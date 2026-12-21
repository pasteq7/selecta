//! A phone connected by USB. Calls to it run on a thread of their own with a time limit, because
//! a phone can take minutes to answer, or never do.
use super::{
    wpd::{self, Com, Device, Files, Found},
    *,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

/// Opening a phone that is still busy with an abandoned call took 34 s.
const OPEN: Duration = Duration::from_secs(60);
/// For the few folders read at once. Listing takes about 10 ms per file.
const LIST: Duration = Duration::from_secs(180);
/// Soon after plugging in, one deletion can stall for 126 s before it is answered.
const REMOVE: Duration = Duration::from_secs(180);
const PUT: Duration = Duration::from_secs(120);
/// Bytes per second. Slower than any phone seen: 5 MB/s to an SD card is usual.
const SLOWEST: u64 = 500_000;
/// How often a wait looks whether it is still wanted.
const TICK: Duration = Duration::from_millis(50);
/// Windows may refuse to open a phone for a moment after it is plugged in.
const TRIES: u32 = 3;

pub const GONE: &str =
    "The phone was disconnected. Plug it in, unlock it, choose File transfer and sync again.";
const SILENT: &str =
    "The phone stopped answering. Unplug it, plug it in again and sync to continue.";
/// Replaces the two above once the phone is there again.
pub const BACK: &str = "The sync was interrupted. Sync again to continue.";
/// Whether an error is about the connection, and not about the phone's contents.
pub fn lost(error: &str) -> bool {
    [GONE, SILENT].contains(&error)
}
const STOPPED: &str = "Stopped";
const FULL: &str = "The phone is full. Free up some space, then sync again.";
const LOCKED: &str = "Unlock the phone and choose File transfer in its USB notification.";
const NO_CARD: &str =
    "That storage is not in the phone now. If it is an SD card, check that it is inserted.";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    /// Stays the same between connections.
    pub id: String,
    pub name: String,
    pub free: u64,
    pub capacity: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phone {
    /// Stays the same between connections.
    pub id: String,
    pub name: String,
    /// Empty while the phone is locked or only charges.
    pub storages: Vec<Storage>,
}

/// The phones connected now, and whether something else was there that did not answer.
pub fn connected() -> Result<(Vec<Phone>, bool)> {
    idle(&AtomicBool::new(false))?;
    let found = within(OPEN, || {
        let _com = Com::start()?;
        wpd::connected()
    })?;
    let (mut phones, mut silent) = (Vec::new(), false);
    for found in found {
        let phone = within(OPEN, move || {
            let _com = Com::start()?;
            describe(&found)
        });
        match phone {
            Ok(phone) => phones.extend(phone),
            Err(_) => silent = true,
        }
    }
    Ok((phones, silent))
}

fn describe(found: &Found) -> windows::core::Result<Option<Phone>> {
    let device = Device::open(&found.path)?;
    if !device.is_phone()? {
        return Ok(None);
    }
    let storages = device.storages()?.into_iter().map(|s| Storage {
        id: s.id,
        name: s.name,
        free: s.free,
        capacity: s.capacity,
    });
    Ok(Some(Phone {
        storages: storages.collect(),
        id: identity(&device, found)?,
        name: found.name.clone(),
    }))
}
fn identity(device: &Device, found: &Found) -> windows::core::Result<String> {
    let serial = device.serial()?;
    Ok(if serial.trim().is_empty() {
        found.path.clone()
    } else {
        serial
    })
}

/// When each call that a phone has not answered yet began. One that was given up on keeps the
/// phone from answering anything else, a new connection included.
static CALLS: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
static ANSWERED: Condvar = Condvar::new();
fn calls() -> MutexGuard<'static, Vec<Instant>> {
    CALLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
/// A call in progress, until dropped.
struct Call(Instant);
impl Call {
    fn begin() -> Self {
        let now = Instant::now();
        calls().push(now);
        Self(now)
    }
}
impl Drop for Call {
    fn drop(&mut self) {
        let mut calls = calls();
        if let Some(at) = calls.iter().position(|c| *c == self.0) {
            calls.remove(at);
        }
        ANSWERED.notify_all();
    }
}
/// Whether the phone still works on a call nobody waits for. Calls older than any limit do not
/// count: they may never end.
fn occupied(calls: &[Instant]) -> bool {
    calls.iter().any(|c| c.elapsed() < REMOVE)
}
/// The same, for a moment in which nothing is being asked.
pub fn working() -> bool {
    occupied(&calls())
}
/// Waits until the phone is done with calls that were given up on.
fn idle(stop: &AtomicBool) -> Result<()> {
    let mut calls = calls();
    while occupied(&calls) {
        if stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        calls = ANSWERED
            .wait_timeout(calls, TICK)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
    Ok(())
}

/// Runs a call on a thread of its own. When it takes too long, the thread is left to end alone.
fn within<T: Send + 'static>(
    limit: Duration,
    call: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    let (done, answer) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let running = Call::begin();
        let result = call();
        drop(running);
        let _ = done.send(result);
    });
    match answer.recv_timeout(limit) {
        Ok(result) => result.map_err(|e| explain(&e)),
        Err(_) => Err(SILENT.into()),
    }
}

fn explain(e: &windows::core::Error) -> crate::library::Error {
    match e.code().0 as u32 {
        // Not functioning, not ready, no such device, removed, not connected, object gone, closed.
        0x8007_001F | 0x8007_0015 | 0x8007_01B1 | 0x8007_0651 | 0x8007_048F | 0x8007_0490
        | 0x802A_0006 => GONE.into(),
        0x8007_0070 | 0x8007_0027 => FULL.into(),
        // Access denied, sharing violation.
        0x8007_0005 | 0x8007_0020 => format!("The phone refused access. {LOCKED}").into(),
        code => format!(
            "The phone reported an error (0x{code:08X}). {}",
            e.message()
        )
        .into(),
    }
}

type Job = Box<dyn FnOnce(&mut Files<'_>) + Send>;

/// One storage of a phone, as a place to sync to. Connects when first used, and
/// again after an error. Once `stop` is set, only a copy in progress is still waited for.
pub struct Card {
    phone: String,
    storage: String,
    stop: Arc<AtomicBool>,
    connection: Mutex<Option<mpsc::Sender<Job>>>,
}
impl Card {
    pub fn new(phone: &str, storage: &str, stop: Arc<AtomicBool>) -> Self {
        Self {
            phone: phone.into(),
            storage: storage.into(),
            stop,
            connection: Mutex::new(None),
        }
    }

    /// Starts the thread that owns the connection, and waits until it is open.
    fn connect(&self) -> Result<mpsc::Sender<Job>> {
        idle(&self.stop)?;
        let (jobs, work) = mpsc::channel::<Job>();
        let (ready, opened) = mpsc::sync_channel(1);
        let (phone, storage) = (self.phone.clone(), self.storage.clone());
        std::thread::spawn(move || {
            let run = || {
                let opening = Call::begin();
                let _com = Com::start().map_err(|e| explain(&e))?;
                let device = find(&phone)?;
                let mut files = device.files(&pick(&device, &storage)?);
                drop(opening);
                let _ = ready.send(Ok(()));
                // Ends when the card, or a call that gave up, lets go of `jobs`.
                while let Ok(job) = work.recv() {
                    let _running = Call::begin();
                    job(&mut files);
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = ready.send(Err(e));
            }
        });
        self.wait(&opened, OPEN, false)?.map(|()| jobs)
    }
    /// Waits for an answer. Unless it is to `finish`, only until `stop` is set.
    fn wait<T>(&self, answer: &mpsc::Receiver<T>, limit: Duration, finish: bool) -> Result<T> {
        let until = Instant::now() + limit;
        loop {
            match answer.recv_timeout(TICK) {
                Ok(value) => return Ok(value),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(GONE.into()),
                Err(_) if !finish && self.stop.load(Ordering::Relaxed) => {
                    return Err(STOPPED.into())
                }
                Err(_) if Instant::now() >= until => return Err(SILENT.into()),
                Err(_) => {}
            }
        }
    }

    #[cfg(test)]
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let path = path.to_owned();
        self.call(PUT, true, move |files| files.bytes(&path))
    }

    fn call<T: Send + 'static>(
        &self,
        limit: Duration,
        finish: bool,
        call: impl FnOnce(&mut Files<'_>) -> windows::core::Result<T> + Send + 'static,
    ) -> Result<T> {
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let jobs = match connection.take() {
            Some(jobs) => jobs,
            None => self.connect()?,
        };
        let (done, answer) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |files| {
            let _ = done.send(call(files));
        });
        jobs.send(job).map_err(|_| GONE)?;
        // The connection is not trusted after an error: the next call makes a new one.
        let value = self
            .wait(&answer, limit, finish)?
            .map_err(|e| explain(&e))?;
        *connection = Some(jobs);
        Ok(value)
    }
}

fn find(phone: &str) -> Result<Device> {
    for attempt in 1.. {
        let mut refused = false;
        for found in wpd::connected().map_err(|e| explain(&e))? {
            // It may be another device, which is not this one's problem.
            let Ok(device) = Device::open(&found.path) else {
                refused = true;
                continue;
            };
            if identity(&device, &found).is_ok_and(|id| id == phone) {
                return Ok(device);
            }
        }
        if !refused || attempt == TRIES {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(GONE.into())
}

fn pick(device: &Device, storage: &str) -> Result<wpd::Storage> {
    let storages = device.storages().map_err(|e| explain(&e))?;
    if storages.is_empty() {
        return Err(LOCKED.into());
    }
    let found = storages.into_iter().find(|s| s.id == storage);
    found.ok_or_else(|| NO_CARD.into())
}

impl Target for Card {
    fn list(&self, folders: &[String]) -> Result<Vec<Entry>> {
        let folders = folders.to_vec();
        self.call(LIST, false, move |files| files.list(&folders))
    }
    fn folders(&self, folder: &str) -> Result<Option<Vec<String>>> {
        let folder = folder.to_owned();
        self.call(OPEN, false, move |files| files.folders(&folder))
    }
    fn free(&self) -> Result<u64> {
        self.call(OPEN, false, |files| files.free())
    }
    fn put(&self, path: &str, from: &Path) -> Result<u64> {
        let size = std::fs::metadata(from).map_err(err)?.len();
        let (path, from) = (path.to_owned(), from.to_owned());
        let limit = PUT + Duration::from_secs(size / SLOWEST);
        self.call(limit, true, move |files| files.put(&path, &from))
    }
    fn remove(&self, paths: &[&str]) -> Result<()> {
        let paths: Vec<_> = paths.iter().map(|p| (*p).to_owned()).collect();
        self.call(REMOVE, false, move |files| files.remove(&paths))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_silent_phone_is_given_up_on() {
        let slow = within(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_millis(400));
            Ok(())
        });
        assert_eq!(slow.unwrap_err().to_string(), SILENT);
        // Nothing else is asked of it until it has answered, unless nobody wants that any more.
        assert_eq!(
            idle(&AtomicBool::new(true)).unwrap_err().to_string(),
            STOPPED
        );
        let start = Instant::now();
        idle(&AtomicBool::new(false)).unwrap();
        assert!(start.elapsed() > Duration::from_millis(200));
        assert_eq!(within(Duration::from_secs(5), || Ok(7)).unwrap(), 7);
    }
    #[test]
    fn stopping_waits_only_for_a_copy() {
        let card = Card::new("phone", "card", Arc::new(AtomicBool::new(true)));
        let answer = |finish| {
            let (done, answer) = mpsc::sync_channel(1);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let _ = done.send(7);
            });
            card.wait(&answer, Duration::from_secs(5), finish)
        };
        assert_eq!(answer(false).unwrap_err().to_string(), STOPPED);
        assert_eq!(answer(true).unwrap(), 7);
    }
    #[test]
    fn a_call_that_never_ends_is_forgotten() {
        assert!(occupied(&[Instant::now()]));
        if let Some(old) = Instant::now().checked_sub(REMOVE) {
            assert!(!occupied(&[old]));
        }
    }
    #[test]
    fn errors_say_what_to_do() {
        let said = |code: u32| {
            let code = windows::core::HRESULT(code as i32);
            explain(&windows::core::Error::from_hresult(code)).to_string()
        };
        assert_eq!(said(0x8007_001F), GONE);
        assert_eq!(said(0x8007_0070), FULL);
        assert!(said(0x8007_0005).contains("Unlock the phone"));
        assert!(said(0x8000_4005).contains("0x80004005"));
    }
}
