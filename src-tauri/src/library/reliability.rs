//! Stored Windows file identities reconnect moved directories without reparsing music.
//! Handles are short-lived: retaining a child handle prevents parent renames on Windows.
use super::*;
use std::{
    fs::{File, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
};
use windows_sys::Win32::Storage::FileSystem::*;

/// A background pass still going after this shows as a library job (a whole-root one at once).
pub(super) const SHOW_BACKGROUND_AFTER: Duration = Duration::from_secs(2);
/// What the library job says while the watcher indexes folder changes.
pub(super) const BACKGROUND_PHASE: &str = "Updating after folder changes…";

pub fn identity(file: &File) -> Result<String> {
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err("Cannot read Windows file identity".into());
    }
    if info.nFileIndexHigh == 0 && info.nFileIndexLow == 0 {
        return Ok(String::new());
    }
    Ok(format!(
        "{}:{}:{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}
fn directory(path: &Path) -> Result<File> {
    crate::profile::reject_reparse(path)?;
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)
}
/// Lower-cased names directly inside `dir` (Windows names are case-insensitive), or None when
/// it cannot be listed. One listing replaces a stat per file; callers only use it to skip
/// the exact check for names it shows, so anything it misses still gets the exact check.
fn listing(dir: &Path) -> Option<std::collections::HashSet<String>> {
    let mut names = std::collections::HashSet::new();
    for entry in std::fs::read_dir(dir).ok()? {
        names.insert(entry.ok()?.file_name().to_string_lossy().to_lowercase());
    }
    Some(names)
}
fn listed(names: &std::collections::HashSet<String>, relative: &str) -> bool {
    Path::new(relative)
        .file_name()
        .is_some_and(|name| names.contains(&name.to_string_lossy().to_lowercase()))
}
/// Whether nothing is at `path` any more. Only "not found" counts: access errors or a drive
/// that stopped answering leave the entry alone.
fn gone(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}
fn by_identity(hint: &File, expected: &str) -> Option<File> {
    let parts = expected
        .split(':')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() != 3 || identity(hint).ok()?.split(':').next()? != parts[0].to_string() {
        return None;
    }
    let descriptor = FILE_ID_DESCRIPTOR {
        dwSize: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: FileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 {
            FileId: ((u64::from(parts[1]) << 32) | u64::from(parts[2])) as i64,
        },
    };
    let handle = unsafe {
        OpenFileById(
            hint.as_raw_handle(),
            &descriptor,
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )
    };
    if handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return None;
    }
    let file = unsafe { File::from_raw_handle(handle) };
    let meta = file.metadata().ok()?;
    if !meta.is_dir()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || identity(&file).ok()?.as_str() != expected
    {
        return None;
    }
    Some(file)
}
impl Library {
    pub fn remember_directory(&self, root: i64, folder: i64, path: &Path) -> Result<String> {
        let file = directory(path)?;
        let id = identity(&file)?;
        if folder != 0 {
            self.directory_stamps
                .lock()
                .map_err(|_| "Folder tracking unavailable")?
                .insert(
                    (root, folder),
                    file.metadata().map_err(err)?.modified().map_err(err)?,
                );
        }
        Ok(id)
    }
    pub fn revision(&self) -> Result<i64> {
        self.connect()?
            .query_row(
                "SELECT value FROM library_meta WHERE key='revision'",
                [],
                |r| r.get(0),
            )
            .map_err(err)
    }
    /// Relinks moved folders and indexes music copied into the roots. Roots on fixed local
    /// disks are watched (`watch`): a move is relinked about half a second after it settles and
    /// new music is indexed 3 s after the copy goes quiet, with a timed check every 30 s as a
    /// safety net. Other roots (USB/SD, network) are checked every 2 s as before, and get no
    /// automatic indexing: copies there still need a rescan.
    pub fn start_sync(self: &Arc<Self>, stop: Arc<AtomicBool>) {
        const ROOTS: Duration = Duration::from_secs(5);
        const RELINK_QUIET: Duration = Duration::from_millis(500);
        const ADD_QUIET: Duration = Duration::from_secs(3);
        const WATCHED: Duration = Duration::from_secs(30);
        let lib = Arc::downgrade(self);
        std::thread::spawn(move || {
            // Once at startup: relink moved folders, then drop what was deleted meanwhile.
            if let Some(lib) = lib.upgrade() {
                if !lib.busy.load(Ordering::Relaxed) {
                    let _ = lib.synchronize(true);
                    let _ = lib.prune_missing(&stop);
                }
            }
            let changes = Arc::new(watch::Changes::default());
            let mut watches = watch::Watches::default();
            let mut all_watched = false;
            let mut roots_read: Option<std::time::Instant> = None;
            let mut next_check = std::time::Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let Some(lib) = lib.upgrade() else {
                    break;
                };
                // Keep the watches in step with the roots (added, removed, relinked, back online).
                if roots_read.is_none_or(|t| t.elapsed() >= ROOTS) {
                    roots_read = Some(std::time::Instant::now());
                    if let Ok(roots) = lib.roots() {
                        all_watched = watches.update(&roots, &changes);
                    }
                }
                let idle = !lib.busy.load(Ordering::Relaxed);
                let relink = idle && changes.take_relink(RELINK_QUIET);
                if idle && (relink || std::time::Instant::now() >= next_check) {
                    let started = std::time::Instant::now();
                    let mut touched = Vec::new();
                    if lib.synchronize_with(false, &mut touched).unwrap_or(false) {
                        roots_read = None;
                    }
                    // Roots without a watch (USB, SD, network, or a watch that failed) learn
                    // of new music from their folders' changed times instead: index the
                    // folders that changed, the way a watch's additions are.
                    for (root, relative) in touched {
                        if watches.watched(root) {
                            continue;
                        }
                        if relative.is_empty() {
                            changes.restore(root, Vec::new(), true);
                        } else {
                            changes.restore(root, vec![PathBuf::from(relative)], false);
                        }
                    }
                    // Unwatched roots: every 2 s, but 19x as long as a pass took when that is
                    // more, so a big library never keeps a core busy (at most ~5%).
                    let pause = if all_watched {
                        WATCHED
                    } else {
                        (started.elapsed() * 19)
                            .clamp(Duration::from_secs(2), Duration::from_secs(30))
                    };
                    next_check = std::time::Instant::now() + pause;
                }
                if !lib.busy.load(Ordering::Relaxed) {
                    for (root, paths, whole) in changes.take_additions(ADD_QUIET) {
                        if let Err((paths, whole)) = lib.index_changes(root, paths, whole) {
                            changes.restore(root, paths, whole);
                        }
                    }
                }
                drop(lib);
                changes.wait(Duration::from_millis(250));
            }
        });
    }
    /// Indexes paths a watch saw added or written under `root` (whole root on overflow), the
    /// way a published import is: relink first, then index only those paths, never prune.
    /// A quick pass runs silently and leaves the visible library job as it was; a whole-root
    /// pass, or one still going after [`SHOW_BACKGROUND_AFTER`], shows as a job the user can
    /// stop. A Rescan pressed meanwhile cancels the pass and takes over. Gives the paths back
    /// when a scan or import holds the library.
    pub(super) fn index_changes(
        self: &Arc<Self>,
        root: i64,
        paths: Vec<PathBuf>,
        whole: bool,
    ) -> std::result::Result<(), (Vec<PathBuf>, bool)> {
        let busy = {
            let mut background = self.background();
            let Some(busy) = self.try_busy() else {
                return Err((paths, whole));
            };
            background.running = true;
            self.background_cancel.store(false, Ordering::SeqCst);
            busy
        };
        self.cancel.store(false, Ordering::SeqCst);
        let shown = self.status().unwrap_or_default();
        // Hidden until shown: the last job keeps its id and state, so the UI reports nothing.
        self.update(|j| {
            *j = Job {
                id: shown.id,
                kind: shown.kind.clone(),
                state: shown.state.clone(),
                phase: BACKGROUND_PHASE.into(),
                errors: shown.errors.clone(),
                ..Default::default()
            }
        });
        let started = std::time::Instant::now();
        let visible = AtomicBool::new(false);
        let show = || {
            // A Rescan pressed meanwhile already owns the visible job.
            let background = self.background();
            if background.queued.is_none() && !visible.swap(true, Ordering::SeqCst) {
                let id = self.sequence.fetch_add(1, Ordering::SeqCst);
                self.update(|j| {
                    j.id = id;
                    j.kind = "index".into();
                    j.state = "running".into();
                    j.errors.clear();
                });
            }
        };
        let (done, finished) = std::sync::mpsc::channel::<()>();
        let result = std::thread::scope(|s| {
            if whole {
                show();
            } else {
                let show = &show;
                s.spawn(move || {
                    if finished.recv_timeout(SHOW_BACKGROUND_AFTER)
                        == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    {
                        show();
                    }
                });
            }
            let result = self.guarded(|| self.index_paths(root, paths, whole));
            drop(done);
            result
        });
        // The timer thread has ended (the scope joined it), so `visible` is settled.
        let mut background = self.background();
        background.running = false;
        if let Some(queued) = background.queued.take() {
            // Keep `busy` for the queued scan, so nothing else can take the library first.
            std::mem::forget(busy);
            self.update(|j| {
                *j = Job {
                    id: j.id,
                    kind: j.kind.clone(),
                    state: j.state.clone(),
                    phase: j.phase.clone(),
                    ..Default::default()
                }
            });
            drop(background);
            self.spawn_scan(queued);
            return Ok(());
        }
        if visible.load(Ordering::SeqCst) {
            self.finish(started, result);
        } else {
            self.update(|j| *j = shown);
        }
        // Let go of `busy` before `background`: a Rescan in between must see one or the other.
        drop(busy);
        drop(background);
        Ok(())
    }
    fn index_paths(&self, root: i64, paths: Vec<PathBuf>, whole: bool) -> Result<()> {
        self.sync_paths()?;
        let Some(root_path) = self.roots()?.into_iter().find(|r| r.id == root) else {
            return Ok(());
        };
        // `roots()` gives display paths (no `\\?\`); `scan_root` only accepts paths under
        // the canonical root, so build the targets from that same form.
        let Ok(root_path) = safe_fs::validate_root(Path::new(&root_path.path), &self.profile)
        else {
            return Ok(());
        };
        let targets = watch::indexable(&root_path, paths, whole);
        if targets.is_empty() {
            return Ok(());
        }
        self.refresh_import(root, &targets, &self.background_cancel)
    }
    /// A track that failed to open is flagged removed when its file (or whole folder) is
    /// gone while the music root itself is reachable. Offline roots and files that still
    /// exist are left alone; a rescan restores anything that comes back.
    pub fn mark_missing(&self, id: i64) -> Result<bool> {
        let db = self.connect()?;
        let Some((root, relative, folder)): Option<(String, String, i64)> = db
            .query_row(
                "SELECT r.path,t.relative,t.folder_id FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.id=?1 AND t.removed=0",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(err(e)),
            })?
        else {
            return Ok(false);
        };
        let root = PathBuf::from(root);
        if !root.is_dir() || root.join(&relative).symlink_metadata().is_ok() {
            return Ok(false);
        }
        let folder_relative: String = db
            .query_row("SELECT relative FROM folders WHERE id=?1", [folder], |r| {
                r.get(0)
            })
            .map_err(err)?;
        let folder_gone = root.join(&folder_relative).symlink_metadata().is_err();
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        let result = (|| -> Result<()> {
            if folder_gone {
                db.execute(
                    "UPDATE library_tracks SET removed=1 WHERE folder_id=?1 AND removed=0",
                    [folder],
                )
                .map_err(err)?;
                db.execute("UPDATE folders SET removed=1 WHERE id=?1", [folder])
                    .map_err(err)?;
            } else {
                db.execute("UPDATE library_tracks SET removed=1 WHERE id=?1", [id])
                    .map_err(err)?;
            }
            db.execute(
                "UPDATE library_meta SET value=value+1 WHERE key='revision'",
                [],
            )
            .map_err(err)?;
            groups::rebuild(&db)
        })();
        match result {
            Ok(()) => db.execute_batch("COMMIT").map_err(err)?,
            Err(e) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        Ok(true)
    }
    /// Flags tracks whose files are gone from reachable music roots. Offline roots are
    /// skipped entirely so an unplugged drive never empties the collection.
    pub fn prune_missing(&self, stop: &AtomicBool) -> Result<u64> {
        let db = self.connect()?;
        let roots: Vec<(i64, String)> = {
            let mut stmt = db.prepare("SELECT id,path FROM roots").map_err(err)?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(err)?;
            rows
        };
        let mut missing: Vec<i64> = Vec::new();
        for (root_id, root) in roots {
            let root = PathBuf::from(root);
            if !root.is_dir() {
                continue;
            }
            let mut stmt = db
                .prepare("SELECT id,relative FROM library_tracks WHERE root_id=?1 AND removed=0")
                .map_err(err)?;
            let tracks = stmt
                .query_map([root_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(err)?;
            // Check directory by directory: one listing replaces a stat per file. A file is
            // only flagged after the exact check, so the listing can never remove a track.
            let mut tracks = tracks;
            let parent = |relative: &str| {
                relative
                    .rsplit_once('/')
                    .map_or("", |(dir, _)| dir)
                    .to_owned()
            };
            tracks.sort_by_cached_key(|(_, relative)| parent(relative));
            let mut current: Option<(String, Option<std::collections::HashSet<String>>)> = None;
            for (id, relative) in tracks {
                if stop.load(Ordering::Relaxed) {
                    return Ok(0);
                }
                let dir = parent(&relative);
                if current.as_ref().map(|(name, _)| name) != Some(&dir) {
                    let names = listing(&root.join(&dir));
                    current = Some((dir, names));
                }
                let seen = current
                    .as_ref()
                    .and_then(|(_, names)| names.as_ref())
                    .is_some_and(|names| listed(names, &relative));
                if !seen && root.join(&relative).symlink_metadata().is_err() {
                    missing.push(id);
                }
            }
        }
        if missing.is_empty() {
            return Ok(0);
        }
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        let result = (|| -> Result<()> {
            let mut update = db
                .prepare("UPDATE library_tracks SET removed=1 WHERE id=?1")
                .map_err(err)?;
            for id in &missing {
                update.execute([id]).map_err(err)?;
            }
            db.execute("UPDATE folders SET removed=1 WHERE removed=0 AND NOT EXISTS(SELECT 1 FROM library_tracks t WHERE t.folder_id=folders.id AND t.removed=0) AND id IN (SELECT DISTINCT folder_id FROM library_tracks WHERE removed=1)",[]).map_err(err)?;
            db.execute(
                "UPDATE library_meta SET value=value+1 WHERE key='revision'",
                [],
            )
            .map_err(err)?;
            groups::rebuild(&db)
        })();
        match result {
            Ok(()) => db.execute_batch("COMMIT").map_err(err)?,
            Err(e) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        Ok(missing.len() as u64)
    }
    pub fn sync_paths(&self) -> Result<bool> {
        self.synchronize(true)
    }
    fn synchronize(&self, wait: bool) -> Result<bool> {
        self.synchronize_with(wait, &mut Vec::new())
    }
    /// `synchronize`, also listing (root id, relative path) of known folders whose modified
    /// time changed in place since the last pass: something inside was added or removed.
    fn synchronize_with(&self, wait: bool, touched: &mut Vec<(i64, String)>) -> Result<bool> {
        // Filesystem work uses a read snapshot. Never reserve the SQLite writer while
        // opening hundreds of directories: interactive likes/settings must stay writable.
        let db = self.connect()?;
        db.execute_batch("BEGIN").map_err(err)?;
        let revision: i64 = db
            .query_row(
                "SELECT value FROM library_meta WHERE key='revision'",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        let roots = self.roots()?;
        let mut root_updates = Vec::new();
        let mut folder_updates = Vec::new();
        let mut file_updates = Vec::new();
        // Folders and tracks deleted (or moved out of their root) while Selecta runs.
        let mut gone_folders: Vec<i64> = Vec::new();
        let mut gone_tracks: Vec<i64> = Vec::new();
        let old_stamps = self
            .directory_stamps
            .lock()
            .map_err(|_| "Folder tracking unavailable")?
            .clone();
        let mut next_stamps = std::collections::HashMap::new();
        let mut changed = false;
        let audit = wait
            || self
                .sync_audit
                .fetch_add(1, Ordering::Relaxed)
                .is_multiple_of(15);
        for root in &roots {
            let old: PathBuf = db
                .query_row("SELECT path FROM roots WHERE id=?", [root.id], |r| {
                    r.get::<_, String>(0)
                })
                .map(PathBuf::from)
                .map_err(err)?;
            let expected: String = db
                .query_row(
                    "SELECT file_identity FROM roots WHERE id=?",
                    [root.id],
                    |r| r.get(0),
                )
                .map_err(err)?;
            let found = directory(&old)
                .ok()
                .filter(|f| expected.is_empty() || identity(f).ok().as_deref() == Some(&expected))
                .or_else(|| {
                    if expected.is_empty() {
                        return None;
                    }
                    let hint = old.ancestors().skip(1).find_map(|p| directory(p).ok())?;
                    if let Some(file) = by_identity(&hint, &expected) {
                        return Some(file);
                    }
                    std::fs::read_dir(old.parent()?)
                        .ok()?
                        .take(4096)
                        .filter_map(|e| e.ok())
                        .filter_map(|e| directory(&e.path()).ok())
                        .find(|f| identity(f).ok().as_deref() == Some(&expected))
                });
            let Some(root_file) = found else {
                continue;
            };
            let actual = safe_fs::handle_path(&root_file)?;
            let Ok(actual) = safe_fs::validate_root(&actual, &self.profile) else {
                continue;
            };
            let key = path_key(&actual.to_string_lossy());
            let overlaps:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM roots WHERE id<>?1 AND (path_key=?2 OR substr(path_key,1,length(?2)+1)=?2||'\' OR substr(?2,1,length(path_key)+1)=path_key||'\'))",params![root.id,key],|r|r.get(0)).map_err(err)?;
            if overlaps {
                continue;
            }
            let actual_id = identity(&root_file)?;
            if old != actual || expected != actual_id || root.status == "offline" {
                changed |= old != actual || root.status == "offline";
                root_updates.push((root.id, actual.clone(), actual_id));
            }
            let mut stmt=db.prepare("SELECT id,relative,file_identity FROM folders WHERE root_id=? AND removed=0 ORDER BY length(relative)").map_err(err)?;
            let folders = stmt
                .query_map([root.id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(err)?;
            let (mut root_gone_folders, mut root_gone_tracks) = (Vec::new(), Vec::new());
            for (id, relative, expected) in folders {
                // Ordinary polling needs no directory handle. Exact identity audits
                // and changed/missing paths use short-lived handles only.
                if !audit && !expected.is_empty() {
                    if let Ok(metadata) = std::fs::symlink_metadata(actual.join(&relative)) {
                        if metadata.is_dir()
                            && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                        {
                            if let Ok(stamp) = metadata.modified() {
                                if old_stamps.get(&(root.id, id)) == Some(&stamp) {
                                    next_stamps.insert((root.id, id), stamp);
                                    continue;
                                }
                            }
                        }
                    }
                }
                let found = directory(&actual.join(&relative))
                    .ok()
                    .filter(|f| {
                        expected.is_empty() || identity(f).ok().as_deref() == Some(&expected)
                    })
                    .or_else(|| by_identity(&root_file, &expected));
                let Some(file) = found else {
                    if gone(&actual.join(&relative)) {
                        root_gone_folders.push(id);
                    }
                    continue;
                };
                let path = safe_fs::handle_path(&file)?;
                if crate::profile::reject_reparse(&path).is_err() {
                    continue;
                }
                // Found by identity outside the root (the Recycle Bin, another folder): gone
                // from this root.
                let Ok(next) = path.strip_prefix(&actual) else {
                    if gone(&actual.join(&relative)) {
                        root_gone_folders.push(id);
                    }
                    continue;
                };
                let next = next.to_string_lossy().replace('\\', "/");
                let actual_id = identity(&file)?;
                if next != relative || expected != actual_id {
                    changed |= next != relative;
                    folder_updates.push((id, next.clone(), actual_id, next != relative));
                }
                let stamp = file.metadata().map_err(err)?.modified().map_err(err)?;
                next_stamps.insert((root.id, id), stamp);
                if next == relative
                    && old_stamps
                        .get(&(root.id, id))
                        .is_some_and(|old| *old != stamp)
                {
                    touched.push((root.id, relative.clone()));
                }
                if old_stamps.get(&(root.id, id)) != Some(&stamp) || next != relative {
                    let (updates, gone) = plan_filenames(&db, root.id, id, &actual, &path)?;
                    changed |= !updates.is_empty();
                    file_updates.extend(updates);
                    root_gone_tracks.extend(gone);
                }
            }
            // A drive that went away during the pass makes everything look gone: keep it all.
            if actual.is_dir() {
                gone_folders.append(&mut root_gone_folders);
                gone_tracks.append(&mut root_gone_tracks);
            }
        }
        db.execute_batch("COMMIT").map_err(err)?;
        changed |= !gone_folders.is_empty() || !gone_tracks.is_empty();
        if root_updates.is_empty()
            && folder_updates.is_empty()
            && file_updates.is_empty()
            && gone_folders.is_empty()
            && gone_tracks.is_empty()
        {
            *self
                .directory_stamps
                .lock()
                .map_err(|_| "Folder tracking unavailable")? = next_stamps;
            return Ok(false);
        }
        if !wait {
            db.busy_timeout(Duration::ZERO).map_err(err)?;
        }
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        let current: i64 = db
            .query_row(
                "SELECT value FROM library_meta WHERE key='revision'",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        if current != revision {
            db.execute_batch("ROLLBACK").map_err(err)?;
            return Ok(false);
        }
        let result = (|| -> Result<()> {
            for (id, path, identity) in root_updates {
                db.execute("UPDATE roots SET path=?1,path_key=?2,label=?3,file_identity=?4,status=CASE WHEN status='offline' THEN 'online' ELSE status END,error=CASE WHEN status='offline' THEN NULL ELSE error END WHERE id=?5",params![path.to_string_lossy(),path_key(&path.to_string_lossy()),text(&path.file_name().unwrap_or_default().to_string_lossy()),identity,id]).map_err(err)?;
            }
            // Reserve temporary keys for mutually renamed folders/tracks inside this transaction.
            for (id, _, _, moved) in &folder_updates {
                if *moved {
                    db.execute(
                        "UPDATE folders SET path_key=char(0)||'relink-'||id WHERE id=?",
                        [id],
                    )
                    .map_err(err)?;
                    db.execute("UPDATE library_tracks SET path_key=char(0)||'relink-'||id WHERE folder_id=?",[id]).map_err(err)?;
                }
            }
            for (id, relative, identity, moved) in folder_updates {
                if moved {
                    relocate_folder(&db, id, &relative)?;
                }
                db.execute(
                    "UPDATE folders SET file_identity=?1 WHERE id=?2",
                    params![identity, id],
                )
                .map_err(err)?;
            }
            for (id, relative, folder) in file_updates {
                relocate_track(&db, id, &relative, &folder)?;
            }
            // Flagged, not deleted: a rescan, or the folder coming back, restores the same ids.
            for id in &gone_folders {
                db.execute(
                    "UPDATE library_tracks SET removed=1 WHERE folder_id=?1 AND removed=0",
                    [id],
                )
                .map_err(err)?;
                db.execute("UPDATE folders SET removed=1 WHERE id=?1", [id])
                    .map_err(err)?;
            }
            for id in &gone_tracks {
                db.execute("UPDATE library_tracks SET removed=1 WHERE id=?1", [id])
                    .map_err(err)?;
            }
            if changed {
                db.execute(
                    "UPDATE library_meta SET value=value+1 WHERE key='revision'",
                    [],
                )
                .map_err(err)?;
                groups::rebuild(&db)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                db.execute_batch("COMMIT").map_err(err)?;
                *self
                    .directory_stamps
                    .lock()
                    .map_err(|_| "Folder tracking unavailable")? = next_stamps;
                Ok(changed)
            }
            Err(error) => {
                let _ = db.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

fn relocate_folder(db: &Connection, id: i64, relative: &str) -> Result<()> {
    db.execute(
        "UPDATE folders SET relative=?1,path_key=?2,name=?3 WHERE id=?4",
        params![
            relative,
            path_key(relative),
            text(
                &Path::new(relative)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            ),
            id
        ],
    )
    .map_err(err)?;
    let mut stmt = db
        .prepare("SELECT id,relative FROM library_tracks WHERE folder_id=?")
        .map_err(err)?;
    let tracks = stmt
        .query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    for (track, old) in tracks {
        let name = old.rsplit('/').next().ok_or("Missing filename")?;
        let next = if relative.is_empty() {
            name.to_owned()
        } else {
            format!("{relative}/{name}")
        };
        relocate_track(db, track, &next, relative)?;
    }
    Ok(())
}
pub fn relocate_track(db: &Connection, id: i64, relative: &str, folder: &str) -> Result<()> {
    let edition = super::scan::edition_folder(folder);
    db.execute("UPDATE library_tracks SET relative=?1,path_key=?2||CASE WHEN cue_index>0 THEN char(31)||cue_index ELSE '' END,folder_key=?3,album_key=json_set(album_key,'$[1]',?4) WHERE id=?5", params![relative,path_key(relative),path_key(folder),path_key(&edition),id]).map_err(err)?;
    let search:String=db.query_row("SELECT title||char(10)||artist||char(10)||album||char(10)||album_artist||char(10)||genre||char(10)||relative||char(10)||edition||char(10)||composer||char(10)||work||char(10)||movement||char(10)||conductor||char(10)||performer FROM library_tracks WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    db.execute(
        "UPDATE library_tracks SET search_text=?1 WHERE id=?2",
        params![search::normalize(&search), id],
    )
    .map_err(err)?;
    let annotated: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM annotations WHERE track_id=?)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if annotated {
        personal::apply(db, id)?;
    }
    Ok(())
}

/// (track id, new relative path, its folder's relative path) for a track renamed in place.
type Rename = (i64, String, String);
/// Tracks in `folder` renamed in place, and the ids of tracks whose files are gone.
fn plan_filenames(
    db: &Connection,
    root_id: i64,
    folder_id: i64,
    root: &Path,
    folder: &Path,
) -> Result<(Vec<Rename>, Vec<i64>)> {
    let mut stmt = db
        .prepare(
            "SELECT id,relative,file_identity FROM library_tracks WHERE folder_id=? AND removed=0",
        )
        .map_err(err)?;
    let missing = stmt
        .query_map([folder_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    // At startup every folder lands here, so list each folder once instead of
    // statting every track; only names the listing lacks get the exact check.
    let names = listing(folder);
    let missing = missing
        .into_iter()
        .filter(|(_, path, _)| {
            let here = root.join(path);
            let in_listing = here.parent() == Some(folder)
                && names.as_ref().is_some_and(|names| listed(names, path));
            !in_listing && !here.exists()
        })
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // Renamed in place (same identity, new name) is relinked; anything else whose file is
    // really gone was deleted or moved away, and is flagged removed.
    let mut matched = std::collections::HashSet::new();
    let mut updates = Vec::new();
    if missing.iter().any(|(_, _, expected)| !expected.is_empty()) {
        renamed(
            db,
            root_id,
            root,
            folder,
            &missing,
            &mut matched,
            &mut updates,
        )?;
    }
    let gone = missing
        .iter()
        .filter(|(id, path, _)| !matched.contains(id) && gone(&root.join(path)))
        .map(|(id, _, _)| *id)
        .collect();
    Ok((updates, gone))
}
/// Missing tracks found again in `folder` under another name, by file identity.
fn renamed(
    db: &Connection,
    root_id: i64,
    root: &Path,
    folder: &Path,
    missing: &[(i64, String, String)],
    matched: &mut std::collections::HashSet<i64>,
    updates: &mut Vec<Rename>,
) -> Result<()> {
    let relative_folder = folder
        .strip_prefix(root)
        .map_err(err)?
        .to_string_lossy()
        .replace('\\', "/");
    for entry in std::fs::read_dir(folder).map_err(err)?.take(10000) {
        let path = entry.map_err(err)?.path();
        if !path.is_file() {
            continue;
        }
        let Ok(file) = safe_fs::open(root, &path) else {
            continue;
        };
        let identity = identity(&file)?;
        if identity.is_empty() {
            continue;
        }
        // Every track of the file (cue sheet entries share one) is still here, not gone.
        matched.extend(
            missing
                .iter()
                .filter(|(_, _, expected)| expected == &identity)
                .map(|(id, _, _)| *id),
        );
        if let Some((id, old, _)) = missing
            .iter()
            .find(|(_, _, expected)| expected == &identity)
        {
            let relative = path
                .strip_prefix(root)
                .map_err(err)?
                .to_string_lossy()
                .replace('\\', "/");
            let occupied:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM library_tracks WHERE root_id=?1 AND path_key=?2||coalesce((SELECT CASE WHEN cue_index>0 THEN char(31)||cue_index ELSE '' END FROM library_tracks WHERE id=?3),'') AND id<>?3)",params![root_id,path_key(&relative),id],|r|r.get(0)).map_err(err)?;
            if !occupied && &relative != old {
                updates.push((*id, relative, relative_folder.clone()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_changed_in_place_are_reported_for_polling() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("poll-roots-{}-{}", std::process::id(), now()));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        fixtures::create_wav(&music.join("Album/01.wav"), 0.2).unwrap();
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        let pass = || {
            let mut touched = Vec::new();
            lib.synchronize_with(false, &mut touched).unwrap();
            touched
        };
        // The first pass only learns the folders' times.
        pass();
        assert!(pass().is_empty(), "nothing changed");
        fixtures::create_wav(&music.join("Album/02.wav"), 0.2).unwrap();
        let touched: Vec<String> = pass().into_iter().map(|(_, r)| r).collect();
        assert_eq!(touched, ["Album"]);
        std::fs::create_dir(music.join("New Album")).unwrap();
        let touched: Vec<String> = pass().into_iter().map(|(_, r)| r).collect();
        assert_eq!(touched, [""], "a new top-level folder touches the root");
    }

    /// Deleting an album folder, or a track's file, while Selecta runs drops it from the
    /// library at the next sync pass, without waiting for a restart, a rescan or a failed play.
    #[test]
    fn sync_drops_deleted_folders_and_files_but_relinks_renames() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("sync-deleted-{}-{}", std::process::id(), now()));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        for name in [
            "Gone/01.wav",
            "Gone/Disc 2/01.wav",
            "Kept/01.wav",
            "Kept/02.wav",
            "Kept/03.wav",
        ] {
            fixtures::create_wav(&music.join(name), 0.2).unwrap();
        }
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        let live = || -> Vec<String> {
            let db = lib.connect().unwrap();
            let mut stmt = db
                .prepare("SELECT relative FROM library_tracks WHERE removed=0 ORDER BY relative")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .collect::<std::result::Result<_, _>>()
                .unwrap()
        };
        let pass = || lib.synchronize_with(false, &mut Vec::new()).unwrap();
        pass();
        assert_eq!(live().len(), 5);
        let revision = lib.revision().unwrap();
        std::fs::remove_dir_all(music.join("Gone")).unwrap();
        std::fs::remove_file(music.join("Kept/02.wav")).unwrap();
        std::fs::rename(music.join("Kept/03.wav"), music.join("Kept/03 renamed.wav")).unwrap();
        assert!(pass(), "the pass reports a change");
        assert_eq!(live(), ["Kept/01.wav", "Kept/03 renamed.wav"]);
        assert!(lib.revision().unwrap() > revision, "views refresh");
        let removed_folders: i64 = lib
            .connect()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM folders WHERE removed=1 AND relative LIKE 'Gone%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(removed_folders, 2);
        assert!(!pass(), "nothing left to drop");
        // Coming back restores the same entry.
        fixtures::create_wav(&music.join("Kept/02.wav"), 0.2).unwrap();
        lib.scan(None).unwrap();
        assert_eq!(live().len(), 3);
    }
}
