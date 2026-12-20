//! The Phone page's service, with a plain folder for a phone.
use super::{
    phone::{Phone, Storage},
    service::{Change, Ports, Service, State, Status},
    store,
    tests::{songs, Folder, Setup},
    *,
};
use std::{
    cell::Cell,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone)]
struct Fake {
    root: PathBuf,
    phones: Arc<Mutex<Vec<Phone>>>,
    unplug_at: Arc<Mutex<Option<usize>>>,
}
impl Ports for Fake {
    fn connected(&self) -> Result<Vec<Phone>> {
        Ok(self.phones.lock().unwrap().clone())
    }
    fn open(&self, phone: &str, storage: &str) -> Box<dyn Target> {
        assert!(phone == "phone" && ["card", "other"].contains(&storage));
        Box::new(Folder {
            root: self.root.clone(),
            free: Cell::new(1 << 40),
            unplug_at: Cell::new(self.unplug_at.lock().unwrap().take()),
            puts: Cell::new(0),
            remove_fails: Cell::new(None),
        })
    }
}
fn phone(storages: &[&str]) -> Phone {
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

    let status = plug(&service, &fake, vec![phone(&["card"])]);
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
    *fake.phones.lock().unwrap() = vec![phone(&[])];
    service.look(Duration::ZERO);
    // Not `settle`: a locked phone is looked for again and again.
    service.step();
    let status = service.status().unwrap();
    assert_eq!(status.locked, ["Phone"]);
    assert!(status.targets[0].storage.is_none());
    let status = plug(&service, &fake, vec![phone(&["card", "other"])]);
    assert!(status.locked.is_empty());
    assert_eq!(status.targets.len(), 2);
    assert_eq!(status.targets[1].known.phone, "Phone");
}

#[test]
fn an_unplugged_sync_says_so_and_continues() {
    let setup = Setup::new("service-unplug", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![phone(&["card"])]);
    service.sync(setup.target).unwrap();
    *fake.unplug_at.lock().unwrap() = Some(2);
    service.settle();
    let status = service.status().unwrap();
    let job = status.job.as_ref().unwrap();
    assert_eq!(job.state, State::Failed);
    assert_eq!(job.error.as_deref(), Some("unplugged"));
    assert_eq!(counts(&status), (2, 0, 0, 2));
    service.sync(setup.target).unwrap();
    service.settle();
    assert_eq!(counts(&service.status().unwrap()), (0, 0, 0, 4));
}

#[test]
fn a_sync_can_be_stopped_before_it_starts() {
    let setup = Setup::new("service-stop", songs);
    let (service, fake) = service(&setup);
    plug(&service, &fake, vec![phone(&["card"])]);
    service.sync(setup.target).unwrap();
    service.cancel();
    assert_eq!(
        service.status().unwrap().job.unwrap().state,
        State::Stopping
    );
    service.settle();
    assert_eq!(
        service.status().unwrap().job.unwrap().state,
        State::Cancelled
    );
    assert!(setup.phone.files().is_empty());
}
