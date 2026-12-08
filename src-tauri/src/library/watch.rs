//! Windows folder-change notifications (`ReadDirectoryChangesW`) for music roots, so folder
//! moves are relinked within about a second and music copied in (from another drive, too) is
//! indexed without a manual rescan.
//!
//! Only roots on fixed, non-hot-plug local disks are watched: an open watch handle would stop
//! Windows ejecting a USB/SD drive, and network shares can drop notifications. Those roots keep
//! the timed check in `start_sync`. A watch holds one directory handle on the root, which (as for
//! any open folder) stops a folder *above* the root from being renamed while Selecta runs; the root
//! itself and everything inside it can still be renamed or moved.
//!
//! Watches never write: they only record which root paths changed. The sync loop then relinks
//! (`synchronize`) and indexes the new or changed paths (`refresh_import`, which never prunes).
use super::*;
use std::{
    collections::HashMap,
    fs::File,
    os::windows::{ffi::OsStrExt, io::AsRawHandle, io::FromRawHandle},
    sync::Condvar,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, ERROR_NOTIFY_ENUM_DIR, HANDLE, INVALID_HANDLE_VALUE,
        WAIT_TIMEOUT,
    },
    Storage::FileSystem::*,
    System::{
        Ioctl::{
            PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY,
            STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
        },
        Threading::CreateEventW,
        IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
    },
};

/// Paths per root before a root is treated as "changed everywhere" (refreshed from its top).
const MAX_PATHS: usize = 4096;
const BUFFER: usize = 64 * 1024;
/// `GetDriveTypeW` result for a fixed disk (WindowsProgramming, not otherwise needed).
const DRIVE_FIXED: u32 = 3;

#[derive(Default)]
struct Pending {
    /// Relative paths that were added, written or renamed into place.
    paths: Vec<PathBuf>,
    /// Too many changes, or Windows dropped some: refresh the whole root.
    overflow: bool,
    /// Something moved, was renamed or removed: relink.
    relink: bool,
    last: Option<Instant>,
}

/// Changes recorded by the watches, read by the sync loop.
#[derive(Default)]
pub(super) struct Changes {
    roots: Mutex<HashMap<i64, Pending>>,
    wake: Condvar,
}
impl Changes {
    fn record(&self, root: i64, f: impl FnOnce(&mut Pending)) {
        if let Ok(mut roots) = self.roots.lock() {
            let pending = roots.entry(root).or_default();
            f(pending);
            pending.last = Some(Instant::now());
        }
        self.wake.notify_all();
    }
    /// True (once) when some root asked for a relink and has been quiet for `quiet`.
    pub(super) fn take_relink(&self, quiet: Duration) -> bool {
        let Ok(mut roots) = self.roots.lock() else {
            return false;
        };
        let mut any = false;
        for pending in roots.values_mut() {
            if pending.relink && pending.last.is_some_and(|t| t.elapsed() >= quiet) {
                pending.relink = false;
                any = true;
            }
        }
        any
    }
    /// Roots with additions that have been quiet for `quiet`: (root, relative paths, whole root).
    pub(super) fn take_additions(&self, quiet: Duration) -> Vec<(i64, Vec<PathBuf>, bool)> {
        let Ok(mut roots) = self.roots.lock() else {
            return vec![];
        };
        let ready: Vec<i64> = roots
            .iter()
            .filter(|(_, p)| {
                (p.overflow || !p.paths.is_empty()) && p.last.is_some_and(|t| t.elapsed() >= quiet)
            })
            .map(|(id, _)| *id)
            .collect();
        ready
            .into_iter()
            .filter_map(|id| {
                let pending = roots.get_mut(&id)?;
                let paths = std::mem::take(&mut pending.paths);
                let overflow = std::mem::take(&mut pending.overflow);
                Some((id, paths, overflow))
            })
            .collect()
    }
    /// Puts additions back after a refresh could not run (e.g. a scan started meanwhile).
    pub(super) fn restore(&self, root: i64, paths: Vec<PathBuf>, overflow: bool) {
        self.record(root, |p| {
            p.overflow |= overflow || p.paths.len() + paths.len() > MAX_PATHS;
            if !p.overflow {
                p.paths.extend(paths);
            }
        });
    }
    /// Waits up to `timeout` for a new change.
    pub(super) fn wait(&self, timeout: Duration) {
        if let Ok(roots) = self.roots.lock() {
            let _ = self.wake.wait_timeout(roots, timeout);
        }
    }
}

/// The outermost of `paths`: a path whose ancestor is also listed is covered by that ancestor.
pub(super) fn outermost(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort_by_key(|p| p.components().count());
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !kept.iter().any(|k| path.starts_with(k)) {
            kept.push(path);
        }
    }
    kept
}

/// One root's watch thread. Dropping it stops the thread within half a second.
struct Watch {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The current set of watches, kept in step with the roots.
#[derive(Default)]
pub(super) struct Watches {
    active: HashMap<i64, Watch>,
    /// Roots that cannot be watched (removable, network, failed), with when to try again.
    skipped: HashMap<i64, (PathBuf, Instant)>,
}
impl Watches {
    /// Starts and stops watches to match `roots`. Returns true when every reachable root is
    /// watched, so the timed check can slow down.
    /// Whether a live watch reports this root's changes.
    pub(super) fn watched(&self, root: i64) -> bool {
        self.active
            .get(&root)
            .is_some_and(|w| w.alive.load(Ordering::Relaxed))
    }
    pub(super) fn update(&mut self, roots: &[Root], changes: &Arc<Changes>) -> bool {
        self.active.retain(|id, w| {
            w.alive.load(Ordering::Relaxed)
                && roots
                    .iter()
                    .any(|r| r.id == *id && Path::new(&r.path) == w.path)
        });
        self.skipped.retain(|id, (path, _)| {
            roots
                .iter()
                .any(|r| r.id == *id && Path::new(&r.path) == path)
        });
        let mut all = true;
        for root in roots {
            if self.active.contains_key(&root.id) {
                continue;
            }
            let path = PathBuf::from(&root.path);
            if self
                .skipped
                .get(&root.id)
                .is_some_and(|(_, retry)| Instant::now() < *retry)
            {
                all = false;
                continue;
            }
            match watchable(&path).then(|| start(root.id, &path, changes.clone())) {
                Some(Some(watch)) => {
                    self.skipped.remove(&root.id);
                    self.active.insert(root.id, watch);
                }
                _ => {
                    all = false;
                    // Retry now and then: a drive may come online or the folder reappear.
                    self.skipped
                        .insert(root.id, (path, Instant::now() + Duration::from_secs(60)));
                }
            }
        }
        all
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// A root can be watched when it is a folder on a fixed local disk that is not on a hot-plug
/// bus (USB, FireWire, SD/MMC), so an open handle never blocks ejecting a drive.
fn watchable(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    let mut volume = [0u16; 261];
    if unsafe {
        GetVolumePathNameW(
            wide(path).as_ptr(),
            volume.as_mut_ptr(),
            volume.len() as u32,
        )
    } == 0
        || unsafe { GetDriveTypeW(volume.as_ptr()) } != DRIVE_FIXED
    {
        return false;
    }
    let mut name = [0u16; 64];
    if unsafe {
        GetVolumeNameForVolumeMountPointW(volume.as_ptr(), name.as_mut_ptr(), name.len() as u32)
    } == 0
    {
        return false;
    }
    // `\\?\Volume{…}\` names the root folder; without the slash it names the device.
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    if end == 0 || name[end - 1] != u16::from(b'\\') {
        return false;
    }
    name[end - 1] = 0;
    let device = unsafe {
        CreateFileW(
            name.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if device == INVALID_HANDLE_VALUE {
        return false;
    }
    let device = unsafe { File::from_raw_handle(device) };
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut descriptor: STORAGE_DEVICE_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            device.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast(),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&mut descriptor as *mut STORAGE_DEVICE_DESCRIPTOR).cast(),
            std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0
        && !descriptor.RemovableMedia
        && ![BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc].contains(&descriptor.BusType)
}

/// Opens `path` for change notifications and starts its thread; None if it cannot be opened.
/// Returns once the first change request is queued, so nothing written after this is missed.
fn start(root: i64, path: &Path, changes: Arc<Changes>) -> Option<Watch> {
    crate::profile::reject_reparse(path).ok()?;
    let handle = unsafe {
        CreateFileW(
            wide(path).as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let directory = unsafe { File::from_raw_handle(handle) };
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let alive = Arc::new(AtomicBool::new(true));
    let watch = Watch {
        path: path.to_owned(),
        stop: stop.clone(),
        alive: alive.clone(),
    };
    let opened = path.to_owned();
    let (armed, queued) = std::sync::mpsc::sync_channel(1);
    // A HANDLE is a raw pointer (not Send); the thread owns this event from here on.
    let event = event as usize;
    std::thread::spawn(move || {
        let event = event as HANDLE;
        run(root, &opened, &directory, event, &changes, &stop, armed);
        unsafe { CloseHandle(event) };
        alive.store(false, Ordering::Relaxed);
    });
    match queued.recv_timeout(Duration::from_secs(2)) {
        Ok(false) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        _ => Some(watch),
    }
}

fn run(
    root: i64,
    opened: &Path,
    directory: &File,
    event: HANDLE,
    changes: &Changes,
    stop: &AtomicBool,
    armed: std::sync::mpsc::SyncSender<bool>,
) {
    let mut armed = Some(armed);
    let handle = directory.as_raw_handle();
    // u32 alignment is required for FILE_NOTIFY_INFORMATION records.
    let mut buffer = vec![0u32; BUFFER / 4];
    let mut checked = Instant::now();
    loop {
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event;
        let issued = unsafe {
            ReadDirectoryChangesW(
                handle,
                buffer.as_mut_ptr().cast(),
                BUFFER as u32,
                1,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                std::ptr::null_mut(),
                &mut overlapped,
                None,
            )
        };
        if let Some(armed) = armed.take() {
            let _ = armed.send(issued != 0);
        }
        if issued == 0 {
            return;
        }
        let mut bytes = 0u32;
        loop {
            if unsafe { GetOverlappedResultEx(handle, &overlapped, &mut bytes, 500, 0) } != 0 {
                break;
            }
            let error = unsafe { GetLastError() };
            if error == ERROR_NOTIFY_ENUM_DIR {
                // Windows dropped notifications; treat the whole root as changed.
                bytes = 0;
                break;
            }
            if error != WAIT_TIMEOUT || stop.load(Ordering::Relaxed) {
                // The buffer must outlive the request: cancel and wait for it to finish.
                unsafe {
                    CancelIoEx(handle, &overlapped);
                    GetOverlappedResult(handle, &overlapped, &mut bytes, 1);
                }
                return;
            }
            // The root itself was renamed or moved (no event inside it): relink promptly.
            if checked.elapsed() >= Duration::from_secs(2) {
                checked = Instant::now();
                let moved =
                    safe_fs::handle_path(directory).is_ok_and(|now| !same_place(&now, opened));
                if moved {
                    changes.record(root, |p| p.relink = true);
                }
            }
        }
        if bytes == 0 {
            changes.record(root, |p| {
                p.overflow = true;
                p.relink = true;
                p.paths.clear();
            });
            continue;
        }
        let data =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), bytes as usize) };
        record(root, data, changes);
    }
}

/// Whether two spellings name the same folder. The handle's path comes back verbatim
/// (`\\?\C:\…`) while roots are opened by their display path (`C:\…`), so compare display forms.
fn same_place(a: &Path, b: &Path) -> bool {
    path_key(&display_path(a)) == path_key(&display_path(b))
}

/// Reads FILE_NOTIFY_INFORMATION records into `changes`.
fn record(root: i64, data: &[u8], changes: &Changes) {
    let mut added = Vec::new();
    let mut relink = false;
    let mut at = 0usize;
    while at + 12 <= data.len() {
        let word = |offset: usize| {
            u32::from_le_bytes(
                data[at + offset..at + offset + 4]
                    .try_into()
                    .unwrap_or([0; 4]),
            )
        };
        let (next, action, length) = (word(0) as usize, word(4), word(8) as usize);
        let name: Vec<u16> = data
            .get(at + 12..at + 12 + length)
            .unwrap_or_default()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let relative = PathBuf::from(String::from_utf16_lossy(&name));
        match action {
            FILE_ACTION_ADDED | FILE_ACTION_MODIFIED | FILE_ACTION_RENAMED_NEW_NAME => {
                relink |= action == FILE_ACTION_RENAMED_NEW_NAME;
                added.push(relative);
            }
            _ => relink = true,
        }
        if next == 0 {
            break;
        }
        at += next;
    }
    changes.record(root, |p| {
        p.relink |= relink;
        if p.overflow || p.paths.len() + added.len() > MAX_PATHS {
            p.overflow = true;
            p.paths.clear();
        } else {
            p.paths.extend(added);
            if p.paths.len() > 256 {
                let paths = std::mem::take(&mut p.paths);
                p.paths = outermost(paths);
            }
        }
    });
}

/// The paths worth indexing under `root`: folders, audio and cue files that still exist and
/// are not reparse points. Whole-root changes list the root's top-level entries.
pub(super) fn indexable(root: &Path, relative: Vec<PathBuf>, whole: bool) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> = if whole {
        std::fs::read_dir(root)
            .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default()
    } else {
        outermost(relative)
            .into_iter()
            .map(|r| root.join(r))
            .collect()
    };
    paths
        .into_iter()
        .filter(|path| {
            let Ok(meta) = path.symlink_metadata() else {
                return false;
            };
            if crate::profile::reject_reparse(path).is_err() {
                return false;
            }
            meta.is_dir()
                || path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .is_some_and(|e| e == "cue" || scan::FORMATS.contains(&e.as_str()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_outermost_keeps_only_top_paths() {
        let kept = outermost(vec![
            PathBuf::from(r"Artist\Album\01.flac"),
            PathBuf::from(r"Artist\Album"),
            PathBuf::from(r"Other\02.flac"),
            PathBuf::from(r"Artist\Album\02.flac"),
        ]);
        assert_eq!(
            kept,
            vec![
                PathBuf::from(r"Artist\Album"),
                PathBuf::from(r"Other\02.flac")
            ]
        );
    }

    #[test]
    fn watch_same_place_ignores_verbatim_prefix_and_case() {
        assert!(same_place(
            Path::new(r"\\?\C:\Music\Albums"),
            Path::new(r"c:\music\albums")
        ));
        assert!(same_place(
            Path::new(r"\\?\UNC\server\share\Music"),
            Path::new(r"\\server\share\music")
        ));
        assert!(!same_place(
            Path::new(r"\\?\C:\Music\Albums"),
            Path::new(r"C:\Music\Albums 2")
        ));
    }

    /// Roots reach the watch by their display path (`Library::roots`), not the verbatim one:
    /// a quiet root must not ask for a relink every 2 s.
    #[test]
    fn watch_on_display_path_stays_quiet() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("watch-quiet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shown = PathBuf::from(display_path(&std::fs::canonicalize(&dir).unwrap()));
        let changes = Arc::new(Changes::default());
        let watch = start(3, &shown, changes.clone()).expect("watch starts");
        std::thread::sleep(Duration::from_millis(2600));
        assert!(
            !changes.take_relink(Duration::ZERO),
            "quiet root asked for a relink"
        );
        drop(watch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn watch_reports_new_music_and_ignores_other_files() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "watch-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let changes = Arc::new(Changes::default());
        let watch = start(7, &dir, changes.clone()).expect("watch starts");
        std::fs::create_dir_all(dir.join("Artist").join("Album")).unwrap();
        std::fs::write(dir.join("Artist").join("Album").join("01.flac"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        let mut found = Vec::new();
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(100));
            found.extend(changes.take_additions(Duration::ZERO));
            if !found.is_empty() {
                std::thread::sleep(Duration::from_millis(300));
                found.extend(changes.take_additions(Duration::ZERO));
                break;
            }
        }
        assert!(!found.is_empty(), "no change reported");
        assert!(found.iter().all(|(root, _, _)| *root == 7));
        let relative: Vec<PathBuf> = found.into_iter().flat_map(|(_, p, _)| p).collect();
        let paths = indexable(&dir, relative, false);
        assert_eq!(paths, vec![dir.join("Artist")]);
        drop(watch);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
