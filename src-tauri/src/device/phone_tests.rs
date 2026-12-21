//! Checks with a real phone, only ever in a folder of their own with generated music. Run one with
//! `SELECTA_PHONE_STORAGE="name" cargo test device::phone_tests::NAME -- --ignored --nocapture`.
use super::{
    phone::{connected, Card},
    store, sync,
    tests::{song, Setup},
    watch::Watch,
    *,
};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
    time::{Duration, Instant},
};

const TEST: &str = "Music/Selecta test";

const MOVED: &str = "Music/Selecta test 2";

fn set_folder(setup: &Setup, folder: &str) {
    let db = setup.lib.connect().unwrap();
    let mut settings = store::settings(&db, setup.target).unwrap();
    settings.folder = folder.into();
    store::save_settings(&db, setup.target, &settings).unwrap();
}

/// The phone and storage to test with.
fn chosen() -> Option<(String, String)> {
    let name = std::env::var("SELECTA_PHONE_STORAGE").unwrap();
    connected().unwrap().0.into_iter().find_map(|p| {
        let storage = p.storages.into_iter().find(|s| s.name == name)?;
        Some((p.id, storage.id))
    })
}
fn open(phone: &str, storage: &str) -> Card {
    Card::new(phone, storage, Arc::default())
}
fn prepare(setup: &Setup, card: &Card) -> Result<sync::Prepared> {
    let prepared = sync::prepare(
        &setup.lib,
        setup.target,
        card,
        &mut sync::Listing::default(),
        &AtomicBool::new(false),
        &|_, _| {},
    );
    Ok(prepared?.expect("nobody stops it"))
}
fn run(setup: &Setup, card: &Card) -> Result<sync::Progress> {
    let start = Instant::now();
    let prepared = prepare(setup, card)?;
    println!(
        "  {:.1}s to compare: {} to copy, {} to remove",
        start.elapsed().as_secs_f32(),
        prepared.plan.copy.len(),
        prepared.plan.remove.len()
    );
    let mpv = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
    let done = sync::run(
        &setup.lib,
        &mpv,
        setup.target,
        card,
        &prepared,
        &AtomicBool::new(false),
        &|_| {},
    )
    .map(|done| done.progress);
    match &done {
        Ok(p) => println!(
            "  {:.1}s in all: copied {} ({} bytes), removed {}, failed {:?}",
            start.elapsed().as_secs_f32(),
            p.copied,
            p.bytes,
            p.removed,
            p.failed
        ),
        Err(e) => println!("  stopped after {:.1}s: {e}", start.elapsed().as_secs_f32()),
    }
    done
}
/// What a new connection sees is what was recorded, plus `others`.
fn matches(setup: &Setup, card: &Card, others: &[&str]) {
    let db = setup.lib.connect().unwrap();
    let folder = store::settings(&db, setup.target).unwrap().folder;
    let mut there = card.list(&[folder]).unwrap();
    for other in others {
        let at = there.iter().position(|e| e.path == *other);
        there.remove(at.unwrap_or_else(|| panic!("{other} is gone")));
    }
    let recorded = store::recorded(&setup.lib.connect().unwrap(), setup.target).unwrap();
    let mut recorded: Vec<_> = recorded.into_iter().map(|r| (r.path, r.size)).collect();
    let mut there: Vec<_> = there.into_iter().map(|e| (e.path, e.size)).collect();
    recorded.sort();
    there.sort();
    assert_eq!(there, recorded);
}
/// Removes the test folder, which must be empty.
fn clean(phone: &str, storage: &str) {
    open(phone, storage).remove(&[TEST]).unwrap();
}

#[test]
#[ignore = "Needs a phone: lists what is connected"]
fn what_is_connected() {
    let start = Instant::now();
    for p in connected().unwrap().0 {
        println!("{} (id of {} characters)", p.name, p.id.len());
        for s in p.storages {
            println!("  {:?}: {} free of {}", s.name, s.free, s.capacity);
        }
    }
    println!("{:.1}s", start.elapsed().as_secs_f32());
}

#[test]
#[ignore = "Needs a phone: syncs generated music to a folder of its own, then removes it"]
fn a_phone_follows_the_library() {
    let (phone, storage) = chosen().expect("the phone is connected and unlocked");
    let setup = Setup::new("phone", |music| (1..=40).for_each(|n| song(music, n)));
    set_folder(&setup, TEST);
    let card = || open(&phone, &storage);
    let other = setup.lib.profile.join("other.txt");
    std::fs::write(&other, "not Selecta's").unwrap();
    assert!(
        card().list(&[TEST.into()]).unwrap().is_empty(),
        "the folder is empty"
    );
    card()
        .put("Music/Selecta test/Mine/Album/other.txt", &other)
        .unwrap();
    let mut noise = 1u32;
    let bytes: Vec<u8> = (0..20_000_003)
        .map(|_| {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (noise >> 24) as u8
        })
        .collect();
    let large = setup.lib.profile.join("large.bin");
    std::fs::write(&large, &bytes).unwrap();
    let name = "Music/Selecta test/Été/Album/\u{1f3b5} l\u{2019}œuvre.bin";
    card().put(name, &large).unwrap();
    assert!(card().read(name).unwrap() == bytes, "every byte arrived");
    card().remove(&[name]).unwrap();
    println!("a 20 MB file came back the same");

    println!("first sync");
    assert_eq!(run(&setup, &card()).unwrap().copied, 40);
    matches(
        &setup,
        &card(),
        &["Music/Selecta test/Mine/Album/other.txt"],
    );
    println!("nothing to do");
    assert_eq!(run(&setup, &card()).unwrap().copied, 0);
    println!("ten fewer, one edited");
    setup.sql("UPDATE library_tracks SET favorite=0 WHERE track<=10");
    setup.sql("UPDATE library_tracks SET title='Nouveau été' WHERE track=11");
    let done = run(&setup, &card()).unwrap();
    assert_eq!((done.copied, done.removed), (1, 11));
    matches(
        &setup,
        &card(),
        &["Music/Selecta test/Mine/Album/other.txt"],
    );
    println!("another folder");
    set_folder(&setup, MOVED);
    let done = run(&setup, &card()).unwrap();
    assert_eq!((done.copied, done.removed), (30, 30));
    matches(&setup, &card(), &[]);
    let left = card().list(&[TEST.into()]).unwrap();
    assert_eq!(left.len(), 1, "only the other file is left: {left:?}");
    let folders = card().folders("Music").unwrap().unwrap();
    assert!(folders.contains(&"Selecta test".to_owned()), "{folders:?}");
    assert_eq!(card().folders("Music/No such folder").unwrap(), None);
    println!("no more music");
    setup.sql("UPDATE library_tracks SET favorite=0");
    run(&setup, &card()).unwrap();
    matches(&setup, &card(), &[]);
    card().remove(&[MOVED]).unwrap();

    card()
        .remove(&["Music/Selecta test/Mine/Album/other.txt"])
        .unwrap();
    clean(&phone, &storage);
}

#[test]
#[ignore = "Needs a phone and a hand: plug in, unplug during the copy, plug in again"]
fn an_unplugged_phone_is_continued() {
    let setup = Setup::new("unplug", |music| {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        for n in 1..=60u32 {
            let path = music.join(format!("long {n}.wav"));
            let mut wav = hound::WavWriter::create(path, spec).unwrap();
            let mut noise = n;
            for _ in 0..44_100 * 2 * 75 {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                wav.write_sample((noise >> 18) as i16).unwrap();
            }
            wav.finalize().unwrap();
        }
    });
    setup.choose(Format::Original);
    set_folder(&setup, TEST);
    let (tell, told) = mpsc::channel();
    let _watch = Watch::start(move || _ = tell.send(Instant::now())).unwrap();
    // Waits until the phone comes back and shows its storages, which it may do some time after
    // Windows sees it.
    let plugged = || {
        let until = Instant::now() + Duration::from_secs(3000);
        let mut seen = None;
        while Instant::now() < until {
            if let Ok(at) = told.recv_timeout(Duration::from_secs(2)) {
                println!("  Windows says a device came or went");
                seen = Some(at);
            }
            if let (Some(at), Some(found)) = (seen, seen.and_then(|_| chosen())) {
                println!("  storages after {:.1}s", at.elapsed().as_secs_f32());
                return found;
            }
        }
        panic!("nobody plugged the phone in");
    };
    println!("ready: unplug the phone and plug it in again");
    let (phone, storage) = plugged();
    println!("copying: unplug now");
    let card = || open(&phone, &storage);
    let error = run(&setup, &card()).expect_err("the phone was unplugged");
    println!("said: {error}");
    let before = store::recorded(&setup.lib.connect().unwrap(), setup.target).unwrap();
    let before = before.iter().filter(|r| r.size > 0).count();
    println!("{before} copied before; waiting for the phone");
    assert_eq!(plugged(), (phone.clone(), storage.clone()), "same ids");
    let done = run(&setup, &card()).unwrap();
    assert_eq!(before + done.copied, 60, "nothing is copied twice");
    matches(&setup, &card(), &[]);
    println!("removing");
    setup.sql("UPDATE library_tracks SET favorite=0");
    run(&setup, &card()).unwrap();
    matches(&setup, &card(), &[]);
    clean(&phone, &storage);
    println!("all good");
}
