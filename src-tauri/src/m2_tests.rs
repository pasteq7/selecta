//! Explicit, ignored Windows integration test. No installed music/player or network.
use crate::{
    library::{self, personal, query},
    session::{Action, QueueAction, Session},
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
fn require(ok: bool, message: &str) {
    assert!(ok, "{message}");
}
fn hash(path: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
#[ignore = "Explicit generated Windows/mpv contention regression; no encoder or personal profile"]
fn native_checkpoint_contention_keeps_audio_and_metadata_session() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let profile = repo.join(".local/tests").join(format!(
        "checkpoint-audio-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let root = profile.join("generated/Music");
    let file = root.join("Album/Generated.wav");
    library::fixtures::create_wav(&file, 20.).unwrap();
    let source_hash = hash(&file);
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let mut session =
        Session::new(repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe"));
    let before = session
        .play(&lib, &query::Request::default(), false, None)
        .unwrap();
    let track = before.current.unwrap();
    let writer = lib.connect().unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    std::thread::sleep(Duration::from_millis(3200));
    let checkpoint_started = Instant::now();
    session.tick_for_test(&lib).unwrap();
    assert!(
        checkpoint_started.elapsed() < Duration::from_millis(1200),
        "Background checkpoint must not block the player mutex"
    );
    let locked = session.snapshot().unwrap();
    assert!(locked.player.running && !locked.player.paused && locked.player.position > 2.);
    assert_eq!(locked.player.pid, before.player.pid);
    assert!(locked.errors.is_empty(), "{:?}", locked.errors);
    writer.execute_batch("COMMIT").unwrap();
    let summary = personal::album_details(&lib, &track.album_key).unwrap();
    personal::save_album(
        &lib,
        &track.album_key,
        serde_json::from_value(summary["review"].clone()).unwrap(),
        serde_json::from_value(json!({"genre":{"value":"Edited while playing"}})).unwrap(),
    )
    .unwrap();
    session.refresh_current_metadata(&lib);
    std::thread::sleep(Duration::from_millis(3200));
    session.tick_for_test(&lib).unwrap();
    let after = session.snapshot().unwrap();
    assert_eq!(after.current.unwrap().genre, "Edited while playing");
    assert_eq!(after.selection_id, before.selection_id);
    assert_eq!(after.player.pid, before.player.pid);
    assert!(
        after.player.running
            && !after.player.paused
            && after.player.position > locked.player.position
    );
    assert!(after.errors.is_empty(), "{:?}", after.errors);
    let saved: String = writer
        .query_row("SELECT json FROM playback_state WHERE id=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap()["position"]
            .as_f64()
            .unwrap()
            > 3.
    );
    assert_eq!(hash(&file), source_hash);
    session.stop().unwrap();
}
#[test]
#[ignore = "Explicit generated Windows/mpv album pick regression; no encoder or personal profile"]
fn native_album_pick_plays_at_once_and_the_queue_goes_on() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let profile = repo.join(".local/tests").join(format!(
        "album-pick-audio-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let root = profile.join("generated/Music");
    for name in ["A/01.wav", "A/02.wav", "A/03.wav", "B/01.wav", "B/02.wav"] {
        library::fixtures::create_wav(&root.join(name), 5.).unwrap();
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let mut s =
        Session::new(repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe"));
    s.transport(&lib, Action::Volume { value: 0. }).unwrap();
    let before = s
        .play(&lib, &query::Request::default(), true, None)
        .unwrap();
    assert!(!before.queue_kept);
    let playing = before.current.unwrap();
    let album = query::Request {
        filter: query::Filter {
            group: Some(query::GroupFilter::Album {
                key: playing.album_key.clone(),
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let tracks = query::resolve(&lib, &album).unwrap();
    assert!(tracks.len() < 5, "two albums");
    let pick = *tracks.iter().find(|id| **id != playing.id).unwrap();
    let picked = s.play(&lib, &album, false, Some(pick)).unwrap();
    assert!(picked.queue_kept);
    assert!(picked.player.running && !picked.player.paused);
    assert_eq!(picked.current.unwrap().id, pick);
    assert_eq!((picked.selection_count, picked.selection_index), (5, 1));
    let next = s.ids[2];
    let on = s.transport(&lib, Action::Next {}).unwrap();
    assert_eq!(on.current.unwrap().id, next);
    // The album's own Play still replaces the queue.
    let whole = s.play(&lib, &album, false, None).unwrap();
    assert!(!whole.queue_kept);
    assert_eq!(whole.selection_count, tracks.len());
    s.stop().unwrap();
}
#[test]
#[ignore = "Explicit generated Windows/mpv gapless regression; no encoder or personal profile"]
fn native_gapless_hands_next_track_to_mpv() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let profile = repo.join(".local/tests").join(format!(
        "gapless-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let root = profile.join("generated/Music");
    for name in ["01 First.wav", "02 Second.wav", "03 Third.wav"] {
        library::fixtures::create_wav(&root.join("Album").join(name), 3.).unwrap();
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let mut s =
        Session::new(repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe"));
    let pid = s
        .play(&lib, &query::Request::default(), false, None)
        .unwrap()
        .player
        .pid;
    s.tick_for_test(&lib).unwrap();
    require(
        s.property_for_test("playlist-count") == 2,
        "next track queued in mpv",
    );
    let began = Instant::now();
    while s.property_for_test("playlist-pos") != 1 {
        require(
            began.elapsed() < Duration::from_secs(6),
            "mpv moves on by itself",
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    s.tick_for_test(&lib).unwrap();
    let joined = s.snapshot().unwrap();
    require(
        joined.selection_index == 1
            && !joined.player.paused
            && joined.player.pid == pid
            && joined.errors.is_empty(),
        "session follows the gapless join",
    );
    require(
        s.property_for_test("playlist-count") == 2,
        "following track queued after the join",
    );
    s.transport(&lib, Action::Next {}).unwrap();
    require(
        s.property_for_test("playlist-count") == 1,
        "manual change drops the queued entry",
    );
    s.transport(&lib, Action::Gapless { enabled: false })
        .unwrap();
    s.tick_for_test(&lib).unwrap();
    require(
        s.property_for_test("playlist-count") == 1 && !s.snapshot().unwrap().gapless,
        "gapless off queues nothing",
    );
    s.stop().unwrap();
}
#[test]
#[ignore = "Explicit Windows audio integration; run scripts/generate-m2-fixtures.ps1 first"]
fn native_m2_generated_audio_and_state() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let fixture = repo.join(".local/m2-fixtures");
    let profile = repo
        .join(".local/profiles")
        .join(format!("m2-native-{}", library::now()));
    let _profile_lock = crate::profile::Profile::open(profile.clone()).unwrap();
    let lib = library::Library::new(&profile).unwrap();
    let root = profile.join("generated/Formats");
    fs::create_dir_all(&root).unwrap();
    let formats = ["mp3", "flac", "m4a", "ogg", "opus", "wav", "ape", "aac"];
    for ext in formats {
        fs::copy(
            fixture.join(format!("tone.{ext}")),
            root.join(format!("tone.{ext}")),
        )
        .unwrap();
    }
    for name in ["boundary-44100.wav", "boundary-48000.wav"] {
        fs::copy(fixture.join(name), root.join(name)).unwrap();
    }
    fs::write(root.join("broken.wav"), b"invalid generated audio").unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    lib.scan(Some(root_id)).unwrap();
    let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
    let mut s = Session::new(binary.clone());
    let ids = query::resolve(&lib, &query::Request::default()).unwrap();
    let mut results = vec![];
    for ext in formats {
        let id = ids
            .iter()
            .copied()
            .find(|id| query::track(&lib, *id).unwrap().relative == format!("tone.{ext}"))
            .unwrap();
        let path = root.join(format!("tone.{ext}"));
        let before = hash(&path);
        let snap = s
            .play(&lib, &query::Request::default(), false, Some(id))
            .unwrap();
        assert_eq!(
            snap.current.as_ref().map(|t| t.id),
            Some(id),
            "{ext} selection failed: {:?}",
            snap.errors
        );
        std::thread::sleep(Duration::from_millis(300));
        let snap = s.snapshot().unwrap();
        require(
            snap.player.running && !snap.player.paused && snap.player.position > 0.,
            "native playing time advances",
        );
        require(snap.player.output == "wasapi", "real WASAPI output");
        s.transport(&lib, Action::Seek { seconds: 2. }).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let seek = s.snapshot().unwrap();
        require(
            seek.player.position >= 1.8 && seek.player.position < 3.,
            "native exact seek",
        );
        results.push(json!({"format":ext,"positionAfterSeek":seek.player.position,"source":seek.player.source_params,"output":seek.player.audio_params,"sha256":before}));
        s.stop().unwrap();
        require(hash(&path) == before, "playback leaves file unchanged");
    }
    let wav = ids
        .iter()
        .copied()
        .find(|id| query::track(&lib, *id).unwrap().relative == "tone.wav")
        .unwrap();
    let original = hash(&root.join("tone.wav"));
    let mtime = fs::metadata(root.join("tone.wav"))
        .unwrap()
        .modified()
        .unwrap();
    let edits = personal::Edits {
        favorite: true,
        rating: 5,
        tags: vec!["Night set 東京".into()],
        notes: "personal searchable note".into(),
        title: Some("Virtual Café 東京".into()),
        artist: Some("Virtual artist".into()),
        album: Some("Virtual album".into()),
        album_artist: Some("Virtual album artist".into()),
        genre: Some("Virtual genre".into()),
        year: Some(2026),
        track: Some(7),
        disc: Some(2),
    };
    personal::save(&lib, wav, edits).unwrap();
    let mut search = query::Request::default();
    search.filter.search = "night set 東京".into();
    require(
        query::resolve(&lib, &search).unwrap() == vec![wav],
        "tags searchable",
    );
    lib.connect()
        .unwrap()
        .execute("UPDATE library_tracks SET mtime='' WHERE id=?", [wav])
        .unwrap();
    lib.scan(Some(root_id)).unwrap();
    let t = query::track(&lib, wav).unwrap();
    for view in [
        query::View::Tracks,
        query::View::Albums,
        query::View::Artists,
        query::View::Folders,
    ] {
        for descending in [false, true] {
            let request = query::Request {
                view,
                descending,
                ..Default::default()
            };
            let at = query::locate(&lib, request.clone(), wav).unwrap().unwrap();
            let page = query::browse(
                &lib,
                query::Request {
                    offset: at.offset,
                    ..request
                },
            )
            .unwrap();
            if view == query::View::Tracks {
                require(page.tracks.iter().any(|t| t.id == wav), "locate track page");
            } else {
                require(
                    page.groups
                        .iter()
                        .any(|g| Some(&g.key) == at.group_key.as_ref()),
                    "locate collection page",
                );
            }
        }
    }
    require(
        t.title == "Virtual Café 東京" && t.favorite && t.rating == 5 && t.disc == 2,
        "personal state survives source reparse",
    );
    let d = personal::details(&lib, wav).unwrap();
    require(d.technical["sampleRate"] == 48000, "technical details");
    require(
        hash(&root.join("tone.wav")) == original
            && fs::metadata(root.join("tone.wav"))
                .unwrap()
                .modified()
                .unwrap()
                == mtime,
        "virtual edits preserve hash and timestamp",
    );
    s.play(&lib, &query::Request::default(), true, Some(wav))
        .unwrap();
    s.play(&lib, &query::Request::default(), false, Some(wav))
        .unwrap();
    require(
        s.snapshot().unwrap().shuffled,
        "ordinary selection preserves shuffle",
    );
    s.transport(&lib, Action::Shuffle { enabled: false })
        .unwrap();
    s.transport(&lib, Action::Volume { value: 23. }).unwrap();
    s.transport(
        &lib,
        Action::Repeat {
            mode: crate::session::Repeat::All,
        },
    )
    .unwrap();
    s.transport(
        &lib,
        Action::Gain {
            mode: crate::session::Gain::Album,
        },
    )
    .unwrap();
    s.transport(&lib, Action::Follow { enabled: true }).unwrap();
    s.transport(&lib, Action::Seek { seconds: 2. }).unwrap();
    s.transport(&lib, Action::Pause {}).unwrap();
    s.persist(&lib).unwrap();
    s.stop().unwrap();
    let mut restored = Session::new(binary.clone());
    restored.restore(&lib).unwrap();
    let snap = restored.snapshot().unwrap();
    require(
        !snap.player.running
            && snap.player.paused
            && snap.player.position >= 1.8
            && snap.volume == 23.
            && snap.follow
            && snap.selection_count == ids.len(),
        "restore is paused with queue, position, volume and modes",
    );
    restored.transport(&lib, Action::Play {}).unwrap();
    require(
        restored.snapshot().unwrap().player.position >= 1.8,
        "restored native seek",
    );
    let mut snap = restored.transport(&lib, Action::Pause {}).unwrap();
    let pos = snap.player.position;
    let local = snap.current.unwrap().id;
    let preview = ids
        .iter()
        .copied()
        .find(|id| *id != local && query::track(&lib, *id).unwrap().relative == "tone.flac")
        .unwrap();
    let pid = snap.player.pid;
    snap = restored
        .transport(&lib, Action::Preview { id: preview })
        .unwrap();
    require(
        snap.preview && snap.player.pid == pid,
        "preview reuses single engine",
    );
    snap = restored.transport(&lib, Action::Return {}).unwrap();
    require(
        !snap.preview
            && snap.player.paused
            && snap.current.unwrap().id == local
            && (snap.player.position - pos).abs() < 0.3,
        "preview returns local paused position",
    );
    let q = restored.queue(&lib, None).unwrap();
    restored
        .edit_queue(&lib, q.revision, QueueAction::Move { from: 0, to: 1 })
        .unwrap();
    require(
        restored
            .edit_queue(&lib, q.revision, QueueAction::Remove { position: 0 })
            .is_err(),
        "stale queue edit rejected",
    );
    let q = restored.queue(&lib, None).unwrap();
    restored
        .edit_queue(&lib, q.revision, QueueAction::ClearUpcoming {})
        .unwrap();
    require(restored.ids.len() == restored.index + 1, "clear upcoming");
    restored.enqueue_track(&lib, wav).unwrap();
    let devices = restored.devices().unwrap();
    require(
        devices.as_array().is_some_and(|v| !v.is_empty()),
        "real device enumeration",
    );
    require(
        restored
            .transport(
                &lib,
                Action::Device {
                    name: "wasapi/not-a-device".into(),
                    exclusive: false,
                },
            )
            .is_err(),
        "unknown device rejected and pauses",
    );
    restored
        .transport(
            &lib,
            Action::Device {
                name: "auto".into(),
                exclusive: false,
            },
        )
        .unwrap();
    restored.transport(&lib, Action::Play {}).unwrap();
    // The production pump detects a killed sidecar, keeps queue/position, and permits retry.
    let arc = Arc::new(Mutex::new(restored));
    let stop = Arc::new(AtomicBool::new(false));
    Session::pump(arc.clone(), lib.clone(), stop.clone());
    arc.lock().unwrap().kill_engine_for_test();
    std::thread::sleep(Duration::from_millis(800));
    let mut guard = arc.lock().unwrap();
    require(
        !guard.snapshot().unwrap().player.running,
        "engine death detected without renderer",
    );
    guard.transport(&lib, Action::Play {}).unwrap();
    require(guard.snapshot().unwrap().player.running, "engine recovery");
    guard.stop().unwrap();
    drop(guard);
    stop.store(true, Ordering::Relaxed);
    // Missing and unsupported entries advance to a valid entry without replacing the queue.
    let mut recovery = Session::new(binary);
    let mut r = query::Request::default();
    r.filter.search = "tone.wav".into();
    recovery.enqueue(&lib, &r).unwrap();
    let missing = recovery.ids[0];
    fs::rename(root.join("tone.wav"), root.join("tone.wav.held")).unwrap();
    let flac = ids
        .iter()
        .copied()
        .find(|id| query::track(&lib, *id).unwrap().relative == "tone.flac")
        .unwrap();
    recovery.enqueue_track(&lib, flac).unwrap();
    let snap = recovery.transport(&lib, Action::Play {}).unwrap();
    require(
        snap.current.unwrap().id == flac && !snap.errors.is_empty(),
        "missing track skipped",
    );
    recovery.stop().unwrap();
    fs::rename(root.join("tone.wav.held"), root.join("tone.wav")).unwrap();
    let _ = missing;
    let broken = ids
        .iter()
        .copied()
        .find(|id| query::track(&lib, *id).unwrap().relative == "broken.wav")
        .unwrap();
    let mut unsupported =
        Session::new(repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe"));
    unsupported.enqueue_track(&lib, broken).unwrap();
    unsupported.enqueue_track(&lib, flac).unwrap();
    let snap = unsupported.transport(&lib, Action::Play {}).unwrap();
    require(
        snap.current.unwrap().id == flac && !snap.errors.is_empty(),
        "unsupported track skipped",
    );
    unsupported.stop().unwrap();
    let mut boundary =
        Session::new(repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe"));
    let mut br = query::Request::default();
    br.filter.search = "boundary-".into();
    boundary.play(&lib, &br, false, None).unwrap();
    let first = boundary.snapshot().unwrap().current.unwrap().id;
    let source_before = boundary.snapshot().unwrap().player.source_params;
    boundary
        .transport(&lib, Action::Seek { seconds: 1.8 })
        .unwrap();
    let began = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(50));
        boundary.tick_for_test(&lib).unwrap();
        if boundary.snapshot().unwrap().current.unwrap().id != first {
            break;
        }
        require(
            began.elapsed() < Duration::from_secs(3),
            "native automatic advance",
        );
    }
    let transition_ms = began.elapsed().as_secs_f64() * 1000.;
    let source_after = boundary.snapshot().unwrap().player.source_params;
    let output_after = boundary.snapshot().unwrap().player.audio_params;
    require(
        source_before["samplerate"] == 44100 && source_after["samplerate"] == 48000,
        "mixed-rate decoding",
    );
    boundary
        .transport(
            &lib,
            Action::Repeat {
                mode: crate::session::Repeat::One,
            },
        )
        .unwrap();
    let repeated = boundary.snapshot().unwrap().current.unwrap().id;
    boundary
        .transport(&lib, Action::Seek { seconds: 1.8 })
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    boundary.tick_for_test(&lib).unwrap();
    require(
        boundary.snapshot().unwrap().current.unwrap().id == repeated
            && boundary.snapshot().unwrap().player.position < 1.,
        "repeat one",
    );
    boundary
        .transport(
            &lib,
            Action::Repeat {
                mode: crate::session::Repeat::All,
            },
        )
        .unwrap();
    boundary
        .transport(&lib, Action::Seek { seconds: 1.8 })
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    boundary.tick_for_test(&lib).unwrap();
    require(
        boundary.snapshot().unwrap().current.unwrap().id == first,
        "repeat all wraps",
    );
    boundary.transport(&lib, Action::Next {}).unwrap();
    boundary
        .transport(
            &lib,
            Action::Repeat {
                mode: crate::session::Repeat::Off,
            },
        )
        .unwrap();
    boundary
        .transport(&lib, Action::Seek { seconds: 1.8 })
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    boundary.tick_for_test(&lib).unwrap();
    require(
        boundary.snapshot().unwrap().player.paused,
        "repeat off ends paused",
    );
    boundary.transport(&lib, Action::Previous {}).unwrap();
    boundary
        .transport(&lib, Action::Volume { value: 19. })
        .unwrap();
    require(boundary.property_for_test("volume") == 19., "native volume");
    boundary
        .transport(
            &lib,
            Action::Gain {
                mode: crate::session::Gain::Track,
            },
        )
        .unwrap();
    require(
        boundary.property_for_test("replaygain") == "track",
        "native ReplayGain track",
    );
    boundary
        .transport(
            &lib,
            Action::Gain {
                mode: crate::session::Gain::Album,
            },
        )
        .unwrap();
    require(
        boundary.property_for_test("replaygain") == "album",
        "native ReplayGain album",
    );
    boundary
        .transport(
            &lib,
            Action::Gain {
                mode: crate::session::Gain::Off,
            },
        )
        .unwrap();
    require(
        matches!(
            boundary.property_for_test("replaygain"),
            serde_json::Value::Bool(false)
        ) || boundary.property_for_test("replaygain") == "no",
        "native ReplayGain off",
    );
    boundary.enqueue_track(&lib, flac).unwrap();
    let q = boundary.queue(&lib, None).unwrap();
    boundary
        .edit_queue(&lib, q.revision, QueueAction::Jump { position: 2 })
        .unwrap();
    let exclusive_result = boundary.transport(
        &lib,
        Action::Device {
            name: "auto".into(),
            exclusive: true,
        },
    );
    let _ = boundary.transport(&lib, Action::Play {});
    std::thread::sleep(Duration::from_millis(350));
    let exclusive_snapshot=boundary.snapshot().ok().map(|s|json!({"output":s.player.output,"requested":s.player.exclusive_requested,"params":s.player.audio_params}));
    let exclusive_accepted = exclusive_result.is_ok();
    boundary
        .transport(
            &lib,
            Action::Device {
                name: "auto".into(),
                exclusive: false,
            },
        )
        .unwrap();
    boundary.transport(&lib, Action::Play {}).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    require(
        boundary.snapshot().unwrap().player.output == "wasapi"
            && boundary.snapshot().unwrap().player.position > 0.,
        "shared output recovers after exclusive request",
    );
    boundary.stop().unwrap();
    let audio_investigation = json!({"mixedRateSourceBefore":source_before,"mixedRateSourceAfter":source_after,"mixedRateOutputAfter":output_after,"seekNearEndToNextLoadedMs":transition_ms,"exclusiveOptionAccepted":exclusive_accepted,"exclusiveSnapshot":exclusive_snapshot,"repeatOffOneAll":true,"volumeAndReplayGainOptions":true,"gapless":"Not claimed: queue dispatch follows EOF polling (production 200ms), not a preloaded native mpv playlist; no waveform capture."});
    let report = json!({"milestone":"M2","passed":true,"profile":library::display_path(&profile),"formats":results,"personalPersistenceAndReadOnly":true,"queueAndPausedRestore":true,"previewSingleEngineReturn":true,"nativePumpEngineRecovery":true,"missingAndUnsupportedSkip":true,"devices":devices,"audioInvestigation":audio_investigation,"qualification":"Actual Windows WASAPI decoding/time/seek. No loopback waveform capture, exclusive hardware attestation or gapless claim. UI and actual application restart checked separately.","completed":library::now()});
    fs::write(
        profile.join("m2-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("M2_REPORT={}", profile.join("m2-report.json").display());
    let _ = Instant::now();
}
