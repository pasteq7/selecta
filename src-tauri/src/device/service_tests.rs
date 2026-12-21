//! The Phone page's service, with a plain folder for a phone.
use super::{
    phone::{self, Phone, Storage},
    service::{Change, Ports, Service, State, Status},
    store,
    tests::{songs, Folder, Setup},
    *,
};
use std::{
    cell::Cell,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

/// What happens while folders are read: something the page does meanwhile, or an error.
type Reading = Box<dyn FnMut() -> Result<()> + Send>;
#[derive(Clone)]
struct Fake {
    root: PathBuf,
    reading: Arc<Mutex<Option<Reading>>>,
    reads: Arc<AtomicUsize>,
    phones: Arc<Mutex<Vec<Phone>>>,
    unplug_at: Arc<Mutex<Option<usize>>>,
}
impl Ports for Fake {
    fn connected(&self) -> Result<(Vec<Phone>, bool)> {
        Ok((self.phones.lock().unwrap().clone(), false))
    }
    fn open(&self, phone: &str, storage: &str, _: Arc<AtomicBool>) -> Box<dyn Target> {
        assert!(phone == "phone" && ["card", "other"].contains(&storage));
        let folder = Folder {
            root: self.root.clone(),
            free: Cell::new(1 << 40),
            unplug_at: Cell::new(self.unplug_at.lock().unwrap().take()),
            puts: Cell::new(0),
            remove_fails: Cell::new(None),
            stopped: None,
        };
        Box::new(Watched(folder, self.clone()))
    }
}
struct Watched(Folder, Fake);
impl Target for Watched {
    fn list(&self, folders: &[String]) -> Result<Vec<Entry>> {
        self.1.reads.fetch_add(1, Ordering::Relaxed);
        if let Some(reading) = &mut *self.1.reading.lock().unwrap() {
            reading()?;
        }
        self.0.list(folders)
    }
    fn folders(&self, folder: &str) -> Result<Option<Vec<String>>> {
        self.0.folders(folder)
    }
    fn free(&self) -> Result<u64> {
        self.0.free()
    }
    fn put(&self, path: &str, from: &Path) -> Result<u64> {
        self.0.put(path, from)
    }
    fn remove(&self, paths: &[&str]) -> Result<()> {
        self.0.remove(paths)
    }
}
fn plugged(storages: &[&str]) -> Phone {
    Phone {
        id: "phone".into(),
        name: "Phone".into(),
        storages: storages
            .iter()
            .map(|id| Storage {
                id: (*id).into(),
                name: "Card".into(),
                free: 1 << 40,
                capacity: 1 << 41,
            })
            .collect(),
    }
}
/// The service, the phones it sees, and the setup's one target.
fn service(setup: &Setup) -> (Arc<Service>, Fake) {
    let fake = Fake {
        root: setup.phone.root.clone(),
        reading: Arc::default(),
        reads: Arc::default(),
        phones: Arc::default(),
        unplug_at: Arc::default(),
    };
    let mpv = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
    let service = Service::new(
        setup.lib.clone(),
        mpv,
        Box::new(fake.clone()),
        Arc::default(),
    );
    (service, fake)
}
fn plug(service: &Service, fake: &Fake, phones: Vec<Phone>) -> Status {
    *fake.phones.lock().unwrap() = phones;
    service.look(Duration::ZERO);
    service.settle();
    service.status().unwrap()
}
fn counts(status: &Status) -> (usize, usize, usize, usize) {
    let review = status.targets[0].review.as_ref().unwrap();
    assert!(!review.checking && review.error.is_none());
    let c = review.changes.as_ref().unwrap();
    (c.add, c.replace, c.remove, c.keep)
}

#[test]
fn a_phone_is_found_compared_synced_and_missed() {
    let setup = Setup::new("service", songs);
    let (service, fake) = service(&setup);
    let status = plug(&service, &fake, Vec::new());
    assert!(status.targets[0].storage.is_none() && status.targets[0].review.is_none());
    assert!(service.sync(setup.target).is_err(), "it is not connected");

    let status = plug(&service, &fake, vec![plugged(&["card"])]);
    assert!(status.targets[0].storage.is_some());
    assert_eq!(counts(&status), (4, 0, 0, 0));
    let rows = service.changes(setup.target, Change::Add, 1).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].title, "Song 2");
    assert!(setup.phone.files().is_empty(), "looking writes nothing");

    service.sync(setup.target).unwrap();
    let settings = store::settings(&setup.lib.connect().unwrap(), setup.target).unwrap();
    assert!(
        service.save(setup.target, settings.clone()).is_err(),
        "busy"
    );
    assert!(service.sync(setup.target).is_err(), "busy");
    service.settle();
    let status = service.status().unwrap();
    let job = status.job.as_ref().unwrap();
    assert_eq!((job.state, job.progress.copied), (State::Done, 4));
    assert_eq!(counts(&status), (0, 0, 0, 4));
    assert_eq!(status.targets[0].known.files, 4);
    assert!(status.targets[0].known.synced > 0);
    service.dismiss();
    assert!(service.status().unwrap().job.is_none());

    // Another choice is compared without asking the phone again.
    let chosen = Settings {
        sources: Vec::new(),
        ..settings.clone()
    };
    service.save(setup.target, chosen.clone()).unwrap();
    service.settle();
    assert_eq!(counts(&service.status().unwrap()), (0, 0, 4, 0));
    let rows = service.changes(setup.target, Change::Remove, 0).unwrap();
    assert_eq!(rows[0].title, "01 - Song 1.opus");
    assert_eq!(rows[0].detail, "AC_DC · Été");

    // Another folder moves the music.
    let moved = Settings {
        folder: "/Phone/Songs/".into(),
        ..settings.clone()
    };
    service.save(setup.target, moved).unwrap();
    service.settle();
    let status = service.status().unwrap();
    assert_eq!(counts(&status), (0, 0, 0, 0));
    let review = status.targets[0].review.as_ref().unwrap();
    assert_eq!(review.changes.as_ref().unwrap().moved, 4);
    assert_eq!(status.targets[0].known.settings.folder, "Phone/Songs");
    let rows = service.changes(setup.target, Change::Move, 0).unwrap();
    assert_eq!(rows.len(), 4);
    service.save(setup.target, chosen).unwrap();

    // Unplugged, the choice still says how much music it is.
    let status = plug(&service, &fake, Vec::new());
    let review = status.targets[0].review.as_ref().unwrap();
    assert!(review.changes.is_none() && !review.checking);
    service.save(setup.target, settings_liked()).unwrap();
    service.settle();
    let review = service.status().unwrap().targets[0].review.clone().unwrap();
    assert_eq!(review.tracks, 4);
    assert!(review.bytes > 0 && review.changes.is_none());
}
fn settings_liked() -> Settings {
    Settings {
        sources: vec![Source::Liked],
        ..Settings::default()
    }
}

#[test]
fn a_locked_phone_is_named_and_new_storages_are_remembered() {
    let setup = Setup::new("service-locked", songs);
    let (service, fake) = service(&setup);
    *fake.phones.lock().unwrap() = vec![plugged(&[])];
    service.look(Duration::ZERO);
    // Not `settle`: a locked phone is looked for again and again.
    service.step();
    let status = service.status().unwrap();
    assert_eq!(status.locked, ["Phone"]);
    assert!(status.targets[0].storage.is_none());
    let status = plug(&service, &fake, vec![plugged(&["card", "other"])]);
    assert!(status.locked.is_empty());
    assert_eq!(status.targets.len(), 2);
    assert_eq!(status.targets[1].known.phone, "Phone");
}

#[test]
fn an_unplugged_sync_says_so_and_continues() {
    let setup = Setup::new("service-unplug", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![plugged(&["card"])]);
    service.sync(setup.target).unwrap();
    *fake.unplug_at.lock().unwrap() = Some(2);
    service.settle();
    let status = service.status().unwrap();
    let job = status.job.as_ref().unwrap();
    assert_eq!(job.state, State::Failed);
    // The phone is there, so the page does not go on asking for it.
    assert_eq!(job.error.as_deref(), Some(phone::BACK));
    assert_eq!(counts(&status), (2, 0, 0, 2));
    service.sync(setup.target).unwrap();
    service.settle();
    assert_eq!(counts(&service.status().unwrap()), (0, 0, 0, 4));
}

#[test]
fn a_sync_can_be_stopped_before_it_starts() {
    let setup = Setup::new("service-stop", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![plugged(&["card"])]);
    service.sync(setup.target).unwrap();
    service.cancel();
    assert_eq!(
        service.status().unwrap().job.unwrap().state,
        State::Cancelled,
        "at once"
    );
    service.settle();
    assert_eq!(
        service.status().unwrap().job.unwrap().state,
        State::Cancelled
    );
    assert!(setup.phone.files().is_empty());
}

#[test]
fn the_changes_are_known_before_the_phone_was_read() {
    let setup = Setup::new("service-assume", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![plugged(&["card"])]);
    let reads = fake.reads.load(Ordering::Relaxed);
    service.sync(setup.target).unwrap();
    service.settle();
    assert_eq!(counts(&service.status().unwrap()), (0, 0, 0, 4));
    let after = fake.reads.load(Ordering::Relaxed);
    assert_eq!(after, reads, "neither the sync nor the check reads again");

    // One song less, and one that was deleted on the phone, which only reading it can tell.
    setup.sql("UPDATE library_tracks SET favorite=0 WHERE title='Song 1'");
    std::fs::remove_file(setup.phone.root.join(&setup.phone.files()[3])).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (weak, saw, target) = (Arc::downgrade(&service), seen.clone(), setup.target);
    *fake.reading.lock().unwrap() = Some(Box::new(move || {
        let service = weak.upgrade().unwrap();
        let mut seen = saw.lock().unwrap();
        let review = service.status().unwrap().targets[0].review.clone().unwrap();
        let c = review.changes.unwrap();
        seen.push((review.checking, c.add, c.remove, c.keep));
        // Sync need not wait for the check.
        if seen.len() == 1 {
            service.sync(target).unwrap();
        }
        Ok(())
    }));
    service.look(Duration::ZERO);
    service.settle();
    assert_eq!(seen.lock().unwrap()[0], (true, 0, 1, 3));
    let status = service.status().unwrap();
    let job = status.job.as_ref().unwrap();
    assert_eq!((job.state, job.progress.copied), (State::Done, 1));
    assert_eq!(job.progress.removed, 1);
    assert_eq!(counts(&status), (0, 0, 0, 3));
}

#[test]
fn a_phone_that_fails_to_answer_is_asked_again() {
    let setup = Setup::new("service-retry", songs);
    let (service, fake) = service(&setup);
    let failures = |mut left: usize| -> Option<Reading> {
        Some(Box::new(move || {
            if left == 0 {
                return Ok(());
            }
            left -= 1;
            Err(phone::GONE.into())
        }))
    };
    *fake.reading.lock().unwrap() = failures(3);
    let status = plug(&service, &fake, vec![plugged(&["card"])]);
    assert_eq!(counts(&status), (4, 0, 0, 0));

    // It gives up in the end and says so, and looking again starts anew.
    *fake.reading.lock().unwrap() = failures(usize::MAX);
    let status = plug(&service, &fake, vec![plugged(&["card"])]);
    let review = status.targets[0].review.as_ref().unwrap();
    assert!(!review.checking && review.changes.is_none());
    assert_eq!(review.error.as_deref(), Some(phone::GONE));
    *fake.reading.lock().unwrap() = None;
    let status = plug(&service, &fake, vec![plugged(&["card"])]);
    assert_eq!(counts(&status), (4, 0, 0, 0));
}

#[test]
fn an_interrupted_sync_with_nothing_left_is_put_away() {
    let setup = Setup::new("service-back", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![plugged(&["card"])]);
    service.sync(setup.target).unwrap();
    service.settle();
    // The connection breaks while there is nothing to do.
    let mut broken = false;
    *fake.reading.lock().unwrap() = Some(Box::new(move || {
        if std::mem::replace(&mut broken, true) {
            return Ok(());
        }
        Err(phone::GONE.into())
    }));
    service.forget();
    service.sync(setup.target).unwrap();
    service.settle();
    let status = service.status().unwrap();
    assert!(status.job.is_none());
    assert_eq!(counts(&status), (0, 0, 0, 4));
}

#[test]
fn reading_the_phone_can_be_stopped() {
    let setup = Setup::new("service-stop-reading", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![plugged(&["card"])]);
    let weak = Arc::downgrade(&service);
    *fake.reading.lock().unwrap() = Some(Box::new(move || {
        weak.upgrade().unwrap().cancel();
        Ok(())
    }));
    service.forget();
    service.sync(setup.target).unwrap();
    service.settle();
    let status = service.status().unwrap();
    assert_eq!(status.job.as_ref().unwrap().state, State::Cancelled);
    assert!(setup.phone.files().is_empty());
    assert_eq!(counts(&status), (4, 0, 0, 0));
}
