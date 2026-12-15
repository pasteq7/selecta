use super::*;

/// Interactive writes (settings, likes) must succeed while a scan is running; the scan
/// commits in short batches instead of holding the single SQLite writer for the walk.
#[test]
fn writes_succeed_while_scan_is_running() {
    // Enough for a scan of a few seconds, i.e. several 500 ms commit batches.
    const TRACKS: i64 = 300;
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "scan-lock-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    for i in 0..TRACKS {
        fixtures::create_wav(&music.join(format!("Album {}/{i}.wav", i % 20)), 0.2).unwrap();
    }
    lib.add_root(&music).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let scanner = {
        let (lib, done) = (lib.clone(), done.clone());
        std::thread::spawn(move || {
            let result = lib.scan(None);
            done.store(true, Ordering::SeqCst);
            result
        })
    };
    let (mut during, mut failures) = (0, Vec::new());
    while !done.load(Ordering::SeqCst) {
        let db = lib.connect().unwrap();
        let started = std::time::Instant::now();
        let write = db.execute(
            "UPDATE library_meta SET value=value WHERE key='revision'",
            [],
        );
        if !done.load(Ordering::SeqCst) {
            during += 1;
        }
        // A waiting write must get in well inside the busy timeout. By design it can wait
        // a 500 ms batch, a mid-scan group rebuild (up to 600 ms) and one busy-retry sleep,
        // about 1.2 s, and more on a loaded machine; a scan that held the writer for its
        // whole walk would make writes fail outright.
        let limit = crate::sqlite::BUSY_TIMEOUT * 2 / 3;
        if let Err(e) = write {
            failures.push(e.to_string());
        } else if started.elapsed() > limit {
            failures.push(format!("write waited {:?}", started.elapsed()));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    scanner.join().unwrap().unwrap();
    assert!(failures.is_empty(), "writes blocked by scan: {failures:?}");
    assert!(
        during >= 3,
        "scan finished too fast to exercise locking ({during})"
    );
    let total: i64 = lib
        .connect()
        .unwrap()
        .query_row(
            "SELECT count(*) FROM library_tracks WHERE removed=0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(total, TRACKS);
}

#[test]
fn filename_numbers_are_read_only_when_unambiguous() {
    use super::scan::numbered_name;
    assert_eq!(numbered_name("03. 경고"), Some((None, 3, "경고")));
    assert_eq!(
        numbered_name("04 - More Than I Can Say"),
        Some((None, 4, "More Than I Can Say"))
    );
    assert_eq!(numbered_name("05_짝사랑"), Some((None, 5, "짝사랑")));
    assert_eq!(
        numbered_name("07-하루하루 (Original)"),
        Some((None, 7, "하루하루 (Original)"))
    );
    assert_eq!(numbered_name("2-03 Title"), Some((Some(2), 3, "Title")));
    assert_eq!(numbered_name("1979"), None);
    assert_eq!(numbered_name("2024 Remaster"), None);
    assert_eq!(numbered_name("00 Intro"), None);
    assert_eq!(numbered_name("12."), None);
    assert_eq!(numbered_name("Intro"), None);
}

#[test]
fn cue_image_is_split_into_tracks_and_follows_its_sheet() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!("cue-scan-{}-{}", std::process::id(), super::now()));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let dir = music.join("Generated Album");
    fixtures::create_wav(&dir.join("image.wav"), 10.).unwrap();
    let sheet = |title: &str| {
        format!("PERFORMER \"Generated Band\"\nTITLE \"Generated Album\"\nFILE \"image.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"{title}\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Second\"\n    PERFORMER \"Guest\"\n    INDEX 01 00:04:00\n  TRACK 03 AUDIO\n    TITLE \"Third\"\n    INDEX 01 00:07:30\n")
    };
    std::fs::write(dir.join("image.cue"), sheet("First")).unwrap();
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    let rows = |lib: &Library| -> Vec<(i64, String, String, f64, f64, String)> {
        lib.connect()
            .unwrap()
            .prepare("SELECT id,title,artist,cue_start,duration,relative FROM library_tracks WHERE removed=0 ORDER BY track")
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    };
    let first = rows(&lib);
    assert_eq!(first.len(), 3, "one row per CUE track: {first:?}");
    let titles: Vec<_> = first.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(titles, ["First", "Second", "Third"]);
    assert_eq!(
        first[0].2, "Generated Band",
        "track artist falls back to the album performer"
    );
    assert_eq!(first[1].2, "Guest");
    assert!((first[1].3 - 4.).abs() < 1e-6 && (first[2].3 - 7.4).abs() < 1e-6);
    assert!(
        (first[0].4 - 4.).abs() < 0.05
            && (first[1].4 - 3.4).abs() < 0.05
            && (first[2].4 - 2.6).abs() < 0.1
    );
    assert!(
        first.iter().all(|r| r.5 == first[0].5),
        "tracks share one audio file"
    );
    let (start, length) = query::playback_file(&lib, first[1].0).unwrap().cue.unwrap();
    assert!(
        (start - 4.).abs() < 1e-6 && (length - 3.4).abs() < 0.05,
        "{start} {length}"
    );

    // An unchanged rescan keeps the same rows.
    lib.scan(None).unwrap();
    assert_eq!(
        rows(&lib).iter().map(|r| r.0).collect::<Vec<_>>(),
        first.iter().map(|r| r.0).collect::<Vec<_>>()
    );

    // Editing the sheet updates the same tracks in place.
    std::fs::write(dir.join("image.cue"), sheet("Renamed First")).unwrap();
    lib.scan(None).unwrap();
    let edited = rows(&lib);
    assert_eq!(
        edited.iter().map(|r| r.0).collect::<Vec<_>>(),
        first.iter().map(|r| r.0).collect::<Vec<_>>()
    );
    assert_eq!(edited[0].1, "Renamed First");

    // Without the sheet the image is one ordinary track again.
    std::fs::remove_file(dir.join("image.cue")).unwrap();
    lib.scan(None).unwrap();
    let plain = rows(&lib);
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert!((plain[0].4 - 10.).abs() < 0.1);
    assert!(query::playback_file(&lib, plain[0].0)
        .unwrap()
        .cue
        .is_none());
}

/// A FLAC file with stream info and Vorbis comments but no audio frames: enough for tags and
/// length.
fn tagged_flac(path: &Path, seconds: u64, comments: &[(&str, &str)]) {
    let mut out = b"fLaC".to_vec();
    let block = |out: &mut Vec<u8>, kind: u8, last: bool, body: &[u8]| {
        out.push(kind | if last { 0x80 } else { 0 });
        out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(body);
    };
    let mut info = vec![0x10, 0x00, 0x10, 0x00, 0, 0, 0, 0, 0, 0];
    let packed: u64 = (44_100u64 << 44) | (1 << 41) | (15 << 36) | (44_100 * seconds);
    info.extend_from_slice(&packed.to_be_bytes());
    info.extend_from_slice(&[0; 16]);
    block(&mut out, 0, false, &info);
    let mut vorbis = Vec::new();
    let vendor = b"generated";
    vorbis.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    vorbis.extend_from_slice(vendor);
    vorbis.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for (key, value) in comments {
        let item = format!("{key}={value}");
        vorbis.extend_from_slice(&(item.len() as u32).to_le_bytes());
        vorbis.extend_from_slice(item.as_bytes());
    }
    block(&mut out, 4, true, &vorbis);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

#[test]
fn cue_sheets_with_several_files_and_embedded_sheets_are_split() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!("cue-files-{}-{}", std::process::id(), super::now()));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let multi = music.join("Multi");
    fixtures::create_wav(&multi.join("a.wav"), 10.).unwrap();
    fixtures::create_wav(&multi.join("b.wav"), 3.).unwrap();
    std::fs::write(
        multi.join("album.cue"),
        "TITLE \"Generated Multi\"
FILE \"a.wav\" WAVE
  TRACK 01 AUDIO
    TITLE \"One\"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE \"Two\"
    INDEX 01 00:05:00
FILE \"b.wav\" WAVE
  TRACK 03 AUDIO
    TITLE \"Three\"
    INDEX 01 00:00:00
",
    )
    .unwrap();
    let sheet = "PERFORMER \"Generated Band\"
TITLE \"Generated Embedded\"
FILE \"old name.wav\" WAVE
  TRACK 01 AUDIO
    TITLE \"Opening\"
    INDEX 00 00:00:00
    INDEX 01 00:12:00
  TRACK 02 AUDIO
    TITLE \"Closing\"
    INDEX 01 00:20:00
";
    tagged_flac(
        &music.join("Embedded/disc.flac"),
        30,
        &[("ARTIST", "Generated Band"), ("CUESHEET", sheet)],
    );
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    let rows = |lib: &Library| -> Vec<(i64, String, String, i64, f64, f64)> {
        lib.connect()
            .unwrap()
            .prepare("SELECT id,relative,title,cue_index,cue_start,duration FROM library_tracks WHERE removed=0 ORDER BY relative,track")
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    };
    let first = rows(&lib);
    let shape: Vec<_> = first
        .iter()
        .map(|r| (r.2.as_str(), r.3, (r.5 * 10.).round() / 10.))
        .collect();
    assert_eq!(
        shape,
        [
            ("Hidden track", 3, 12.),
            ("Opening", 1, 8.),
            ("Closing", 2, 10.),
            ("One", 1, 5.),
            ("Two", 2, 5.),
            ("b", 0, 3.),
        ],
        "{first:?}"
    );
    // An unchanged rescan keeps every row, embedded splits included.
    lib.scan(None).unwrap();
    assert_eq!(
        rows(&lib).iter().map(|r| r.0).collect::<Vec<_>>(),
        first.iter().map(|r| r.0).collect::<Vec<_>>()
    );
}

#[test]
fn dsd_files_are_indexed_with_their_tags_and_play_as_pcm() {
    use super::dsd::fixtures;
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!("dsd-scan-{}-{}", std::process::id(), super::now()));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let dir = music.join("Generated DSD");
    std::fs::create_dir_all(&dir).unwrap();
    let tag = fixtures::id3("Tagged Tone", "Generated Band", "Generated DSD Album");
    std::fs::write(
        dir.join("01 Tagged Tone.dsf"),
        fixtures::dsf(1.0, 0.5, Some(&tag)),
    )
    .unwrap();
    std::fs::write(dir.join("02 Plain Tone.dff"), fixtures::dff(2.0, 0.5, None)).unwrap();
    std::fs::write(dir.join("03 Broken.dsf"), b"DSD not really").unwrap();
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    type Row = (i64, String, String, String, f64, i64, i64, String);
    let rows: Vec<Row> = lib
        .connect()
        .unwrap()
        .prepare("SELECT id,title,album,format,duration,sample_rate,bit_depth,metadata_status FROM library_tracks WHERE removed=0 ORDER BY relative")
        .unwrap()
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
        })
        .unwrap()
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let (tagged, plain, broken) = (&rows[0], &rows[1], &rows[2]);
    assert_eq!(
        (tagged.1.as_str(), tagged.2.as_str(), tagged.3.as_str()),
        ("Tagged Tone", "Generated DSD Album", "dsf")
    );
    assert_eq!(tagged.7, "tagged");
    assert!((tagged.4 - 1.).abs() < 0.01 && (plain.4 - 2.).abs() < 0.01);
    assert_eq!((tagged.5, tagged.6), (2_822_400, 1));
    // No tag: the file name gives the title, the folder the album.
    assert_eq!(
        (plain.1.as_str(), plain.2.as_str(), plain.3.as_str()),
        ("Plain Tone", "Generated DSD", "dff")
    );
    assert_eq!(broken.7, "unreadable metadata");
    // The player sees the PCM rate mpv decodes DSD64 to.
    let file = query::playback_file(&lib, tagged.0).unwrap();
    assert_eq!(
        (file.sample_rate(), file.channels()),
        (Some(352_800.), Some(2))
    );
    // DSD counts as lossless and hi-res.
    let db = lib.connect().unwrap();
    for quality in ["lossless", "hires"] {
        let n: i64 = db
            .query_row(
                &format!(
                    "SELECT count(*) FROM library_tracks t WHERE t.removed=0 AND {}",
                    match quality {
                        "lossless" => super::query::LOSSLESS_SQL.to_owned(),
                        _ => format!(
                            "{} AND (t.bit_depth>16 OR t.sample_rate>48000)",
                            super::query::LOSSLESS_SQL
                        ),
                    }
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(n >= 2, "{quality}: {n}");
    }
    drop(db);
    drop(file);
    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&music);
}

/// An MP3 whose ID3 tag is followed by stray bytes that look like an AAC (ADTS) header:
/// lofty's content sniff calls it AAC and fails, so the scan must fall back to the extension.
fn mp3_with_adts_looking_junk(title: &str, genre: &str) -> Vec<u8> {
    let mut frames = Vec::new();
    for (id, value) in [
        (b"TIT2", title),
        (b"TPE1", "Generated Artist"),
        (b"TALB", "Generated Album"),
        (b"TCON", genre),
    ] {
        frames.extend_from_slice(id);
        frames.extend_from_slice(&(value.len() as u32 + 1).to_be_bytes());
        frames.extend_from_slice(&[0, 0, 0]); // flags, then ISO-8859-1 encoding
        frames.extend_from_slice(value.as_bytes());
    }
    let n = frames.len() as u32;
    let mut out = b"ID3\x03\x00\x00".to_vec();
    out.extend([21, 14, 7, 0].map(|shift| (n >> shift) as u8 & 0x7f));
    out.extend(frames);
    // The bytes found after the tag of a real-world file: FF F0 is an ADTS sync word.
    out.extend([
        0x06, 0, 0, 0, 0, 0, 0x0d, 0x20, 0xc0, 0, 0, 0x2f, 0xff, 0xf0, 0x36, 0x8c,
    ]);
    // 200 silent MPEG-1 Layer III frames, 128 kbit/s, 44.1 kHz (417 bytes each): ~5.2 s.
    for _ in 0..200 {
        let mut frame = vec![0u8; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        out.extend(frame);
    }
    out
}

#[test]
fn mp3_mistaken_for_aac_by_its_content_is_read_as_mp3() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "aac-sniff-scan-{}-{}",
            std::process::id(),
            super::now()
        ));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let dir = music.join("Generated Album");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("01 What a Day.mp3");
    std::fs::write(&path, mp3_with_adts_looking_junk("What a Day", "Reggae")).unwrap();
    // The fixture must still fool the sniff, or this test proves nothing.
    assert_eq!(
        lofty::probe::Probe::open(&path)
            .unwrap()
            .guess_file_type()
            .unwrap()
            .file_type(),
        Some(lofty::file::FileType::Aac)
    );
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    let row: (String, String, String, String, f64) = lib
        .connect()
        .unwrap()
        .query_row(
            "SELECT title,artist,genre,metadata_status,duration FROM library_tracks WHERE removed=0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        (
            row.0.as_str(),
            row.1.as_str(),
            row.2.as_str(),
            row.3.as_str()
        ),
        ("What a Day", "Generated Artist", "Reggae", "tagged")
    );
    assert!((row.4 - 5.2).abs() < 0.1, "duration {}", row.4);
    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&music);
}

#[test]
fn classical_tags_are_indexed_searchable_and_browsable() {
    use lofty::{
        config::WriteOptions,
        file::TaggedFileExt,
        tag::{ItemKey, TagExt},
    };
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "composer-scan-{}-{}",
            std::process::id(),
            super::now()
        ));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let dir = music.join("Generated Symphony");
    for (n, name) in ["one.wav", "two.wav"].iter().enumerate() {
        let path = dir.join(name);
        fixtures::create_wav(&path, 1.).unwrap();
        fixtures::tag(
            &path,
            fixtures::Tags {
                title: name,
                artist: "Generated Orchestra",
                album: "Generated Symphony",
                genre: "Classical",
                year: 2001,
                track: n as u32 + 1,
                disc: 1,
                edition: "",
                picture: None,
            },
        )
        .unwrap();
    }
    let path = dir.join("two.wav");
    let mut file = lofty::read_from_path(&path).unwrap();
    let tag = file.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::Composer, "Generated Composer".into());
    tag.insert_text(ItemKey::Work, "Symphony No. 9".into());
    tag.insert_text(ItemKey::Movement, "Scherzo".into());
    tag.insert_text(ItemKey::MovementNumber, "2/4".into());
    tag.insert_text(ItemKey::Conductor, "Generated Conductor".into());
    tag.save_to_path(&path, WriteOptions::default()).unwrap();
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();

    let tracks = |filter: query::Filter| {
        query::browse(
            &lib,
            query::Request {
                view: query::View::Tracks,
                filter,
                ..Default::default()
            },
        )
        .unwrap()
        .tracks
    };
    let all = tracks(query::Filter::default());
    assert_eq!(all.len(), 2);
    let tagged = all.iter().find(|t| t.title == "two.wav").unwrap();
    assert_eq!(
        (
            tagged.composer.as_str(),
            tagged.work.as_str(),
            tagged.movement.as_str(),
            tagged.movement_number,
            tagged.movement_total
        ),
        ("Generated Composer", "Symphony No. 9", "Scherzo", 2, 4)
    );
    assert_eq!(tagged.conductor, "Generated Conductor");
    assert!(
        tagged.performer.is_empty(),
        "ID3 has no generic performer key"
    );
    let plain = all.iter().find(|t| t.title == "one.wav").unwrap();
    assert!(plain.composer.is_empty() && plain.work.is_empty() && plain.movement_number == 0);

    for search in [
        "generated composer",
        "symphony no. 9",
        "scherzo",
        "generated conductor",
    ] {
        let found = tracks(query::Filter {
            search: search.into(),
            ..Default::default()
        });
        assert_eq!(found.len(), 1, "search {search:?}");
    }
    let by_composer = tracks(query::Filter {
        composer: Some("Generated Composer".into()),
        ..Default::default()
    });
    assert_eq!(
        by_composer.iter().map(|t| t.id).collect::<Vec<_>>(),
        [tagged.id]
    );
    let by_conductor = tracks(query::Filter {
        conductor: Some("generated conductor".into()),
        ..Default::default()
    });
    assert_eq!(
        by_conductor.len(),
        1,
        "conductor filter is case-insensitive"
    );
    let albums = query::browse(
        &lib,
        query::Request {
            filter: query::Filter {
                composer: Some("Nobody".into()),
                ..Default::default()
            },
            view: query::View::Albums,
            limit: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(albums.total, 0, "the albums follow the composer too");
    let facet = |prefix: &str| {
        query::facets(
            &lib,
            query::FacetRequest {
                kind: "composer".into(),
                prefix: prefix.into(),
                offset: 0,
            },
        )
        .unwrap()
    };
    assert_eq!(
        facet(""),
        ["Generated Composer"],
        "untagged tracks are not a composer"
    );
    assert_eq!(facet("gen"), ["Generated Composer"]);
    assert!(facet("x").is_empty());
    let conductors = query::facets(
        &lib,
        query::FacetRequest {
            kind: "conductor".into(),
            prefix: String::new(),
            offset: 0,
        },
    )
    .unwrap();
    assert_eq!(conductors, ["Generated Conductor"]);

    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&music);
}

#[test]
fn performers_are_distinct_and_joined() {
    use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};
    let mut tag = Tag::new(TagType::VorbisComments);
    for name in ["First Soloist", " Second Soloist ", "First Soloist", ""] {
        tag.push(TagItem::new(
            ItemKey::Performer,
            ItemValue::Text(name.into()),
        ));
    }
    assert_eq!(scan::performers(&tag), "First Soloist; Second Soloist");
    assert_eq!(scan::performers(&Tag::new(TagType::VorbisComments)), "");
}

#[test]
fn rip_logs_mark_their_folder_and_follow_changes() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "riplog-scan-{}-{}",
            std::process::id(),
            super::now()
        ));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    let dir = music.join("Generated Rip");
    fixtures::create_wav(&dir.join("01.wav"), 1.).unwrap();
    fixtures::create_wav(&music.join("Other").join("02.wav"), 1.).unwrap();
    let log = |second: &str, summary: &str| {
        format!("Exact Audio Copy V1.6 from 23. October 2020\n\nUsed drive  : GENERATED   Adapter: 1  ID: 0\n\nRead mode               : Secure\n\nTrack  1\n\n     Accurately ripped (confidence 5)  [A]  (AR v2)\n     Copy OK\n\nTrack  2\n\n{second}\n\n{summary}\n\nEnd of status report\n")
    };
    std::fs::write(
        dir.join("Generated Rip.log"),
        log(
            "     Accurately ripped (confidence 2)  [B]  (AR v2)",
            "No errors occurred",
        ),
    )
    .unwrap();
    std::fs::write(dir.join("notes.log"), "not a rip log").unwrap();
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    let tracks = |quality: Option<&str>| {
        query::browse(
            &lib,
            query::Request {
                view: query::View::Tracks,
                filter: query::Filter {
                    quality: quality.map(Into::into),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .unwrap()
        .tracks
    };
    let rip = |title: &str| tracks(None).iter().find(|t| t.title == title).unwrap().rip;
    assert_eq!(rip("01"), riplog::ACCURATE);
    assert_eq!(rip("02"), riplog::NONE, "other folders are unaffected");
    let accurate = tracks(Some("accurate"));
    assert_eq!(accurate.len(), 1);
    let details = personal::details(&lib, accurate[0].id).unwrap();
    let logs = details.rip_logs.as_array().unwrap();
    assert_eq!(logs.len(), 1, "only the EAC log is summarised: {logs:?}");
    assert_eq!(logs[0]["ripper"], "EAC");
    assert_eq!(logs[0]["accurate"], 2);

    // Unchanged logs are not re-read; a changed log is.
    lib.scan(None).unwrap();
    assert_eq!(rip("01"), riplog::ACCURATE);
    std::fs::write(
        dir.join("Generated Rip.log"),
        log(
            "     Suspicious position 0:01:00\n     Copy finished",
            "There were errors",
        ),
    )
    .unwrap();
    lib.scan(None).unwrap();
    assert_eq!(rip("01"), riplog::PROBLEM);
    assert_eq!(tracks(Some("ripissues")).len(), 1);

    std::fs::remove_file(dir.join("Generated Rip.log")).unwrap();
    lib.scan(None).unwrap();
    assert_eq!(rip("01"), riplog::NONE);
    assert!(personal::details(&lib, accurate[0].id)
        .unwrap()
        .rip_logs
        .as_array()
        .unwrap()
        .is_empty());

    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&music);
}

/// An unchanged rescan reparses nothing, yet still restores rows flagged removed, keeps a
/// chosen cover, picks up a folder cover added since, and lets a later scan prune what left.
#[test]
fn unchanged_rescan_updates_only_what_changed() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "unchanged-rescan-{}-{}",
            std::process::id(),
            super::now()
        ));
    let lib = Library::new(&base).unwrap();
    let music = base.with_extension("generated-music");
    for name in ["A/01.wav", "A/02.wav", "B/03.wav"] {
        fixtures::create_wav(&music.join(name), 0.2).unwrap();
    }
    lib.add_root(&music).unwrap();
    lib.scan(None).unwrap();
    let row = |title: &str| -> (i64, i64, Option<String>, String) {
        lib.connect()
            .unwrap()
            .query_row(
                "SELECT id,removed,art_key,art_origin FROM library_tracks WHERE title=?",
                [title],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
    };
    let png = |edge: u32| {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(edge, edge, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 251) as u8, ((x ^ y) % 251) as u8])
        }))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
        out.into_inner()
    };
    let db = lib.connect().unwrap();
    db.execute(
        "UPDATE library_tracks SET removed=1 WHERE id=?",
        [row("01").0],
    )
    .unwrap();
    let chosen = artwork::cache(&lib.art_dir, &png(300)).unwrap().unwrap();
    db.execute(
        "INSERT INTO selected_artwork(track_id,art_key) VALUES(?1,?2)",
        params![row("02").0, chosen],
    )
    .unwrap();
    drop(db);
    std::fs::write(music.join("B/cover.png"), png(400)).unwrap();

    lib.update(|j| *j = Default::default());
    lib.scan(None).unwrap();
    let job = lib.status().unwrap();
    assert_eq!((job.parsed, job.unchanged), (0, 3), "nothing reparsed");
    let first = row("01");
    assert_eq!((first.1, first.2, first.3.as_str()), (0, None, "none"));
    let second = row("02");
    assert_eq!(
        (second.2.as_deref(), second.3.as_str()),
        (Some(chosen.as_str()), "selected")
    );
    let third = row("03");
    assert!(third.2.is_some(), "the new folder cover is used");
    assert_eq!(third.3, "folder");
    let meta = |key: &str| -> i64 {
        lib.connect()
            .unwrap()
            .query_row("SELECT value FROM library_meta WHERE key=?", [key], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let current = || meta("summary_revision") == meta("revision");
    assert!(current(), "those changes rebuilt the summaries");

    // Nothing changed: the collection keeps its revision and summaries.
    let revision = meta("revision");
    lib.scan(None).unwrap();
    assert_eq!(meta("revision"), revision, "no change, no new revision");
    // Summaries already behind (a like bumps the revision alone) are rebuilt.
    lib.connect()
        .unwrap()
        .execute(
            "UPDATE library_meta SET value=value+1 WHERE key='revision'",
            [],
        )
        .unwrap();
    lib.scan(None).unwrap();
    assert!(current(), "summaries behind the revision are rebuilt");
    // After a scan that did not finish, rows committed in batches may be missing from the
    // summaries: the next scan rebuilds them even when it changes nothing.
    let albums = || -> i64 {
        lib.connect()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM library_groups WHERE view='albums'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    let shown = albums();
    assert!(shown > 0);
    let db = lib.connect().unwrap();
    db.execute("UPDATE roots SET status='interrupted'", [])
        .unwrap();
    db.execute("DELETE FROM library_groups", []).unwrap();
    drop(db);
    lib.scan(None).unwrap();
    assert_eq!(
        albums(),
        shown,
        "an unfinished root's summaries are rebuilt"
    );

    let revision = meta("revision");
    std::fs::remove_file(music.join("A/02.wav")).unwrap();
    lib.scan(None).unwrap();
    assert_eq!(row("02").1, 1, "a file gone since is pruned");
    assert_eq!(row("01").1, 0);
    assert_eq!(row("03").1, 0);
    assert!(
        meta("revision") > revision && current(),
        "a prune is a change"
    );

    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&music);
}
