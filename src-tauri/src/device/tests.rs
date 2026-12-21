//! Whole syncs of generated music to a plain folder that can be made to fail like a phone.
use super::{compare::key, store, sync, *};
use crate::library::{fixtures, Library};
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey},
};
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

/// A folder standing in for the device.
pub(super) struct Folder {
    pub(super) root: PathBuf,
    pub(super) free: Cell<u64>,
    /// The copy that breaks off halfway, counted from 0.
    pub(super) unplug_at: Cell<Option<usize>>,
    pub(super) puts: Cell<usize>,
    /// Deletions report an error: after doing the work, or instead of it.
    pub(super) remove_fails: Cell<Option<bool>>,
    /// Set by a deletion, like someone who stops a sync while the phone does not answer one.
    pub(super) stopped: Option<Arc<AtomicBool>>,
}
impl Folder {
    /// The songs, or all that is not a playlist.
    pub(super) fn files(&self) -> Vec<String> {
        let mut files = self.everything();
        files.retain(|p| !p.ends_with(lists::EXTENSION));
        files
    }
    fn lists(&self) -> Vec<String> {
        let mut files = self.everything();
        files.retain(|p| p.ends_with(lists::EXTENSION));
        files
    }
    fn everything(&self) -> Vec<String> {
        let mut paths: Vec<_> = self
            .list(&["".into()])
            .unwrap()
            .into_iter()
            .map(|e| e.path)
            .collect();
        paths.sort();
        paths
    }
    fn read(&self, path: &str) -> lofty::file::TaggedFile {
        lofty::read_from_path(self.root.join(path)).unwrap()
    }
}
impl Target for Folder {
    fn list(&self, folders: &[String]) -> Result<Vec<Entry>> {
        let stopped = |stop: &Arc<AtomicBool>| stop.load(Ordering::Relaxed);
        if self.stopped.as_ref().is_some_and(stopped) {
            return Err("still deleting".into());
        }
        fn walk(root: &Path, folder: &Path, out: &mut Vec<Entry>) {
            for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
                if entry.is_dir() {
                    walk(root, &entry, out);
                } else {
                    let path = entry.strip_prefix(root).unwrap().to_string_lossy();
                    out.push(Entry {
                        path: path.replace('\\', "/"),
                        size: entry.metadata().unwrap().len(),
                    });
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &self.root, &mut out);
        let within = |path: &str, folder: &String| {
            folder.is_empty() || key(path).starts_with(&format!("{}/", key(folder)))
        };
        out.retain(|e| folders.iter().any(|f| within(&e.path, f)));
        Ok(out)
    }
    fn folders(&self, folder: &str) -> Result<Option<Vec<String>>> {
        let Ok(entries) = fs::read_dir(self.root.join(folder)) else {
            return Ok(None);
        };
        let folders = entries.map(|e| e.unwrap()).filter(|e| e.path().is_dir());
        let names = folders.map(|e| e.file_name().to_string_lossy().into_owned());
        Ok(Some(names.collect()))
    }
    fn free(&self) -> Result<u64> {
        Ok(self.free.get())
    }
    fn put(&self, path: &str, from: &Path) -> Result<u64> {
        let to = self.root.join(path);
        assert!(!to.exists(), "{path} is in use");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        let bytes = fs::read(from).unwrap();
        let n = self.puts.replace(self.puts.get() + 1);
        if self.unplug_at.get() == Some(n) {
            fs::write(to, &bytes[..bytes.len() / 2]).unwrap();
            return Err(phone::GONE.into());
        }
        fs::write(to, &bytes).unwrap();
        Ok(bytes.len() as u64)
    }
    fn remove(&self, paths: &[&str]) -> Result<()> {
        let fails = self.remove_fails.get();
        if fails != Some(false) {
            for path in paths {
                let path = self.root.join(path);
                fs::remove_file(&path).unwrap();
                for folder in path.ancestors().skip(1).take_while(|p| **p != self.root) {
                    let _ = fs::remove_dir(folder); // Only works when empty.
                }
            }
        }
        if let Some(stop) = &self.stopped {
            stop.store(true, Ordering::Relaxed);
            return Err("not waited for".into());
        }
        match fails {
            Some(_) => Err("no answer".into()),
            None => Ok(()),
        }
    }
}

pub(super) struct Setup {
    base: PathBuf,
    pub(super) music: PathBuf,
    pub(super) lib: Arc<Library>,
    pub(super) phone: Folder,
    pub(super) target: i64,
}
impl Setup {
    /// A library of the files `make` puts in its music folder, all of them liked.
    pub(super) fn new(name: &str, make: impl FnOnce(&Path)) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .with_file_name(".local")
            .join(format!(
                "tests/device-{name}-{}-{}-{}",
                std::process::id(),
                crate::library::now(),
                COUNT.fetch_add(1, Ordering::SeqCst)
            ));
        let (music, root) = (base.join("music"), base.join("phone"));
        fs::create_dir_all(&music).unwrap();
        fs::create_dir_all(&root).unwrap();
        make(&music);
        let lib = Library::new(&base.join("profile")).unwrap();
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        let db = lib.connect().unwrap();
        db.execute("UPDATE library_tracks SET favorite=1", [])
            .unwrap();
        let target = store::target(&db, "phone", "card", "Phone", "Card").unwrap();
        drop(db);
        let setup = Self {
            base,
            music,
            lib,
            phone: Folder {
                root,
                free: Cell::new(1 << 40),
                unplug_at: Cell::new(None),
                puts: Cell::new(0),
                remove_fails: Cell::new(None),
                stopped: None,
            },
            target,
        };
        setup.choose(Format::Opus);
        setup
    }
    pub(super) fn choose(&self, format: Format) {
        let settings = Settings {
            sources: vec![Source::Liked],
            format,
            ..Settings::default()
        };
        store::save_settings(&self.lib.connect().unwrap(), self.target, &settings).unwrap();
    }
    pub(super) fn sql(&self, sql: &str) {
        self.lib.connect().unwrap().execute(sql, []).unwrap();
    }
    fn prepare(&self) -> sync::Prepared {
        let prepared = sync::prepare(
            &self.lib,
            self.target,
            &self.phone,
            &mut sync::Listing::default(),
            &AtomicBool::new(false),
            &|_, _| {},
        );
        prepared.unwrap().expect("nobody stops it")
    }
    fn sync(&self) -> Result<sync::Progress> {
        self.sync_until(&AtomicBool::new(false), &|_| {})
    }
    fn sync_until(
        &self,
        cancel: &AtomicBool,
        report: &dyn Fn(&sync::Progress),
    ) -> Result<sync::Progress> {
        let prepared = self.prepare();
        let mpv = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let done = sync::run(
            &self.lib,
            &mpv,
            self.target,
            &self.phone,
            &prepared,
            cancel,
            report,
        );
        let staging = self.lib.profile.join("device-staging/1");
        assert!(!staging.exists(), "staging is emptied");
        let done = done?;
        if let Some(present) = done.present {
            // What the sync says is there now is what a new look finds.
            let there = self.phone.list(prepared.folders()).unwrap().into_iter();
            let there: std::collections::HashMap<_, _> =
                there.map(|e| (key(&e.path), e.size)).collect();
            for (path, size) in there {
                assert_eq!(present.get(&path), Some(&size), "{path}");
            }
            for path in present.keys() {
                assert!(self.phone.root.join(path).exists(), "{path}");
            }
        }
        Ok(done.progress)
    }
    /// Nothing left to do, and every record matches a file.
    fn settled(&self) {
        let p = self.prepare();
        assert!(p.plan.copy.is_empty() && p.plan.remove.is_empty());
        assert!(p.files_plan.copy.is_empty() && p.files_plan.remove.is_empty());
        for r in store::recorded(&self.lib.connect().unwrap(), self.target).unwrap() {
            let file = self.phone.root.join(&r.path);
            assert_eq!(file.metadata().unwrap().len(), r.size, "{}", r.path);
        }
    }
}
impl Drop for Setup {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            // The library still has its database open; the bulk of the files can go.
            let _ = fs::remove_dir_all(&self.music);
            let _ = fs::remove_dir_all(&self.phone.root);
        }
    }
}

pub(super) fn song(music: &Path, n: u32) {
    let path = music.join(format!("{n}.wav"));
    fixtures::create_wav(&path, 3.).unwrap();
    fixtures::tag(
        &path,
        fixtures::Tags {
            title: &format!("Song {n}"),
            artist: "AC/DC",
            album: "Été",
            genre: "Rock",
            year: 1980,
            track: n,
            disc: 1,
            edition: "",
            picture: Some(fixtures::cover(1).unwrap()),
        },
    )
    .unwrap();
}
pub(super) fn songs(music: &Path) {
    (1..=4).for_each(|n| song(music, n));
}
const SONGS: [&str; 4] = [
    "Music/Selecta/AC_DC/Été/01 - Song 1.opus",
    "Music/Selecta/AC_DC/Été/02 - Song 2.opus",
    "Music/Selecta/AC_DC/Été/03 - Song 3.opus",
    "Music/Selecta/AC_DC/Été/04 - Song 4.opus",
];

#[test]
fn every_format_keeps_tags_cover_and_length() {
    let setup = Setup::new("formats", |music| {
        song(music, 1); // 8 kHz mono
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 96_000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(music.join("hires.wav"), spec).unwrap();
        for n in 0..96_000 * 3 {
            let x = (f64::from(n) / 96_000. * 440. * std::f64::consts::TAU).sin();
            (0..2).for_each(|_| wav.write_sample((x * 900_000.) as i32).unwrap());
        }
        wav.finalize().unwrap();
    });
    let original = fs::read(setup.music.join("1.wav")).unwrap();
    for (format, extension) in [
        (Format::Opus, "opus"),
        (Format::Vorbis, "ogg"),
        (Format::Mp3, "mp3"),
        (Format::Aac, "m4a"),
        (Format::Original, "wav"),
    ] {
        setup.choose(format);
        let done = setup.sync().unwrap();
        assert_eq!((done.failed.len(), done.copied), (0, 2), "{format:?}");
        assert_eq!(setup.phone.files().len(), 2, "old format removed");
        let file = setup
            .phone
            .read(&format!("Music/Selecta/AC_DC/Été/01 - Song 1.{extension}"));
        let tag = file.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("Song 1"), "{format:?}");
        assert_eq!(tag.artist().as_deref(), Some("AC/DC"));
        assert_eq!(tag.album().as_deref(), Some("Été"));
        assert_eq!(tag.get_string(ItemKey::AlbumArtist), Some("AC/DC"));
        assert_eq!((tag.track(), tag.disk()), (Some(1), Some(1)));
        assert_eq!(tag.picture_count(), 1, "{format:?}");
        let length = file.properties().duration().as_secs_f64();
        assert!((length - 3.).abs() < 0.2, "{format:?}: {length}");
        setup.settled();
    }
    assert_eq!(fs::read(setup.music.join("1.wav")).unwrap(), original);
}

#[test]
fn a_sync_follows_the_library_and_leaves_other_files_alone() {
    let setup = Setup::new("follow", songs);
    let own = setup
        .phone
        .root
        .join("Music/Selecta/AC_DC/Été/04 - song 4.OPUS");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "mine").unwrap();
    assert_eq!(setup.sync().unwrap().copied, 4);
    let mut expected = SONGS.map(String::from);
    expected[3] = "Music/Selecta/AC_DC/Été/04 - Song 4 (2).opus".into();
    assert!(expected.iter().all(|p| setup.phone.files().contains(p)));
    setup.settled();

    // A new title, a track no longer liked, and one deleted on the phone.
    setup.sql("UPDATE library_tracks SET title='Renamed' WHERE title='Song 1'");
    setup.sql("UPDATE library_tracks SET favorite=0 WHERE title='Song 2'");
    fs::remove_file(setup.phone.root.join(SONGS[2])).unwrap();
    let prepared = setup.prepare();
    assert_eq!(prepared.plan.copy.len(), 2);
    assert_eq!(prepared.dropped().len(), 1);
    let done = setup.sync().unwrap();
    assert_eq!((done.copied, done.removed), (2, 2));
    let mut files = setup.phone.files();
    files.sort_by_key(|p| key(p));
    assert_eq!(
        files,
        [
            "Music/Selecta/AC_DC/Été/01 - Renamed.opus",
            SONGS[2],
            "Music/Selecta/AC_DC/Été/04 - Song 4 (2).opus",
            "Music/Selecta/AC_DC/Été/04 - song 4.OPUS",
        ]
    );
    setup.settled();

    // Nothing is chosen any more: only the file that is not Selecta's stays.
    setup.sql("UPDATE library_tracks SET favorite=0");
    setup.sync().unwrap();
    assert_eq!(
        setup.phone.files(),
        ["Music/Selecta/AC_DC/Été/04 - song 4.OPUS"]
    );
    assert_eq!(fs::read(own).unwrap(), b"mine");
}

#[test]
fn another_folder_gets_the_music_and_the_old_one_is_emptied() {
    let setup = Setup::new("folder", songs);
    setup.sync().unwrap();
    let own = setup.phone.root.join("Music/Mine/Album/own.mp3");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "mine").unwrap();
    let choose = |folder: &str| {
        let db = setup.lib.connect().unwrap();
        let mut settings = store::settings(&db, setup.target).unwrap();
        settings.folder = folder.into();
        store::save_settings(&db, setup.target, &settings).unwrap();
        let music = sync::Music::read(&setup.lib, setup.target).unwrap();
        music.folders()
    };
    // Into the folder above, which holds other music, and out to a new one.
    for (folder, listed) in [
        (
            "Music",
            vec![
                "Music/AC_DC",
                "Music/Playlists",
                "Music/Selecta/AC_DC",
                "Music/Selecta/Playlists",
            ],
        ),
        (
            "Phone/Songs",
            vec![
                "Music/AC_DC",
                "Music/Playlists",
                "Phone/Songs/AC_DC",
                "Phone/Songs/Playlists",
            ],
        ),
    ] {
        assert_eq!(choose(folder), listed);
        let plan = setup.prepare().plan;
        assert!(plan.copy.iter().all(|c| c.reason == compare::Reason::Moved));
        // Unplugged on the way: the rest follows, and nothing is lost or copied twice.
        setup.phone.puts.set(0);
        setup.phone.unplug_at.set(Some(2));
        setup.sync().unwrap_err();
        setup.phone.unplug_at.set(None);
        assert_eq!(setup.sync().unwrap().copied, 2);
        let mut expected = SONGS.map(|s| s.replace("Music/Selecta", folder)).to_vec();
        expected.push("Music/Mine/Album/own.mp3".into());
        expected.sort();
        assert_eq!(setup.phone.files(), expected);
        setup.settled();
    }
    assert_eq!(choose("phone/songs").len(), 2, "case is ignored");
    assert_eq!(fs::read(own).unwrap(), b"mine");
}

#[test]
fn playlists_follow_the_music() {
    let setup = Setup::new("playlists", songs);
    setup.sql("INSERT INTO playlists VALUES(7,'Road/Trip',0)");
    setup.sql("INSERT INTO playlist_tracks SELECT 7,id,-track FROM library_tracks WHERE track<4");
    let choose = |sources: Vec<Source>, folder: &str| {
        let settings = Settings {
            sources,
            folder: folder.into(),
            ..Settings::default()
        };
        let db = setup.lib.connect().unwrap();
        store::save_settings(&db, setup.target, &settings).unwrap();
    };
    let road = Source::Playlist { id: 7 };
    let rock = Source::Genre {
        name: "Rock".into(),
    };
    let own = setup.phone.root.join("Music/Selecta/Playlists/own.m3u8");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "mine").unwrap();
    let content = |path: &str| fs::read_to_string(setup.phone.root.join(path)).unwrap();
    let song = |n: u32| format!("#EXTINF:3,AC/DC - Song {n}\n../AC_DC/Été/0{n} - Song {n}.opus\n");

    choose(vec![road.clone(), Source::Liked], FOLDER);
    assert_eq!(setup.sync().unwrap().lists, 2);
    setup.settled();
    let (path, liked) = (
        "Music/Selecta/Playlists/Road_Trip.m3u8",
        "Music/Selecta/Playlists/Liked tracks.m3u8",
    );
    let ordered = |songs: &[u32]| {
        let songs: String = songs.iter().map(|n| song(*n)).collect();
        format!("#EXTM3U\n{songs}")
    };
    assert_eq!(content(path), ordered(&[3, 2, 1]), "in playlist order");
    assert_eq!(content(liked), ordered(&[1, 2, 3, 4]));
    // Every line leads to a file.
    for line in content(path).lines().filter(|l| !l.starts_with('#')) {
        assert!(own.with_file_name(line).is_file(), "{line}");
    }

    // Another order changes one playlist and no music.
    setup.sql("UPDATE playlist_tracks SET position=track_id");
    let done = setup.sync().unwrap();
    assert_eq!((done.copied, done.removed, done.lists), (0, 0, 1));
    assert_eq!(content(path), ordered(&[1, 2, 3]));
    // One deleted on the phone comes back, a new name replaces the old one.
    fs::remove_file(setup.phone.root.join(liked)).unwrap();
    setup.sql("UPDATE playlists SET name='Trip'");
    assert_eq!(setup.sync().unwrap().lists, 2);
    let trip = "Music/Selecta/Playlists/Trip.m3u8";
    let own_path = "Music/Selecta/Playlists/own.m3u8";
    assert_eq!(setup.phone.lists(), [liked, trip, own_path]);

    // A song that cannot be made is left out, until it can.
    let original = fs::read(setup.music.join("2.wav")).unwrap();
    fs::remove_file(setup.phone.root.join(SONGS[1])).unwrap();
    fs::write(setup.music.join("2.wav"), "not music").unwrap();
    let done = setup.sync().unwrap();
    assert_eq!((done.failed.len(), content(trip)), (1, ordered(&[1, 3])));
    fs::write(setup.music.join("2.wav"), original).unwrap();
    assert_eq!(setup.sync().unwrap().copied, 1);
    assert_eq!(content(trip), ordered(&[1, 2, 3]));
    setup.settled();

    // Unticked, only its file goes: the genre still has the songs.
    choose(vec![road.clone(), rock.clone()], "Phone");
    let done = setup.sync().unwrap();
    assert_eq!((done.copied, done.lists), (4, 2));
    assert_eq!(setup.phone.lists(), [own_path, "Phone/Playlists/Trip.m3u8"]);
    choose(vec![rock], "Phone");
    let done = setup.sync().unwrap();
    assert_eq!((done.copied, done.removed, done.lists), (0, 0, 1));
    assert_eq!(setup.phone.lists(), [own_path]);
    assert_eq!(fs::read(own).unwrap(), b"mine");
    setup.settled();
}

#[test]
fn folders_are_checked() {
    for (typed, stored) in [
        ("Music", "Music"),
        (" /Music\\My songs/ ", "Music/My songs"),
        ("Été/L’été", "Été/L’été"),
    ] {
        assert_eq!(folder(typed).unwrap(), stored);
    }
    for bad in [
        "",
        " / ",
        "Android/data",
        "Music/..",
        "a:b",
        "Music/.hidden",
        "x?",
    ] {
        assert!(folder(bad).is_err(), "{bad}");
    }
    let older = r#"{"sources":[],"format":"opus","kbps":128,"convertLossy":false}"#;
    let older: Settings = serde_json::from_str(older).unwrap();
    assert_eq!(older.folder, FOLDER);
}

#[test]
fn an_interrupted_sync_continues_without_copying_twice() {
    let setup = Setup::new("unplug", songs);
    setup.phone.unplug_at.set(Some(2));
    assert_eq!(setup.sync().unwrap_err().to_string(), phone::GONE);
    assert_eq!(setup.phone.files().len(), 3, "two whole files and a half");
    setup.phone.unplug_at.set(None);
    let done = setup.sync().unwrap();
    assert_eq!(done.copied, 2);
    assert_eq!(setup.phone.files(), SONGS);
    setup.settled();
    for path in SONGS {
        let length = setup.phone.read(path).properties().duration();
        assert!((length.as_secs_f64() - 3.).abs() < 0.2);
    }
}

#[test]
fn an_unanswered_deletion_is_checked_on_the_device() {
    let setup = Setup::new("delete", songs);
    setup.sync().unwrap();
    setup.sql("UPDATE library_tracks SET favorite=0 WHERE title='Song 1'");
    // Not deleted: the sync fails and the file stays on record.
    setup.phone.remove_fails.set(Some(false));
    assert_eq!(setup.sync().unwrap_err().to_string(), "no answer");
    assert_eq!(setup.prepare().plan.remove.len(), 1);
    // Deleted, but the device never said so.
    setup.phone.remove_fails.set(Some(true));
    assert_eq!(setup.sync().unwrap().removed, 1);
    assert_eq!(setup.phone.files(), SONGS[1..]);
    setup.settled();
}

#[test]
fn an_unplugged_music_drive_removes_nothing() {
    let setup = Setup::new("offline", songs);
    setup.sync().unwrap();
    let away = setup.base.join("away");
    fs::rename(&setup.music, &away).unwrap();
    setup.choose(Format::Mp3); // Would replace every file.
    let prepared = setup.prepare();
    assert_eq!(prepared.plan.unavailable, 4);
    setup.sync().unwrap();
    assert_eq!(setup.phone.files(), SONGS);
    fs::rename(&away, &setup.music).unwrap();
    assert_eq!(setup.sync().unwrap().copied, 4);
    setup.settled();
}

#[test]
fn a_track_that_cannot_be_converted_is_reported_and_its_old_file_stays() {
    let setup = Setup::new("broken", songs);
    setup.sync().unwrap();
    fs::write(setup.music.join("1.wav"), "not music").unwrap();
    setup.choose(Format::Mp3);
    let done = setup.sync().unwrap();
    assert_eq!(done.copied, 3);
    assert_eq!(done.failed.len(), 1);
    assert_eq!(done.failed[0].0, "AC/DC – Song 1");
    assert!(setup.phone.files().contains(&SONGS[0].to_owned()));
}

#[test]
fn room_is_checked_before_anything_is_copied() {
    const MB: u64 = 1024 * 1024;
    let setup = Setup::new("room", songs);
    setup.phone.free.set(10 * MB);
    let error = setup.sync().unwrap_err().to_string();
    assert!(error.contains("does not fit"), "{error}");
    assert!(setup.phone.files().is_empty());
    setup.phone.free.set(100 * MB);
    assert_eq!(setup.sync().unwrap().copied, 4);
}

#[test]
fn cancelling_keeps_what_was_copied() {
    let setup = Setup::new("cancel", songs);
    let cancel = AtomicBool::new(false);
    let done = setup
        .sync_until(&cancel, &|p| {
            if p.copied == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert!(done.cancelled);
    assert_eq!((done.copied, setup.phone.files().len()), (1, 1));
    assert_eq!(setup.sync().unwrap().copied, 3);
    setup.settled();
}

#[test]
fn stopping_does_not_wait_for_a_deletion() {
    let mut setup = Setup::new("cancel-delete", songs);
    setup.sync().unwrap();
    // The liked tracks' playlist is replaced, which deletes the old file.
    setup.sql("UPDATE library_tracks SET favorite=0 WHERE title='Song 1'");
    let cancel = Arc::new(AtomicBool::new(false));
    setup.phone.stopped = Some(cancel.clone());
    let done = setup.sync_until(&cancel, &|_| {}).unwrap();
    assert!(done.cancelled);
    assert_eq!((done.lists, done.removed), (0, 0));
    setup.phone.stopped = None;
    assert!(setup.phone.lists().is_empty(), "deleted all the same");
    let done = setup.sync().unwrap();
    assert_eq!((done.copied, done.lists, done.removed), (0, 1, 1));
    setup.settled();
}

#[test]
fn cue_tracks_are_cut_out_of_their_image() {
    let setup = Setup::new("cue", |music| {
        fixtures::create_wav(&music.join("image.wav"), 9.).unwrap();
        fs::write(
            music.join("image.cue"),
            "PERFORMER \"Band\"\nTITLE \"Live\"\nFILE \"image.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Intro\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Outro\"\n    INDEX 01 00:05:00\n",
        )
        .unwrap();
    });
    for (format, extension) in [(Format::Opus, "opus"), (Format::Original, "flac")] {
        setup.choose(format);
        assert_eq!(setup.sync().unwrap().copied, 2);
        for (name, title, seconds) in [("01 - Intro", "Intro", 5.), ("02 - Outro", "Outro", 4.)] {
            let file = setup
                .phone
                .read(&format!("Music/Selecta/Band/Live/{name}.{extension}"));
            assert_eq!(file.primary_tag().unwrap().title().as_deref(), Some(title));
            let length = file.properties().duration().as_secs_f64();
            assert!((length - seconds).abs() < 0.2, "{name}: {length}");
        }
    }
}

#[test]
fn compressed_files_are_copied_with_the_edits_only_selecta_has() {
    let setup = Setup::new("lossy", songs);
    setup.choose(Format::Mp3);
    setup.sync().unwrap();
    // The MP3s just made become the library of a second setup.
    let second = Setup::new("lossy-library", |music| {
        for (n, path) in setup.phone.files().iter().enumerate() {
            fs::copy(setup.phone.root.join(path), music.join(format!("{n}.mp3"))).unwrap();
        }
    });
    second.sync().unwrap();
    let path = "Music/Selecta/AC_DC/Été/01 - Song 1.mp3";
    let copy = fs::read(second.phone.root.join(path)).unwrap();
    assert!(
        copy == fs::read(second.music.join("0.mp3")).unwrap(),
        "identical"
    );
    second.sql("INSERT INTO annotations SELECT id,'{\"favorite\":true,\"rating\":0,\"tags\":[],\"notes\":\"\",\"title\":\"Mine\"}' FROM library_tracks WHERE title='Song 1'");
    second.sql("UPDATE library_tracks SET title='Mine' WHERE title='Song 1'");
    second.sync().unwrap();
    let file = second.phone.read("Music/Selecta/AC_DC/Été/01 - Mine.mp3");
    let tag = file.primary_tag().unwrap();
    assert_eq!(tag.title().as_deref(), Some("Mine"));
    assert_eq!(
        (tag.album().as_deref(), tag.picture_count()),
        (Some("Été"), 1)
    );
    second.settled();
}

#[test]
fn a_track_stays_while_any_source_has_it() {
    let setup = Setup::new("sources", songs);
    let db = setup.lib.connect().unwrap();
    db.execute_batch(
        "INSERT INTO playlists VALUES(1,'Mix',0);
         INSERT INTO playlist_tracks SELECT 1,id,id FROM library_tracks WHERE title IN('Song 1','Song 2');
         UPDATE library_tracks SET favorite=title IN('Song 2','Song 3');",
    )
    .unwrap();
    let titles = |sources: Vec<Source>| {
        let settings = Settings {
            sources,
            ..Settings::default()
        };
        let mut titles: Vec<_> = select::wanted(&db, &settings)
            .unwrap()
            .into_iter()
            .map(|w| w.tags.title)
            .collect();
        titles.sort();
        titles.join(",")
    };
    let playlist = Source::Playlist { id: 1 };
    assert_eq!(titles(vec![]), "");
    assert_eq!(
        titles(vec![playlist.clone(), Source::Liked]),
        "Song 1,Song 2,Song 3"
    );
    assert_eq!(titles(vec![playlist]), "Song 1,Song 2");
    assert_eq!(titles(vec![Source::Playlist { id: 99 }]), "");
    let genre = |name: &str| vec![Source::Genre { name: name.into() }];
    assert_eq!(titles(genre("rock")), "Song 1,Song 2,Song 3,Song 4");
    let artist = Source::Artist {
        name: "AC/DC".into(),
    };
    assert_eq!(titles(vec![artist]), "Song 1,Song 2,Song 3,Song 4");
    // The entire library has each song once, whatever else is chosen, and only what is still there.
    assert_eq!(
        titles(vec![Source::Library, Source::Liked]),
        "Song 1,Song 2,Song 3,Song 4"
    );
    setup.sql("UPDATE library_tracks SET removed=1 WHERE title='Song 4'");
    assert_eq!(titles(vec![Source::Library]), "Song 1,Song 2,Song 3");
    assert_eq!(select::count(&db, &[Source::Library]).unwrap(), [3]);
}

#[test]
fn an_album_is_found_chosen_and_kept_when_its_key_changes() {
    use crate::library::choices::{find, Kind};
    let setup = Setup::new("album", songs);
    let names = |of, text: &str| -> Vec<(Kind, String, i64)> {
        let found = find(&setup.lib, of, text, 0).unwrap();
        found
            .into_iter()
            .map(|c| (c.kind, c.name, c.tracks))
            .collect()
    };
    let album = (Kind::Album, "Été".to_owned(), 4);
    let artist = (Kind::Artist, "AC/DC".to_owned(), 4);
    let genre = (Kind::Genre, "Rock".to_owned(), 4);
    assert_eq!(
        names(None, ""),
        [genre.clone(), artist.clone(), album.clone()]
    );
    assert_eq!(names(Some(Kind::Album), ""), std::slice::from_ref(&album));
    assert_eq!(names(None, "ete"), std::slice::from_ref(&album));
    assert_eq!(names(None, "roc"), [genre]);
    // The artist's albums come after the artist.
    assert_eq!(names(None, "dc"), [artist, album]);
    assert!(names(None, "nobody").is_empty());
    assert!(find(&setup.lib, None, "", 3).unwrap().is_empty());

    let found = find(&setup.lib, Some(Kind::Album), "", 0)
        .unwrap()
        .remove(0);
    assert_eq!(found.artist, "AC/DC");
    let db = setup.lib.connect().unwrap();
    let count = |key: &str| {
        let source = Source::Album {
            key: key.into(),
            name: found.name.clone(),
            artist: found.artist.clone(),
        };
        let settings = Settings {
            sources: vec![source.clone()],
            ..Settings::default()
        };
        let wanted = select::wanted(&db, &settings).unwrap().len();
        assert_eq!(
            select::count(&db, &[source, Source::Liked]).unwrap(),
            [wanted as i64, 4]
        );
        wanted
    };
    assert_eq!(count(&found.key), 4);
    // Another folder and year make another key for the same album.
    setup.sql("UPDATE library_tracks SET album_key=json_set(album_key,'$[1]','moved','$[4]',1999)");
    assert_eq!(count(&found.key), 4);
    setup.sql("UPDATE library_tracks SET album_key=json_set(album_key,'$[3]','another')");
    assert_eq!(count(&found.key), 0);
    assert_eq!(count("not a key"), 0);
}
