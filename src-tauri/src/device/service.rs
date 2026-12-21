//! What the Phone page works with. One worker does everything that touches a phone (looking for
//! it, listing its files, syncing), so two things never talk to it at once.
use super::{
    compare::Reason,
    phone::{self, Card, Phone},
    store::{self, Known},
    sync::{self, Listing, Music, Prepared, Progress},
    *,
};
use crate::{
    library::{choices, Library},
    push::Push,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// A phone needs a moment after Windows sees it, and unlocking it sends no message at all.
const SETTLE: Duration = Duration::from_millis(700);
/// Leaves the app its first moments for showing the library.
const START: Duration = Duration::from_secs(2);
const AGAIN: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 3000 });
/// How often a phone that is there but fails to answer is asked again by itself.
const RETRIES: u32 = 5;
/// A sync that starts this soon after the phone was read does not read it again.
const FRESH: Duration = Duration::from_secs(120);
/// Rows per request for the lists of what will change.
const PAGE: usize = 200;

/// Finds phones and opens a folder on one. Tests put a plain folder here.
pub trait Ports: Send + Sync {
    /// The phones, and whether something else was there that did not answer.
    fn connected(&self) -> Result<(Vec<Phone>, bool)>;
    /// Whether a phone still works on something that was not waited for.
    fn working(&self) -> bool {
        false
    }
    /// Once `stop` is set, the target gives up on what it can.
    fn open(&self, phone: &str, storage: &str, stop: Arc<AtomicBool>) -> Box<dyn Target>;
}
pub struct Usb;
impl Ports for Usb {
    fn connected(&self) -> Result<(Vec<Phone>, bool)> {
        phone::connected()
    }
    fn working(&self) -> bool {
        phone::working()
    }
    fn open(&self, phone: &str, storage: &str, stop: Arc<AtomicBool>) -> Box<dyn Target> {
        Box::new(Card::new(phone, storage, stop))
    }
}

/// What a sync would change on the phone.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub add: usize,
    /// Whole already, but in the folder chosen before.
    #[serde(rename = "move")]
    pub moved: usize,
    pub replace: usize,
    pub remove: usize,
    /// Playlist files to write or remove.
    pub lists: usize,
    pub keep: usize,
    /// Tracks whose music folder is not available on the PC now.
    pub unavailable: usize,
    pub needed: u64,
    pub freed: u64,
    /// Bytes missing on the phone; 0 when it all fits.
    pub short: u64,
    /// Bytes Selecta's files take there now.
    pub used: u64,
    pub free: u64,
}
impl Changes {
    fn none(&self) -> bool {
        self.add + self.moved + self.replace + self.remove + self.lists == 0
    }
}
/// The chosen music, and what it means for the phone when that is connected.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// Not final yet. Until the phone was read, `changes` come from what was copied before.
    pub checking: bool,
    pub error: Option<String>,
    pub tracks: usize,
    pub bytes: u64,
    pub changes: Option<Changes>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    Stopping,
    Done,
    Cancelled,
    Failed,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub target: i64,
    pub state: State,
    /// Unix milliseconds.
    pub started: u64,
    pub error: Option<String>,
    #[serde(flatten)]
    pub progress: Progress,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    #[serde(flatten)]
    pub known: Known,
    /// The storage as the phone reports it now; none while it is not connected.
    pub storage: Option<phone::Storage>,
    pub review: Option<Review>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub targets: Vec<Place>,
    /// Names of connected phones that show no storage: locked, or only charging.
    pub locked: Vec<String>,
    pub looking: bool,
    pub job: Option<Job>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Add,
    Move,
    Replace,
    Remove,
    Lists,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    pub title: String,
    pub detail: String,
}

/// Music to choose from, and how many songs it has.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    pub source: Source,
    pub count: i64,
}

#[derive(Default)]
struct Data {
    phones: Vec<Phone>,
    reviews: HashMap<i64, Review>,
    /// The lists behind each review's counts.
    prepared: HashMap<i64, Arc<Prepared>>,
    /// What each storage held when it was last read, so a changed choice needs no new reading.
    listings: HashMap<i64, Listing>,
    job: Option<Job>,
    cancel: Arc<AtomicBool>,
    /// Interrupts the check in progress for something more urgent. It continues afterwards.
    pause: Arc<AtomicBool>,
    /// Tries left for a phone that fails to answer.
    retries: u32,
    looking: bool,
    /// When to look for phones next.
    look: Option<Instant>,
    /// Forget the listings at the next look: the phone may hold something else now.
    stale: bool,
    checks: Vec<i64>,
    sync: Option<i64>,
    asks: Vec<Ask>,
}
/// A question about the folders on a phone, for the page's folder choice.
struct Ask {
    target: i64,
    folder: String,
    answer: mpsc::SyncSender<Result<Option<Vec<String>>>>,
}
impl Data {
    fn storage(&self, known: &Known) -> Option<&phone::Storage> {
        let phone = self.phones.iter().find(|p| p.id == known.device)?;
        phone.storages.iter().find(|s| s.id == known.storage_id)
    }
    fn pause(&self) {
        self.pause.store(true, Ordering::Relaxed);
    }
    fn check(&mut self, target: i64) {
        if !self.checks.contains(&target) {
            self.checks.push(target);
        }
        self.reviews.entry(target).or_default().checking = true;
    }
    /// Looks for phones again in a moment, unless that was tried often enough.
    fn retry(&mut self) -> bool {
        let left = self.retries > 0;
        if left {
            self.retries -= 1;
            self.look.get_or_insert(Instant::now() + AGAIN);
        }
        left
    }
    fn busy(&self) -> bool {
        self.sync.is_some()
            || self
                .job
                .as_ref()
                .is_some_and(|j| matches!(j.state, State::Running | State::Stopping))
    }
}

enum Task {
    Look,
    Sync(i64),
    Check(i64, Arc<AtomicBool>),
    Answer(Ask),
}

pub struct Service {
    lib: Arc<Library>,
    mpv: PathBuf,
    ports: Box<dyn Ports>,
    push: Arc<Push>,
    data: Mutex<Data>,
    wake: Condvar,
    stop: AtomicBool,
    watch: Mutex<Option<watch::Watch>>,
}
impl Service {
    /// Looks for phones at once, and again whenever one is plugged in or out.
    pub fn start(lib: Arc<Library>, mpv: PathBuf, push: Arc<Push>) -> Arc<Self> {
        let service = Self::new(lib, mpv, Box::new(Usb), push);
        let weak = Arc::downgrade(&service);
        // Without this, the page's own button still finds a phone.
        let watch = watch::Watch::start(move || {
            if let Some(service) = weak.upgrade() {
                service.look(SETTLE);
            }
        });
        if let Ok(mut slot) = service.watch.lock() {
            *slot = watch.ok();
        }
        service.look(START);
        let worker = service.clone();
        std::thread::spawn(move || worker.work());
        service
    }
    pub(super) fn new(
        lib: Arc<Library>,
        mpv: PathBuf,
        ports: Box<dyn Ports>,
        push: Arc<Push>,
    ) -> Arc<Self> {
        Arc::new(Self {
            lib,
            mpv,
            ports,
            push,
            data: Mutex::default(),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            watch: Mutex::new(None),
        })
    }
    fn data(&self) -> MutexGuard<'_, Data> {
        self.data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn changed(&self) {
        if self.push.visible() {
            self.push.emit(crate::push::DEVICES_CHANGED, ());
        }
    }

    pub fn status(&self) -> Result<Status> {
        let known = store::all(&*self.lib.connect()?)?;
        let data = self.data();
        Ok(Status {
            targets: known
                .into_iter()
                .map(|known| Place {
                    storage: data.storage(&known).cloned(),
                    review: data.reviews.get(&known.id).cloned(),
                    known,
                })
                .collect(),
            locked: data
                .phones
                .iter()
                .filter(|p| p.storages.is_empty())
                .map(|p| p.name.clone())
                .collect(),
            looking: data.looking,
            job: data.job.clone(),
        })
    }

    /// Looks for phones after `wait`, and forgets what was read from them.
    pub fn look(&self, wait: Duration) {
        let mut data = self.data();
        data.look = Some(Instant::now() + wait);
        data.stale = true;
        data.retries = RETRIES;
        data.pause();
        self.wake.notify_all();
    }

    pub fn save(&self, target: i64, mut settings: Settings) -> Result<()> {
        settings.folder = folder(&settings.folder)?;
        if self.data().busy() {
            return Err("Wait for the sync to finish, or stop it first".into());
        }
        store::save_settings(&*self.lib.connect()?, target, &settings)?;
        {
            let mut data = self.data();
            // What the last sync did says nothing about the new choice.
            data.job = None;
            data.pause();
        }
        self.check(target);
        Ok(())
    }

    /// Works out again what a sync would do, for a changed choice or library.
    pub fn check(&self, target: i64) {
        self.data().check(target);
        self.wake.notify_all();
        self.changed();
    }

    pub fn sync(&self, target: i64) -> Result<()> {
        let known = self.known(target)?;
        let mut data = self.data();
        if data.busy() {
            return Err("A sync is already running".into());
        }
        if data.storage(&known).is_none() {
            return Err(phone::GONE.into());
        }
        data.cancel = Arc::default();
        data.sync = Some(target);
        data.pause();
        data.job = Some(Job {
            target,
            state: State::Running,
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            error: None,
            progress: Progress::default(),
        });
        drop(data);
        self.wake.notify_all();
        self.changed();
        Ok(())
    }

    /// The names of the folders in a typed folder on the phone ('' is the storage), or None when
    /// it does not exist. Fails for one that cannot be chosen.
    pub fn folders(&self, target: i64, typed: &str) -> Result<Option<Vec<String>>> {
        let folder = if typed.is_empty() {
            String::new()
        } else {
            folder(typed)?
        };
        let (answer, answered) = mpsc::sync_channel(1);
        {
            let mut data = self.data();
            if data.busy() {
                return Err("Wait for the sync to finish, or stop it first".into());
            }
            data.asks.push(Ask {
                target,
                folder,
                answer,
            });
            data.pause();
        }
        self.wake.notify_all();
        answered
            .recv_timeout(Duration::from_secs(90))
            .unwrap_or_else(|_| Err("The phone is busy. Try again in a moment.".into()))
    }

    /// A page of the genres, artists and albums found by typed text, with how many songs each has.
    pub fn choices(
        &self,
        of: Option<choices::Kind>,
        text: &str,
        offset: usize,
    ) -> Result<Vec<Found>> {
        let found = choices::find(&self.lib, of, text, offset)?;
        let found = found.into_iter().map(|c| Found {
            count: c.tracks,
            source: match c.kind {
                choices::Kind::Genre => Source::Genre { name: c.name },
                choices::Kind::Artist => Source::Artist { name: c.name },
                choices::Kind::Album => Source::Album {
                    key: c.key,
                    name: c.name,
                    artist: c.artist,
                },
            },
        });
        Ok(found.collect())
    }
    pub fn count(&self, sources: &[Source]) -> Result<Vec<i64>> {
        select::count(&*self.lib.connect()?, sources)
    }

    /// Stops after the file being copied. A phone that is deleting is left to finish that alone.
    pub fn cancel(&self) {
        let mut data = self.data();
        data.cancel.store(true, Ordering::Relaxed);
        // One that still waits for its turn has nothing to stop.
        let waiting = data.sync.take().is_some();
        if let Some(job) = data.job.as_mut().filter(|j| j.state == State::Running) {
            job.state = if waiting {
                State::Cancelled
            } else {
                State::Stopping
            };
        }
        drop(data);
        self.changed();
    }

    /// Puts away the result of a finished sync.
    pub fn dismiss(&self) {
        let mut data = self.data();
        if !data.busy() {
            data.job = None;
        }
        drop(data);
        self.changed();
    }

    /// A page of the tracks behind one of the review's counts.
    pub fn changes(&self, target: i64, change: Change, offset: usize) -> Result<Vec<Row>> {
        let Some(prepared) = self.data().prepared.get(&target).cloned() else {
            return Ok(Vec::new());
        };
        if change == Change::Lists {
            let written = prepared.files_plan.copy.iter().map(|c| Row {
                title: prepared.files[c.index].wanted.tags.title.clone(),
                detail: match c.reason {
                    Reason::New | Reason::Missing => "New",
                    Reason::Moved => "Moved",
                    Reason::Changed => "Updated",
                }
                .into(),
            });
            let gone = prepared.dropped_lists().into_iter().map(|r| {
                let name = r.path.rsplit('/').next().unwrap_or_default();
                let name = name.strip_suffix(lists::EXTENSION).unwrap_or(name);
                Row {
                    title: name.trim_end_matches('.').into(),
                    detail: "Removed".into(),
                }
            });
            return Ok(written.chain(gone).skip(offset).take(PAGE).collect());
        }
        if change == Change::Remove {
            let rows = prepared.dropped();
            return Ok(rows
                .iter()
                .skip(offset)
                .take(PAGE)
                .map(|r| {
                    let mut names = r.path.rsplit('/');
                    let mut name = || names.next().unwrap_or_default();
                    let (title, album, artist) = (name(), name(), name());
                    Row {
                        title: title.into(),
                        detail: format!("{artist} · {album}"),
                    }
                })
                .collect());
        }
        let copies = prepared.plan.copy.iter();
        let copies = copies.filter(|c| belongs(c.reason, change));
        Ok(copies
            .skip(offset)
            .take(PAGE)
            .map(|c| {
                let tags = &prepared.wanted[c.index].tags;
                Row {
                    title: tags.title.clone(),
                    detail: format!("{} · {}", tags.artist, tags.album),
                }
            })
            .collect())
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        {
            let data = self.data();
            data.cancel.store(true, Ordering::Relaxed);
            data.pause();
        }
        self.wake.notify_all();
        if let Ok(mut watch) = self.watch.lock() {
            watch.take();
        }
        // Gives a file that is almost copied, and the conversions, a moment to end.
        let until = Instant::now() + Duration::from_secs(3);
        while self.data().busy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn known(&self, target: i64) -> Result<Known> {
        store::all(&*self.lib.connect()?)?
            .into_iter()
            .find(|k| k.id == target)
            .ok_or_else(|| "This phone is not set up".into())
    }

    fn work(&self) {
        while let Some(task) = self.next() {
            self.perform(task);
        }
    }
    /// Waits for something to do; none when the app closes.
    fn next(&self) -> Option<Task> {
        let mut data = self.data();
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return None;
            }
            if data.look.is_some_and(|at| at <= Instant::now()) {
                return Some(Task::Look);
            }
            if !data.asks.is_empty() {
                return Some(Task::Answer(data.asks.remove(0)));
            }
            if let Some(target) = data.sync.take() {
                return Some(Task::Sync(target));
            }
            if !data.checks.is_empty() {
                data.pause = Arc::default();
                return Some(Task::Check(data.checks.remove(0), data.pause.clone()));
            }
            let wait = data.look.map_or(Duration::from_secs(60), |at| {
                at.saturating_duration_since(Instant::now())
            });
            data = self
                .wake
                .wait_timeout(data, wait)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
    /// Does the next thing waiting. For tests, which have no worker.
    #[cfg(test)]
    pub(super) fn step(&self) {
        if let Some(task) = self.next() {
            self.perform(task);
        }
    }
    #[cfg(test)]
    pub(super) fn settle(&self) {
        let waiting = || {
            let data = self.data();
            data.look.is_some() || data.sync.is_some() || !data.checks.is_empty()
        };
        while waiting() {
            self.step();
        }
    }
    /// As if what was read of the phones were too old to use.
    #[cfg(test)]
    pub(super) fn forget(&self) {
        self.data().listings.clear();
    }
    fn perform(&self, task: Task) {
        match task {
            Task::Look => self.find(),
            Task::Sync(target) => self.run(target),
            Task::Check(target, pause) => self.review(target, &pause),
            Task::Answer(ask) => {
                let answer = self.known(ask.target).and_then(|known| {
                    let stop = Arc::default();
                    let device = self.ports.open(&known.device, &known.storage_id, stop);
                    device.folders(&ask.folder)
                });
                let _ = ask.answer.send(answer);
            }
        }
        self.changed();
    }

    fn find(&self) {
        {
            let mut data = self.data();
            data.look = None;
            data.looking = true;
            // Now, because a phone that comes or goes from here on makes them stale again.
            if std::mem::take(&mut data.stale) {
                data.listings.clear();
            }
        }
        self.changed();
        let (found, silent) = self.ports.connected().unwrap_or((Vec::new(), true));
        let known = self.remember(&found).unwrap_or_default();
        let mut data = self.data();
        data.looking = false;
        let new = data.phones != found;
        if silent {
            data.retry();
        }
        // A locked phone says nothing when it is unlocked.
        if found.iter().any(|p| p.storages.is_empty()) && data.look.is_none() {
            data.look = Some(Instant::now() + AGAIN);
        }
        data.phones = found;
        for k in &known {
            let here = data.storage(k).is_some();
            if let Some(job) = data.job.as_mut().filter(|j| here && j.target == k.id) {
                // It asks for the phone, which is there.
                if job.state == State::Failed && job.error.as_deref().is_some_and(phone::lost) {
                    job.error = Some(phone::BACK.into());
                }
            }
            if data.storage(k).is_none() {
                data.listings.remove(&k.id);
                let gone = data.reviews.get(&k.id).is_some_and(|r| r.changes.is_some());
                if gone {
                    data.check(k.id);
                }
            } else if new || !data.listings.contains_key(&k.id) {
                data.check(k.id);
            }
        }
    }
    /// Keeps a record of every storage seen, so its music can be chosen without the phone too.
    fn remember(&self, phones: &[Phone]) -> Result<Vec<Known>> {
        let db = self.lib.connect()?;
        for phone in phones {
            for storage in &phone.storages {
                store::target(&db, &phone.id, &storage.id, &phone.name, &storage.name)?;
            }
        }
        store::all(&db)
    }

    fn review(&self, target: i64, pause: &Arc<AtomicBool>) {
        let review = self.prepare(target, pause);
        let mut data = self.data();
        let review = match review {
            // Something else goes first, then it continues with what was read until now.
            Ok(None) => return data.check(target),
            Ok(Some((prepared, connected))) => {
                let review = Review {
                    checking: data.checks.contains(&target),
                    ..summary(&prepared, connected)
                };
                data.prepared.insert(target, Arc::new(prepared));
                if connected {
                    data.retries = RETRIES;
                    // All of an interrupted sync turned out to be done.
                    let nothing = review.changes.as_ref().is_some_and(Changes::none);
                    let back = |j: &Job| j.error.as_deref() == Some(phone::BACK);
                    if nothing && data.job.as_ref().is_some_and(back) {
                        data.job = None;
                    }
                }
                review
            }
            Err(e) => {
                let known = self.known(target);
                let here = known.is_ok_and(|k| data.storage(&k).is_some());
                if here && data.retry() {
                    // `find` checks it again, since there is no listing.
                    data.reviews.entry(target).or_default().checking = true;
                    return;
                }
                data.prepared.remove(&target);
                Review {
                    checking: data.checks.contains(&target),
                    error: Some(e.to_string()),
                    ..Review::default()
                }
            }
        };
        data.reviews.insert(target, review);
    }
    /// The comparison, and whether the phone was there for it. None when it was interrupted.
    fn prepare(&self, target: i64, pause: &Arc<AtomicBool>) -> Result<Option<(Prepared, bool)>> {
        let known = self.known(target)?;
        let music = Music::read(&self.lib, target)?;
        let Some(free) = self.data().storage(&known).map(|s| s.free) else {
            return Ok(Some((music.compare(&[], 0), false)));
        };
        let mut listing = self.data().listings.remove(&target).unwrap_or_default();
        let prepared = if listing.unread(&music).is_empty() {
            Some(listing.compare(music, free))
        } else {
            // Reading a phone can take a minute: what was copied before says enough to begin with.
            let assumed = listing.assume(music, free);
            {
                let mut data = self.data();
                let review = Review {
                    checking: true,
                    ..summary(&assumed, true)
                };
                data.reviews.insert(target, review);
                data.prepared.insert(target, Arc::new(assumed));
            }
            self.changed();
            let device = self
                .ports
                .open(&known.device, &known.storage_id, pause.clone());
            sync::prepare(&self.lib, target, &*device, &mut listing, pause, &|_, _| {})?
        };
        self.data().listings.insert(target, listing);
        Ok(prepared.map(|p| (p, true)))
    }

    fn run(&self, target: i64) {
        let (cancel, listing) = {
            let mut data = self.data();
            let listing = data.listings.remove(&target);
            (data.cancel.clone(), listing)
        };
        let mut listing = listing
            .filter(|l| l.at.elapsed() < FRESH)
            .unwrap_or_default();
        let _awake = Awake::new();
        let done = self.known(target).and_then(|known| {
            let device = self
                .ports
                .open(&known.device, &known.storage_id, cancel.clone());
            let report = |progress: &Progress| {
                if let Some(job) = &mut self.data().job {
                    job.progress = progress.clone();
                }
                self.changed();
            };
            if self.ports.working() {
                report(&Progress {
                    phase: sync::Phase::Waiting,
                    ..Progress::default()
                });
            }
            let reading = |read, to_read| {
                report(&Progress {
                    read,
                    to_read,
                    ..Progress::default()
                });
            };
            let prepared =
                sync::prepare(&self.lib, target, &*device, &mut listing, &cancel, &reading);
            let prepared = match prepared {
                Ok(Some(prepared)) => prepared,
                Err(e) if !cancel.load(Ordering::Relaxed) => return Err(e),
                // Nothing was changed.
                _ => {
                    let progress = Progress {
                        cancelled: true,
                        ..Progress::default()
                    };
                    return Ok((progress, Some(listing)));
                }
            };
            let done = sync::run(
                &self.lib, &self.mpv, target, &*device, &prepared, &cancel, &report,
            )?;
            let left = done.present.map(|p| Listing::after(&prepared, p));
            Ok((done.progress, left))
        });
        let mut data = self.data();
        let (state, error) = match done {
            Ok((progress, left)) => {
                let state = if progress.cancelled {
                    State::Cancelled
                } else {
                    State::Done
                };
                if let Some(job) = &mut data.job {
                    job.progress = progress;
                }
                if let Some(listing) = left {
                    data.listings.insert(target, listing);
                    // For the free space; what is on the phone is known.
                    data.look = Some(Instant::now());
                }
                data.check(target);
                (state, None)
            }
            Err(e) => {
                // Reads what the phone really has now.
                data.look = Some(Instant::now());
                data.stale = true;
                data.retries = RETRIES;
                (State::Failed, Some(e.to_string()))
            }
        };
        if let Some(job) = &mut data.job {
            (job.state, job.error) = (state, error);
        }
    }
}

/// What the page shows of a comparison. Without the phone there is nothing to change.
fn summary(prepared: &Prepared, connected: bool) -> Review {
    let count = |change| {
        let copies = prepared.plan.copy.iter();
        copies.filter(|c| belongs(c.reason, change)).count()
    };
    Review {
        checking: false,
        error: None,
        tracks: prepared.wanted.len(),
        bytes: prepared.wanted.iter().map(|w| w.estimate).sum(),
        changes: connected.then(|| Changes {
            add: count(Change::Add),
            moved: count(Change::Move),
            replace: count(Change::Replace),
            remove: prepared.dropped().len(),
            lists: prepared.files_plan.copy.len() + prepared.dropped_lists().len(),
            keep: prepared.plan.keep,
            unavailable: prepared.plan.unavailable,
            needed: prepared.needed,
            freed: prepared.freed,
            short: prepared.short(),
            used: prepared.used,
            free: prepared.free,
        }),
    }
}

fn belongs(reason: Reason, change: Change) -> bool {
    change
        == match reason {
            Reason::New | Reason::Missing => Change::Add,
            Reason::Moved => Change::Move,
            Reason::Changed => Change::Replace,
        }
}

/// Keeps the PC from going to sleep during a sync, which would cut the phone off.
struct Awake;
impl Awake {
    fn new() -> Self {
        use windows_sys::Win32::System::Power::*;
        // SAFETY: only sets flags for the calling thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Power::*;
        // SAFETY: only clears the flags set by `new`, on the same thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
