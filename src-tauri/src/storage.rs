//! Settings › Storage: what the profile holds on disk, one size limit for everything Selecta can
//! rebuild (preview clips, spectrum analysis, the window's web cache), and resets.
//!
//! The web cache and the resets touch files that are in use while Selecta runs (WebView2's
//! folders, the databases), so they are written to `storage-pending.json` and done by the next
//! start, right after the profile lock is taken and before anything opens them.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

const MB: u64 = 1024 * 1024;
/// The cache sizes a user can pick.
pub const LIMITS: [u64; 5] = [250 * MB, 500 * MB, 1024 * MB, 2048 * MB, 5120 * MB];
const DEFAULT_LIMIT: u64 = 500 * MB;
const PREFS_FILE: &str = "storage.json";
const PENDING_FILE: &str = "storage-pending.json";
/// WebView2's caches: rebuilt as the window needs them.
const WEB_CACHES: [&str; 3] = [
    "webview/EBWebView/Default/Cache",
    "webview/EBWebView/Default/Code Cache",
    "webview/EBWebView/Default/GPUCache",
];
/// Where the window keeps its own settings (view, sort, appearance, ...).
const LOCAL_STORAGE: &str = "webview/EBWebView/Default/Local Storage";
/// Files that hold only settings and sign-ins; a settings reset removes them.
const SETTINGS_FILES: [&str; 7] = [
    "preferences.sqlite3",
    "preferences.sqlite3-wal",
    "preferences.sqlite3-shm",
    "updates.json",
    "window-state.json",
    "mini-window.json",
    PREFS_FILE,
];
/// What a full reset keeps: the profile's identity, its lock, and the backups it adds to.
const KEPT: [&str; 3] = [".selecta-profile", "session.lock", "backups"];

static LIMIT: AtomicU64 = AtomicU64::new(DEFAULT_LIMIT);
static RELAUNCH: AtomicBool = AtomicBool::new(false);

/// The caches that share the limit.
pub enum Cache {
    Previews,
    Spectrum,
    Web,
}

/// This cache's share of the limit: half for spectrum analysis, a quarter each for preview clips
/// and the web cache, so together they stay under the size the user picked.
pub fn budget(cache: Cache) -> u64 {
    let limit = LIMIT.load(Ordering::Relaxed);
    match cache {
        Cache::Spectrum => limit / 2,
        Cache::Previews | Cache::Web => limit / 4,
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    cache_limit: Option<u64>,
}

#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Pending {
    reset: Option<Scope>,
    clear_web_cache: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// Settings, sign-ins and the window's saved state; the library stays.
    Settings,
    /// Everything but the backups.
    Everything,
}

/// Runs right after the profile is locked, before anything opens its files: does a reset or
/// web-cache clear the last run asked for, then loads the cache limit. Never stops the start:
/// what fails is reported and left as it was.
pub fn prepare(root: &Path) {
    let pending_path = root.join(PENDING_FILE);
    if crate::profile::reject_reparse(&pending_path).is_ok() {
        if let Ok(bytes) = fs::read(&pending_path) {
            let pending: Pending = serde_json::from_slice(&bytes).unwrap_or_default();
            // Gone first: a reset that fails part way must not run again on every start.
            let _ = fs::remove_file(&pending_path);
            if let Err(error) = apply(root, &pending) {
                eprintln!("Selecta: {error}");
            }
        }
    }
    LIMIT.store(
        read_prefs(root).cache_limit.unwrap_or(DEFAULT_LIMIT),
        Ordering::Relaxed,
    );
}

fn apply(root: &Path, pending: &Pending) -> Result<(), String> {
    if let Some(scope) = pending.reset {
        // The way back: the databases as they were, beside the update backups.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        crate::profile::backup_databases(
            root,
            &format!("reset-{stamp}"),
            env!("CARGO_PKG_VERSION"),
        )?;
        match scope {
            Scope::Settings => {
                for name in SETTINGS_FILES.iter().chain([&LOCAL_STORAGE]) {
                    remove(&root.join(name))?;
                }
            }
            Scope::Everything => {
                for entry in fs::read_dir(root).map_err(|e| e.to_string())?.flatten() {
                    if !KEPT.iter().any(|kept| entry.file_name() == *kept) {
                        remove(&entry.path())?;
                    }
                }
            }
        }
    }
    if pending.clear_web_cache {
        for name in WEB_CACHES {
            remove(&root.join(name))?;
        }
    }
    Ok(())
}

/// Removes a file or folder, waiting a little for the last run's WebView2 processes to let go.
fn remove(path: &Path) -> Result<(), String> {
    crate::profile::reject_reparse(path)?;
    let mut last = String::new();
    for attempt in 0..20 {
        let result = match fs::symlink_metadata(path) {
            Err(_) => return Ok(()),
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
        };
        match result {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        if attempt < 19 {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Err(format!("Could not remove {}: {last}", path.display()))
}

fn read_prefs(root: &Path) -> Prefs {
    let path = root.join(PREFS_FILE);
    if crate::profile::reject_reparse(&path).is_err() {
        return Prefs::default();
    }
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    crate::profile::reject_reparse(path)?;
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes)
        .and_then(|()| fs::rename(&temp, path))
        .map_err(|e| e.to_string())
}

/// Called last on exit: after a reset, opens Selecta again. The new copy waits for this process
/// to end before it takes the profile (the same hand-over a portable update uses).
pub fn relaunch() {
    if !RELAUNCH.load(Ordering::SeqCst) {
        return;
    }
    let started = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .env(crate::updates::AFTER_UPDATE, std::process::id().to_string())
            .spawn()
    });
    if let Err(error) = started {
        eprintln!("Selecta: could not restart after the reset: {error}");
    }
}

/// Bytes of the files under `path`, not following junctions or links.
fn measure(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(meta) => measured(path, &meta),
        Err(_) => 0,
    }
}

/// On Windows a directory listing already carries each entry's size and attributes, so this
/// opens no file: asking each of ten thousand covers for its own metadata took seconds.
fn measured(path: &Path, meta: &fs::Metadata) -> u64 {
    if meta.file_type().is_symlink() || reparse(meta) {
        return 0;
    }
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.metadata().map_or(0, |m| measured(&e.path(), &m)))
                .sum()
        })
        .unwrap_or(0)
}

fn reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
        != 0
}

fn web_cache(root: &Path) -> u64 {
    WEB_CACHES
        .iter()
        .map(|name| measure(&root.join(name)))
        .sum()
}

/// Removes every file in `dir` it can; one in use (a clip playing) stays.
fn empty(dir: &Path) {
    if crate::profile::reject_reparse(dir).is_err() {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn free_space(path: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut available = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

fn open_folder(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let verb: Vec<u16> = "explore\0".encode_utf16().collect();
    let folder: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            folder.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("Explorer could not open the profile folder".into());
    }
    Ok(())
}

/// One row of the breakdown.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    id: &'static str,
    bytes: u64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    path: String,
    /// installed, portable or custom (`SELECTA_PROFILE`).
    layout: &'static str,
    total: u64,
    /// Space left on the profile's drive.
    free: Option<u64>,
    /// library, covers, cache, backups, other; largest first.
    parts: Vec<Part>,
    /// What compacting the library database would give back.
    reclaimable: u64,
    cache_limit: u64,
    limits: [u64; 5],
    /// The web cache is cleared the next time Selecta starts.
    web_cache_pending: bool,
    /// The indexed music files, which live outside the profile.
    music: Option<Music>,
}

#[derive(Serialize, Debug)]
pub struct Music {
    bytes: u64,
    files: u64,
    folders: u64,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Open,
    ClearCache,
    Compact,
    RemoveBackups,
    Limit { bytes: u64 },
    Reset { scope: Scope },
}

pub struct Service {
    root: PathBuf,
    layout: &'static str,
    lib: Arc<crate::library::Library>,
}

impl Service {
    pub fn new(root: &Path, layout: &'static str, lib: Arc<crate::library::Library>) -> Arc<Self> {
        let service = Arc::new(Self {
            root: root.to_owned(),
            layout,
            lib,
        });
        // The web cache can only be cleared before the window starts: a while after this start,
        // look whether it went past its share, and if so clear it next time.
        let weak = Arc::downgrade(&service);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(120));
            if let Some(service) = weak.upgrade() {
                let _ = service.check_web_cache();
            }
        });
        service
    }

    fn pending(&self) -> Pending {
        let path = self.root.join(PENDING_FILE);
        if crate::profile::reject_reparse(&path).is_err() {
            return Pending::default();
        }
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn set_pending(&self, pending: &Pending) -> Result<(), String> {
        write_json(&self.root.join(PENDING_FILE), pending)
    }

    fn check_web_cache(&self) -> Result<(), String> {
        let mut pending = self.pending();
        if !pending.clear_web_cache && web_cache(&self.root) > budget(Cache::Web) {
            pending.clear_web_cache = true;
            self.set_pending(&pending)?;
        }
        Ok(())
    }

    pub fn status(&self) -> Status {
        let root = &self.root;
        let mut parts = [
            ("library", 0u64),
            ("covers", 0),
            ("cache", 0),
            ("backups", 0),
            ("other", 0),
        ];
        // The music totals come from the database while the folders are walked.
        let music = std::thread::scope(|scope| {
            let music = scope.spawn(|| self.music().ok());
            self.measure_parts(&mut parts);
            music.join().ok().flatten()
        });
        let total = parts.iter().map(|p| p.1).sum();
        let mut parts: Vec<Part> = parts
            .into_iter()
            .map(|(id, bytes)| Part { id, bytes })
            .collect();
        parts.sort_by_key(|p| std::cmp::Reverse(p.bytes));
        Status {
            path: crate::library::display_path(root),
            layout: self.layout,
            total,
            free: free_space(root),
            parts,
            reclaimable: self.reclaimable().unwrap_or(0),
            cache_limit: LIMIT.load(Ordering::Relaxed),
            limits: LIMITS,
            web_cache_pending: self.pending().clear_web_cache,
            music,
        }
    }

    fn measure_parts(&self, parts: &mut [(&'static str, u64); 5]) {
        let root = &self.root;
        let web = web_cache(root);
        for entry in fs::read_dir(root).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = measure(&entry.path());
            let part = match name.as_str() {
                n if n.starts_with("library.sqlite3") => 0,
                "thumbnails" => 1,
                "previews" | "spectrum" => 2,
                "backups" | "tag-backups" => 3,
                _ => 4,
            };
            parts[part].1 += bytes;
        }
        // The web cache lives inside `webview`, counted under other until here.
        parts[4].1 = parts[4].1.saturating_sub(web);
        parts[2].1 += web;
    }

    /// Size and number of the files the library indexes, as of its last scan. The tracks of a CUE
    /// sheet share one audio image, counted once through its first track.
    fn music(&self) -> Result<Music, String> {
        let db = self.lib.connect().map_err(Into::<String>::into)?;
        db.query_row(
            "SELECT COALESCE(SUM(size),0),COUNT(*),COUNT(DISTINCT root_id) FROM library_tracks WHERE removed=0 AND cue_index<=1",
            [],
            |r| {
                Ok(Music {
                    bytes: r.get::<_, i64>(0)?.max(0) as u64,
                    files: r.get::<_, i64>(1)?.max(0) as u64,
                    folders: r.get::<_, i64>(2)?.max(0) as u64,
                })
            },
        )
        .map_err(|e| e.to_string())
    }

    /// Free pages in the library database plus its write-ahead log, which compacting returns.
    fn reclaimable(&self) -> Result<u64, String> {
        let db = self.lib.connect().map_err(Into::<String>::into)?;
        let free: i64 = db
            .query_row(
                "SELECT (SELECT freelist_count FROM pragma_freelist_count)*(SELECT page_size FROM pragma_page_size)",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let wal = fs::metadata(self.root.join("library.sqlite3-wal")).map_or(0, |m| m.len());
        Ok(free.max(0) as u64 + wal)
    }

    pub fn act(&self, action: Action, app: &tauri::AppHandle) -> Result<Status, String> {
        match action {
            Action::Open => open_folder(&self.root)?,
            Action::ClearCache => {
                empty(&self.root.join("previews"));
                empty(&self.root.join("spectrum"));
                let mut pending = self.pending();
                if web_cache(&self.root) > 0 {
                    pending.clear_web_cache = true;
                    self.set_pending(&pending)?;
                }
            }
            Action::Compact => {
                if self.lib.busy.load(Ordering::SeqCst) {
                    return Err("The library is busy with a scan. Try again when it's done.".into());
                }
                let db = self.lib.connect_unpooled().map_err(Into::<String>::into)?;
                db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
                    .map_err(|e| format!("Could not compact the library: {e}"))?;
            }
            Action::RemoveBackups => {
                for name in ["backups", "tag-backups"] {
                    remove(&self.root.join(name))?;
                }
            }
            Action::Limit { bytes } => {
                if !LIMITS.contains(&bytes) {
                    return Err("Unexpected cache limit".into());
                }
                let mut prefs = read_prefs(&self.root);
                prefs.cache_limit = Some(bytes);
                write_json(&self.root.join(PREFS_FILE), &prefs)?;
                LIMIT.store(bytes, Ordering::Relaxed);
                crate::discovery::prune_previews(&self.root.join("previews"));
                crate::spectrum::prune(&self.root.join("spectrum"));
                self.check_web_cache()?;
            }
            Action::Reset { scope } => {
                let mut pending = self.pending();
                pending.reset = Some(scope);
                self.set_pending(&pending)?;
                RELAUNCH.store(true, Ordering::SeqCst);
                // The normal exit path stops playback and closes everything; `relaunch` runs last.
                app.exit(0);
            }
        }
        Ok(self.status())
    }
}

#[tauri::command]
pub async fn storage_status(
    window: tauri::WebviewWindow,
    service: tauri::State<'_, Arc<Service>>,
) -> Result<Status, crate::Fault> {
    crate::main_caller(&window)?;
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.status())
        .await
        .map_err(|e| crate::Fault::from(e.to_string()))
}

#[tauri::command]
pub async fn storage_action(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    service: tauri::State<'_, Arc<Service>>,
    action: Action,
) -> Result<Status, crate::Fault> {
    crate::main_caller(&window)?;
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.act(action, &app))
        .await
        .map_err(|e| crate::Fault::from(e.to_string()))?
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(label: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("storage-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(root: &Path, name: &str, bytes: usize) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    fn database(root: &Path, name: &str) {
        let db = rusqlite::Connection::open(root.join(name)).unwrap();
        db.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES(1);")
            .unwrap();
    }

    #[test]
    fn budgets_share_the_limit() {
        let limit = LIMIT.load(Ordering::Relaxed);
        assert!(budget(Cache::Previews) + budget(Cache::Spectrum) + budget(Cache::Web) <= limit);
    }

    #[test]
    fn settings_reset_keeps_the_library_and_backs_up_first() {
        let root = fresh("settings");
        database(&root, "library.sqlite3");
        database(&root, "preferences.sqlite3");
        file(&root, "updates.json", 10);
        file(&root, "thumbnails/a.jpg", 10);
        file(&root, &format!("{LOCAL_STORAGE}/leveldb/000003.log"), 10);
        file(&root, "webview/EBWebView/Default/Preferences", 10);
        write_json(
            &root.join(PENDING_FILE),
            &Pending {
                reset: Some(Scope::Settings),
                clear_web_cache: false,
            },
        )
        .unwrap();
        prepare(&root);
        assert!(root.join("library.sqlite3").is_file());
        assert!(root.join("thumbnails/a.jpg").is_file());
        assert!(root.join("webview/EBWebView/Default/Preferences").is_file());
        assert!(!root.join("preferences.sqlite3").exists());
        assert!(!root.join("updates.json").exists());
        assert!(!root.join(LOCAL_STORAGE).exists());
        assert!(!root.join(PENDING_FILE).exists(), "runs once");
        let backup = fs::read_dir(root.join("backups"))
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("before-reset-"))
            .expect("a backup of the databases");
        let zip = fs::File::open(backup.path().join("databases.zip")).unwrap();
        let mut zip = zip::ZipArchive::new(zip).unwrap();
        assert!(zip.by_name("preferences.sqlite3").is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn full_reset_keeps_only_identity_lock_and_backups() {
        let root = fresh("everything");
        database(&root, "library.sqlite3");
        file(&root, ".selecta-profile", 4);
        file(&root, "session.lock", 0);
        file(&root, "backups/before-0.3.0/library.sqlite3", 10);
        file(&root, "thumbnails/a.jpg", 10);
        file(&root, "webview/EBWebView/Default/Cache/data_0", 10);
        file(&root, "fonts/a.ttf", 10);
        write_json(
            &root.join(PENDING_FILE),
            &Pending {
                reset: Some(Scope::Everything),
                clear_web_cache: false,
            },
        )
        .unwrap();
        prepare(&root);
        let mut left: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, [".selecta-profile", "backups", "session.lock"]);
        assert!(root.join("backups/before-0.3.0/library.sqlite3").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn web_cache_clears_alone_and_is_counted_as_cache() {
        let root = fresh("web");
        file(&root, "webview/EBWebView/Default/Cache/data_0", 1000);
        file(&root, "webview/EBWebView/Default/Code Cache/js/a", 500);
        file(&root, "webview/EBWebView/Default/Preferences", 10);
        file(&root, "spectrum/a.bin", 100);
        assert_eq!(web_cache(&root), 1500);
        write_json(
            &root.join(PENDING_FILE),
            &Pending {
                reset: None,
                clear_web_cache: true,
            },
        )
        .unwrap();
        prepare(&root);
        assert_eq!(web_cache(&root), 0);
        assert!(root.join("webview/EBWebView/Default/Preferences").is_file());
        assert!(root.join("spectrum/a.bin").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn music_counts_each_file_once_and_skips_removed_tracks() {
        let root = fresh("music");
        let lib = crate::library::Library::new(&root).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        // (key, size, cue index, removed): a file, a CUE image of three tracks, a removed file.
        for (id, (key, size, cue, removed)) in [
            ("a.flac", 1000, 0, 0),
            ("image.flac#1", 5000, 1, 0),
            ("image.flac#2", 5000, 2, 0),
            ("image.flac#3", 5000, 3, 0),
            ("gone.flac", 7000, 0, 1),
        ]
        .into_iter()
        .enumerate()
        {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,cue_index) VALUES(?1,1,1,?2,?2,'',?3,'','','t','a','b','a','','flac','ok','k','','t','a','b','','t',1,?4,?5)",
                rusqlite::params![id as i64 + 1, key, size, removed, cue]).unwrap();
        }
        drop(db);
        let music = Service::new(&root, "custom", lib).status().music.unwrap();
        assert_eq!((music.bytes, music.files, music.folders), (6000, 2, 1));
    }

    #[test]
    fn unknown_pending_files_change_nothing() {
        let root = fresh("garbage");
        database(&root, "preferences.sqlite3");
        file(&root, PENDING_FILE, 0);
        fs::write(root.join(PENDING_FILE), b"{not json").unwrap();
        prepare(&root);
        assert!(root.join("preferences.sqlite3").is_file());
        assert!(!root.join(PENDING_FILE).exists());
        fs::remove_dir_all(root).unwrap();
    }
}
