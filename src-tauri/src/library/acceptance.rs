use super::fixtures::{self, Tags};
use super::query::{self, Filter, GroupFilter, Request, View};
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, time::Instant};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("M1 acceptance: {message}").into())
    }
}
fn fingerprint(root: &Path, path: &Path) -> Result<(String, String)> {
    use std::io::Read;
    let mut f = safe_fs::open(root, path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = f.read(&mut buffer).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let hash = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((
        hash,
        format!("{:?}", f.metadata().map_err(err)?.modified().map_err(err)?),
    ))
}
fn manifest(root: &Path) -> Result<BTreeMap<PathBuf, (String, String)>> {
    manifest_checked(root, None)
}
fn manifest_checked(
    root: &Path,
    lib: Option<&Library>,
) -> Result<BTreeMap<PathBuf, (String, String)>> {
    use std::{os::windows::fs::MetadataExt, sync::atomic::AtomicUsize};
    crate::profile::reject_reparse(root)?;
    let root = fs::canonicalize(root).map_err(err)?;
    let mut files = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        if let Some(lib) = lib {
            lib.cancelled()?;
        }
        for entry in fs::read_dir(dir).map_err(err)? {
            let path = entry.map_err(err)?.path();
            let meta = fs::symlink_metadata(&path).map_err(err)?;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue;
            }
            if meta.is_dir() {
                dirs.push(path);
            } else if meta.is_file() && path.extension().is_some_and(|s| s == "wav") {
                files.push(path);
            }
        }
    }
    let cursor = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let phase = lib
        .map(|l| l.status())
        .transpose()?
        .map(|j| j.phase)
        .unwrap_or_default();
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..if files.len() > 256 { 4 } else { 1 } {
            workers.push(scope.spawn(|| -> Result<Vec<_>> {
                let mut results = Vec::new();
                loop {
                    if let Some(lib) = lib {
                        lib.cancelled()?;
                    }
                    let index = cursor.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(index) else {
                        break;
                    };
                    results.push((path.clone(), fingerprint(&root, path)?));
                    let count = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    if count.is_multiple_of(256) {
                        if let Some(lib) = lib {
                            lib.update(|j| {
                                j.phase = format!("{phase} · {count} / {}", files.len())
                            });
                        }
                    }
                }
                Ok(results)
            }));
        }
        let mut result = BTreeMap::new();
        for worker in workers {
            result.extend(
                worker
                    .join()
                    .map_err(|_| "Generated audio hash worker failed".to_owned())??,
            );
        }
        Ok(result)
    })
}
fn tagged(
    path: &Path,
    title: &str,
    album: &str,
    disc: u32,
    track: u32,
    edition: &str,
    picture: Option<Vec<u8>>,
) -> Result<()> {
    fixtures::create_wav(path, 0.3)?;
    fixtures::tag(
        path,
        Tags {
            title,
            artist: "Atelier Écho",
            album,
            genre: "Ambient",
            year: 2021,
            track,
            disc,
            edition,
            picture,
        },
    )
}
pub fn cases(lib: &Library) -> Result<serde_json::Value> {
    let a = lib.profile.join("generated/A");
    let b = lib.profile.join("generated/B");
    let outside = lib.profile.join("generated/Outside");
    for p in [&a, &b, &outside] {
        crate::profile::reject_reparse(p)?;
        fs::create_dir_all(p).map_err(err)?;
    }
    let image = fixtures::cover(0)?;
    tagged(
        &a.join("Same/tagged.wav"),
        "Café 東京 Signal",
        "Same record",
        1,
        1,
        "ORIG",
        Some(image.clone()),
    )?;
    fixtures::create_wav(&a.join("Same/plain.wav"), 0.3)?;
    fixtures::create_wav(&a.join("Unicode/①.wav"), 0.3)?;
    fixtures::create_wav(&a.join("Unicode/1.wav"), 0.3)?;
    fs::write(a.join("Same/cover.png"), &image).map_err(err)?;
    tagged(
        &a.join("Edition/Disc 1/one.wav"),
        "First",
        "Edition",
        1,
        1,
        "ORIG",
        None,
    )?;
    tagged(
        &a.join("Edition/Disc 1/two.wav"),
        "Second",
        "Edition",
        1,
        2,
        "ORIG",
        None,
    )?;
    tagged(
        &a.join("Edition/Disc 2/one.wav"),
        "Third",
        "Edition",
        2,
        1,
        "ORIG",
        None,
    )?;
    tagged(
        &a.join("Deluxe/one.wav"),
        "Deluxe",
        "Edition",
        1,
        1,
        "DLX",
        None,
    )?;
    fixtures::create_wav(&a.join("部分/音.wav"), 0.3)?;
    {
        use lofty::{
            config::WriteOptions,
            tag::{Accessor, Tag, TagExt, TagType},
        };
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("明日の音".into());
        tag.save_to_path(a.join("部分/音.wav"), WriteOptions::default())
            .map_err(err)?;
    }
    fs::write(a.join("Broken.wav"), b"not an audio file").map_err(err)?;
    tagged(
        &b.join("Same/tagged.wav"),
        "Other",
        "Same record",
        1,
        1,
        "ORIG",
        None,
    )?;
    fs::create_dir_all(a.join("Empty")).map_err(err)?;
    fixtures::create_wav(&outside.join("escape.wav"), 0.3)?;
    junction::create(&outside, a.join("Escape junction")).map_err(err)?;
    junction::create(&a, a.join("Loop junction")).map_err(err)?;
    let before = manifest(&a)?;
    let before_b = manifest(&b)?;
    let ra = lib.add_root(&a)?;
    let rb = lib.add_root(&b)?;
    require(
        lib.add_root(&a).is_err()
            && lib.add_root(&a.join("Same")).is_err()
            && lib.add_root(&a.join("Escape junction")).is_err(),
        "overlapping or reparse roots accepted",
    )?;
    lib.scan(None)?;
    let first = query::browse(lib, Request::default())?;
    require(
        first.total == 11,
        "initial scan count / junction containment",
    )?;
    require(
        manifest(&a)? == before && manifest(&b)? == before_b,
        "scanner modified music bytes or timestamps",
    )?;
    let ids: Vec<_> = first
        .tracks
        .iter()
        .map(|t| (t.root_id, t.relative.clone(), t.id))
        .collect();
    let plain = first
        .tracks
        .iter()
        .find(|t| t.relative == "Same/plain.wav")
        .ok_or("Missing fallback track")?;
    let plain_id = plain.id;
    let plain_art = plain.art_key.clone();
    require(
        plain.title == "plain"
            && plain.artist == "Unknown artist"
            && plain.genre == "Unknown genre",
        "untagged fallback",
    )?;
    require(
        first
            .tracks
            .iter()
            .any(|t| t.title == "明日の音" && t.metadata_status == "partial" && t.album == "部分"),
        "partial Unicode metadata fallback",
    )?;
    require(
        first
            .tracks
            .iter()
            .any(|t| t.relative == "Broken.wav" && t.metadata_status == "unreadable metadata"),
        "corrupt metadata was hidden or fabricated",
    )?;
    lib.update(|j| {
        j.parsed = 0;
        j.unchanged = 0;
    });
    lib.scan(None)?;
    let incremental = lib.status()?;
    require(
        incremental.parsed == 0 && incremental.unchanged == 11,
        "unchanged audio was reparsed",
    )?;
    let second = query::browse(lib, Request::default())?;
    require(
        ids == second
            .tracks
            .iter()
            .map(|t| (t.root_id, t.relative.clone(), t.id))
            .collect::<Vec<_>>(),
        "track IDs changed on rescan",
    )?;
    for search in ["東京", "CAFÉ", "Cafe\u{301}", "écho"] {
        let p = query::browse(
            lib,
            Request {
                filter: Filter {
                    search: search.into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        require(p.total > 0, "Unicode substring search")?;
    }
    for search in ["%_\"", "' OR 1=1 --", "does-not-exist"] {
        let p = query::browse(
            lib,
            Request {
                filter: Filter {
                    search: search.into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        require(p.total == 0, "search literal escaping")?;
    }
    let target = first
        .tracks
        .iter()
        .find(|t| t.title == "Café 東京 Signal")
        .ok_or("Missing tagged fixture")?
        .id;
    lib.connect()?
        .execute(
            "UPDATE library_tracks SET favorite=1,rating=4 WHERE id=?1",
            [target],
        )
        .map_err(err)?;
    let combined = Filter {
        search: "café".into(),
        root_id: Some(ra.id),
        genre: Some("AMBIENT".into()),
        artist: Some("Atelier Écho".into()),
        year_from: Some(2021),
        year_to: Some(2021),
        favorites_only: true,
        min_rating: 4,
        ..Default::default()
    };
    require(
        query::browse(
            lib,
            Request {
                filter: combined.clone(),
                ..Default::default()
            },
        )?
        .total
            == 1,
        "combined search/genre/artist/year/favorite/rating filters",
    )?;
    require(
        query::browse(
            lib,
            Request {
                filter: Filter {
                    min_rating: 5,
                    ..combined
                },
                ..Default::default()
            },
        )?
        .total
            == 0,
        "rating filter boundary",
    )?;
    let albums = query::browse(
        lib,
        Request {
            view: View::Albums,
            ..Default::default()
        },
    )?;
    require(
        albums
            .groups
            .iter()
            .filter(|g| g.label == "Same record")
            .count()
            == 2,
        "equal album titles across roots merged",
    )?;
    let edition = albums
        .groups
        .iter()
        .find(|g| g.label == "Edition" && g.count == 3)
        .ok_or("Multi-disc album group is missing")?;
    require(
        albums
            .groups
            .iter()
            .filter(|g| g.label == "Edition")
            .count()
            == 2,
        "edition distinction",
    )?;
    let expanded = query::browse(
        lib,
        Request {
            filter: Filter {
                group: Some(GroupFilter::Album {
                    key: edition.key.clone(),
                }),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    require(
        expanded
            .tracks
            .iter()
            .map(|t| (t.disc, t.track))
            .collect::<Vec<_>>()
            == vec![(1, 1), (1, 2), (2, 1)],
        "disc/track ordering",
    )?;
    let folders = query::browse(
        lib,
        Request {
            view: View::Folders,
            ..Default::default()
        },
    )?;
    let same: Vec<_> = folders
        .groups
        .iter()
        .filter(|g| g.label == "Same")
        .collect();
    require(
        same.len() == 2 && same[0].detail != same[1].detail,
        "same folder names lack root distinction",
    )?;
    let edition_folder = folders
        .groups
        .iter()
        .find(|g| g.label == "Edition")
        .ok_or("Missing indexed folder")?;
    let folder_id = edition_folder.key.parse().map_err(err)?;
    require(
        query::browse(
            lib,
            Request {
                filter: Filter {
                    group: Some(GroupFilter::Folder {
                        id: folder_id,
                        recursive: true,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?
        .total
            == 3,
        "recursive indexed folder scope",
    )?;
    require(
        folders
            .groups
            .iter()
            .any(|g| g.label == "Empty" && g.count == 0),
        "empty directories not indexed",
    )?;
    let key = plain_art.ok_or("Missing folder thumbnail")?;
    require(
        lib.thumbnail(&key)?.is_some() && lib.thumbnail("../outside").is_err(),
        "thumbnail storage/scope",
    )?;
    fs::write(a.join("Same/cover.png"), fixtures::cover(2)?).map_err(err)?;
    lib.scan(Some(ra.id))?;
    let changed = query::track(lib, plain_id)?;
    require(
        changed.art_key.as_deref() != Some(&key),
        "folder artwork cache was stale",
    )?;
    require(
        query::track(lib, target)?.art_key.as_deref() == Some(&key),
        "folder artwork replaced embedded cover",
    )?;
    let reopened = Library::new(&lib.profile)?;
    require(
        reopened
            .thumbnail(changed.art_key.as_deref().ok_or("Missing changed art")?)?
            .is_some(),
        "thumbnail cache not persistent",
    )?;
    // A rename is now recoverable. Hold this generated fixture in app-private storage
    // to simulate an unavailable/unauthorized root; the library must not follow it there.
    let offline = lib.profile.join("offline-generated-fixture");
    require(
        a.is_absolute()
            && b.starts_with(lib.profile.join("generated"))
            && offline.starts_with(&lib.profile),
        "fixture rename escaped its isolated profile",
    )?;
    fs::rename(&b, &offline).map_err(err)?;
    let offline_result = (|| {
        lib.scan(Some(rb.id))?;
        require(
            query::browse(lib, Request::default())?.total == 11,
            "offline root entries pruned",
        )?;
        require(
            lib.roots()?
                .iter()
                .any(|r| r.id == rb.id && r.status == "offline"),
            "offline root status",
        )
    })();
    fs::rename(&offline, &b).map_err(err)?;
    offline_result?;
    lib.scan(Some(rb.id))?;
    let plain_path = a.join("Same/plain.wav");
    let held = a.join("Same/plain.wav.held");
    fs::rename(&plain_path, &held).map_err(err)?;
    let deletion_result = (|| {
        lib.scan(Some(ra.id))?;
        require(
            query::browse(lib, Request::default())?.total == 10
                && query::track(lib, plain_id).is_err(),
            "successful scan did not prune deleted file",
        )
    })();
    fs::rename(&held, &plain_path).map_err(err)?;
    deletion_result?;
    lib.scan(Some(ra.id))?;
    require(
        query::track(lib, plain_id)?.id == plain_id,
        "reappeared file lost stable ID",
    )?;
    lib.cancel.store(true, Ordering::Relaxed);
    require(lib.scan(Some(ra.id)).is_err(), "cancel was ignored")?;
    lib.cancel.store(false, Ordering::Relaxed);
    require(
        query::browse(lib, Request::default())?.total == 11,
        "cancel pruned entries",
    )?;
    require(
        manifest(&a)? == before && manifest(&b)? == before_b,
        "scanner changed audio after incremental/offline/deleted tests",
    )?;
    Ok(
        serde_json::json!({"passed":true,"tracks":11,"unchangedReparsed":incremental.parsed,"unchangedSkipped":incremental.unchanged,"readOnlyHashesAndTimestamps":true,"stableIds":true,"overlapRejected":true,"junctionEscapeAndLoopExcluded":true,"unicodeSubstringAndLiterals":true,"distinctCompatibilityFilenames":true,"combinedFilters":true,"multiDiscOrder":true,"editionsAndEqualFolderNames":true,"emptyFoldersIndexed":true,"thumbnailInvalidationAndPersistence":true,"offlineRetained":true,"deletedPruned":true,"reappearanceIdStable":true,"cancelRetained":true}),
    )
}
pub fn run(lib: &Library) -> Result<serde_json::Value> {
    let case_dir = lib.profile.join(format!(
        "validation-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    ));
    let case_lib = Library::new(&case_dir)?;
    lib.update(|j| j.phase = "Verifying generated offline / Unicode / junction cases".into());
    let cases = cases(&case_lib)?;
    lib.update(|j| j.phase = "Generating benchmark music".into());
    let fixtures_reused = lib.profile.join("generated/Benchmark 50000").is_dir();
    let generate = Instant::now();
    let root = fixtures::benchmark(lib)?;
    let generate_ms = generate.elapsed().as_secs_f64() * 1000.;
    let root_path = lib.profile.join("generated/Benchmark 50000");
    lib.update(|j| j.phase = "Hashing 50,000 WAVs before scan".into());
    let before = manifest_checked(&root_path, Some(lib))?;
    require(before.len() == 50000, "benchmark fixture count")?;
    lib.update(|j| {
        j.visited = 0;
        j.parsed = 0;
        j.unchanged = 0;
        j.phase = "Scanning 50,000 actual music files".into();
    });
    let scan = Instant::now();
    lib.scan(Some(root))?;
    let scan_ms = scan.elapsed().as_secs_f64() * 1000.;
    let initial = lib.status()?;
    let request = Request {
        filter: Filter {
            root_id: Some(root),
            ..Default::default()
        },
        ..Default::default()
    };
    let cold = query::browse(lib, request.clone())?;
    require(
        cold.total == 50000 && cold.tracks.len() == 50,
        "50k bounded browse",
    )?;
    let all = query::resolve(lib, &request)?;
    require(all.len() == 50000, "complete selection resolution")?;
    let second = query::browse(
        lib,
        Request {
            offset: 50,
            ..request.clone()
        },
    )?;
    require(
        all[50] == second.tracks[0].id,
        "resolution does not span pages",
    )?;
    let mut scenarios = Vec::new();
    for (name, req) in [
        ("browse", request.clone()),
        (
            "trigram substring",
            Request {
                filter: Filter {
                    search: "gnal 003".into(),
                    ..request.filter.clone()
                },
                ..request.clone()
            },
        ),
        (
            "two-character substring",
            Request {
                filter: Filter {
                    search: "03".into(),
                    ..request.filter.clone()
                },
                ..request.clone()
            },
        ),
        (
            "combined genre year",
            Request {
                filter: Filter {
                    genre: Some("Ambient".into()),
                    year_from: Some(2000),
                    year_to: Some(2020),
                    ..request.filter.clone()
                },
                ..request.clone()
            },
        ),
        (
            "albums",
            Request {
                view: View::Albums,
                ..request.clone()
            },
        ),
        (
            "artists",
            Request {
                view: View::Artists,
                ..request.clone()
            },
        ),
        (
            "folders",
            Request {
                view: View::Folders,
                ..request.clone()
            },
        ),
    ] {
        let first = query::browse(lib, req.clone())?;
        let mut times = Vec::new();
        for _ in 0..20 {
            lib.cancelled()?;
            times.push(query::browse(lib, req.clone())?.elapsed_ms);
        }
        times.sort_by(f64::total_cmp);
        scenarios.push(serde_json::json!({"name":name,"firstMs":first.elapsed_ms,"p50Ms":times[9],"p95Ms":times[18],"total":first.total,"plan":first.plan}));
    }
    lib.update(|j| {
        j.phase = "Checking unchanged scan of 50,000 files".into();
        j.parsed = 0;
        j.unchanged = 0;
    });
    let warm = Instant::now();
    lib.scan(Some(root))?;
    let warm_scan_ms = warm.elapsed().as_secs_f64() * 1000.;
    let incremental = lib.status()?;
    require(
        incremental.parsed == 0 && incremental.unchanged == 50000,
        "50k incremental reparsed unchanged audio",
    )?;
    lib.update(|j| j.phase = "Rechecking audio hashes and timestamps".into());
    require(
        manifest_checked(&root_path, Some(lib))? == before,
        "50k scan changed music",
    )?;
    lib.update(|j| j.phase = "Testing complete selection / shuffle through bundled mpv".into());
    let binary = std::env::current_exe()
        .map_err(err)?
        .parent()
        .ok_or("Missing executable directory")?
        .join("selecta-mpv.exe");
    let mut session = crate::session::Session::transient(binary);
    let beyond = session.play(lib, &request, false, Some(all[50]))?;
    require(
        beyond.selection_count == 50000
            && beyond.selection_index == 50
            && beyond.current.as_ref().map(|t| t.id) == Some(all[50]),
        "native play did not resolve beyond the visible page",
    )?;
    let advanced = session.transport(lib, crate::session::Action::Next {})?;
    require(
        advanced.selection_index == 51 && advanced.current.as_ref().map(|t| t.id) == Some(all[51]),
        "native next-track load / path normalization",
    )?;
    session.stop()?;
    session.play(lib, &request, true, None)?;
    let mut shuffled = session.ids.clone();
    shuffled.sort_unstable();
    let mut expected = all.clone();
    expected.sort_unstable();
    require(
        shuffled == expected,
        "shuffle omitted or duplicated matching IDs",
    )?;
    session.stop()?;
    let report = serde_json::json!({"milestone":"M1","passed":true,"fixture":"50000 tagged WAVs, 5000 albums, 500 artists; repeated folder PNG artwork; separate generated edge cases","cases":cases,"benchmarkRootId":root,"fixturePreparationMs":generate_ms,"fixtureFilesReused":fixtures_reused,"scanMs":scan_ms,"firstScanParsed":initial.parsed,"firstScanUnchanged":initial.unchanged,"incrementalScanMs":warm_scan_ms,"incrementalParsed":incremental.parsed,"incrementalUnchanged":incremental.unchanged,"firstBrowseMs":cold.elapsed_ms,"scenarios":scenarios,"allMatchingIds":all.len(),"crossPageNativePlayIndex":beyond.selection_index,"nativeNextTrackLoad":true,"shuffleCompleteAndUnique":true,"all50000AudioHashesAndTimestampsUnchanged":true,"qualification":"Rust service request timings include connection, count, page and EXPLAIN. OS cache not flushed; UI/IPC/debounce measured separately. Hash verification uses at most four workers. WAV transport only; no gapless or bit-perfect claim."});
    let output = lib.profile.join("m1-report.json");
    crate::profile::reject_reparse(&output)?;
    fs::write(output, serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_lib() -> Arc<Library> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "m1-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        Library::new(&path).unwrap()
    }
    #[test]
    fn real_generated_library_contract() {
        let lib = test_lib();
        assert!(cases(&lib).unwrap()["passed"].as_bool().unwrap());
    }
    #[test]
    fn request_bounds_and_stale_revisions() {
        let lib = test_lib();
        assert!(query::browse(
            &lib,
            Request {
                limit: 51,
                ..Default::default()
            }
        )
        .is_err());
        assert!(query::browse(
            &lib,
            Request {
                filter: Filter {
                    min_rating: 6,
                    ..Default::default()
                },
                ..Default::default()
            }
        )
        .is_err());
        assert!(query::browse(
            &lib,
            Request {
                revision: Some(99),
                ..Default::default()
            }
        )
        .is_err());
        assert!(query::resolve(
            &lib,
            &Request {
                revision: Some(99),
                ..Default::default()
            }
        )
        .is_err());
        assert!(serde_json::from_value::<crate::session::Action>(
            serde_json::json!({"kind":"play","path":"C:/outside.wav"})
        )
        .is_err());
    }
}
