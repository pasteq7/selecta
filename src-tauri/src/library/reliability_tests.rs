use super::query::{self, Filter, Request, Sort, View};
use super::*;
use std::fs;
#[test]
fn album_grouping_subtitled_discs_volumes_and_source_disc_recovery() {
    for name in [
        "Disc 2 - Blazing Stars",
        "Disk 2: Chapter",
        "CD2 Chapter",
        "Volume 2",
        "Vol. 02 - Score",
        "Disc 2 of 4 - Chapter",
        "Disc 2 Of Stars",
    ] {
        assert_eq!(
            scan::edition_folder(&format!("Release/{name}")),
            "Release",
            "{name}"
        );
        assert_eq!(scan::folder_disc_number(name), Some(2));
    }
    assert_eq!(
        scan::edition_folder("Release/Evolution 2"),
        "Release/Evolution 2"
    );
    assert_eq!(scan::folder_disc_number("Disc Two"), Some(2));
    assert_eq!(scan::edition_folder("Release/CD Two"), "Release");
    assert_eq!(
        scan::edition_folder("Release/Disc Ones"),
        "Release/Disc Ones"
    );
    for bonus in ["Bonus", "Bonus Tracks", "Bonus CD 2", "bonus_disc (FLAC)"] {
        assert_eq!(
            scan::edition_folder(&format!("Release/{bonus}")),
            "Release",
            "{bonus}"
        );
    }
    assert_eq!(scan::edition_folder("Bonus"), "Bonus");
    assert_eq!(
        scan::edition_folder("Release/Bonus Round"),
        "Release/Bonus Round"
    );
    for tagged in [
        "Album (Bonus Tracks)",
        "Album [Bonus Disc]",
        "Album - Bonus",
        "Album (Bonus Track Version)",
        "Album, Disc 2",
        "Album: CD 1",
        "Album - Disc One",
        "Album (Disc 2: Live at Home)",
        "Album [CD 2] (Bonus Tracks)",
    ] {
        assert_eq!(scan::album_title(tagged), "Album", "{tagged}");
    }
    assert_eq!(scan::album_title("Bonus"), "Bonus");
    assert_eq!(
        scan::album_title("Album (Bonus Round)"),
        "Album (Bonus Round)"
    );
    assert_eq!(
        scan::album_title("Star Wars: Episode IV"),
        "Star Wars: Episode IV"
    );
    assert_eq!(scan::album_title("Album - Volume 2"), "Album - Volume 2");
    assert_eq!(
        scan::album_title("Album - Disc 2 - Deluxe"),
        "Album - Disc 2 - Deluxe"
    );
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "subtitled-volumes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    let mut originals = Vec::new();
    for (release, title, folders, counts) in [
        (
            "Shimmering Voyage",
            "Genshin Impact - The Shimmering Voyage",
            vec![
                "Disc 1 - Fairytale of the Isles",
                "Disc 2 - Blazing Stars",
                "Disc 3 - Roar of the Formidable",
                "Disc 4 - A Stranger's Sojourn",
            ],
            vec![15, 23, 6, 24],
        ),
        (
            "GTA V",
            "Grand Theft Auto V",
            vec!["Volume 1", "Volume 2", "Volume 3"],
            vec![18, 22, 19],
        ),
    ] {
        for (at, folder) in folders.iter().enumerate() {
            let disc = at as u32 + 1;
            for track in 1..=counts[at] {
                let path = root
                    .join(release)
                    .join(folder)
                    .join(format!("{track:02}.wav"));
                fixtures::create_wav(&path, 0.02).unwrap();
                fixtures::tag(
                    &path,
                    fixtures::Tags {
                        title: "Generated track",
                        artist: if track % 2 == 0 {
                            "Performer A"
                        } else {
                            "Performer B"
                        },
                        album: title,
                        genre: "Soundtrack",
                        year: 2021,
                        track,
                        disc: if release == "GTA V" && track > 1 {
                            3
                        } else {
                            disc
                        },
                        edition: "",
                        picture: None,
                    },
                )
                .unwrap();
                originals.push((path.clone(), fs::read(path).unwrap()));
            }
        }
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let albums = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(albums.total, 2);
    let gta = albums
        .groups
        .iter()
        .find(|g| g.label == "Grand Theft Auto V")
        .unwrap();
    let voyage = albums
        .groups
        .iter()
        .find(|g| g.label.contains("Shimmering"))
        .unwrap();
    assert_eq!((gta.count, voyage.count), (59, 68));
    let request = |key: String| Request {
        filter: Filter {
            group: Some(query::GroupFilter::Album { key }),
            ..Default::default()
        },
        ..Default::default()
    };
    let gta_page = query::browse(&lib, request(gta.key.clone())).unwrap();
    let voyage_page = query::browse(&lib, request(voyage.key.clone())).unwrap();
    assert_eq!(
        gta_page
            .disc_layout
            .iter()
            .map(|d| (d.disc, d.offset, d.count))
            .collect::<Vec<_>>(),
        vec![(1, 0, 18), (2, 18, 22), (3, 40, 19)]
    );
    assert_eq!(
        voyage_page
            .disc_layout
            .iter()
            .map(|d| (d.disc, d.offset, d.count))
            .collect::<Vec<_>>(),
        vec![(1, 0, 15), (2, 15, 23), (3, 38, 6), (4, 44, 24)]
    );
    let track = gta_page
        .tracks
        .iter()
        .find(|t| t.disc == 1 && t.track == 2)
        .unwrap();
    let id = track.id;
    let details = personal::details(&lib, id).unwrap();
    assert_eq!(details.source["disc"], 3);
    assert_eq!(details.track.disc, 1);
    personal::save(
        &lib,
        id,
        personal::Edits {
            disc: Some(8),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(query::track(&lib, id).unwrap().disc, 8);
    collection::grouping(&lib, true).unwrap();
    assert_eq!(
        query::track(&lib, id).unwrap().disc,
        8,
        "Explicit virtual disc edits take priority"
    );
    personal::save(&lib, id, Default::default()).unwrap();
    assert_eq!(
        query::track(&lib, id).unwrap().disc,
        3,
        "Strict grouping restores the original tag value"
    );
    collection::grouping(&lib, false).unwrap();
    let ids = query::resolve(&lib, &request(gta.key.clone())).unwrap();
    let db = lib.connect().unwrap();
    db.execute("UPDATE library_tracks SET album_key=json_array(root_id,folder_key,album_artist,album,year,edition),disc=(SELECT json_extract(json,'$.disc') FROM source_metadata WHERE track_id=library_tracks.id)",[]).unwrap();
    db.execute(
        "UPDATE library_meta SET value=3 WHERE key='album_grouping_version'",
        [],
    )
    .unwrap();
    drop(db);
    drop(lib);
    let reopened = Library::new(&profile).unwrap();
    let albums = query::browse(
        &reopened,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(albums.total, 2);
    assert_eq!(query::track(&reopened, id).unwrap().disc, 1);
    let gta = albums
        .groups
        .iter()
        .find(|g| g.label == "Grand Theft Auto V")
        .unwrap();
    assert_eq!(
        ids,
        query::resolve(&reopened, &request(gta.key.clone())).unwrap()
    );
    assert_eq!(personal::details(&reopened, id).unwrap().source["disc"], 3);
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn album_grouping_box_set_per_disc_catalog_numbers() {
    assert_eq!(
        scan::folder_disc_number("CD 2 [TOCP-71345; TOCP-71359]"),
        Some(2)
    );
    assert_eq!(
        scan::edition_folder("Release [JP]/CD 1 [CAT-001]"),
        "Release [JP]"
    );
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "box-set-catalog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    for (disc, folder, edition, count) in [
        (1, "CD 1 [CAT-001; CAT-101]", "CAT-001", 3),
        (2, "CD 2 [CAT-002; CAT-102]", "CAT-002", 4),
    ] {
        for track in 1..=count {
            let path = root
                .join("Band/1997 - Release [JP - CAT-001~02]")
                .join(folder)
                .join(format!("{track:02}.wav"));
            fixtures::create_wav(&path, 0.02).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title: "Generated track",
                    artist: "Band",
                    album: "Release",
                    genre: "Rock",
                    year: 1997,
                    track,
                    disc,
                    edition,
                    picture: None,
                },
            )
            .unwrap();
        }
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let albums = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(albums.total, 1);
    let page = query::browse(
        &lib,
        Request {
            filter: Filter {
                group: Some(query::GroupFilter::Album {
                    key: albums.groups[0].key.clone(),
                }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        page.disc_layout
            .iter()
            .map(|d| (d.disc, d.offset, d.count))
            .collect::<Vec<_>>(),
        vec![(1, 0, 3), (2, 3, 4)]
    );
    collection::grouping(&lib, true).unwrap();
    let strict = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        strict.total, 2,
        "Strict grouping keeps catalog numbers apart"
    );
}

#[test]
fn album_metadata_complete_atomic_virtual_edits() {
    use personal::{album_details, save_album, AlbumPatch, Edits};
    use serde_json::json;
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "album-metadata-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/music");
    let mut originals = Vec::new();
    for index in 0..56 {
        let path = root
            .join(if index == 55 {
                "Other edition"
            } else {
                "Release"
            })
            .join(format!("{index:02}.wav"));
        fixtures::create_wav(&path, 0.01).unwrap();
        fixtures::tag(
            &path,
            fixtures::Tags {
                title: "Generated track",
                artist: "Generated artist",
                album: "Generated album",
                genre: if index % 2 == 0 { "Jazz" } else { "Ambient" },
                year: 2000,
                track: index + 1,
                disc: 1,
                edition: "",
                picture: None,
            },
        )
        .unwrap();
        originals.push((path.clone(), fs::read(path).unwrap()));
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let albums = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    let key = &albums.groups.iter().find(|g| g.count == 55).unwrap().key;
    let tracks = query::browse(
        &lib,
        Request {
            filter: Filter {
                group: Some(query::GroupFilter::Album { key: key.clone() }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    let id = tracks.tracks[0].id;
    personal::save(
        &lib,
        id,
        Edits {
            favorite: true,
            rating: 4,
            notes: "Keep notes".into(),
            tags: vec!["Keep tag".into()],
            title: Some("Keep title".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let summary = album_details(&lib, key).unwrap();
    assert_eq!(summary["count"], 55);
    assert_eq!(summary["fields"]["genre"]["mixed"], true);
    let revision = summary["revision"].as_i64().unwrap();
    let review: personal::AlbumReview = serde_json::from_value(summary["review"].clone()).unwrap();
    let current_review = |lib: &Library, key: &str| {
        serde_json::from_value::<personal::AlbumReview>(
            album_details(lib, key).unwrap()["review"].clone(),
        )
        .unwrap()
    };
    let patch = |v| serde_json::from_value::<AlbumPatch>(v).unwrap();
    assert!(save_album(
        &lib,
        key,
        review.clone(),
        patch(json!({"genre":{"value":"Bad\nvalue"}}))
    )
    .is_err());
    assert!(save_album(
        &lib,
        key,
        review.clone(),
        patch(json!({"year":{"value":10000}}))
    )
    .is_err());
    assert!(save_album(&lib, key, review.clone(), AlbumPatch::default()).is_err());
    assert!(save_album(
        &lib,
        "missing",
        review.clone(),
        patch(json!({"genre":{"value":"Electronic"}}))
    )
    .is_err());
    assert_eq!(lib.revision().unwrap(), revision);
    let latest = personal::details(&lib, id).unwrap();
    personal::save(
        &lib,
        id,
        Edits {
            notes: "Concurrent notes".into(),
            ..latest.edits
        },
    )
    .unwrap();
    collection::like(&lib, id, true).unwrap();
    // A quick rating keeps the like and notes already saved, and refuses more than five stars.
    collection::rate(&lib, id, 4).unwrap();
    assert!(collection::rate(&lib, id, 6).is_err());
    let rated = personal::details(&lib, id).unwrap().edits;
    assert_eq!(
        (rated.rating, rated.favorite, rated.notes.as_str()),
        (4, true, "Concurrent notes")
    );
    assert_eq!(query::track(&lib, id).unwrap().rating, 4);
    let background = lib.connect().unwrap();
    background
        .execute(
            "UPDATE library_tracks SET art_key='generated-background-art' WHERE id=?",
            [id],
        )
        .unwrap();
    background
        .execute(
            "UPDATE library_meta SET value=value+1 WHERE key='revision'",
            [],
        )
        .unwrap();
    drop(background);
    assert!(lib.revision().unwrap() > revision);

    assert_eq!(
        save_album(
            &lib,
            key,
            review.clone(),
            patch(json!({"genre":{"value":"Electronic"}}))
        )
        .unwrap()["count"],
        55
    );
    let db = lib.connect().unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM library_tracks WHERE genre='Electronic'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        55
    );
    let preserved = personal::details(&lib, id).unwrap();
    assert!(preserved.edits.favorite);
    assert_eq!(preserved.edits.rating, 4);
    assert_eq!(preserved.edits.notes, "Concurrent notes");
    assert_eq!(preserved.edits.tags, vec!["Keep tag"]);
    assert_eq!(preserved.track.title, "Keep title");
    assert!(save_album(
        &lib,
        key,
        review.clone(),
        patch(json!({"genre":{"value":"Stale"}}))
    )
    .is_err());
    let changed = query::browse(
        &lib,
        Request {
            filter: Filter {
                search: "Electronic".into(),
                genre: Some("Electronic".into()),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(changed.total, 55);
    let reviewed = current_review(&lib, key);
    save_album(
        &lib,
        key,
        current_review(&lib, key),
        patch(json!({"year":{"value":2001}})),
    )
    .unwrap();
    save_album(
        &lib,
        key,
        reviewed,
        patch(json!({"genre":{"value":"Electronic"}})),
    )
    .unwrap();
    // Membership changes require a fresh review, even if metadata is identical.
    let reviewed = current_review(&lib, key);
    let member = tracks.tracks[1].id;
    let membership_db = lib.connect().unwrap();
    membership_db
        .execute("UPDATE library_tracks SET removed=1 WHERE id=?", [member])
        .unwrap();
    assert!(save_album(
        &lib,
        key,
        reviewed,
        patch(json!({"genre":{"value":"Wrong membership"}}))
    )
    .is_err());
    membership_db
        .execute("UPDATE library_tracks SET removed=0 WHERE id=?", [member])
        .unwrap();
    drop(membership_db);
    // Rename/year/album artist affect grouping atomically; per-track identity stays intact.
    save_album(&lib,key,current_review(&lib,key),patch(json!({"album":{"value":"Renamed album"},"albumArtist":{"value":"New album artist"},"year":{"value":2026}}))).unwrap();
    let renamed = query::track(&lib, id).unwrap();
    assert_eq!(renamed.album, "Renamed album");
    assert_eq!(renamed.album_artist, "New album artist");
    assert_eq!(renamed.year, Some(2026));
    assert!(album_details(&lib, key).is_err());
    let new_key = renamed.album_key;
    assert_eq!(album_details(&lib, &new_key).unwrap()["count"], 55);
    drop(db);
    drop(lib);
    let lib = Library::new(&profile).unwrap();
    assert_eq!(query::track(&lib, id).unwrap().genre, "Electronic");
    save_album(
        &lib,
        &new_key,
        current_review(&lib, &new_key),
        patch(json!({"genre":{"value":null}})),
    )
    .unwrap();
    assert_eq!(
        album_details(&lib, &new_key).unwrap()["fields"]["genre"]["mixed"],
        true
    );
    assert!(personal::details(&lib, id).unwrap().edits.genre.is_none());
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn album_grouping_decorated_four_disc_folders_rebuild_existing_index() {
    assert_eq!(
        scan::edition_folder("Edition/Release - Disc 4 (FLAC)"),
        "Edition"
    );
    assert_eq!(
        scan::edition_folder("Edition/Release - Disc 4 (Deluxe)"),
        "Edition/Release - Disc 4 (Deluxe)"
    );
    assert_eq!(
        scan::album_title("Album - Subtitle Disc 1"),
        "Album - Subtitle Disc 1"
    );
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "four-disc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Video Games/Final Fantasy");
    let album = root.join("Final Fantasy 9 Original Soundtrack [FLAC]");
    let mut originals = Vec::new();
    for (index, count) in [32, 26, 26, 26].into_iter().enumerate() {
        let disc = index as u32 + 1;
        let folder = album.join(format!(
            "Final Fantasy IX Original Soundtrack - Disc {disc} (FLAC)"
        ));
        for track in 1..=count {
            let path = folder.join(format!("{track:02}.wav"));
            fixtures::create_wav(&path, 0.02).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title: "Generated soundtrack",
                    artist: if track % 2 == 0 {
                        "Composer A"
                    } else {
                        "Composer B"
                    },
                    album: "Final Fantasy IX",
                    genre: "Soundtrack",
                    year: 2000,
                    track,
                    disc,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
            originals.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let albums = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(albums.total, 1);
    assert_eq!(albums.groups[0].count, 110);
    let key = albums.groups[0].key.clone();
    let page = query::browse(
        &lib,
        Request {
            offset: 75,
            filter: Filter {
                group: Some(query::GroupFilter::Album { key: key.clone() }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        page.disc_layout
            .iter()
            .map(|d| (d.disc, d.offset, d.count))
            .collect::<Vec<_>>(),
        vec![(1, 0, 32), (2, 32, 26), (3, 58, 26), (4, 84, 26)]
    );
    assert_eq!(page.tracks[0].disc, 3);
    assert_eq!(page.tracks.last().unwrap().disc, 4);
    let ids = query::resolve(
        &lib,
        &Request {
            filter: Filter {
                group: Some(query::GroupFilter::Album { key }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    let db = lib.connect().unwrap();
    db.execute("UPDATE library_tracks SET album_key=json_array(root_id,folder_key,artist,album,year,edition)",[]).unwrap();
    db.execute(
        "UPDATE library_meta SET value=2 WHERE key='album_grouping_version'",
        [],
    )
    .unwrap();
    drop(db);
    drop(lib);
    let reopened = Library::new(&profile).unwrap();
    let albums = query::browse(
        &reopened,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        albums.total, 1,
        "Existing cached disc-folder keys must repair without a rescan"
    );
    let restored = query::resolve(
        &reopened,
        &Request {
            filter: Filter {
                group: Some(query::GroupFilter::Album {
                    key: albums.groups[0].key.clone(),
                }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ids, restored);
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
#[test]
fn album_grouping_compilations_disc_titles_and_reopen() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "album-grouping-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    let mut originals = Vec::new();
    for (folder, album, artist, disc, edition) in [
        (
            "Compilation/CD 1 of 2",
            "Compilation (CD 1)",
            "First artist",
            1,
            "CAT-1",
        ),
        (
            "Compilation/[Disc 2]",
            "Compilation - Disc 2",
            "Second artist",
            2,
            "CAT-1",
        ),
        (
            "Compilation/Third artist",
            "Compilation",
            "Third artist",
            1,
            "CAT-1",
        ),
        (
            "Fourth artist/Compilation",
            "Compilation",
            "Fourth artist",
            1,
            "CAT-1",
        ),
        (
            "Other edition/Disc 1",
            "Compilation",
            "First artist",
            1,
            "CAT-2",
        ),
    ] {
        let path = root.join(folder).join("track.wav");
        fixtures::create_wav(&path, 0.1).unwrap();
        fixtures::tag(
            &path,
            fixtures::Tags {
                title: "Track",
                artist,
                album,
                genre: "Ambient",
                year: 2020 + disc,
                track: 1,
                disc: 0,
                edition,
                picture: None,
            },
        )
        .unwrap();
        originals.push((path.clone(), fs::read(path).unwrap()));
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let albums = query::browse(
        &lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        albums.total, 2,
        "Artists and discs must not split the release"
    );
    let compilation = albums.groups.iter().find(|g| g.count == 4).unwrap();
    assert_eq!(compilation.label, "Compilation");
    assert_eq!(compilation.artist.as_deref(), Some("Various artists"));
    let tracks = query::browse(
        &lib,
        Request {
            filter: Filter {
                group: Some(query::GroupFilter::Album {
                    key: compilation.key.clone(),
                }),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(tracks.tracks.last().unwrap().disc, 2);
    let ids = tracks.tracks.iter().map(|t| t.id).collect::<Vec<_>>();
    // Exercise derived-key upgrade without changing a single source tag.
    let db = lib.connect().unwrap();
    db.execute(
        "UPDATE library_meta SET value=1 WHERE key='album_grouping_version'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE library_tracks SET album_key=json_set(album_key,'$[2]',artist)",
        [],
    )
    .unwrap();
    drop(db);
    drop(lib);
    let reopened = Library::new(&profile).unwrap();
    assert_eq!(
        query::browse(
            &reopened,
            Request {
                view: View::Albums,
                ..Default::default()
            }
        )
        .unwrap()
        .total,
        2
    );
    for id in ids {
        assert!(query::track(&reopened, id).is_ok());
    }
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
#[test]
fn library_reliability_identity_artwork_recent_and_reopen() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "reliability-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    let audio = root.join("First/Disc 1/one.wav");
    fixtures::create_wav(&audio, 0.2).unwrap();
    let original = fs::read(&audio).unwrap();
    let added = lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let first = query::browse(&lib, Request::default()).unwrap().tracks[0].clone();
    let worker = lib.clone();
    let background = std::thread::spawn(move || {
        for _ in 0..12 {
            let _ = worker.sync_paths();
        }
    });
    for _ in 0..12 {
        collection::like(&lib, first.id, true).unwrap();
    }
    background.join().unwrap();
    let parsed = lib.status().unwrap().parsed;
    fs::rename(root.join("First"), root.join("Renamed 東京")).unwrap();
    assert!(lib.sync_paths().unwrap());
    let track = query::track(&lib, first.id).unwrap();
    assert!(track.relative.starts_with("Renamed 東京/Disc 1/"));
    assert!(track.favorite);
    assert_eq!(
        fs::read(query::playback_file(&lib, first.id).unwrap().path.clone()).unwrap(),
        original
    );
    assert_eq!(
        lib.status().unwrap().parsed,
        parsed,
        "Rename must not reparse tracks"
    );
    // A second, longer basename tests native filename recovery too.
    fs::rename(
        root.join(&track.relative),
        root.join("Renamed 東京/Disc 1/renamed.wav"),
    )
    .unwrap();
    lib.sync_paths().unwrap();
    assert!(query::track(&lib, first.id)
        .unwrap()
        .relative
        .ends_with("renamed.wav"));
    let current = root.join("Renamed 東京/Disc 1/renamed.wav");
    let held = lib.profile.join("generated/held-original.wav");
    fs::rename(&current, &held).unwrap();
    fixtures::create_wav(&current, 0.3).unwrap();
    assert!(
        query::playback_file(&lib, first.id).is_err(),
        "A replacement file must not play under a stale track ID"
    );
    fs::remove_file(&current).unwrap();
    fs::rename(&held, &current).unwrap();
    assert!(query::playback_file(&lib, first.id).is_ok());
    // Root move outside its old parent, including while this app is closed.
    let moved = lib.profile.join("generated/Other/Moved music");
    fs::create_dir_all(moved.parent().unwrap()).unwrap();
    fs::rename(&root, &moved).unwrap();
    lib.sync_paths().unwrap();
    assert!(lib.roots().unwrap()[0].path.ends_with("Moved music"));
    let second = moved.join("Latest/two.wav");
    fixtures::create_wav(&second, 0.2).unwrap();
    lib.scan(Some(added.id)).unwrap();
    let recent = query::browse(
        &lib,
        Request {
            view: View::Albums,
            sort: Sort::Added,
            descending: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(recent.groups[0].label, "Latest");
    let latest = query::browse(
        &lib,
        Request {
            sort: Sort::Added,
            descending: true,
            ..Default::default()
        },
    )
    .unwrap()
    .tracks[0]
        .clone();
    assert!(query::locate(
        &lib,
        Request {
            view: View::Albums,
            sort: Sort::Added,
            descending: true,
            ..Default::default()
        },
        latest.id
    )
    .unwrap()
    .is_some());
    let missing = query::browse(
        &lib,
        Request {
            view: View::Albums,
            filter: Filter {
                missing_artwork: true,
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(missing.total, 2);
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(1200, 1200, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 100])
    }))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let key = artwork::cache(&lib.art_dir, png.get_ref())
        .unwrap()
        .unwrap();
    let image = image::open(lib.art_dir.join(format!("{key}.jpg"))).unwrap();
    assert_eq!((image.width(), image.height()), (1024, 1024));
    let disc = moved.join("Higher cover/Disc 1/embedded.wav");
    fixtures::create_wav(&disc, 0.2).unwrap();
    fixtures::tag(
        &disc,
        fixtures::Tags {
            title: "Detailed cover",
            artist: "Fixture artist",
            album: "Higher cover",
            genre: "Test",
            year: 2026,
            track: 1,
            disc: 1,
            edition: "",
            picture: Some(fixtures::cover(9).unwrap()),
        },
    )
    .unwrap();
    fs::write(moved.join("Higher cover/cover.png"), png.get_ref()).unwrap();
    let before_art = fs::read(&disc).unwrap();
    lib.scan(None).unwrap();
    let detailed = query::browse(
        &lib,
        Request {
            filter: Filter {
                search: "Detailed cover".into(),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        detailed.tracks[0].art_key.as_deref(),
        Some(key.as_str()),
        "A high-resolution parent album cover must beat a small embedded disc thumbnail"
    );
    assert_eq!(fs::read(&disc).unwrap(), before_art);
    artwork_search::apply(&lib, &latest.album_key, &key).unwrap();
    lib.scan(None).unwrap();
    assert_eq!(
        query::track(&lib, latest.id).unwrap().art_key.as_deref(),
        Some(key.as_str())
    );
    assert_eq!(
        query::browse(
            &lib,
            Request {
                view: View::Albums,
                filter: Filter {
                    missing_artwork: true,
                    ..Default::default()
                },
                ..Default::default()
            }
        )
        .unwrap()
        .total,
        1
    );
    let closed = moved.parent().unwrap().join("Closed move");
    drop(lib);
    fs::rename(&moved, &closed).unwrap();
    fs::rename(closed.join("Renamed 東京"), closed.join("Closed album")).unwrap();
    let reopened = Library::new(&profile).unwrap();
    reopened.sync_paths().unwrap();
    assert!(reopened.roots().unwrap()[0].path.ends_with("Closed move"));
    assert!(query::track(&reopened, first.id)
        .unwrap()
        .relative
        .starts_with("Closed album/"));
    assert!(query::playback_file(&reopened, first.id).is_ok());
    assert!(query::track(&reopened, first.id).unwrap().favorite);
}
#[test]
fn prune_missing_flags_only_files_that_are_gone() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "prune-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    for file in [
        "Album A/one.wav",
        "Album A/two.wav",
        "Album A/Disc 2/three.wav",
        "Album B/four.wav",
        "Album C/five.wav",
    ] {
        fixtures::create_wav(&root.join(file), 0.2).unwrap();
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let count = |lib: &Library| query::browse(lib, Request::default()).unwrap().tracks.len();
    assert_eq!(count(&lib), 5);
    let stop = AtomicBool::new(false);
    assert_eq!(lib.prune_missing(&stop).unwrap(), 0, "nothing is gone yet");
    // Gone: one file, and a whole folder. Present: a file renamed only in case.
    fs::remove_file(root.join("Album A/two.wav")).unwrap();
    fs::remove_dir_all(root.join("Album B")).unwrap();
    fs::rename(root.join("Album A/one.wav"), root.join("Album A/ONE.wav")).unwrap();
    assert_eq!(lib.prune_missing(&stop).unwrap(), 2);
    assert_eq!(count(&lib), 3);
    assert_eq!(lib.prune_missing(&stop).unwrap(), 0);
}
#[test]
fn watched_additions_are_indexed_without_a_rescan() {
    let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "additions-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = Library::new(&profile).unwrap();
    let root = lib.profile.join("generated/Music");
    fixtures::create_wav(&root.join("Album A/one.wav"), 0.2).unwrap();
    let added = lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let count = |lib: &Library| query::browse(lib, Request::default()).unwrap().tracks.len();
    assert_eq!(count(&lib), 1);
    // A folder copied in, reported by relative path as a watch (or timed check) does.
    fixtures::create_wav(&root.join("Artist/Album B/two.wav"), 0.2).unwrap();
    fixtures::create_wav(&root.join("Artist/Album B/three.wav"), 0.2).unwrap();
    lib.index_changes(added.id, vec![PathBuf::from("Artist")], false)
        .unwrap();
    assert_eq!(count(&lib), 3, "new album indexed from its relative path");
    // Whole-root refresh (a watch overflow) picks up the rest and keeps what is there.
    fixtures::create_wav(&root.join("Album C/four.wav"), 0.2).unwrap();
    lib.index_changes(added.id, Vec::new(), true).unwrap();
    assert_eq!(count(&lib), 4, "whole-root refresh indexes new folders");
    assert!(!lib.busy.load(Ordering::SeqCst));
}
#[test]
fn locate_names_the_exact_row_past_the_first_page() {
    let lib = Library::new(&background_profile("locate")).unwrap();
    let db = lib.connect().unwrap();
    db.execute_batch(
        "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'C:/music','c:/music','music','ready');",
    )
    .unwrap();
    for id in 1..=120i64 {
        let name = format!("album {id:03}");
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(?1,1,?2,?2,?2)",
            params![id, name],
        )
        .unwrap();
        db.execute(
            "INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(?1,1,?1,?2||'/a.wav',?2||'/a.wav',?2,1,'1','1',?2,?2,?2,?2,'Pop','wav','ok',json_array(1,?2,?2,?2,NULL,''),'',?2,?2,?2,'pop','',1)",
            params![id, name],
        )
        .unwrap();
    }
    groups::rebuild(&db).unwrap();
    // The list loads windows that start and end at any row, so a page start is not enough to tell whether one
    // holds the track. Both the summary (no filter) and the filtered path must agree.
    for genre in [None, Some("Pop".to_owned())] {
        for view in [View::Albums, View::Artists, View::Folders, View::Tracks] {
            let request = Request {
                view,
                filter: Filter {
                    genre: genre.clone(),
                    ..Default::default()
                },
                ..Default::default()
            };
            for id in [1i64, 50, 82, 120] {
                let at = query::locate(&lib, request.clone(), id).unwrap().unwrap();
                assert_eq!(at.offset as i64, id - 1, "{genre:?} track {id}");
            }
        }
    }
}
fn background_profile(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
}
fn wait_for_job(lib: &Library, id: u64) -> Job {
    let began = std::time::Instant::now();
    loop {
        let job = lib.status().unwrap();
        if job.id == id && job.state != "running" && !lib.busy.load(Ordering::SeqCst) {
            return job;
        }
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "job {id} never finished"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
#[test]
fn quick_background_passes_stay_hidden_and_whole_root_ones_show() {
    let lib = Library::new(&background_profile("background-shown")).unwrap();
    let root = lib.profile.join("generated/Music");
    fixtures::create_wav(&root.join("Album A/one.wav"), 0.2).unwrap();
    let added = lib.add_root(&root).unwrap();
    let id = lib.start("scan", None).unwrap();
    let scanned = wait_for_job(&lib, id);
    assert_eq!(scanned.state, "complete");
    // A few folders, done well inside the delay: the finished scan stays on show.
    fixtures::create_wav(&root.join("Album B/two.wav"), 0.2).unwrap();
    lib.index_changes(added.id, vec![PathBuf::from("Album B")], false)
        .unwrap();
    let after = lib.status().unwrap();
    assert_eq!(
        (after.id, after.kind.as_str(), after.state.as_str()),
        (id, "scan", "complete")
    );
    // A whole-root pass shows as its own job, finished like a scan.
    fixtures::create_wav(&root.join("Album C/three.wav"), 0.2).unwrap();
    lib.index_changes(added.id, Vec::new(), true).unwrap();
    let shown = lib.status().unwrap();
    assert!(shown.id > id);
    assert_eq!(shown.kind, "index");
    assert_eq!(shown.state, "complete");
    assert_eq!(shown.phase, reliability::BACKGROUND_PHASE);
    assert!(!lib.busy.load(Ordering::SeqCst));
}
#[test]
fn rescan_takes_over_from_the_background_pass() {
    let lib = Library::new(&background_profile("background-rescan")).unwrap();
    let root = lib.profile.join("generated/Music");
    fixtures::create_wav(&root.join("Album A/one.wav"), 0.2).unwrap();
    let added = lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    fixtures::create_wav(&root.join("Album B/two.wav"), 0.2).unwrap();
    // Hold the database so the background pass is stuck mid-way when Rescan is pressed.
    let blocker = lib.connect().unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let pass = {
        let lib = lib.clone();
        std::thread::spawn(move || lib.index_changes(added.id, Vec::new(), true).is_ok())
    };
    let began = std::time::Instant::now();
    while !lib.background().running {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "pass never started"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let id = lib
        .start("scan", None)
        .expect("Rescan is accepted during a background pass");
    assert!(
        lib.start("scan", None).is_err(),
        "a second Rescan is not queued twice"
    );
    let queued = lib.status().unwrap();
    assert_eq!((queued.id, queued.state.as_str()), (id, "running"));
    blocker.execute_batch("ROLLBACK").unwrap();
    drop(blocker);
    assert!(pass.join().unwrap());
    let job = wait_for_job(&lib, id);
    assert_eq!(
        (job.kind.as_str(), job.state.as_str()),
        ("scan", "complete"),
        "{:?}",
        job.errors
    );
    let tracks = query::browse(&lib, Request::default())
        .unwrap()
        .tracks
        .len();
    assert_eq!(tracks, 2, "the scan picked up what the pass was indexing");
    assert!(!lib.background().running);
}
#[test]
fn rescan_during_an_import_explains_the_wait() {
    let lib = Library::new(&background_profile("background-import")).unwrap();
    let held = lib.try_busy().unwrap();
    let error = lib.start("scan", None).unwrap_err().to_string();
    assert!(error.contains("import"), "{error}");
    drop(held);
    assert!(!lib.busy.load(Ordering::SeqCst));
}
#[test]
fn a_job_that_panics_frees_the_library() {
    let lib = Library::new(&background_profile("background-panic")).unwrap();
    let root = lib.profile.join("generated/Music");
    fixtures::create_wav(&root.join("Album A/one.wav"), 0.2).unwrap();
    let added = lib.add_root(&root).unwrap();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _busy = lib.try_busy().unwrap();
        panic!("job failed");
    }));
    assert!(unwound.is_err());
    assert!(
        !lib.busy.load(Ordering::SeqCst),
        "the guard let go while unwinding"
    );
    lib.connect()
        .unwrap()
        .execute("UPDATE roots SET status='scanning' WHERE id=?1", [added.id])
        .unwrap();
    let result = lib.guarded(|| panic!("scan failed"));
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("stopped unexpectedly"));
    let status: String = lib
        .connect()
        .unwrap()
        .query_row("SELECT status FROM roots WHERE id=?1", [added.id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(status, "partial", "a root is not left showing as scanning");
}
