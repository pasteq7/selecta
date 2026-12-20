//! A phone connected by USB. Calls to it run on a thread of their own with a time limit, because
//! a phone can take minutes to answer, or never do.
use super::{
    wpd::{self, Com, Device, Files, Found},
    *,
};
use std::{
    sync::{mpsc, Mutex},
    time::Duration,
};

/// Opening a phone that is still busy with an abandoned call took 34 s.
const OPEN: Duration = Duration::from_secs(60);
/// Listing takes a few milliseconds per file.
const LIST: Duration = Duration::from_secs(180);
/// Soon after plugging in, one deletion can stall for 126 s before it is answered.
const REMOVE: Duration = Duration::from_secs(180);
const PUT: Duration = Duration::from_secs(120);
/// Bytes per second. Slower than any phone seen: 5 MB/s to an SD card is usual.
const SLOWEST: u64 = 500_000;

pub const GONE: &str =
    "The phone was disconnected. Plug it in, unlock it, choose File transfer and sync again.";
const SILENT: &str =
    "The phone stopped answering. Unplug it, plug it in again and sync to continue.";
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

/// The phones connected now. One that does not answer is left out.
pub fn connected() -> Result<Vec<Phone>> {
    let found = within(OPEN, || {
        let _com = Com::start()?;
        wpd::connected()
    })?;
    let phones = found.into_iter().filter_map(|found| {
        within(OPEN, move || {
            let _com = Com::start()?;
            describe(&found)
        })
        .unwrap_or(None)
    });
    Ok(phones.collect())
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

/// Runs a call on a thread of its own. When it takes too long, the thread is left to end alone.
fn within<T: Send + 'static>(
    limit: Duration,
    call: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    let (done, answer) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = done.send(call());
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
/// again after an error.
pub struct Card {
    phone: String,
    storage: String,
    connection: Mutex<Option<mpsc::Sender<Job>>>,
}
impl Card {
    pub fn new(phone: &str, storage: &str) -> Self {
        Self {
            phone: phone.into(),
            storage: storage.into(),
            connection: Mutex::new(None),
        }
    }

    /// Starts the thread that owns the connection, and waits until it is open.
    fn connect(&self) -> Result<mpsc::Sender<Job>> {
        let (jobs, work) = mpsc::channel::<Job>();
        let (ready, opened) = mpsc::sync_channel(1);
        let (phone, storage) = (self.phone.clone(), self.storage.clone());
        std::thread::spawn(move || {
            let run = || {
                let _com = Com::start().map_err(|e| explain(&e))?;
                let device = find(&phone)?;
                let mut files = device.files(&pick(&device, &storage)?);
                let _ = ready.send(Ok(()));
                // Ends when the card, or a call that gave up, lets go of `jobs`.
                while let Ok(job) = work.recv() {
                    job(&mut files);
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = ready.send(Err(e));
            }
        });
        match opened.recv_timeout(OPEN) {
            Ok(result) => result.map(|()| jobs),
            Err(_) => Err(SILENT.into()),
        }
    }

    #[cfg(test)]
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let path = path.to_owned();
        self.call(PUT, move |files| files.bytes(&path))
    }

    fn call<T: Send + 'static>(
        &self,
        limit: Duration,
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
        match answer.recv_timeout(limit) {
            Ok(Ok(value)) => {
                *connection = Some(jobs);
                Ok(value)
            }
            Ok(Err(e)) => Err(explain(&e)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(SILENT.into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(GONE.into()),
        }
    }
}

fn find(phone: &str) -> Result<Device> {
    for found in wpd::connected().map_err(|e| explain(&e))? {
        // Another device that cannot be opened is not this one's problem.
        let Ok(device) = Device::open(&found.path) else {
            continue;
        };
        if identity(&device, &found).is_ok_and(|id| id == phone) {
            return Ok(device);
        }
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
        self.call(LIST, move |files| files.list(&folders))
    }
    fn folders(&self, folder: &str) -> Result<Option<Vec<String>>> {
        let folder = folder.to_owned();
        self.call(OPEN, move |files| files.folders(&folder))
    }
    fn free(&self) -> Result<u64> {
        self.call(OPEN, |files| files.free())
    }
    fn put(&self, path: &str, from: &Path) -> Result<u64> {
        let size = std::fs::metadata(from).map_err(err)?.len();
        let (path, from) = (path.to_owned(), from.to_owned());
        self.call(PUT + Duration::from_secs(size / SLOWEST), move |files| {
            files.put(&path, &from)
        })
    }
    fn remove(&self, paths: &[&str]) -> Result<()> {
        let paths: Vec<_> = paths.iter().map(|p| (*p).to_owned()).collect();
        self.call(REMOVE, move |files| files.remove(&paths))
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
        assert_eq!(within(Duration::from_secs(5), || Ok(7)).unwrap(), 7);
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
