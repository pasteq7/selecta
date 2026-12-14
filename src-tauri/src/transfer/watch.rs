//! Read-only view of what a program run is writing into its working folder.
//!
//! The run itself decides what is imported (see `run_program`); this only lists
//! files that were not in the run's baseline so the Activity overview can show
//! progress while the program works. Folders whose timestamp has not changed are
//! not read again, so polling a large music root stays cheap. Folder timestamps
//! are coarse or lazy on some filesystems, so a folder changed shortly before it
//! was read is read again, and every folder is re-read now and then regardless.
use super::*;
use std::{collections::HashSet, os::windows::fs::MetadataExt, time::SystemTime};

const REPARSE_POINT: u32 = 0x400;
/// A music file counts as complete once it has stopped changing for this long.
const SETTLE_MS: u64 = 2500;
const MAX_DIRS: usize = 20000;
const MAX_FILES: usize = 2000;
const SHOWN: usize = 300;
/// A folder whose timestamp is this close to when it was read may change again
/// without its timestamp moving (FAT keeps 2 s, NTFS can lag), so it is read again.
const RACY_MS: u64 = 3000;
/// Every folder is read again after this long, for filesystems that never move
/// folder timestamps (some network shares).
const REFRESH_MS: u64 = 30000;
/// Suffixes downloaders use for files that are still being written.
const PARTIAL: &[&str] = &[
    "part",
    "ytdl",
    "tmp",
    "temp",
    "crdownload",
    "download",
    "partial",
    "aria2",
    "!qb",
];

struct Folder {
    modified: Option<SystemTime>,
    read_at: u64,
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
}
pub(super) struct Tracker {
    root: PathBuf,
    known: HashSet<String>,
    folders: HashMap<PathBuf, Folder>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFile {
    pub name: String,
    pub folder: String,
    pub bytes: u64,
    pub modified: u64,
    /// `complete` (music file no longer changing), `writing` (music file still
    /// growing), `partial` (downloader temp file) or `other`.
    pub status: &'static str,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    pub folder: Option<String>,
    pub live: bool,
    pub files: Vec<WatchedFile>,
    pub complete: usize,
    pub truncated: bool,
}

fn millis(t: SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn status(path: &Path, bytes: u64, age: u64, live: bool) -> &'static str {
    let ext = extension(path);
    if PARTIAL.contains(&ext.as_str()) {
        "partial"
    } else if ext == "zip" || library::scan::FORMATS.contains(&ext.as_str()) {
        if bytes == 0 || (live && age < SETTLE_MS) {
            "writing"
        } else {
            "complete"
        }
    } else {
        "other"
    }
}

/// Whether a folder read earlier must be read again.
fn stale(folder: &Folder, modified: Option<SystemTime>, now: u64) -> bool {
    let Some(stamp) = folder.modified.filter(|_| folder.modified == modified) else {
        return true;
    };
    millis(stamp) + RACY_MS > folder.read_at || now.saturating_sub(folder.read_at) >= REFRESH_MS
}

impl Tracker {
    fn new(root: PathBuf, known: HashSet<String>) -> Self {
        Self {
            root,
            known,
            folders: HashMap::new(),
        }
    }
    fn key(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase()
    }
    /// New files under the root; a folder is read again only when its timestamp moved.
    fn scan(&mut self) -> (Vec<PathBuf>, bool) {
        let mut stack = vec![self.root.clone()];
        let mut seen = HashSet::new();
        let mut found = vec![];
        let mut truncated = false;
        while let Some(dir) = stack.pop() {
            if seen.len() >= MAX_DIRS || found.len() >= MAX_FILES {
                truncated = true;
                break;
            }
            seen.insert(dir.clone());
            let modified = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
            let now = millis(SystemTime::now());
            if self
                .folders
                .get(&dir)
                .is_none_or(|f| stale(f, modified, now))
            {
                let mut folder = Folder {
                    modified,
                    read_at: now,
                    dirs: vec![],
                    files: vec![],
                };
                if let Ok(items) = std::fs::read_dir(&dir) {
                    for item in items.flatten() {
                        let Ok(m) = item.metadata() else { continue };
                        if m.file_attributes() & REPARSE_POINT != 0 {
                            continue;
                        }
                        let path = item.path();
                        if m.is_dir() {
                            folder.dirs.push(path);
                        } else if m.is_file() && !self.known.contains(&self.key(&path)) {
                            folder.files.push(path);
                        }
                    }
                }
                self.folders.insert(dir.clone(), folder);
            }
            if let Some(folder) = self.folders.get(&dir) {
                found.extend(folder.files.iter().cloned());
                stack.extend(folder.dirs.iter().cloned());
            }
        }
        // Forget folders that disappeared so a recreated one is read again.
        if !truncated {
            self.folders.retain(|path, _| seen.contains(path));
        }
        (found, truncated)
    }
}

impl Service {
    pub fn watch(&self, id: u64) -> Result<Watch> {
        let (root, known, live, ids) = {
            let d = self.data()?;
            let job = d.jobs.iter().find(|j| j.id == id).ok_or("Unknown run")?;
            if job.kind != "program" {
                return Ok(Watch::default());
            }
            let live = job.state == "running";
            let ids = d.jobs.iter().map(|j| j.id).collect::<HashSet<_>>();
            if let Some(retry) = d.retries.get(&id) {
                let tracked = self
                    .watchers
                    .lock()
                    .ok()
                    .and_then(|w| w.get(&id).map(|t| t.root == retry.cwd))
                    .unwrap_or(false);
                // Only build the baseline set when a tracker for this folder does not exist yet.
                let set = (!tracked).then(|| {
                    retry
                        .baseline
                        .iter()
                        .filter(|e| !e.directory)
                        .map(|e| e.relative.to_lowercase())
                        .collect::<HashSet<_>>()
                });
                (retry.cwd.clone(), set, live, ids)
            } else if let Some(working) = d.working.get(&id).cloned() {
                // Finished with output that is no longer retryable: list what the run recorded.
                drop(d);
                return Ok(recorded(&working));
            } else {
                return Ok(Watch {
                    folder: job.stage.as_deref().map(library::display_path),
                    live,
                    ..Watch::default()
                });
            }
        };
        let mut watchers = self
            .watchers
            .lock()
            .map_err(|_| "Folder monitor unavailable")?;
        watchers.retain(|k, _| ids.contains(k));
        let tracker = match watchers.get_mut(&id) {
            Some(t) if t.root == root => t,
            _ => {
                watchers.insert(id, Tracker::new(root.clone(), known.unwrap_or_default()));
                watchers.get_mut(&id).ok_or("Folder monitor unavailable")?
            }
        };
        let (paths, truncated) = tracker.scan();
        drop(watchers);
        let now = millis(SystemTime::now());
        let mut files = paths
            .into_iter()
            .filter_map(|path| {
                let m = std::fs::symlink_metadata(&path).ok()?;
                let modified = m.modified().map(millis).unwrap_or(now);
                let bytes = m.len();
                let status = status(&path, bytes, now.saturating_sub(modified), live);
                let folder = path
                    .parent()
                    .and_then(|p| p.strip_prefix(&root).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                Some(WatchedFile {
                    name: path.file_name()?.to_string_lossy().into_owned(),
                    folder,
                    bytes,
                    modified,
                    status,
                })
            })
            .collect::<Vec<_>>();
        files.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        let complete = files.iter().filter(|f| f.status == "complete").count();
        let truncated = truncated || files.len() > SHOWN;
        files.truncate(SHOWN);
        Ok(Watch {
            folder: Some(library::display_path(&root)),
            live,
            files,
            complete,
            truncated,
        })
    }
}

/// What a finished run recorded, as far as it is still in its working folder.
fn recorded(working: &Working) -> Watch {
    let now = millis(SystemTime::now());
    let mut files = working
        .files
        .iter()
        .filter_map(|e| {
            let path = working.folder.join(fs::relative(&e.relative).ok()?);
            let m = std::fs::symlink_metadata(&path).ok()?;
            let (folder, name) = e.relative.rsplit_once('/').unwrap_or(("", &e.relative));
            Some(WatchedFile {
                name: name.to_string(),
                folder: folder.to_string(),
                bytes: m.len(),
                modified: m.modified().map(millis).unwrap_or(now),
                status: status(&path, m.len(), u64::MAX, false),
            })
        })
        .collect::<Vec<_>>();
    files.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    let complete = files.iter().filter(|f| f.status == "complete").count();
    let truncated = files.len() > SHOWN;
    files.truncate(SHOWN);
    Watch {
        folder: Some(library::display_path(&working.folder)),
        live: false,
        files,
        complete,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn music_settles_before_counting_as_complete() {
        let p = Path::new("Album/01 Track.flac");
        assert_eq!(status(p, 1000, 100, true), "writing");
        assert_eq!(status(p, 1000, 5000, true), "complete");
        assert_eq!(status(p, 1000, 100, false), "complete");
        assert_eq!(status(p, 0, 5000, false), "writing");
        assert_eq!(status(Path::new("a.flac.part"), 9, 9000, true), "partial");
        assert_eq!(status(Path::new("cover.jpg"), 9, 9000, true), "other");
        assert_eq!(status(Path::new("Release.ZIP"), 9, 9000, true), "complete");
    }
    #[test]
    fn scan_lists_only_files_missing_from_the_baseline() {
        let root = std::env::temp_dir().join(format!("selecta-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Old")).unwrap();
        std::fs::write(root.join("Old/a.mp3"), b"x").unwrap();
        let mut tracker = Tracker::new(root.clone(), ["old/a.mp3".to_string()].into());
        assert!(tracker.scan().0.is_empty());
        std::fs::create_dir_all(root.join("New")).unwrap();
        std::fs::write(root.join("New/b.flac"), b"x").unwrap();
        std::fs::write(root.join("Old/c.flac"), b"x").unwrap();
        let mut found = tracker
            .scan()
            .0
            .iter()
            .map(|p| tracker.key(p))
            .collect::<Vec<_>>();
        found.sort();
        assert_eq!(found, ["new/b.flac", "old/c.flac"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn folders_are_read_again_when_their_timestamp_cannot_be_trusted() {
        let at = |ms: u64| std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
        let folder = |modified: u64, read_at: u64| Folder {
            modified: Some(at(modified)),
            read_at,
            dirs: vec![],
            files: vec![],
        };
        let settled = folder(100_000, 110_000);
        assert!(!stale(&settled, Some(at(100_000)), 111_000));
        assert!(stale(&settled, Some(at(105_000)), 111_000));
        assert!(stale(&settled, None, 111_000));
        assert!(stale(&settled, Some(at(100_000)), 140_000));
        assert!(stale(&folder(100_000, 101_000), Some(at(100_000)), 101_500));
        let unknown = Folder {
            modified: None,
            ..folder(0, 110_000)
        };
        assert!(stale(&unknown, None, 111_000));
    }
}
