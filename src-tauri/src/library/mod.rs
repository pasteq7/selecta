#[cfg(test)]
mod acceptance;
pub(crate) mod artwork;
pub mod artwork_search;
#[cfg(test)]
mod artwork_tests;
#[cfg(test)]
mod bench_tests;
pub mod choices;
pub mod collection;
pub(crate) mod cue;
pub mod dsd;
pub mod duplicates;
mod error;
pub mod features;
#[cfg(test)]
pub mod fixtures;
mod groups;
pub mod listens;
pub mod loudness;
pub mod lyrics;
pub mod metadata_match;
pub mod mixes;
mod naming;
pub mod personal;
pub mod playlist_files;
pub mod playlists;
pub mod popularity;
pub mod quality;
pub mod query;
pub mod reliability;
#[cfg(test)]
mod reliability_tests;
pub mod riplog;
mod safe_fs;
pub(crate) mod scan;
#[cfg(test)]
mod scan_tests;
mod schema;
pub mod scrobble;
mod search;
pub mod smart;
pub mod split;
mod tagedit;
mod tagpatch;
pub mod tagwrite;
mod watch;
pub use safe_fs::PlaybackFile;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use unicode_normalization::UnicodeNormalization;

pub(crate) use error::err;
pub use error::Error;
pub type Result<T> = std::result::Result<T, Error>;
/// Runs synchronous work (image decoding, file writes, a write transaction that may wait on a
/// lock) on the blocking pool, so async code awaits it instead of stalling a runtime thread.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(err)?
}
pub fn fold(s: &str) -> String {
    s.nfkc().flat_map(char::to_lowercase).collect()
}
// Filesystem identity must not NFKC-normalize distinct Windows names (e.g. ① and 1).
pub fn path_key(s: &str) -> String {
    s.to_lowercase()
}
pub fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(unc) = s.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{unc}")
    } else {
        s.trim_start_matches("\\\\?\\").to_owned()
    }
}
pub fn text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect::<String>()
        .trim()
        .to_owned()
}
pub fn now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub kind: String,
    pub state: String,
    pub phase: String,
    pub visited: u64,
    pub parsed: u64,
    pub unchanged: u64,
    pub removed: u64,
    pub skipped: u64,
    pub elapsed_ms: f64,
    pub errors: Vec<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub label: String,
    pub path: String,
    pub status: String,
    pub tracks: i64,
    pub error: Option<String>,
}

/// Holds [`Library::busy`] until dropped, so a job that panics still frees the library.
pub(crate) struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The watcher's background pass, while it holds `busy`, and a Rescan waiting to take over.
#[derive(Default)]
struct Background {
    running: bool,
    /// The root of a Rescan pressed during the pass (`Some(None)`: all roots). The pass is
    /// cancelled and hands `busy` straight to that scan, so nothing else can slip in between.
    queued: Option<Option<i64>>,
}

pub struct Library {
    pub profile: PathBuf,
    pub db_path: PathBuf,
    pub art_dir: PathBuf,
    pub job: Mutex<Job>,
    pub busy: AtomicBool,
    pub cancel: AtomicBool,
    background: Mutex<Background>,
    /// Stops the background pass for a Rescan; the user's Stop uses `cancel`.
    background_cancel: AtomicBool,
    /// Scans in progress. The artwork-upgrade worker waits for 0 so it never
    /// rewrites rows between a scan's commit batches.
    pub(crate) scanning: AtomicU64,
    pub sequence: AtomicU64,
    pub sync_audit: AtomicU64,
    pub directory_stamps: Mutex<std::collections::HashMap<(i64, i64), std::time::SystemTime>>,
    artwork_jobs: std::sync::mpsc::SyncSender<String>,
    artwork_pending: Mutex<std::collections::HashSet<String>>,
    /// Covers whose upgrade is known done this session, so browsing never reads their marker
    /// files again: checking a page of 150 covers on disk took ~300 ms.
    artwork_checked: Mutex<std::collections::HashSet<String>>,
    connections: Arc<crate::sqlite::Pool>,
}
impl Library {
    pub fn new(profile: &Path) -> Result<Arc<Self>> {
        crate::profile::reject_reparse(profile)?;
        std::fs::create_dir_all(profile).map_err(err)?;
        let profile = std::fs::canonicalize(profile).map_err(err)?;
        let db_path = profile.join("library.sqlite3");
        let art_dir = profile.join("thumbnails");
        crate::profile::reject_reparse(&db_path)?;
        crate::profile::reject_reparse(&art_dir)?;
        std::fs::create_dir_all(&art_dir).map_err(err)?;
        let (artwork_jobs, artwork_rx) = std::sync::mpsc::sync_channel::<String>(128);
        let lib = Arc::new(Self {
            profile,
            db_path,
            art_dir,
            job: Mutex::new(Job::default()),
            busy: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            background: Mutex::default(),
            background_cancel: AtomicBool::new(false),
            scanning: AtomicU64::new(0),
            sequence: AtomicU64::new(1),
            sync_audit: AtomicU64::new(0),
            directory_stamps: Mutex::new(std::collections::HashMap::new()),
            artwork_jobs,
            artwork_pending: Mutex::new(std::collections::HashSet::new()),
            artwork_checked: Mutex::new(std::collections::HashSet::new()),
            connections: Arc::default(),
        });
        let db = lib.connect()?;
        schema::initialize(&db)?;
        features::initialize(&db)?;
        loudness::initialize(&db)?;
        mixes::initialize(&db)?;
        smart::initialize(&db)?;
        crate::device::store::initialize(&db)?;
        let mut db = db;
        schema::migrate(&mut db)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        // Housekeeping is best effort; a failure must not stop the app from opening.
        if schema::purge_removed(&mut db, now, now - schema::PURGE_AFTER_SECS).is_ok_and(|n| n > 0)
        {
            let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        let _ = db.execute_batch("PRAGMA optimize;");
        groups::ensure(&db)?;
        db.execute("UPDATE roots SET status='interrupted',error='Scan interrupted; existing entries retained. Rescan this root.' WHERE status='scanning'",[]).map_err(err)?;
        let weak = Arc::downgrade(&lib);
        std::thread::spawn(move || {
            while let Ok(key) = artwork_rx.recv() {
                let Some(lib) = weak.upgrade() else {
                    break;
                };
                while lib.scanning.load(Ordering::SeqCst) > 0 {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let result = scan::upgrade_artwork(&lib, &key);
                // A failed/offline source must not be retried by every tile.
                let checked = lib.art_dir.join(format!("{key}.upgrade-v3"));
                if crate::profile::reject_reparse(&checked).is_ok() {
                    let state: &[u8] = if result.is_ok() { b"checked" } else { b"retry" };
                    let _ = std::fs::write(checked, state);
                }
                if result.is_ok() {
                    if let Ok(mut done) = lib.artwork_checked.lock() {
                        done.insert(key.clone());
                    }
                }
                if let Ok(mut pending) = lib.artwork_pending.lock() {
                    pending.remove(&key);
                };
            }
        });
        Ok(lib)
    }
    /// A library database connection, reused from earlier calls when one is idle. Leave no
    /// per-connection state behind (TEMP tables, ATTACH, pragmas); see [`crate::sqlite::Pool`].
    pub fn connect(&self) -> Result<crate::sqlite::Pooled> {
        self.connections.get(|| self.connect_unpooled())
    }
    /// A connection of its own, closed when dropped: for work that changes per-connection
    /// state. Every new connection, pooled or not, is checked for junctions on the way.
    pub fn connect_unpooled(&self) -> Result<Connection> {
        crate::profile::reject_reparse(&self.db_path)?;
        let db = crate::sqlite::open(&self.db_path)?;
        db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
        Ok(db)
    }
    pub fn roots(&self) -> Result<Vec<Root>> {
        let db = self.connect()?;
        let mut s=db.prepare("SELECT r.id,r.label,r.path,r.status,(SELECT count(*) FROM library_tracks t WHERE t.root_id=r.id AND t.removed=0),r.error FROM roots r ORDER BY r.id LIMIT 32").map_err(err)?;
        let result = s
            .query_map([], |r| {
                Ok(Root {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    path: display_path(Path::new(&r.get::<_, String>(2)?)),
                    status: r.get(3)?,
                    tracks: r.get(4)?,
                    error: r.get(5)?,
                })
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        Ok(result)
    }
    pub fn add_root(&self, path: &Path) -> Result<Root> {
        let path = safe_fs::validate_root(path, &self.profile)?;
        let key = path_key(&path.to_string_lossy());
        let generated_prefix = path_key(&self.profile.join("generated").to_string_lossy()) + "\\";
        let generated = key.starts_with(&generated_prefix);
        let db = self.connect()?;
        let mut s = db.prepare("SELECT path_key FROM roots").map_err(err)?;
        for k in s.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let k = k.map_err(err)?;
            if k.starts_with(&generated_prefix) != generated {
                return Err("Generated fixtures and personal music use separate profiles. Choose a fresh profile for the other library.".into());
            }
            if key == k
                || key.starts_with(&(k.clone() + "\\"))
                || k.starts_with(&(key.clone() + "\\"))
            {
                return Err("Music roots must be distinct and must not overlap".into());
            }
        }
        if self.roots()?.len() >= 32 {
            return Err("At most 32 library roots are supported".into());
        }
        let label = text(&path.file_name().unwrap_or_default().to_string_lossy());
        db.execute(
            "INSERT INTO roots(path,path_key,label,status) VALUES(?1,?2,?3,'new')",
            params![path.to_string_lossy(), key, label],
        )
        .map_err(err)?;
        let id = db.last_insert_rowid();
        self.roots()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or("Added root is unavailable".into())
    }
    pub fn status(&self) -> Result<Job> {
        // A job that panicked mid-update must not hide every later job.
        Ok(self
            .job
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }
    pub fn update(&self, f: impl FnOnce(&mut Job)) {
        f(&mut self
            .job
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner));
    }
    /// Takes `busy` if it is free.
    pub(crate) fn try_busy(&self) -> Option<Busy<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Busy(&self.busy))
    }
    fn background(&self) -> std::sync::MutexGuard<'_, Background> {
        self.background
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn cancelled(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("Cancelled; no incomplete walk was pruned".into())
        } else {
            Ok(())
        }
    }
    pub fn start(self: &Arc<Self>, kind: &str, root: Option<i64>) -> Result<u64> {
        if kind != "scan" {
            return Err("Unknown library job".into());
        }
        let mut background = self.background();
        let busy = self.try_busy();
        if busy.is_none() {
            if background.queued.is_some() {
                return Err("A scan is already starting".into());
            }
            if !background.running {
                return Err(
                    "An import or removal is still updating the library; rescan when it finishes"
                        .into(),
                );
            }
        }
        let id = self.sequence.fetch_add(1, Ordering::SeqCst);
        self.cancel.store(false, Ordering::SeqCst);
        self.update(|j| {
            *j = Job {
                id,
                kind: kind.into(),
                state: "running".into(),
                phase: kind.into(),
                ..Default::default()
            }
        });
        match busy {
            Some(busy) => {
                drop(background);
                std::mem::forget(busy);
                self.spawn_scan(root);
            }
            // The full scan covers whatever the background pass was indexing: stop it, and
            // it starts this scan as it lets go (see `leave_background`).
            None => {
                background.queued = Some(root);
                self.background_cancel.store(true, Ordering::SeqCst);
            }
        }
        Ok(id)
    }
    /// Runs the scan the current job shows. The caller has taken `busy` for it.
    fn spawn_scan(self: &Arc<Self>, root: Option<i64>) {
        let lib = self.clone();
        std::thread::spawn(move || {
            let _busy = Busy(&lib.busy);
            let start = std::time::Instant::now();
            let result = lib.guarded(|| lib.scan(root));
            lib.finish(start, result);
        });
    }
    /// Runs `work`, turning a panic into an error. A root left mid-scan is marked partial,
    /// as an incomplete walk is, so it is not shown as scanning until the app restarts.
    fn guarded(&self, work: impl FnOnce() -> Result<()>) -> Result<()> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
            if let Ok(db) = self.connect() {
                let _ = db.execute(
                    "UPDATE roots SET status='partial',error='Scan stopped unexpectedly; existing entries retained. Rescan this root.' WHERE status='scanning'",
                    [],
                );
            }
            Err("The scan stopped unexpectedly; existing entries retained. Rescan to try again.".into())
        })
    }
    /// Marks the shown job finished with `result`.
    fn finish(&self, start: std::time::Instant, result: Result<()>) {
        let cancelled = self.cancel.load(Ordering::Relaxed);
        self.update(|j| {
            j.elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
            j.state = match result {
                Ok(()) => "complete",
                Err(_) if cancelled => "cancelled",
                Err(_) => "failed",
            }
            .into();
            if let Err(e) = result {
                if j.errors.len() < 25 {
                    j.errors.push(e.to_string());
                }
            }
        });
    }
    pub fn stop_job(&self, id: u64) -> Result<()> {
        if self.status()?.id != id || !self.busy.load(Ordering::Relaxed) {
            return Err("Library job is no longer active".into());
        }
        self.cancel.store(true, Ordering::SeqCst);
        Ok(())
    }
    pub fn thumbnail(&self, key: &str) -> Result<Option<String>> {
        self.queue_artwork_upgrade(key);
        artwork::read(&self.art_dir, key)
    }
    pub fn queue_artwork_upgrade(&self, key: &str) {
        if !artwork::valid_key(key)
            || self
                .artwork_checked
                .lock()
                .is_ok_and(|done| done.contains(key))
        {
            return;
        }
        // A master-format marker cannot prove that every album using those
        // bytes has had its source candidates inspected.
        let checked = self.art_dir.join(format!("{key}.upgrade-v3"));
        if crate::profile::reject_reparse(&checked).is_err() {
            return;
        }
        if std::fs::read(&checked).is_ok_and(|state| state == b"checked") {
            if let Ok(mut done) = self.artwork_checked.lock() {
                done.insert(key.to_owned());
            }
            return;
        }
        if checked
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d < Duration::from_secs(300))
        {
            return;
        }
        if let Ok(mut pending) = self.artwork_pending.lock() {
            if pending.len() < 128
                && pending.insert(key.to_owned())
                && self.artwork_jobs.try_send(key.to_owned()).is_err()
            {
                pending.remove(key);
            }
        }
    }
}
