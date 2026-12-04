//! Deterministic loopback verification; no live providers or private profiles.
// Compiled for unit tests without the harness feature, where only part of it is exercised.
#![cfg_attr(not(feature = "harness"), allow(dead_code))]
use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::AtomicUsize,
};
pub struct Stub {
    pub base: String,
    pub mode: Arc<AtomicUsize>,
    pub requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Stub {
    pub fn start(audio: Vec<u8>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(err)?;
        listener.set_nonblocking(true).map_err(err)?;
        let base = format!("http://{}", listener.local_addr().map_err(err)?);
        let mode = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (m, r, s, b) = (mode.clone(), requests.clone(), stop.clone(), base.clone());
        let audio = Arc::new(audio);
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (m, r, b, a) = (m.clone(), r.clone(), b.clone(), audio.clone());
                        std::thread::spawn(move || {
                            let _ = respond(stream, m, r, &b, &a);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Ok(Self {
            base,
            mode,
            requests,
            stop,
        })
    }
}
fn respond(
    mut stream: TcpStream,
    mode: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Value>>>,
    base: &str,
    audio: &[u8],
) -> Result<()> {
    // Windows accepted sockets can inherit the listener's nonblocking mode.
    // The per-connection worker deliberately uses blocking reads with a timeout.
    stream.set_nonblocking(false).map_err(err)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(err)?;
    let mut bytes = vec![];
    let mut buffer = [0; 8192];
    let (head, end) = loop {
        let n = stream.read(&mut buffer).map_err(err)?;
        if n == 0 {
            return Ok(());
        }
        bytes.extend_from_slice(&buffer[..n]);
        if let Some(at) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&bytes[..at]).to_string(), at + 4);
        }
        if bytes.len() > 65536 {
            return Err("Large HTTP header".into());
        }
    };
    let length = head
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length:")
                .and_then(|s| s.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    if length > 5 * 1024 * 1024 {
        return Err("Large HTTP body".into());
    }
    while bytes.len() < end + length {
        let n = stream.read(&mut buffer).map_err(err)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    let path = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    let body: Value = serde_json::from_slice(&bytes[end..]).unwrap_or(Value::Null);
    requests
        .lock()
        .map_err(|e| e.to_string())?
        .push(json!({"path":path,"body":body}));
    let mut status = 200;
    let mut response = json!({"results":[]});
    let mut binary = None;
    if path.contains("/models") {
        response = json!({"data":[{"id":"stub-model"}],"models":[{"name":"stub-model"}]});
    } else if path.contains("/generate") {
        match mode.load(Ordering::Relaxed) {
            1 => {
                mode.store(0, Ordering::Relaxed);
                status = 429;
            }
            2 => {
                response =
                    json!({"output":[{"content":[{"type":"output_text","text":"{broken"}]}]});
            }
            3 => {
                std::thread::sleep(Duration::from_secs(2));
            }
            4 => status = 401,
            _ => (),
        }
        if response.get("output").is_none() {
            let prompt = body["input"]
                .as_str()
                .or_else(|| body["prompt"].as_str())
                .or_else(|| body["contents"][0]["parts"][0]["text"].as_str())
                .or_else(|| {
                    body["messages"]
                        .as_array()
                        .and_then(|m| m.last())
                        .and_then(|m| m["content"].as_str())
                })
                .unwrap_or("");
            let context: Value = prompt
                .split_once('\n')
                .and_then(|(_, json)| {
                    serde_json::from_str(json.split("\nAvoid prior").next().unwrap_or(json)).ok()
                })
                .unwrap_or(Value::Null);
            let owned = context["seedAlbums"]
                .as_array()
                .and_then(|a| a.last())
                .cloned()
                .unwrap_or(Value::Null);
            let connection = json!([{"ownedKey":owned["id"],"reason":"Spatial arrangements connect this release to your owned album."}]);
            let candidate = |title: &str| json!({"artist":"Stub Ensemble","title":title,"kind":"album","year":2026,"edition":null,"genre":"Ambient","connections":connection});
            let new = candidate("Northern Lights");
            let mut owned_candidate = candidate(owned["title"].as_str().unwrap_or(""));
            owned_candidate["artist"] = owned["artist"].clone();
            owned_candidate["year"] = owned["year"].clone();
            let mut invalid = candidate("Unowned connection");
            invalid["connections"][0]["ownedKey"] = json!("invented");
            let track = |title: &str| json!({"artist":"Stub Ensemble","title":title,"album":"Northern Lights","kind":"track","year":2026,"edition":null,"genre":"Ambient","connections":connection});
            let result = if prompt.contains("Return JSON {\"explanation\"") {
                json!({"explanation":"A grounded test explanation using the reviewed owned album."})
            } else if prompt.contains("Return only individual tracks") {
                json!({"records":[track("First Light"),track("Quiet Hours"),track("Slow Tide"),track("Glass Harbour"),track("Low Orbit"),candidate("Northern Lights")]})
            } else {
                json!({"records":[new,new,owned_candidate,invalid,candidate("No Clip")]})
            };
            let text = result.to_string();
            response = if path.starts_with("/openai/") {
                json!({"output":[{"content":[{"type":"output_text","text":text}]}],"usage":{"input_tokens":100,"output_tokens":30,"total_tokens":130,"input_tokens_details":{"cached_tokens":20},"output_tokens_details":{"reasoning_tokens":5}}})
            } else if path.starts_with("/gemini/") {
                json!({"candidates":[{"content":{"parts":[{"text":text}]}}],"usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":30,"totalTokenCount":135,"thoughtsTokenCount":5}})
            } else if path.starts_with("/anthropic/") {
                json!({"content":[{"type":"thinking","thinking":""},{"type":"text","text":text}],"stop_reason":"end_turn","usage":{"input_tokens":100,"output_tokens":30,"cache_read_input_tokens":20}})
            } else if !path.starts_with("/ollama/") {
                // OpenAI-compatible chat completions; one provider fences its JSON.
                let content = if path.starts_with("/deepseek/") {
                    format!("```json\n{text}\n```")
                } else {
                    text
                };
                json!({"choices":[{"message":{"role":"assistant","content":content},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}})
            } else {
                json!({"response":text,"prompt_eval_count":100,"eval_count":30})
            };
        }
    } else if path.starts_with("/search?") {
        if mode.load(Ordering::Relaxed) == 6 {
            mode.store(0, Ordering::Relaxed);
            return Ok(());
        }
        if (path.contains("Broken+Lookup") || path.contains("Broken%20Lookup"))
            && mode.load(Ordering::Relaxed) == 5
        {
            status = 503;
        }
        if path.contains("First+Light") || path.contains("First%20Light") {
            response = json!({"results":[{"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"First Light","releaseDate":"2026-01-01","trackId":1231,"collectionId":123,"trackViewUrl":"https://music.apple.com/us/album/northern-lights/123?i=1231","previewUrl":format!("{base}/preview/123"),"artworkUrl100":format!("{base}/artwork/123")}]});
        } else if path.contains("Northern+Lights") || path.contains("Northern%20Lights") {
            response = json!({"results":[{"artistName":"Stub Ensemble","collectionName":"Northern Lights","releaseDate":"2026-01-01","collectionId":123,"collectionViewUrl":"https://music.apple.com/us/album/northern-lights/123","artworkUrl100":format!("{base}/artwork/123")}]});
        }
    } else if path.starts_with("/lookup?") {
        response = json!({"results":[
            {"artistName":"Other Artist","collectionName":"Northern Lights","trackId":999,"collectionId":999,"trackName":"Wrong release","previewUrl":format!("{base}/preview/wrong")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"First Light","trackId":1231,"trackNumber":1,"collectionId":123,"previewUrl":format!("{base}/preview/123")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"Second Light","trackId":1232,"trackNumber":2,"collectionId":123,"previewUrl":format!("{base}/preview/124")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"Quiet End","trackId":1233,"trackNumber":3,"collectionId":123},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights (Deluxe)","trackName":"Wrong edition","trackId":1234,"collectionId":123,"previewUrl":format!("{base}/preview/125")}
        ]});
    } else if path.starts_with("/deezer/track/9001") {
        response = json!({"id":9001,"title":"Real Track","artist":{"name":"Stub Ensemble"},"album":{"id":9000,"title":"Deezer Only"},"preview":format!("{base}/preview/9001")});
    } else if path.starts_with("/deezer/album/9000/tracks") {
        response = json!({"data":[{"id":9001,"title":"Real Track","artist":{"name":"Stub Ensemble"},"preview":format!("{base}/preview/9000")},{"id":9002,"title":"Another Track","artist":{"name":"Stub Ensemble"},"preview":format!("{base}/preview/9002")}],"total":2});
    } else if path.starts_with("/deezer/album/9000") {
        response = json!({"id":9000,"title":"Deezer Only","artist":{"name":"Stub Ensemble"}});
    } else if path.starts_with("/deezer/search?") {
        response = json!({"data":[]});
        if (path.contains("Broken+Lookup") || path.contains("Broken%20Lookup"))
            && mode.load(Ordering::Relaxed) == 5
        {
            status = 503;
        }
        if path.contains("Deezer+Only") || path.contains("Deezer%20Only") {
            response = json!({"data":[{"id":9001,"title":"Real Track","artist":{"name":"Stub Ensemble"},"album":{"id":9000,"title":"Deezer Only","cover_medium":format!("{base}/artwork/9000")},"preview":format!("{base}/preview/9000")}]});
        }
    } else if path.starts_with("/sharing/") {
        let data = json!({"props":{"pageProps":{"pageData":{"entityData":{"type":"album","artistName":"Stub Ensemble","title":"Northern Lights"},"sections":[{"links":[{"platform":"amazonMusic","url":"https://music.amazon.fr/albums/B000000001"}]}]}}}});
        binary = Some(format!("<script id=\"__NEXT_DATA__\">{data}</script>").into_bytes());
    } else if path.starts_with("/preview/") {
        binary = Some(audio.to_vec());
    } else if path.starts_with("/artwork/") {
        binary = Some(library::fixtures::cover(7)?);
    }
    let out = binary.unwrap_or_else(|| response.to_string().into_bytes());
    let header=format!("HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",out.len());
    stream.write_all(header.as_bytes()).map_err(err)?;
    stream.write_all(&out).map_err(err)
}
fn ensure(value: bool, label: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(format!("Verification: {label}").into())
    }
}
async fn wait(s: &Service, id: u64) -> Result<Job> {
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        let j = s
            .jobs()?
            .into_iter()
            .find(|j| j.id == id)
            .ok_or("Missing job")?;
        if !["running", "retrying"].contains(&j.state.as_str()) {
            return Ok(j);
        }
        if Instant::now() > deadline {
            return Err(format!("Job timeout: {}", j.kind).into());
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}
fn scope() -> Scope {
    Scope {
        reference: None,
        root_id: None,
        folder_id: None,
        genre: Some("Ambient".into()),
        distance: "adjacent".into(),
        direction: "Spacious textures".into(),
        count: 8,
        memory: None,
        ..Default::default()
    }
}
fn wave(path: &Path, artist: &str, album: &str) -> Result<()> {
    library::fixtures::create_wav(path, 4.)?;
    library::fixtures::tag(
        path,
        library::fixtures::Tags {
            title: "First Light",
            artist,
            album,
            genre: "Ambient",
            year: 2026,
            track: 1,
            disc: 1,
            edition: "",
            picture: None,
        },
    )
}
pub async fn run(lib: Arc<library::Library>, binary: PathBuf) -> Result<Value> {
    ensure(
        lib.roots()?.is_empty(),
        "Run journey in a fresh isolated profile",
    )?;
    let root_path = lib.profile.join("generated/Journey Music");
    for n in 0..70 {
        wave(
            &root_path.join(format!("Album {n:03}/private-filename.wav")),
            "Owned Ensemble",
            &format!("Owned Horizon {n:03}"),
        )?;
    }
    let root = lib.add_root(&root_path)?;
    lib.scan(Some(root.id))?;
    let audio = std::fs::read(root_path.join("Album 000/private-filename.wav")).map_err(err)?;
    let stub = Stub::start(audio)?;
    let service = Service::with_test_base(lib.clone(), Some(stub.base.clone()))?;
    let library_writer = lib.connect()?;
    library_writer
        .execute_batch("BEGIN IMMEDIATE")
        .map_err(err)?;
    for provider in Provider::ALL {
        service.save_config(
            Config {
                provider,
                model: "stub-model".into(),
                ollama_url: provider.default_url().into(),
            },
            if provider.local() {
                None
            } else {
                Some(format!("dummy-{}-isolated-secret", provider.key()))
            },
        )?;
        let check = wait(&service, service.check(provider)?).await?;
        ensure(check.state == "success", "provider model checks")?;
    }
    ensure(
        stub.requests
            .lock()
            .map_err(|e| e.to_string())?
            .iter()
            .all(|r| !r["path"].as_str().unwrap_or("").contains("generate")),
        "No generation from configuration/check/browse",
    )?;
    library_writer.execute_batch("ROLLBACK").map_err(err)?;
    let review = service.prepare(Provider::Openai, scope())?;
    ensure(
        review.albums == 70,
        "Complete deduplicated corpus across pages",
    )?;
    let c = service.current_context(review.id)?;
    ensure(
        !c.prompt.contains("private-filename")
            && !c.prompt.contains(".wav")
            && !c.prompt.contains("C:\\")
            && !c.prompt.contains("dummy-"),
        "Context excludes filenames paths secrets audio",
    )?;
    stub.mode.store(1, Ordering::Relaxed);
    let generated = wait(&service, service.generate(review.id, false, None)?).await?;
    ensure(
        generated.state == "success"
            && generated.attempts == 2
            && generated.counts.accepted == 2
            && generated.counts.owned == 1
            && generated.counts.invalid == 1
            && generated.counts.duplicate == 1,
        &format!(
            "Retries / validation counts: {}",
            serde_json::to_string(&generated).map_err(err)?
        ),
    )?;
    ensure(
        generated.usage.total == Some(130) && generated.usage.cached == Some(20),
        "Reported usage subsets",
    )?;
    let cache = wait(&service, service.generate(review.id, false, None)?).await?;
    ensure(
        cache.cached && cache.usage.total.is_none(),
        "Cache no invented billed usage",
    )?;
    let rows = service.records(generated.result_ids.clone())?;
    let selected = rows
        .iter()
        .find(|r| r.candidate.title == "Northern Lights")
        .ok_or("No generated candidate")?
        .id
        .clone();
    let noclip = rows
        .iter()
        .find(|r| r.candidate.title == "No Clip")
        .ok_or("No clip-less record")?
        .id
        .clone();
    let hydration = service.hydrate(generated.result_ids.clone(), false)?;
    service.shelve(vec![selected.clone(), noclip.clone()], "wish")?;
    let hydrated = wait(&service, hydration).await?;
    ensure(
        hydrated.state == "success",
        &format!("Catalog hydration: {:?}", hydrated.error),
    )?;
    ensure(
        service.record(&selected)?.state == "wish"
            && service.record(&selected)?.catalog.preview.is_some()
            && service.record(&noclip)?.catalog.preview.is_none(),
        "Progressive hydration preserves early shelf choices / no fabricated clips",
    )?;
    let removed = service.shelve(vec![selected.clone(), noclip.clone()], "removed")?;
    ensure(
        service.shelf_page("wish", "genre", 0)?["total"] == 0,
        "Bulk removal",
    )?;
    ensure(service.undo(&removed)? == 2, "Bulk Undo")?;
    service.shelve(vec![noclip.clone()], "rejected")?;
    let negative = service.prepare(Provider::Openai, scope())?;
    let filtered = wait(&service, service.generate(negative.id, true, None)?).await?;
    ensure(
        filtered.counts.shelved == 1 && filtered.counts.rejected == 1,
        "Full shelf and rejection filters",
    )?;
    let export = service.export(true)?;
    ensure(
        export.contains("Northern Lights"),
        "CSV full source metadata",
    )?;
    let fallback = service.resolve(&selected)?;
    ensure(
        !fallback.exact && fallback.url.contains("music.amazon."),
        "Labeled Amazon fallback",
    )?;
    service.confirm_link(&selected, "https://music.amazon.fr/albums/B000000001")?;
    let exact = service.resolve(&selected)?;
    ensure(exact.exact, "Confirmed exact mapping")?;
    ensure(
        service
            .confirm_link(&selected, "https://example.invalid/dp/B000000001")
            .is_err(),
        "Untrusted exact links rejected",
    )?;
    let page = library::query::browse(&lib, library::query::Request::default())?;
    ensure(
        page.tracks.len() == 50 && page.matching_tracks == 70,
        "Bounded browsing",
    )?;
    let mut session = crate::session::Session::new(binary);
    session.play(&lib, &library::query::Request::default(), false, None)?;
    session.transport(&lib, crate::session::Action::Seek { seconds: 1. })?;
    session.transport(&lib, crate::session::Action::Pause {})?;
    let before = session.snapshot()?;
    let preview = service.preview_file(&selected).await?;
    session.catalog_preview(&lib, preview, "Northern Lights".into())?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let during = session.snapshot()?;
    ensure(
        during.preview && during.player.output == "wasapi",
        "Cached provider preview on real WASAPI",
    )?;
    let after = session.transport(&lib, crate::session::Action::Return {})?;
    ensure(
        !after.preview
            && after.player.paused
            && after.selection_count == 70
            && after.current.as_ref().map(|r| r.id) == before.current.as_ref().map(|r| r.id)
            && (after.player.position - before.player.position).abs() < 0.15,
        "Preview Return preserves local paused session",
    )?;
    session.persist(&lib)?;
    session.stop()?;
    let binary = std::env::current_exe()
        .map_err(err)?
        .parent()
        .ok_or("No binary directory")?
        .join("selecta-mpv.exe");
    let mut empty = crate::session::Session::transient(binary);
    empty.catalog_preview(
        &lib,
        service.preview_file(&selected).await?,
        "Empty queue preview".into(),
    )?;
    let empty_return = empty.transport(&lib, crate::session::Action::Return {})?;
    ensure(
        !empty_return.preview && !empty_return.player.running && empty_return.selection_count == 0,
        "Preview Return with no local queue",
    )?;
    let transfers = crate::transfer::Service::new(lib.clone())?;
    let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("No workspace")?
        .join(".local/selecta-m3-helper.exe");
    ensure(helper.is_file(), "Generated program helper installed")?;
    let cwd = lib.profile.join("generated/program-work");
    std::fs::create_dir_all(&cwd).map_err(err)?;
    wave(&cwd.join("seed.wav"), "Stub Ensemble", "Northern Lights")?;
    let (exe, _) = transfers.choice(helper, "executable")?;
    let (dir, _) = transfers.choice(cwd.clone(), "directory")?;
    let program = transfers.save_program(crate::transfer::ProgramDraft {
        id: None,
        label: "Journey helper".into(),
        executable_choice: Some(exe),
        arguments: vec!["success".into(), "{url}".into()],
        directory_choice: Some(dir),
        selected_root: false,
        root_id: None,
        auto_open: true,
    })?;
    let cancelled_link = service.run_record(
        transfers.clone(),
        selected.clone(),
        program.id,
        Some(root.id),
    )?;
    service.cancel(cancelled_link)?;
    ensure(
        wait(&service, cancelled_link).await?.state == "cancelled"
            && transfers.overview()?.jobs.is_empty(),
        "Cancel link resolution before any process is queued",
    )?;
    let lookup = service.run_record(
        transfers.clone(),
        selected.clone(),
        program.id,
        Some(root.id),
    )?;
    ensure(
        wait(&service, lookup).await?.state == "success",
        "Resolved record Run",
    )?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let overview = transfers.overview()?;
        if overview.review.is_some() {
            break;
        }
        ensure(Instant::now() < deadline, "Program auto-open review")?;
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    ensure(
        std::fs::read_to_string(cwd.join("received-args.txt"))
            .map_err(err)?
            .contains(&exact.url),
        "Copy and Run resolver URL parity",
    )?;
    ensure(
        lib.roots()?.iter().map(|r| r.tracks).sum::<i64>() == 70,
        "Program auto-open never auto-imports",
    )?;
    let review = transfers
        .overview()?
        .review
        .ok_or("Missing import review")?;
    let import = transfers.import(crate::transfer::ImportOptions {
        review_id: review.id,
        root_id: root.id,
        destination: String::new(),
        genre_from_destination: false,
        clean_comments: false,
        remove_sources: false,
    })?;
    loop {
        let overview = transfers.overview()?;
        let job = overview
            .jobs
            .iter()
            .find(|j| j.id == import)
            .ok_or("Missing import job")?;
        if !["queued", "running", "importing"].contains(&job.state.as_str()) {
            ensure(
                job.state == "complete",
                &format!("Import: {} {:?}", job.phase, job.warnings),
            )?;
            break;
        }
        ensure(Instant::now() < deadline, "Import completed")?;
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    ensure(
        service.record(&selected)?.state == "owned" && service.record(&noclip)?.state == "rejected",
        "Only newly imported matching Wishlist reconciled",
    )?;
    ensure(
        cwd.join("New Album/track.wav").is_file(),
        "Program original output retained",
    )?;
    service.save_appearance(shelf::Appearance {
        theme: "light".into(),
        scale: 120,
        font: "system".into(),
        custom: None,
    })?;
    let restored = Service::with_test_base(lib.clone(), Some(stub.base.clone()))?;
    ensure(
        restored.credential(Provider::Openai)?.as_deref() == Some("dummy-openai-isolated-secret")
            && restored.credential(Provider::Gemini)?.as_deref()
                == Some("dummy-gemini-isolated-secret"),
        "Provider credential separation and restart decrypt",
    )?;
    let encrypted: Vec<u8> = service
        .preferences()?
        .query_row(
            "SELECT encrypted FROM provider_credentials WHERE provider='openai'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    ensure(
        !encrypted.windows(6).any(|s| s == b"dummy-"),
        "DPAPI credential blob not plaintext",
    )?;
    for provider in Provider::ALL.into_iter().filter(|p| *p != Provider::Openai) {
        let r = service.prepare(provider, scope())?;
        for iteration in 0..8 {
            let j = wait(&service, service.generate(r.id, true, None)?).await?;
            ensure(
                j.state == "success",
                &format!(
                    "{} iteration {iteration} adapter {}: {:?}; attempts={}",
                    provider.key(),
                    j.state,
                    j.error,
                    j.attempts
                ),
            )?;
            if provider == Provider::Ollama {
                ensure(j.usage.total.is_none(), "Ollama total remains unknown")?;
            }
        }
    }
    let r = service.prepare(Provider::Openai, scope())?;
    stub.mode.store(2, Ordering::Relaxed);
    let malformed = wait(&service, service.generate(r.id, true, None)?).await?;
    ensure(
        malformed.state == "failed",
        "Malformed structured JSON surfaces error",
    )?;
    stub.mode.store(4, Ordering::Relaxed);
    let unauthorized = wait(&service, service.generate(r.id, true, None)?).await?;
    ensure(
        unauthorized.state == "failed" && unauthorized.attempts == 1,
        "Provider auth failure, no fallback",
    )?;
    stub.mode.store(3, Ordering::Relaxed);
    let id = service.generate(r.id, true, None)?;
    tokio::time::sleep(Duration::from_millis(80)).await;
    service.cancel(id)?;
    let cancelled = wait(&service, id).await?;
    ensure(
        cancelled.state == "cancelled" && cancelled.elapsed_ms < 1000.,
        "In-flight cancellation bounded",
    )?;
    service.select_provider(Provider::Openai)?;
    ensure(
        Service::with_test_base(lib.clone(), Some(stub.base.clone()))?.active_provider()?
            == Provider::Openai,
        "Active provider restored",
    )?;
    let mut restored_session = crate::session::Session::new(
        std::env::current_exe()
            .map_err(err)?
            .parent()
            .ok_or("No binary parent")?
            .join("selecta-mpv.exe"),
    );
    restored_session.restore(&lib)?;
    let snap = restored_session.snapshot()?;
    ensure(
        snap.selection_count == 70 && !snap.player.running && snap.player.paused,
        "Queue restart paused without audio process",
    )?;
    restored_session.stop()?;
    transfers.shutdown();
    service.shutdown();
    restored.shutdown();
    Ok(
        json!({"passed":true,"physicalOwnedAlbums":70,"boundedPage":50,"providerChecks":Provider::ALL.map(Provider::key),"privacyCompleteContext":true,"encryptedSeparatedCredentials":true,"retryAttempts":generated.attempts,"filterCounts":generated.counts,"usage":generated.usage,"cacheNoRequest":true,"progressiveCatalogShelfPreserved":true,"noClipRetained":true,"previewOutput":during.player.output,"previewReturnPreserved":true,"bulkUndo":true,"editionMappingAndFallback":true,"copyRunUrlParity":true,"newOutputExplicitImport":true,"newlyOwnedWishlistReconciled":true,"rejectedUnrelatedRetained":true,"pausedRestartQueue":snap.selection_count,"credentialAndAppearanceRestart":restored.appearance()?.scale==120,"malformedAndAuthErrors":true,"cancelElapsedMs":cancelled.elapsed_ms,"networkRequests":stub.requests.lock().map_err(|e| e.to_string())?.len(),"profile":lib.profile.display().to_string()}),
    )
}
