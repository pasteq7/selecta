use super::*;
#[test]
fn hotkeys_mute_retains_volume_and_restores_saved_state() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/mute-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    s.transport(&lib, Action::Volume { value: 63. }).unwrap();
    let muted = s.transport(&lib, Action::Mute {}).unwrap();
    assert!(muted.muted);
    assert_eq!(muted.volume, 63.);
    let mut restored = Session::new(PathBuf::from("unused-generated-test-player"));
    restored.restore(&lib).unwrap();
    assert!(restored.snapshot().unwrap().muted);
    let unmuted = restored.transport(&lib, Action::Mute {}).unwrap();
    assert!(!unmuted.muted);
    assert_eq!(unmuted.volume, 63.);
    restored.transport(&lib, Action::Mute {}).unwrap();
    let changed = restored
        .transport(&lib, Action::Volume { value: 68. })
        .unwrap();
    assert!(!changed.muted);
    assert_eq!(changed.volume, 68.);
    let mut old = serde_json::to_value(Saved::default()).unwrap();
    old.as_object_mut().unwrap().remove("muted");
    assert!(!serde_json::from_value::<Saved>(old).unwrap().muted);
}
#[test]
fn shuffle_off_continues_after_the_playing_track() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/shuffle-off-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    s.settings.natural = vec![1, 2, 3, 4, 5, 6];
    s.ids = vec![2, 4, 6, 1, 5, 3];
    s.index = 1;
    s.settings.shuffled = true;
    s.transport(&lib, Action::Shuffle { enabled: false })
        .unwrap();
    assert_eq!(s.ids, vec![2, 4, 5, 6, 1, 3]);
}
#[test]
fn liked_only_is_saved_refused_without_likes_and_steps_wrap() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/liked-only-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    assert!(
        s.transport(&lib, Action::LikedOnly { enabled: true })
            .unwrap()
            .liked_only
    );
    let mut restored = Session::new(PathBuf::from("unused-generated-test-player"));
    restored.restore(&lib).unwrap();
    assert!(restored.snapshot().unwrap().liked_only);
    restored
        .transport(&lib, Action::LikedOnly { enabled: false })
        .unwrap();
    restored.ids = vec![9001, 9002];
    assert!(restored
        .transport(&lib, Action::LikedOnly { enabled: true })
        .is_err());
    assert!(!restored.settings.liked_only);
    restored.settings.manual = vec![9002];
    restored.settings.liked_only = true;
    assert!(restored.allowed(&lib).unwrap().unwrap().contains(&9002));
    assert_eq!(restored.step(1, 1), None);
    restored.settings.repeat = Repeat::All;
    assert_eq!(restored.step(1, 1), Some(0));
    assert_eq!(restored.step(0, -1), Some(1));
    // Without a picked track an unliked selection is refused; a picked unliked track is not.
    let refused = restored.play_ids(&lib, vec![9001], false, None);
    assert!(refused.is_err_and(|e| e.message().contains("No liked tracks")));
    let picked = restored.play_ids(&lib, vec![9001], false, Some(9001));
    assert!(picked.is_err_and(|e| !e.message().contains("No liked tracks")));
    assert_eq!(restored.ids, vec![9001]);
}
#[test]
fn checkpoint_contention_and_storage_failure_are_not_audio_failures() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "checkpoint-{}-{}",
            std::process::id(),
            library::now()
        ));
    let lib = library::Library::new(&profile).unwrap();
    let mut session = Session::new(PathBuf::from("unused-generated-test-player"));
    session.ids = vec![123];
    let db = lib.connect().unwrap();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    session.last_save = Instant::now() - Duration::from_secs(4);
    let started = Instant::now();
    session.tick(&lib).unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
    assert!(session.errors.is_empty());
    assert_eq!(session.ids, vec![123]);
    db.execute_batch("COMMIT").unwrap();
    session.last_save = Instant::now() - Duration::from_secs(4);
    session.tick(&lib).unwrap();
    let saved: String = db
        .query_row("SELECT json FROM playback_state WHERE id=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&saved).unwrap()["ids"],
        serde_json::json!([123])
    );
    db.execute_batch("DROP TABLE playback_state").unwrap();
    session.last_save = Instant::now() - Duration::from_secs(4);
    session.tick(&lib).unwrap();
    assert!(session.errors.last().unwrap().contains("music continues"));
    assert_eq!(session.ids, vec![123]);
}
