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
fn queue_lists_only_what_liked_only_plays_and_shuffle_starts_at_the_pick() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/queue-liked-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let db = lib.connect().unwrap();
    db.execute_batch(
        "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
         INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
    )
    .unwrap();
    // Every third track is liked: 3, 6, ... 180.
    for id in 1..=180 {
        db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,favorite) VALUES(?1,1,1,?2,?2,'',0,'','','t','a','b','a','g','wav','ok','k','','t','a','b','g','t',1,?3)", rusqlite::params![id, format!("{id}.wav"), i64::from(id % 3 == 0)]).unwrap();
    }
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    s.ids = (1..=180).collect();
    s.settings.natural = s.ids.clone();
    // Track 4 plays though unliked, and 8 was queued by hand.
    s.index = 3;
    s.settings.manual = vec![8];
    let all = s.queue(&lib, None).unwrap();
    assert_eq!((all.total, all.index, all.rows.len()), (180, 3, 50));
    let on = s
        .transport(&lib, Action::LikedOnly { enabled: true })
        .unwrap();
    assert_ne!(on.selection_id, all.revision);
    let page = s.queue(&lib, None).unwrap();
    assert_eq!((page.total, page.index, page.playing), (62, 1, 3));
    let ids = |page: &QueuePage| page.rows.iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids(&page)[..5], [3, 4, 6, 8, 9]);
    // The rows after the playing one are the tracks Next reaches, in that order.
    let allowed = s.allowed(&lib).unwrap();
    for row in &page.rows[2..] {
        s.index = s.target(&allowed, 1).unwrap();
        assert_eq!(s.index, row.position);
    }
    // The playing track's page opens by itself, and a page past the end gives the last one.
    s.index = 179;
    let last = s.queue(&lib, None).unwrap();
    assert_eq!((last.offset, last.index, last.rows.len()), (50, 60, 11));
    assert_eq!(s.queue(&lib, Some(150)).unwrap().offset, 50);
    // Moving a row down passes the next row shown, not a hidden track.
    s.index = 3;
    let page = s.queue(&lib, None).unwrap();
    let row = &page.rows[2];
    let (from, to) = (row.position, row.below.unwrap());
    s.edit_queue(&lib, page.revision, QueueAction::Move { from, to })
        .unwrap();
    assert_eq!(ids(&s.queue(&lib, None).unwrap())[..5], [3, 4, 8, 6, 9]);
    // Shuffling from a picked track puts it first, so no other track is left behind it.
    let _ = s.play_ids(&lib, (1..=180).collect(), true, Some(90));
    assert_eq!(s.ids[0], 90);
    s.index = 0;
    let page = s.queue(&lib, None).unwrap();
    assert_eq!((page.total, page.index, page.rows[0].id), (60, 0, 90));
    assert!(page.rows.iter().all(|r| r.id % 3 == 0));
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
#[test]
fn neighbour_art_is_what_previous_and_next_would_play() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/neighbour-art-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let db = lib.connect().unwrap();
    db.execute_batch(
        "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
         INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
    )
    .unwrap();
    // Only track 3 is liked; track 4 has no artwork.
    for id in 1..=4 {
        let art = (id != 4).then(|| format!("art{id}"));
        db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,favorite,art_key) VALUES(?1,1,1,?2,?2,'',0,'','','t','a','b','a','g','wav','ok','k','','t','a','b','g','t',1,?3,?4)", rusqlite::params![id, format!("{id}.wav"), i64::from(id == 3), art]).unwrap();
    }
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    assert_eq!(s.neighbour_art(&lib).unwrap(), [None, None]);
    s.ids = vec![1, 2, 3, 4];
    s.settings.natural = s.ids.clone();
    s.index = 0;
    let art = |s: &Session| {
        s.neighbour_art(&lib)
            .unwrap()
            .map(|k| k.unwrap_or_default())
    };
    assert_eq!(art(&s), ["", "art2"]);
    // Repeat all wraps Previous round to track 4, which has no artwork.
    s.settings.repeat = Repeat::All;
    assert_eq!(art(&s), ["", "art2"]);
    s.index = 1;
    assert_eq!(art(&s), ["art1", "art3"]);
    // Liked only skips to the liked track both ways, wrapping with Repeat all.
    s.settings.liked_only = true;
    assert_eq!(art(&s), ["art3", "art3"]);
}
#[test]
fn a_pick_from_the_shuffled_list_keeps_the_shuffle() {
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    let mut pick = |shuffled: bool, list: &[i64], id: i64| {
        s.ids = vec![4, 1, 3, 2, 5];
        s.index = 1;
        s.settings.shuffled = shuffled;
        let kept = s.pick_from_shuffle(list, id);
        (kept, s.ids.clone(), s.index)
    };
    // The same tracks in another order: the pick plays now, from wherever it was.
    let list = [1, 2, 3, 4, 5];
    assert_eq!(pick(true, &list, 2), (true, vec![4, 1, 2, 3, 5], 2));
    assert_eq!(pick(true, &list, 4), (true, vec![1, 4, 3, 2, 5], 1));
    assert_eq!(pick(true, &list, 1), (true, vec![4, 1, 3, 2, 5], 1));
    // In order, another list, or a track outside it: a new queue.
    assert!(!pick(false, &list, 2).0);
    assert!(!pick(true, &[1, 2, 3, 4, 6], 2).0);
    assert!(!pick(true, &[1, 2, 3, 4], 2).0);
    assert!(!pick(true, &list, 9).0);
}
#[test]
fn a_pick_from_the_playing_album_keeps_the_queue() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../.local/tests/album-pick-{}-{}",
        std::process::id(),
        library::now()
    ));
    let lib = library::Library::new(&profile).unwrap();
    let db = lib.connect().unwrap();
    db.execute_batch(
        "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
         INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
    )
    .unwrap();
    // Album k1 holds tracks 1-4, k2 holds 5-8; only 8 is liked.
    for id in 1..=8 {
        let album = if id <= 4 { "k1" } else { "k2" };
        db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,track,favorite) VALUES(?1,1,1,?2,?2,'',0,'','','t','a',?3,'a','g','wav','ok',?3,'','t','a',?3,'g','t',1,?1,?4)", rusqlite::params![id, format!("{id}.wav"), album, i64::from(id == 8)]).unwrap();
    }
    let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
    let mut pick = |ids: &[i64], index: usize, shuffled: bool, id: i64| {
        s.ids = ids.to_vec();
        s.settings.natural = ids.to_vec();
        s.index = index;
        s.settings.shuffled = shuffled;
        let kept = s.pick_from_album(&lib, "k1", id).unwrap();
        (kept, s.ids.clone(), s.index)
    };
    // Shuffled: the pick plays now and the rest follows, from wherever it was in the queue.
    let queue = [5, 3, 1, 6, 2, 7];
    assert_eq!(
        pick(&queue, 2, true, 2),
        (true, vec![5, 3, 1, 2, 6, 7], 3),
        "still to come"
    );
    assert_eq!(
        pick(&queue, 2, true, 3),
        (true, vec![5, 1, 3, 6, 2, 7], 2),
        "already played"
    );
    assert_eq!(
        pick(&queue, 2, true, 4),
        (true, vec![5, 3, 1, 4, 6, 2, 7], 3),
        "not in the queue"
    );
    assert_eq!(pick(&queue, 2, true, 1), (true, queue.to_vec(), 2));
    // In order: within the album it goes to the track; across other music the pick moves.
    let library = [1, 2, 3, 4, 5, 6];
    assert_eq!(pick(&library, 1, false, 4), (true, library.to_vec(), 3));
    assert_eq!(pick(&library, 2, false, 1), (true, library.to_vec(), 0));
    assert_eq!(
        pick(&[1, 5, 3, 6], 0, false, 3),
        (true, vec![1, 3, 5, 6], 1)
    );
    // The album alone, shuffled: the pick plays now and the shuffle is kept.
    assert_eq!(pick(&[4, 2, 3, 1], 0, true, 3), (true, vec![4, 3, 2, 1], 1));
    // A new queue when another album plays, or nothing else is still to come.
    assert!(!pick(&queue, 0, true, 2).0);
    assert!(!pick(&[1, 2, 3, 4], 0, false, 3).0);
    assert!(!pick(&[5, 6, 1], 2, true, 3).0);
    assert!(!pick(&[], 0, true, 3).0);
    // Repeat all comes round to the rest; Liked only counts just what it will play.
    s.settings.repeat = Repeat::All;
    s.ids = vec![5, 6, 1];
    s.index = 2;
    assert!(s.pick_from_album(&lib, "k1", 3).unwrap());
    s.settings.liked_only = true;
    s.ids = vec![5, 6, 1];
    s.index = 2;
    assert!(!s.pick_from_album(&lib, "k1", 3).unwrap());
    s.ids.push(8);
    assert!(s.pick_from_album(&lib, "k1", 3).unwrap());
    assert_eq!((s.ids.clone(), s.index), (vec![5, 6, 1, 3, 8], 3));
}
