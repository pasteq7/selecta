//! Runs a sync: several tracks are converted at once while one thread talks to the device.
use super::{
    compare::{compare, key, Plan},
    convert, lists,
    select::{self, Wanted},
    store::{self, Recorded},
    *,
};
use crate::library::Library;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Instant,
};

/// Space left alone on the device, which needs some itself.
const MARGIN: u64 = 64 * 1024 * 1024;
const MAX_WORKERS: usize = 6;
/// Folders read per call, so that reading can be stopped, shows how far it is, and stays within
/// the phone's time limit however much music there is.
const FOLDERS: usize = 8;

/// What a sync would do, for the summary shown before it runs.
pub struct Prepared {
    pub wanted: Vec<Wanted>,
    pub plan: Plan,
    /// The playlist files, and what happens to them.
    pub files: Vec<lists::File>,
    pub files_plan: Plan,
    lists: Vec<lists::List>,
    folder: String,
    /// The folders that were listed.
    folders: Vec<String>,
    /// Sizes of the files on the device, by [`key`].
    present: HashMap<String, u64>,
    pub free: u64,
    /// Bytes the copies need, roughly.
    pub needed: u64,
    /// Bytes given back by the files that are removed or replaced.
    pub freed: u64,
    /// Bytes Selecta's files take there.
    pub used: u64,
}
impl Prepared {
    #[cfg(test)]
    pub fn folders(&self) -> &[String] {
        &self.folders
    }
    /// Bytes missing on the device, or 0 when everything fits.
    pub fn short(&self) -> u64 {
        if self.plan.copy.is_empty() {
            return 0;
        }
        (self.needed + MARGIN).saturating_sub(self.free + self.freed)
    }
}

/// What a device held when it was read. Folders are added as they are needed.
pub struct Listing {
    folders: HashSet<String>,
    files: Vec<Entry>,
    /// When the oldest of it was read.
    pub at: Instant,
}
impl Default for Listing {
    fn default() -> Self {
        Self {
            folders: HashSet::new(),
            files: Vec::new(),
            at: Instant::now(),
        }
    }
}
impl Listing {
    /// What a sync left on the device.
    pub fn after(prepared: &Prepared, present: HashMap<String, u64>) -> Self {
        let files = present.into_iter();
        Self {
            folders: prepared.folders.iter().cloned().collect(),
            files: files.map(|(path, size)| Entry { path, size }).collect(),
            at: Instant::now(),
        }
    }
    /// The folders that hold, or are to hold, this music and were not read yet.
    pub fn unread(&self, music: &Music) -> Vec<String> {
        let mut folders = music.folders();
        folders.retain(|f| !self.folders.contains(f));
        folders
    }
    pub fn compare(&self, music: Music, free: u64) -> Prepared {
        music.compare(&self.files, free)
    }
    /// The comparison to show until everything is read. Where the device was not read yet, it is
    /// taken to have what was copied there.
    pub fn assume(&self, music: Music, free: u64) -> Prepared {
        let unread: HashSet<_> = self.unread(&music).iter().map(|f| key(f)).collect();
        let inside = |path: &str| {
            let path = key(path);
            let mut folders = path.match_indices('/').map(|(end, _)| &path[..end]);
            folders.any(|f| unread.contains(f))
        };
        let recorded = music.recorded.iter().chain(&music.recorded_lists);
        let recorded = recorded.filter(|r| r.size > 0 && inside(&r.path));
        let mut files = self.files.clone();
        files.extend(recorded.map(|r| Entry {
            path: r.path.clone(),
            size: r.size,
        }));
        music.compare(&files, free)
    }
}

/// Reads what is missing from `listing` and compares it with the library. None once `stop` is
/// set; what was read until then stays in `listing`. `report` gets the folders read, and all.
pub fn prepare(
    lib: &Library,
    target: i64,
    device: &dyn Target,
    listing: &mut Listing,
    stop: &AtomicBool,
    report: &dyn Fn(usize, usize),
) -> Result<Option<Prepared>> {
    let stopped = || stop.load(Ordering::Relaxed);
    loop {
        // Read again after the device, which can take long enough for the library to change.
        let music = Music::read(lib, target)?;
        let unread = listing.unread(&music);
        if unread.is_empty() {
            return match device.free() {
                Err(_) if stopped() => Ok(None),
                free => Ok(Some(listing.compare(music, free?))),
            };
        }
        for (n, folders) in unread.chunks(FOLDERS).enumerate() {
            if n > 0 {
                report(n * FOLDERS, unread.len());
            }
            match device.list(folders) {
                _ if stopped() => return Ok(None),
                files => listing.files.extend(files?),
            }
            listing.folders.extend(folders.iter().cloned());
        }
    }
}

/// What should be on a device, and what was copied there.
pub struct Music {
    wanted: Vec<Wanted>,
    lists: Vec<lists::List>,
    /// The chosen folder.
    folder: String,
    recorded: Vec<Recorded>,
    recorded_lists: Vec<Recorded>,
}
impl Music {
    pub fn read(lib: &Library, target: i64) -> Result<Self> {
        let settings = store::settings(&*lib.connect()?, target)?;
        select::refresh(lib, &settings)?;
        let db = lib.connect()?;
        let (recorded_lists, recorded) = split(&db, target)?;
        Ok(Self {
            wanted: select::wanted(&db, &settings)?,
            lists: lists::chosen(&db, &settings)?,
            folder: settings.folder,
            recorded,
            recorded_lists,
        })
    }

    /// The folders to look at: the artists', and the one with the playlists. The rest of the chosen folder may hold thousands of files
    /// that are not Selecta's, and a phone takes about 10 ms to tell about each.
    pub fn folders(&self) -> Vec<String> {
        let wanted = self.wanted.iter().map(|w| &w.base);
        let playlists = format!("{}/{}", self.folder, lists::FOLDER);
        let mut all: Vec<_> = wanted
            .chain(self.recorded.iter().map(|r| &r.path))
            // Songs are always at `folder/artist/album/name`.
            .filter_map(|path| path.rsplitn(3, '/').nth(2))
            .chain((!self.lists.is_empty()).then_some(playlists.as_str()))
            .chain(self.recorded_lists.iter().filter_map(|r| {
                let (folder, _) = r.path.rsplit_once('/')?;
                Some(folder)
            }))
            .map(|f| (format!("{}/", key(f)), f))
            .collect();
        all.sort();
        // Listing a folder includes those inside it, which sort right after it.
        let mut out: Vec<(String, &str)> = Vec::new();
        for (key, folder) in all {
            if !out.last().is_some_and(|(last, _)| key.starts_with(last)) {
                out.push((key, folder));
            }
        }
        out.into_iter().map(|(_, f)| f.to_owned()).collect()
    }

    /// What a sync would do, from the files in those folders.
    pub fn compare(self, files: &[Entry], free: u64) -> Prepared {
        let folders = self.folders();
        let Self {
            wanted,
            lists,
            folder,
            recorded,
            recorded_lists,
        } = self;
        let plan = compare(&wanted, &recorded, files);
        let playlists = lists::files(&lists, &folder, &wanted, &plan.paths);
        let files_plan = compare_lists(&playlists, &recorded_lists, files);
        let present: HashMap<_, _> = files.iter().map(|e| (key(&e.path), e.size)).collect();
        let size = |path: &str| present.get(&key(path)).copied().unwrap_or(0);
        let needed = plan.copy.iter().map(|c| wanted[c.index].estimate).sum();
        let freed = plan.remove.iter().map(|r| size(&r.path)).sum::<u64>()
            + plan.copy.iter().map(|c| size(&c.path)).sum::<u64>();
        Prepared {
            files: playlists,
            files_plan,
            lists,
            folder,
            folders,
            used: recorded.iter().map(|r| size(&r.path)).sum(),
            free,
            wanted,
            plan,
            present,
            needed,
            freed,
        }
    }
}

/// The records of playlist files, and of tracks.
fn split(db: &rusqlite::Connection, target: i64) -> Result<(Vec<Recorded>, Vec<Recorded>)> {
    let recorded = store::recorded(db, target)?.into_iter();
    Ok(recorded.partition(|r| lists::is_list(r.track)))
}
fn compare_lists(files: &[lists::File], recorded: &[Recorded], present: &[Entry]) -> Plan {
    let wanted: Vec<_> = files.iter().map(|f| f.wanted.clone()).collect();
    compare(&wanted, recorded, present)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Comparing,
    /// The phone still works on something an earlier sync did not wait for.
    Waiting,
    Copying,
    /// Writing the playlist files.
    Lists,
    /// Can take minutes without a sign of life from the phone.
    Removing,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    /// Folders read, and to read, while comparing.
    pub read: usize,
    pub to_read: usize,
    /// The track copied last.
    pub last: String,
    pub copied: usize,
    pub to_copy: usize,
    pub removed: usize,
    pub to_remove: usize,
    /// Those among them that are old copies of songs copied again: at another path or format.
    pub old: usize,
    /// Playlist files written or removed.
    pub lists: usize,
    pub bytes: u64,
    /// Bytes to copy in all, roughly.
    pub total: u64,
    /// Tracks that could not be made, and why. The sync goes on without them.
    pub failed: Vec<(String, String)>,
    pub cancelled: bool,
}

/// A sync that ended without an error.
pub struct Done {
    pub progress: Progress,
    /// Sizes of the files on the device now, by [`key`]. None when it was left in the middle of
    /// something, and has to be read again.
    pub present: Option<HashMap<String, u64>>,
}

/// Brings the device up to date. An error means the device itself failed or is full; what was
/// done until then is recorded, and the next sync continues from there.
pub fn run(
    lib: &Library,
    mpv: &Path,
    target: i64,
    device: &dyn Target,
    prepared: &Prepared,
    cancel: &AtomicBool,
    report: &dyn Fn(&Progress),
) -> Result<Done> {
    let short = prepared.short();
    if short > 0 {
        let mb = short.div_ceil(1_000_000);
        return Err(format!(
            "This does not fit on the device. Free up {mb} MB or choose less music."
        )
        .into());
    }
    let staging = Staging::new(lib, target)?;
    let mut sync = Sync {
        lib,
        target,
        device,
        prepared,
        free: prepared.free,
        present: prepared.present.clone(),
        progress: Progress {
            to_copy: prepared.plan.copy.len(),
            to_remove: prepared.plan.remove.len(),
            old: prepared.plan.remove.len() - prepared.dropped().len(),
            total: prepared.needed,
            ..Progress::default()
        },
        unmade: HashSet::new(),
        report,
    };
    let done = sync.all(mpv, &staging.0, cancel);
    sync.progress.cancelled = cancel.load(Ordering::Relaxed);
    if !sync.progress.cancelled {
        done?;
        store::finished(&*lib.connect()?, target)?;
    } else if done.is_err() {
        // Nobody waited for the device to answer. What it did shows when it is read again.
        return Ok(Done {
            progress: sync.progress,
            present: None,
        });
    }
    report(&sync.progress);
    Ok(Done {
        progress: sync.progress,
        present: Some(sync.present),
    })
}

/// A folder for files on their way to the device, emptied before and after.
struct Staging(PathBuf);
impl Staging {
    fn new(lib: &Library, target: i64) -> Result<Self> {
        let folder = lib.profile.join("device-staging").join(target.to_string());
        crate::profile::reject_reparse(&folder)?;
        if folder.exists() {
            std::fs::remove_dir_all(&folder).map_err(err)?;
        }
        std::fs::create_dir_all(&folder).map_err(err)?;
        Ok(Self(folder))
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Sync<'a> {
    lib: &'a Library,
    target: i64,
    device: &'a dyn Target,
    prepared: &'a Prepared,
    free: u64,
    /// Sizes of the files on the device now, by [`key`].
    present: HashMap<String, u64>,
    progress: Progress,
    /// Tracks that could not be made: what the device has of them stays.
    unmade: HashSet<i64>,
    report: &'a dyn Fn(&Progress),
}
impl Sync<'_> {
    fn all(&mut self, mpv: &Path, staging: &Path, cancel: &AtomicBool) -> Result<()> {
        let prepared = self.prepared;
        // Deleting can take a phone minutes, so new music goes first whenever there is room.
        let remove_first = prepared.free < prepared.needed + MARGIN;
        if remove_first {
            self.remove(cancel)?;
        }
        self.copy(mpv, staging, cancel)?;
        self.write_lists(staging, cancel)?;
        if !remove_first {
            self.remove(cancel)?;
        }
        Ok(())
    }

    fn enter(&mut self, phase: Phase) {
        self.progress.phase = phase;
        (self.report)(&self.progress);
    }

    fn copy(&mut self, mpv: &Path, staging: &Path, cancel: &AtomicBool) -> Result<()> {
        self.enter(Phase::Copying);
        let (lib, prepared) = (self.lib, self.prepared);
        let copies = &prepared.plan.copy;
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(1, MAX_WORKERS);
        let next = AtomicUsize::new(0);
        // Set when the device fails, so that conversions nobody will copy end at once.
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            // Few finished files wait at a time: the PC may not have room for all of them.
            let (done, made) = mpsc::sync_channel(workers);
            for _ in 0..workers {
                let (done, next, stop) = (done.clone(), &next, &stop);
                scope.spawn(move || {
                    let halted = || cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed);
                    while !halted() {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(copy) = copies.get(index) else { break };
                        let w = &prepared.wanted[copy.index];
                        let file = convert::make(lib, mpv, w, staging, &halted);
                        if done.send((index, file)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(done);
            let mut result = Ok(());
            for (index, file) in &made {
                if result.is_err() || cancel.load(Ordering::Relaxed) {
                    continue; // Let the workers finish; staging is emptied afterwards.
                }
                let copy = &copies[index];
                let w = &prepared.wanted[copy.index];
                match file {
                    Ok(file) => {
                        result = self.put(w, &copy.path, &file).map(|size| {
                            self.progress.copied += 1;
                            self.progress.last = format!("{} – {}", w.tags.artist, w.tags.title);
                            self.progress.bytes += size;
                        });
                        let _ = std::fs::remove_file(file);
                        if result.is_err() {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    Err(e) => {
                        self.unmade.insert(w.id);
                        let name = format!("{} – {}", w.tags.artist, w.tags.title);
                        self.progress.failed.push((name, e.to_string()));
                    }
                }
                (self.report)(&self.progress);
            }
            result
        })
    }

    fn put(&mut self, w: &Wanted, path: &str, file: &Path) -> Result<u64> {
        let size = std::fs::metadata(file).map_err(err)?.len();
        let db = self.lib.connect()?;
        if self.present.contains_key(&key(path)) {
            self.delete(&[path])?;
        }
        if self.free < size + MARGIN / 2 {
            return Err("The device is full. Free up some space, then sync again.".into());
        }
        let mut record = Recorded {
            path: path.into(),
            track: w.id,
            stamp: w.stamp.clone(),
            size: 0,
        };
        store::record(&db, self.target, &record)?;
        let stored = self.device.put(path, file)?;
        self.present.insert(key(path), stored);
        if stored != size {
            return Err("The device did not store a whole file. Sync again to finish.".into());
        }
        record.size = size;
        store::record(&db, self.target, &record)?;
        self.free = self.free.saturating_sub(size);
        Ok(size)
    }

    /// Brings the playlist files in line with the music that is really there now. Comes before
    /// removing music, which can take minutes.
    fn write_lists(&mut self, staging: &Path, cancel: &AtomicBool) -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let prepared = self.prepared;
        let db = self.lib.connect()?;
        let (recorded_lists, recorded) = split(&db, self.target)?;
        let mut paths = prepared.plan.paths.clone();
        // A track that could not be made has its old file, or none.
        for id in &self.unmade {
            let there = |r: &&Recorded| self.present.get(&key(&r.path)) == Some(&r.size);
            let old = recorded.iter().find(|r| r.track == *id && there(r));
            match old {
                Some(r) => paths.insert(*id, r.path.clone()),
                None => paths.remove(id),
            };
        }
        let files = lists::files(&prepared.lists, &prepared.folder, &prepared.wanted, &paths);
        let present: Vec<_> = self
            .present
            .iter()
            .map(|(path, size)| Entry {
                path: path.clone(),
                size: *size,
            })
            .collect();
        let mut plan = compare_lists(&files, &recorded_lists, &present);
        // Replacing a file deletes the old one, so those that are new go first.
        plan.copy
            .sort_by_key(|c| self.present.contains_key(&key(&c.path)));
        if plan.copy.is_empty() && plan.remove.is_empty() {
            return Ok(());
        }
        self.enter(Phase::Lists);
        let made = staging.join("playlist");
        for copy in &plan.copy {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let file = &files[copy.index];
            std::fs::write(&made, &file.content).map_err(err)?;
            self.put(&file.wanted, &copy.path, &made)?;
            self.progress.lists += 1;
        }
        let gone: Vec<_> = plan.remove.iter().map(|r| r.path.as_str()).collect();
        let there: Vec<_> = gone
            .iter()
            .copied()
            .filter(|p| self.present.contains_key(&key(p)))
            .collect();
        if !there.is_empty() {
            self.delete(&there)?;
        }
        store::forget(&db, self.target, &gone)?;
        self.progress.lists += dropped(&plan, files.iter().map(|f| f.wanted.id)).len();
        Ok(())
    }

    fn remove(&mut self, cancel: &AtomicBool) -> Result<()> {
        let unwanted: Vec<_> = self
            .prepared
            .plan
            .remove
            .iter()
            .filter(|r| !self.unmade.contains(&r.track))
            .collect();
        if unwanted.is_empty() {
            return Ok(());
        }
        self.enter(Phase::Removing);
        // An album at a time: quick for the device, and little to repeat after an interruption.
        let folder = |r: &&Recorded| r.path.rsplit_once('/').map(|p| p.0.to_owned());
        for album in unwanted.chunk_by(|a, b| folder(a) == folder(b)) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let on_device: Vec<_> = album
                .iter()
                .map(|r| r.path.as_str())
                .filter(|p| self.present.contains_key(&key(p)))
                .collect();
            if !on_device.is_empty() {
                self.delete(&on_device)?;
            }
            let paths: Vec<_> = album.iter().map(|r| r.path.as_str()).collect();
            store::forget(&*self.lib.connect()?, self.target, &paths)?;
            self.progress.removed += album.len();
            (self.report)(&self.progress);
        }
        Ok(())
    }

    /// Deletes files. When the device reports an error, what it really still has decides: phones
    /// have been seen to delete everything and then not answer.
    fn delete(&mut self, paths: &[&str]) -> Result<()> {
        if let Err(error) = self.device.remove(paths) {
            // Only the folders these files are in: reading all of them can take minutes.
            let folders = paths.iter().filter_map(|p| Some(p.rsplit_once('/')?.0));
            let folders: HashSet<_> = folders.map(str::to_owned).collect();
            let left = self.device.list(&Vec::from_iter(folders))?;
            let left: HashSet<_> = left.iter().map(|e| key(&e.path)).collect();
            if paths.iter().any(|p| left.contains(&key(p))) {
                return Err(error);
            }
        }
        for path in paths {
            self.free += self.present.remove(&key(path)).unwrap_or(0);
        }
        Ok(())
    }
}

/// The files a sync takes away for good: those it only replaces at another path are not counted.
/// `ids` are those the plan's copies point into.
pub fn dropped(plan: &Plan, ids: impl Iterator<Item = i64>) -> Vec<Recorded> {
    let ids: Vec<_> = ids.collect();
    let copied: HashSet<i64> = plan.copy.iter().map(|c| ids[c.index]).collect();
    let gone = plan.remove.iter().filter(|r| !copied.contains(&r.track));
    gone.cloned().collect()
}
impl Prepared {
    /// Songs that leave the device.
    pub fn dropped(&self) -> Vec<Recorded> {
        dropped(&self.plan, self.wanted.iter().map(|w| w.id))
    }
    /// Playlist files that leave the device.
    pub fn dropped_lists(&self) -> Vec<Recorded> {
        dropped(&self.files_plan, self.files.iter().map(|f| f.wanted.id))
    }
}
