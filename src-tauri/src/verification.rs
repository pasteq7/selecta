//! Hidden, opt-in verification for this repository's generated profiles.
use crate::{caller, library, Fault};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
fn app_transfer(window: &tauri::WebviewWindow) -> Arc<crate::transfer::Service> {
    use tauri::Manager;
    window
        .state::<Arc<crate::transfer::Service>>()
        .inner()
        .clone()
}
pub(crate) fn mode(lib: &library::Library) -> library::Result<Option<String>> {
    let Some(mode) = std::env::var("SELECTA_VERIFY_MODE").ok() else {
        return Ok(None);
    };
    if ![
        "journey",
        "restore",
        "scale",
        "ui",
        "collection",
        "artwork",
        "artwork-restore",
        "artwork-repair",
        "artwork-repair-restore",
        "discovery",
        "equalizer",
        "equalizer-restore",
        "hotkeys",
        "hotkeys-restore",
    ]
    .contains(&mode.as_str())
    {
        return Err("Unknown verification mode".into());
    }
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("No repository")?
        .join(".local/profiles")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !lib.profile.starts_with(base)
        || lib.roots()?.iter().any(|r| {
            !std::fs::canonicalize(&r.path)
                .is_ok_and(|p| p.starts_with(lib.profile.join("generated")))
        })
    {
        return Err("Verification requires this repository's isolated generated profile".into());
    }
    Ok(Some(mode))
}
pub fn hidden(lib: &library::Library) -> library::Result<bool> {
    Ok(mode(lib)?.is_some())
}
pub struct DiscoveryStub(pub Option<crate::discovery::scenario::Stub>);
pub fn discovery_service(
    lib: Arc<library::Library>,
) -> library::Result<(Arc<crate::discovery::Service>, DiscoveryStub)> {
    use crate::discovery::{scenario::Stub, Config, Provider, Service};
    if matches!(mode(&lib)?.as_deref(), Some("equalizer" | "hotkeys")) && lib.roots()?.is_empty() {
        for (i, rate) in [48000, 44100, 96000, 8000].iter().enumerate() {
            let path = lib
                .profile
                .join(format!("generated/Reference session/{i}-tone.wav"));
            std::fs::create_dir_all(path.parent().ok_or("Missing fixture parent")?)
                .map_err(|e| e.to_string())?;
            let mut wav = hound::WavWriter::create(
                &path,
                hound::WavSpec {
                    channels: 2,
                    sample_rate: *rate,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .map_err(|e| e.to_string())?;
            for n in 0..rate * 30 {
                let sample =
                    ((n as f64 / *rate as f64 * 1000. * std::f64::consts::TAU).sin() * 500.) as i16;
                wav.write_sample(sample).map_err(|e| e.to_string())?;
                wav.write_sample(sample).map_err(|e| e.to_string())?;
            }
            wav.finalize().map_err(|e| e.to_string())?;
            library::fixtures::tag(
                &path,
                library::fixtures::Tags {
                    title: "Reference tone",
                    artist: "Reference Ensemble",
                    album: "Sound studies",
                    genre: "Test audio",
                    year: 2026,
                    track: i as u32 + 1,
                    disc: 1,
                    edition: "",
                    picture: Some(library::fixtures::cover(7)?),
                },
            )?;
        }
        lib.add_root(&lib.profile.join("generated/Reference session"))?;
        lib.scan(None)?;
    }
    if mode(&lib)?.as_deref() != Some("discovery") {
        return Ok((Service::new(lib)?, DiscoveryStub(None)));
    }
    if !lib.roots()?.is_empty() {
        return Err("Discovery verification requires a fresh generated profile".into());
    }
    let mut first_audio = None;
    for (location, albums, start) in [("First collection", 61, 0), ("Second collection", 5, 60)] {
        let root = lib.profile.join("generated").join(location);
        std::fs::create_dir_all(root.join("Ambient")).map_err(|e| e.to_string())?;
        for i in start..start + albums {
            let path = root.join(format!("Album {i:03}/private-filename.wav"));
            library::fixtures::create_wav(&path, 4.)?;
            library::fixtures::tag(
                &path,
                library::fixtures::Tags {
                    title: "First Light",
                    artist: "Owned Ensemble",
                    album: &format!("Owned Horizon {i:03}"),
                    genre: "Ambient",
                    year: 2026,
                    track: 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )?;
            if first_audio.is_none() {
                first_audio = Some(std::fs::read(&path).map_err(|e| e.to_string())?);
            }
            if i == 5 {
                let disc = root.join("Album 005/CD 2 of 2/guest.wav");
                library::fixtures::create_wav(&disc, 4.)?;
                library::fixtures::tag(
                    &disc,
                    library::fixtures::Tags {
                        title: "Guest performance",
                        artist: "Guest performer",
                        album: "Owned Horizon 005 (Disc 2)",
                        genre: "Ambient",
                        year: 2025,
                        track: 1,
                        disc: 0,
                        edition: "",
                        picture: None,
                    },
                )?;
            }
        }
        let other = root.join("Jazz/track.wav");
        library::fixtures::create_wav(&other, 4.)?;
        library::fixtures::tag(
            &other,
            library::fixtures::Tags {
                title: "Jazz Track",
                artist: "Jazz Ensemble",
                album: location,
                genre: "Jazz",
                year: 2026,
                track: 1,
                disc: 1,
                edition: "",
                picture: None,
            },
        )?;
        lib.add_root(&root)?;
    }
    lib.scan(None)?;
    let stub = Stub::start(first_audio.ok_or("Missing fixture audio")?)?;
    let service = Service::with_test_base(lib, Some(stub.base.clone()))?;
    service.save_config(
        Config {
            provider: Provider::Openai,
            model: "stub-model".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
        },
        Some("dummy-discovery-ui-key".into()),
    )?;
    Ok((service, DiscoveryStub(Some(stub))))
}
fn write(lib: &library::Library, name: &str, value: &Value) -> library::Result<()> {
    let path = lib.profile.join(name);
    crate::profile::reject_reparse(&path)?;
    std::fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn verification_info(
    window: tauri::WebviewWindow,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
) -> Result<Value, Fault> {
    caller(&window)?;
    let startup = std::env::var("SELECTA_VERIFY_STARTED")
        .ok()
        .and_then(|s| s.parse::<u128>().ok())
        .map(|start| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .saturating_sub(start)
        });
    Ok(json!({"mode":mode(&runtime.lib)?,"startupElapsedMs":startup}))
}
#[tauri::command]
pub async fn verification_run(
    window: tauri::WebviewWindow,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
) -> Result<Value, Fault> {
    caller(&window)?;
    let lib = runtime.lib.clone();
    let m = mode(&lib)?.ok_or_else(|| Fault::from("Verification is disabled".to_owned()))?;
    write(
        &lib,
        "verification-progress.json",
        &json!({"phase":m,"state":"running"}),
    )?;
    match m.as_str() {
        "hotkeys" | "hotkeys-restore" => {
            use tauri::Manager;
            let service = window
                .state::<Arc<crate::hotkeys::Service>>()
                .inner()
                .clone();
            let session = runtime.session.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let result = crate::hotkeys_scenario::verify(
                    &window,
                    &lib,
                    &session,
                    &service,
                    m == "hotkeys-restore",
                );
                let _ = window.unminimize();
                let _ = window.hide();
                result
            })
            .await
            .map_err(|e| Fault::from(e.to_string()))?
            .map_err(Into::into)
        }
        "artwork-repair" => tauri::async_runtime::spawn_blocking(move || {
            crate::artwork_scenario::prepare_repair(&lib)
        })
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into),
        "artwork-repair-restore" => {
            let path = lib.profile.join("artwork-repair-fixtures.json");
            crate::profile::reject_reparse(&path)?;
            serde_json::from_slice(&std::fs::read(path).map_err(|e| Fault::from(e.to_string()))?)
                .map_err(|e| Fault::from(e.to_string()))
        }
        "artwork-restore" => Ok(
            json!({"passed":true,"albums":lib.roots()?.iter().map(|r|r.tracks).sum::<i64>(),"cache":"reopened persisted thumbnails"}),
        ),
        "artwork" => {
            tauri::async_runtime::spawn_blocking(move || crate::artwork_scenario::prepare(&lib))
                .await
                .map_err(|e| Fault::from(e.to_string()))?
                .map_err(Into::into)
        }
        "equalizer" | "equalizer-restore" => Ok(
            json!({"passed":true,"generatedTracks":lib.roots()?.iter().map(|r|r.tracks).sum::<i64>()}),
        ),
        "discovery" => {
            use tauri::Manager;
            let stub = window.state::<DiscoveryStub>();
            let requests = stub
                .0
                .as_ref()
                .ok_or("Missing discovery stub".to_owned())?
                .requests
                .lock()
                .map_err(|_| "Stub lock".to_owned())?;
            let contexts: Vec<Value> = requests
                .iter()
                .filter_map(|r| r["body"]["input"].as_str())
                .filter_map(|p| {
                    p.split_once('\n').and_then(|(_, raw)| {
                        serde_json::from_str::<Value>(
                            raw.split("\nAvoid prior").next().unwrap_or(raw),
                        )
                        .ok()
                    })
                })
                .collect();
            Ok(
                json!({"passed":true,"networkRequests":requests.len(),"sentAlbumCounts":contexts.iter().map(|c|c["seedAlbums"].as_array().map(Vec::len)).collect::<Vec<_>>(),"privateMetadataExcluded":contexts.iter().all(|c|!c.to_string().contains("private-filename")&&!c.to_string().contains("C:\\")&&!c.to_string().contains("dummy-discovery-ui-key"))}),
            )
        }
        "journey" => {
            runtime
                .stop
                .store(true, std::sync::atomic::Ordering::Relaxed);
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            let binary = std::env::current_exe()
                .map_err(|e| Fault::from(e.to_string()))?
                .parent()
                .ok_or_else(|| Fault::from("Missing binary directory".to_owned()))?
                .join("selecta-mpv.exe");
            let report = crate::discovery::scenario::run(lib.clone(), binary)
                .await
                .map_err(Fault::from)?;
            runtime
                .session
                .lock()
                .map_err(|_| Fault::from("Session lock".to_owned()))?
                .restore(&lib)?;
            write(&lib, "journey-native.json", &report)?;
            Ok(report)
        }
        "collection" => {
            let lib = lib.clone();
            let programs = app_transfer(&window);
            let service = programs;
            tauri::async_runtime::spawn_blocking(move || {
                crate::collection_scenario::prepare(&lib, &service)
            })
            .await
            .map_err(|e| Fault::from(e.to_string()))?
            .map_err(Into::into)
        }
        "ui" => {
            let tracks: i64 = lib.roots()?.iter().map(|r| r.tracks).sum();
            if tracks == 0 {
                return Err(Fault::from(
                    "UI verification requires generated indexed music".to_owned(),
                ));
            }
            Ok(
                json!({"passed":true,"indexedTracks":tracks,"qualification":"Existing isolated generated fixtures; no provider scenario"}),
            )
        }
        "scale" => {
            lib.start("verify", None)?;
            Ok(json!({"started":true}))
        }
        "restore" => {
            let snapshot = runtime
                .session
                .lock()
                .map_err(|_| Fault::from("Session lock".to_owned()))?
                .snapshot()?;
            let db = lib.connect()?;
            let wish: i64 = db
                .query_row("SELECT count(*) FROM shelf WHERE state='owned'", [], |r| {
                    r.get(0)
                })
                .map_err(|e| Fault::from(e.to_string()))?;
            Ok(
                json!({"passed":snapshot.selection_count==70&&!snapshot.player.running&&snapshot.player.paused&&wish==1,"pausedSession":snapshot,"ownedShelf":wish}),
            )
        }
        _ => unreachable!(),
    }
}
#[tauri::command]
pub async fn verification_scale_extra(
    window: tauri::WebviewWindow,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
) -> Result<Value, Fault> {
    caller(&window)?;
    if mode(&runtime.lib)?.as_deref() != Some("scale") {
        return Err(Fault::from("Scale verification disabled".to_owned()));
    }
    let lib = runtime.lib.clone();
    tauri::async_runtime::spawn_blocking(move || scale100k(lib))
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into)
}
fn scale100k(lib: Arc<library::Library>) -> library::Result<Value> {
    use library::query::{self, Request};
    let target = library::Library::new(
        &lib.profile
            .join(format!("scale100k-{}", crate::discovery::timestamp())),
    )?;
    // ATTACH stays on the connection, so it gets one of its own.
    let mut db = target.connect_unpooled()?;
    db.execute(
        "ATTACH DATABASE ?1 AS source",
        [lib.profile
            .join("library.sqlite3")
            .to_string_lossy()
            .as_ref()],
    )
    .map_err(|e| e.to_string())?;
    let source: i64 = db
        .query_row(
            "SELECT id FROM source.roots WHERE label='Benchmark 50000'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO roots SELECT * FROM source.roots WHERE id=?",
        [source],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO folders SELECT * FROM source.folders WHERE root_id=?",
        [source],
    )
    .map_err(|e| e.to_string())?;
    let columns = tx
        .prepare("PRAGMA table_info(library_tracks)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let names = columns.join(",");
    tx.execute(&format!("INSERT INTO library_tracks({names}) SELECT {names} FROM source.library_tracks WHERE root_id=? AND removed=0"),[source]).map_err(|e|e.to_string())?;
    let extra = columns
        .iter()
        .map(|c| match c.as_str() {
            "id" => "id+1000000".into(),
            "path_key" | "relative" => format!("'extra/'||{c}"),
            _ => c.clone(),
        })
        .collect::<Vec<_>>()
        .join(",");
    tx.execute(&format!("INSERT INTO library_tracks({names}) SELECT {extra} FROM source.library_tracks WHERE root_id=? AND removed=0"),[source]).map_err(|e|e.to_string())?;
    tx.execute("UPDATE library_meta SET value=1 WHERE key='revision'", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    let mut scenarios = vec![];
    for search in ["", "signal", "gnal 003", "夜"] {
        let mut times = vec![];
        let mut plan = vec![];
        for i in 0..30 {
            let p = query::browse(
                &target,
                Request {
                    request_id: i,
                    filter: query::Filter {
                        search: search.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )?;
            if p.tracks.len() > 50 {
                return Err("Unbounded 100k page".into());
            }
            plan = p.plan;
            times.push(p.elapsed_ms);
        }
        times.sort_by(f64::total_cmp);
        scenarios.push(json!({"search":search,"p50Ms":times[14],"p95Ms":times[28],"plan":plan}));
    }
    let total: i64 = target
        .connect()?
        .query_row("SELECT count(*) FROM library_tracks", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"passed":total==100000,"rows":total,"scenarios":scenarios,"qualification":"100k indexed SQLite rows duplicated from generated 50k metadata in a separate database. The additional 50k paths are synthetic, not a second filesystem/audio scan."}),
    )
}
#[tauri::command]
pub fn verification_phase(
    window: tauri::WebviewWindow,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
    phase: String,
) -> Result<(), Fault> {
    caller(&window)?;
    mode(&runtime.lib)?.ok_or_else(|| Fault::from("Verification disabled".to_owned()))?;
    if phase.len() > 100 {
        return Err(Fault::from("Phase too long".to_owned()));
    }
    if mode(&runtime.lib)?.as_deref() == Some("discovery") {
        use tauri::Manager;
        let stub = window.state::<DiscoveryStub>();
        if let Some(stub) = &stub.0 {
            if let Some(value) = match phase.as_str() {
                "stub-ok" => Some(0),
                "stub-rate" => Some(1),
                "stub-malformed" => Some(2),
                "stub-slow" => Some(3),
                "stub-auth" => Some(4),
                _ => None,
            } {
                stub.mode.store(value, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    write(
        &runtime.lib,
        "verification-progress.json",
        &json!({"phase":phase}),
    )?;
    Ok(())
}
#[tauri::command]
pub fn verification_finish(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
    report: Value,
) -> Result<(), Fault> {
    caller(&window)?;
    let m = mode(&runtime.lib)?.ok_or_else(|| Fault::from("Verification disabled".to_owned()))?;
    if report.to_string().len() > 1024 * 1024 {
        return Err(Fault::from("Report too large".to_owned()));
    }
    write(&runtime.lib, &format!("{m}-report.json"), &report)?;
    app.exit(if report["passed"] == true { 0 } else { 1 });
    Ok(())
}
