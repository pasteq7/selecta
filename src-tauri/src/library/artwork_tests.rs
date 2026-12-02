use super::*;
use std::io::Cursor;
fn library() -> Arc<Library> {
    Library::new(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "artwork-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )),
    )
    .unwrap()
}
fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([
            (x % 251) as u8,
            (y % 251) as u8,
            ((x ^ y) % 251) as u8,
            if x < width / 3 { 128 } else { 255 },
        ])
    });
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}
#[test]
fn artwork_jpeg_physical_sizes_persistence_and_bounds() {
    let lib = library();
    let source = png(2400, 1600);
    let key = artwork::cache(&lib.art_dir, &source).unwrap().unwrap();
    let master = image::open(lib.art_dir.join(format!("{key}.jpg"))).unwrap();
    assert_eq!((master.width(), master.height()), (1024, 683));
    let bytes = artwork::variant(&lib.art_dir, &key, 384).unwrap().unwrap();
    assert_eq!(
        image::guess_format(&bytes).unwrap(),
        image::ImageFormat::Jpeg
    );
    let tile = image::load_from_memory(&bytes).unwrap();
    assert_eq!((tile.width(), tile.height()), (384, 384));
    let expected = master
        .resize_to_fill(384, 384, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let error = tile
        .to_rgb8()
        .pixels()
        .zip(expected.pixels())
        .map(|(a, b)| (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))).sum::<u64>())
        .sum::<u64>()
        / (384 * 384 * 3);
    assert!(
        error <= 8,
        "Tiles stay visually faithful (mean error {error})"
    );
    // Persistent derived tiles remain usable without the larger cached master.
    std::fs::remove_file(lib.art_dir.join(format!("{key}.jpg"))).unwrap();
    assert_eq!(
        artwork::variant(&lib.art_dir, &key, 384).unwrap().unwrap(),
        bytes
    );
    let small = artwork::cache(&lib.art_dir, &png(80, 40)).unwrap().unwrap();
    let tile = image::load_from_memory(
        &artwork::variant(&lib.art_dir, &small, 768)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (tile.width(), tile.height()),
        (40, 40),
        "Do not upscale small originals"
    );
    assert!(artwork::variant(&lib.art_dir, "../outside", 192).is_err());
    assert!(artwork::variant(&lib.art_dir, &key, 3000).is_err());
}
#[test]
fn artwork_display_is_independent_of_library_writer_and_missing_sources() {
    let lib = library();
    let key = artwork::cache(&lib.art_dir, &png(128, 128))
        .unwrap()
        .unwrap();
    std::fs::remove_file(lib.art_dir.join(format!("{key}.hq"))).unwrap();
    let db = lib.connect().unwrap();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    // No source and an occupied SQLite writer must not prevent display.
    assert!(lib.thumbnail(&key).unwrap().is_some());
    assert!(artwork::variant(&lib.art_dir, &key, 192).unwrap().is_some());
    db.execute_batch("ROLLBACK").unwrap();
}
#[test]
fn artwork_protocol_rejects_paths_methods_sizes_and_remote_origins() {
    use tauri::http::Request;
    let lib = library();
    let key = artwork::cache(&lib.art_dir, &png(128, 128))
        .unwrap()
        .unwrap();
    let url = format!("http://selecta-art.localhost/v1/{key}/192");
    let request = || Request::builder().uri(&url).body(Vec::new()).unwrap();
    let ok = crate::artwork_protocol::response(&lib, request(), "http://tauri.localhost");
    assert_eq!(ok.status(), 200);
    assert_eq!(ok.headers()["content-type"], "image/jpeg");
    assert!(ok.headers()["cache-control"]
        .to_str()
        .unwrap()
        .contains("immutable"));
    let denied = Request::builder()
        .uri(&url)
        .header("origin", "https://remote.example")
        .body(Vec::new())
        .unwrap();
    assert_eq!(
        crate::artwork_protocol::response(&lib, denied, "http://tauri.localhost").status(),
        403
    );
    for path in [
        format!("/v1/{key}/192/extra"),
        format!("/v1/{key}/0192"),
        format!("/v1/{key}/3000"),
        "/v1/%2e%2e%2fsecret/192".into(),
        format!("/v1/{key}/192?path=C:/private"),
    ] {
        assert!(crate::artwork_protocol::parse(
            &Request::builder().uri(path).body(Vec::new()).unwrap()
        )
        .is_none());
    }
    assert!(crate::artwork_protocol::parse(
        &Request::builder()
            .uri(url)
            .method("POST")
            .body(Vec::new())
            .unwrap()
    )
    .is_none());
}

#[test]
fn artwork_background_upgrade_preserves_explicit_selected_cover() {
    let lib = library();
    let root = lib.profile.join("generated/Selected art");
    fixtures::create_wav(&root.join("Album/one.wav"), 0.1).unwrap();
    std::fs::write(root.join("Album/cover.png"), png(640, 640)).unwrap();
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let track = query::browse(&lib, query::Request::default())
        .unwrap()
        .tracks
        .remove(0);
    let selected = artwork::cache(&lib.art_dir, &png(128, 128))
        .unwrap()
        .unwrap();
    artwork_search::apply(&lib, &track.album_key, &selected).unwrap();
    std::fs::write(lib.art_dir.join(format!("{selected}.hq")), b"v2").unwrap();
    lib.queue_artwork_upgrade(&selected);
    let checked = lib.art_dir.join(format!("{selected}.upgrade-v3"));
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while !checked.exists() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        checked.exists(),
        "Native background worker completed the request"
    );
    assert_eq!(
        query::track(&lib, track.id).unwrap().art_key.as_deref(),
        Some(selected.as_str()),
        "A source cover must never replace an explicit selected cover"
    );
}

#[test]
fn artwork_legacy_upgrade_notifies_collection_and_uses_parent_source() {
    let lib = library();
    let root = lib.profile.join("generated/Legacy artwork");
    let audio = root.join("Album/Disc 1/one.wav");
    fixtures::create_wav(&audio, 0.1).unwrap();
    fixtures::tag(
        &audio,
        fixtures::Tags {
            title: "Legacy detail",
            artist: "Generated",
            album: "Album",
            genre: "Test",
            year: 2026,
            track: 1,
            disc: 1,
            edition: "",
            picture: Some(png(128, 128)),
        },
    )
    .unwrap();
    std::fs::write(root.join("Album/cover.png"), png(1200, 1200)).unwrap();
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let track = query::browse(&lib, query::Request::default())
        .unwrap()
        .tracks
        .remove(0);
    // Recreate an earlier own-app thumbnail without reading a personal profile.
    let old = "a".repeat(64);
    std::fs::write(lib.art_dir.join(format!("{old}.png")), png(128, 128)).unwrap();
    let db = lib.connect().unwrap();
    db.execute(
        "UPDATE library_tracks SET art_key=?1,art_origin='folder' WHERE id=?2",
        params![old, track.id],
    )
    .unwrap();
    db.execute("UPDATE library_groups SET art_key=?1", [&old])
        .unwrap();
    let revision: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let next = scan::upgrade_artwork(&lib, &old).unwrap().unwrap();
    let dimensions = image::image_dimensions(lib.art_dir.join(format!("{next}.jpg"))).unwrap();
    assert_eq!(
        dimensions,
        (1024, 1024),
        "Legacy repair must re-read the full parent cover, not promote the tiny embedded preview"
    );
    let after: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(after>revision,"A repaired artwork pointer must invalidate the collection that is still displaying the old key");
}

#[test]
fn artwork_current_small_master_audits_each_shared_source_folder() {
    let lib = library();
    let root = lib.profile.join("generated/Shared previews");
    let old = artwork::cache(&lib.art_dir, &png(128, 128))
        .unwrap()
        .unwrap();
    let mut expected = Vec::new();
    for (name, pixels) in [("One", 1200), ("Two", 900)] {
        let album = root.join(name);
        fixtures::create_wav(&album.join("one.wav"), 0.1).unwrap();
        let bytes = png(pixels, pixels);
        std::fs::write(album.join("front.jpeg"), &bytes).unwrap();
        expected.push((name, artwork::cache(&lib.art_dir, &bytes).unwrap().unwrap()));
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let db = lib.connect().unwrap();
    db.execute(
        "UPDATE library_tracks SET art_key=?1,art_origin='embedded'",
        [&old],
    )
    .unwrap();
    db.execute("UPDATE library_groups SET art_key=?1", [&old])
        .unwrap();
    // A current master marker and the earlier worker's completion must not
    // suppress checking actual album sources. Browser-cache hits enqueue too.
    std::fs::write(
        lib.art_dir.join(format!("{old}.hq")),
        artwork::QUALITY_MARKER,
    )
    .unwrap();
    std::fs::write(lib.art_dir.join(format!("{old}.upgrade-v2")), b"checked").unwrap();
    lib.queue_artwork_upgrade(&old);
    let end = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let tracks = query::browse(&lib, query::Request::default())
            .unwrap()
            .tracks;
        if expected.iter().all(|(name, key)| {
            tracks
                .iter()
                .any(|t| t.album == *name && t.art_key.as_ref() == Some(key))
        }) {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "Current 128px master must resolve each album's own full cover"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let page = query::browse(
        &lib,
        query::Request {
            view: query::View::Albums,
            ..Default::default()
        },
    )
    .unwrap();
    for (name, key) in expected {
        assert!(page
            .groups
            .iter()
            .any(|g| g.label == name && g.art_key.as_ref() == Some(&key)));
    }
}

#[test]
fn artwork_source_candidates_and_previous_audit_repaired() {
    let lib = library();
    let fixture = crate::artwork_scenario::prepare_repair(&lib).unwrap();
    let expected = fixture["expected"].as_array().unwrap();
    let tracks = query::browse(&lib, query::Request::default())
        .unwrap()
        .tracks;
    let source_bytes = tracks
        .iter()
        .map(|track| {
            let file = query::playback_file(&lib, track.id).unwrap();
            (track.id, std::fs::read(&file.path).unwrap())
        })
        .collect::<Vec<_>>();
    for item in expected {
        lib.queue_artwork_upgrade(item["oldKey"].as_str().unwrap());
    }
    let end = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let ready = query::browse(&lib, query::Request::default())
            .unwrap()
            .tracks;
        if expected.iter().all(|item| {
            ready.iter().any(|t| {
                t.album_key == item["albumKey"].as_str().unwrap()
                    && t.art_key.as_deref() == item["highKey"].as_str()
            })
        }) {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "Every previously marked v3 preview must recover its actual full source"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    lib.scan(None).unwrap();
    let ready = query::browse(&lib, query::Request::default())
        .unwrap()
        .tracks;
    for item in expected {
        let track = ready
            .iter()
            .find(|t| t.album_key == item["albumKey"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            track.art_key.as_deref(),
            item["highKey"].as_str(),
            "Incremental scan must preserve the best source and its correct origin"
        );
    }
    for (id, before) in source_bytes {
        assert_eq!(
            std::fs::read(&query::playback_file(&lib, id).unwrap().path).unwrap(),
            before,
            "Artwork repair never rewrites source tags"
        );
    }
}

#[test]
fn artwork_folder_uses_named_covers_before_any_image() {
    let lib = library();
    let root = lib.profile.join("generated/Fallback");
    let album = root.join("Album");
    std::fs::create_dir_all(&album).unwrap();
    let found = |lib: &Library| {
        artwork::folder(&root, &album, &lib.art_dir, None, None)
            .unwrap()
            .0
    };
    assert!(found(&lib).is_none());
    let any = png(300, 300);
    std::fs::write(album.join("random shot.PNG"), &any).unwrap();
    assert_eq!(
        found(&lib),
        artwork::cache(&lib.art_dir, &any).unwrap(),
        "any image is the last resort"
    );
    let named = png(200, 200);
    std::fs::write(album.join("Artwork.png"), &named).unwrap();
    assert_eq!(
        found(&lib),
        artwork::cache(&lib.art_dir, &named).unwrap(),
        "a conventional name beats an arbitrary larger image"
    );
}

#[test]
fn artwork_folder_copy_never_overwrites() {
    let lib = library();
    let root = lib.profile.join("generated/Save copy");
    let album = root.join("Album");
    fixtures::create_wav(&album.join("one.wav"), 0.1).unwrap();
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let key = lib
        .connect()
        .unwrap()
        .query_row("SELECT album_key FROM library_tracks LIMIT 1", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap();
    let jpeg = {
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(64, 64)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    };
    // Disabled by default.
    assert!(artwork_search::save_to_folder(&lib, &key, &jpeg, false)
        .unwrap()
        .is_none());
    collection::save_artwork(&lib, true).unwrap();
    let note = artwork_search::save_to_folder(&lib, &key, &jpeg, false)
        .unwrap()
        .unwrap();
    assert!(note.contains("cover.jpg"), "{note}");
    assert_eq!(std::fs::read(album.join("cover.jpg")).unwrap(), jpeg);
    let other = png(32, 32);
    let note = artwork_search::save_to_folder(&lib, &key, &other, false)
        .unwrap()
        .unwrap();
    assert!(note.contains("unchanged"), "{note}");
    assert_eq!(std::fs::read(album.join("cover.jpg")).unwrap(), jpeg);
    assert!(!album.join("cover.png").exists());
    // Explicit replace swaps the cover and keeps the old file as a backup.
    let note = artwork_search::save_to_folder(&lib, &key, &other, true)
        .unwrap()
        .unwrap();
    assert!(note.contains("replaced"), "{note}");
    assert_eq!(std::fs::read(album.join("cover.png")).unwrap(), other);
    assert!(!album.join("cover.jpg").exists());
    let backups: Vec<_> = std::fs::read_dir(&album)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(backups[0].path()).unwrap(), jpeg);
}

#[test]
fn artwork_legacy_png_cache_converts_to_jpeg_under_same_key() {
    let lib = library();
    let key = "b".repeat(64);
    let dir = &lib.art_dir;
    std::fs::write(dir.join(format!("{key}.png")), png(1600, 1600)).unwrap();
    std::fs::write(dir.join(format!("{key}.s192-v1.png")), png(192, 192)).unwrap();
    // Before conversion the legacy master still serves JPEG tiles.
    let tile = artwork::variant(dir, &key, 192).unwrap().unwrap();
    assert_eq!(
        image::guess_format(&tile).unwrap(),
        image::ImageFormat::Jpeg
    );
    std::fs::remove_file(dir.join(".jpeg-v1")).ok();
    artwork::convert_masters(dir, || false).unwrap();
    assert!(!dir.join(format!("{key}.png")).exists());
    assert!(!dir.join(format!("{key}.s192-v1.png")).exists());
    let master = dir.join(format!("{key}.jpg"));
    assert_eq!(image::image_dimensions(&master).unwrap(), (1024, 1024));
    assert!(artwork::has_master(dir, &key));
    assert!(lib
        .thumbnail(&key)
        .unwrap()
        .unwrap()
        .starts_with("data:image/jpeg;"));
    assert!(dir.join(".jpeg-v1").exists());
}
