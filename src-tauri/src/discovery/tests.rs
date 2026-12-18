use super::*;
#[test]
fn clear_finished_ai_keeps_running_jobs_and_results() {
    let lib = isolated("clear-ai");
    let service = Service::new(lib.clone()).unwrap();
    let (finished, _) = service
        .start_job("generate", Provider::Ollama, "dummy".into())
        .unwrap();
    let (running, cancel) = service
        .start_job("generate", Provider::Ollama, "dummy".into())
        .unwrap();
    service.update(finished, |j| j.state = "success".into());
    service.data().unwrap().active_generation = Some(finished);
    lib.connect()
        .unwrap()
        .execute(
            "INSERT INTO discovery_cache(key,json,created) VALUES(?1,'{}',0)",
            [format!("job:{finished}")],
        )
        .unwrap();
    assert_eq!(service.clear_finished().unwrap(), 1);
    assert_eq!(
        service.current_generation().unwrap().unwrap().id,
        finished,
        "Clearing before the next renderer poll must preserve the canonical completion"
    );
    assert_eq!(
        service
            .jobs()
            .unwrap()
            .iter()
            .map(|j| j.id)
            .collect::<Vec<_>>(),
        vec![running]
    );
    service.cancel(running).unwrap();
    assert!(cancel.load(Ordering::Relaxed));
    assert_eq!(
        service.job_detail(finished, 0).unwrap()["promptCharacters"],
        0
    );
}
fn isolated(label: &str) -> Arc<library::Library> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    library::Library::new(&root).unwrap()
}
#[test]
fn workflow_destinations_are_real_scoped_remembered_and_revalidated() {
    let lib = isolated("workflow-targets");
    let mut roots = vec![];
    for name in ["First", "Second"] {
        let path = lib.profile.join("generated").join(name);
        std::fs::create_dir_all(path.join("Ambient")).unwrap();
        roots.push(lib.add_root(&path).unwrap().id);
    }
    lib.scan(None).unwrap();
    let service = Service::new(lib.clone()).unwrap();
    let transfers = crate::transfer::Service::new(lib.clone()).unwrap();
    let record = Record {
        id: hash("workflow"),
        origin: Some(Scope {
            reference: None,
            root_id: None,
            folder_id: None,
            genre: Some("Ambient".into()),
            distance: "adjacent".into(),
            direction: String::new(),
            count: 8,
            memory: None,
            ..Default::default()
        }),
        candidate: Candidate {
            artist: "New Artist".into(),
            title: "New Release".into(),
            kind: "album".into(),
            year: None,
            edition: None,
            genre: "Ambient".into(),
            connections: vec![],
            key_track: None,
            alt_artist: None,
            album: None,
            reason: None,
        },
        scope_label: "Ambient".into(),
        context_hash: hash("context"),
        provider: Provider::Ollama,
        model: "dummy".into(),
        catalog: Catalog::default(),
        created: timestamp(),
        state: "available".into(),
    };
    service.store_record(&record).unwrap();
    let choices = service.run_targets(&transfers, &record.id).unwrap();
    assert_eq!(
        choices["choices"].as_array().unwrap().len(),
        2,
        "Both genre folders are offered; no root is silently selected"
    );
    assert!(transfers
        .validate_destination(roots[0], "../Second")
        .is_err());
    assert!(transfers.validate_destination(roots[0], "Missing").is_err());
    assert!(service
        .send_record(&transfers, &record.id, 0, roots[0], "Ambient")
        .unwrap_err()
        .message()
        .contains("exact provider"));
    let choice = transfers.validate_destination(roots[1], "Ambient").unwrap();
    let key = service.destination_scope(&record).unwrap();
    service
        .preferences()
        .unwrap()
        .execute(
            "INSERT INTO discovery_destinations VALUES(?1,?2)",
            params![key, serde_json::to_string(&choice).unwrap()],
        )
        .unwrap();
    let remembered = service.run_targets(&transfers, &record.id).unwrap();
    assert_eq!(remembered["choices"].as_array().unwrap().len(), 1);
    assert_eq!(remembered["remembered"], true);
    std::fs::rename(
        lib.profile.join("generated/Second/Ambient"),
        lib.profile.join("generated/Second/Relocated"),
    )
    .unwrap();
    let stale = service.run_targets(&transfers, &record.id).unwrap();
    assert_eq!(
        stale["remembered"], false,
        "Stale destinations cannot remain selected"
    );
    assert_eq!(stale["choices"].as_array().unwrap().len(), 1);
    transfers.shutdown();
}
#[test]
fn cancelled_preview_preparation_stops_before_io() {
    let service = Service::new(isolated("preview-cancel")).unwrap();
    let first = service.begin_preview().unwrap();
    let second = service.begin_preview().unwrap();
    assert!(first.load(Ordering::Relaxed));
    assert!(!second.load(Ordering::Relaxed));
    service.cancel_preview();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(service.preview_file_for("not-a-record", &second));
    assert_eq!(result.unwrap_err().message(), "Cancelled");
}
fn test_config(model: &str) -> Config {
    Config {
        provider: Provider::Openai,
        model: model.into(),
        ollama_url: "http://127.0.0.1:11434".into(),
    }
}
#[test]
fn provider_preferences_save_during_library_writer_and_rollback_atomically() {
    let lib = isolated("provider-concurrency");
    let service = Service::new(lib.clone()).unwrap();
    let writer = lib.connect().unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    let worker = service.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let result = worker
            .save_config(
                test_config("new-model"),
                Some("dummy-concurrent-secret".into()),
            )
            .and_then(|_| {
                worker.save_appearance(shelf::Appearance {
                    theme: "light".into(),
                    scale: 120,
                    font: "system".into(),
                    custom: None,
                })
            });
        tx.send(result).unwrap();
    });
    let result = rx.recv_timeout(Duration::from_secs(2));
    writer.execute_batch("ROLLBACK").unwrap();
    thread.join().unwrap();
    result
        .expect("Provider preferences waited on the library writer")
        .unwrap();
    assert_eq!(service.config(Provider::Openai).unwrap().model, "new-model");
    assert_eq!(
        service.credential(Provider::Openai).unwrap().as_deref(),
        Some("dummy-concurrent-secret")
    );
    assert_eq!(service.appearance().unwrap().scale, 120);
    let prefs = service.preferences().unwrap();
    prefs.execute_batch("CREATE TRIGGER fail_config BEFORE INSERT ON provider_configs BEGIN SELECT RAISE(ABORT,'injected config failure'); END;").unwrap();
    assert!(service
        .save_config(
            test_config("failed-model"),
            Some("dummy-replacement".into())
        )
        .is_err());
    assert_eq!(
        service.credential(Provider::Openai).unwrap().as_deref(),
        Some("dummy-concurrent-secret")
    );
    assert_eq!(service.config(Provider::Openai).unwrap().model, "new-model");
    assert!(service.active_provider().unwrap() == Provider::Openai);
}
#[test]
fn m4_private_context_and_native_authority() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "m4-contract-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let lib = library::Library::new(&path).unwrap();
    let root = path.join("generated/music");
    let wav = root.join("Nested/private-name.wav");
    library::fixtures::create_wav(&wav, 0.1).unwrap();
    library::fixtures::tag(
        &wav,
        library::fixtures::Tags {
            title: "Private Track",
            artist: "ÉTÉ",
            album: "Owned",
            genre: "Ambient",
            year: 2026,
            track: 1,
            disc: 1,
            edition: "",
            picture: None,
        },
    )
    .unwrap();
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    let s = Service::new(lib.clone()).unwrap();
    s.save_config(
        Config {
            provider: Provider::Openai,
            model: "stub".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
        },
        Some("dummy-contract-secret".into()),
    )
    .unwrap();
    let review = s
        .prepare(
            Provider::Openai,
            Scope {
                reference: None,
                root_id: None,
                folder_id: None,
                genre: Some("Ambient".into()),
                distance: "safe".into(),
                direction: String::new(),
                count: 4,
                memory: None,
                ..Default::default()
            },
        )
        .unwrap();
    // Each distance adds its own fixed rule after the instructions, so Wild cannot read as Familiar.
    let safe_prompt = s.current_context(review.id).unwrap().prompt;
    assert!(safe_prompt.contains("distance is safe:"));
    assert!(!safe_prompt.contains("distance is wildcard:"));
    let wild = s
        .prepare(
            Provider::Openai,
            Scope {
                genre: Some("Ambient".into()),
                distance: "wildcard".into(),
                count: 4,
                ..Default::default()
            },
        )
        .unwrap();
    let wild_prompt = s.current_context(wild.id).unwrap().prompt;
    assert!(wild_prompt.contains("distance is wildcard:"));
    assert!(wild_prompt.contains("artist they do not own"));
    assert!(!wild_prompt.contains("distance is safe:"));
    let owned = library::query::browse(&lib, Default::default())
        .unwrap()
        .tracks[0]
        .clone();
    for reference in [
        Reference::Track { id: owned.id },
        Reference::Album {
            key: owned.album_key.clone(),
        },
        Reference::Artist {
            key: library::fold(&owned.artist),
        },
        Reference::Genre {
            name: owned.genre.clone(),
        },
    ] {
        let reference_review = s
            .prepare(
                Provider::Openai,
                Scope {
                    reference: Some(reference),
                    root_id: None,
                    folder_id: None,
                    genre: None,
                    distance: "safe".into(),
                    direction: String::new(),
                    count: 4,
                    memory: None,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(reference_review.albums, 1);
        let context = s.current_context(reference_review.id).unwrap();
        assert!(!context.prompt.contains("private-name"));
        assert!(!context.prompt.contains("C:\\"));
        assert!(context.prompt.contains("\"reference\""));
    }
    let context = s.current_context(review.id).unwrap();
    assert_eq!(context.albums.len(), 1);
    assert!(!context.prompt.contains("private-name"));
    assert!(!context.prompt.contains("C:\\"));
    // Memory search sends the description and taste only, and keeps tracks that carry a reason.
    let memory_review = s
        .prepare(
            Provider::Openai,
            Scope {
                reference: None,
                root_id: None,
                folder_id: None,
                genre: None,
                distance: "adjacent".into(),
                direction: String::new(),
                count: 3,
                memory: Some("night drive, neon, rain".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(memory_review.albums, 0);
    let memory = s.current_context(memory_review.id).unwrap();
    assert!(memory.prompt.contains("night drive, neon, rain"));
    assert!(!memory.prompt.contains("seedAlbums"));
    assert!(!memory.prompt.contains("private-name"));
    assert!(!memory.prompt.contains("C:\\"));
    let (found, counts) = s
        .filter(&memory, &json!({"records":[{"artist":"Kavinsky","title":"Nightcall","album":"OutRun","kind":"track","year":2010,"genre":"Synthwave","reason":"Neon night-drive pulse.","altArtist":null},{"artist":"Nobody","title":"No reason","album":"Nowhere","kind":"track","year":null,"genre":"Pop","reason":"","altArtist":null}]}), false)
        .unwrap();
    assert_eq!((found.len(), counts.invalid), (1, 1));
    assert_eq!(found[0].candidate.album.as_deref(), Some("OutRun"));
    // A playlist scope sends its tracks in order (no ids or paths) and can ask for tracks only.
    let playlist = library::playlists::create(&lib, "Late night").unwrap();
    library::playlists::add(&lib, playlist, &[owned.id]).unwrap();
    let playlist_review = s
        .prepare(
            Provider::Openai,
            Scope {
                playlist_id: Some(playlist),
                distance: "adjacent".into(),
                count: 4,
                want: "tracks".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((playlist_review.tracks, playlist_review.albums), (1, 1));
    assert_eq!(playlist_review.label, "Playlist · Late night");
    let tracks_context = s.current_context(playlist_review.id).unwrap();
    // Track seeds carry their album name; the albums are not sent again.
    assert!(tracks_context
        .prompt
        .contains("\"seedTracks\":[{\"album\":"));
    assert!(!tracks_context.prompt.contains("\"seedAlbums\":"));
    assert!(tracks_context
        .prompt
        .contains("Return only individual tracks"));
    assert!(!tracks_context.prompt.contains("private-name"));
    assert!(!tracks_context.prompt.contains("C:\\"));
    let (found, counts) = s
        .filter(&tracks_context, &json!({"records":[{"artist":"Kavinsky","title":"Nightcall","album":"OutRun","kind":"track","year":2010,"genre":"Synthwave","connections":[{"ownedKey":"t1","reason":"Same pulse."}]},{"artist":"Kavinsky","title":"OutRun","kind":"album","year":2013,"genre":"Synthwave","connections":[{"ownedKey":"t1","reason":"Same pulse."}]},{"artist":"Kavinsky","title":"Odd Look","album":"OutRun","kind":"track","year":2013,"genre":"Synthwave","connections":[{"ownedKey":"a1","reason":"Album ids are not sent here."}]}]}), false)
        .unwrap();
    assert_eq!((found.len(), counts.invalid), (1, 2));
    assert_eq!(found[0].candidate.kind, "track");
    // A connection to a seed track is stored as the album that track is on.
    assert_eq!(
        found[0].candidate.connections[0].owned_key,
        tracks_context.albums[0].key
    );
    // Liked only: no liked tracks is a clear error; once one is liked, only it is sent as a seed track.
    let liked_scope = || Scope {
        genre: Some(owned.genre.clone()),
        distance: "adjacent".into(),
        count: 4,
        liked_only: true,
        ..Default::default()
    };
    assert!(s
        .prepare(Provider::Openai, liked_scope())
        .is_err_and(|e| e.to_string().contains("No liked tracks")));
    library::collection::like(&lib, owned.id, true).unwrap();
    let liked_review = s.prepare(Provider::Openai, liked_scope()).unwrap();
    assert_eq!((liked_review.tracks, liked_review.albums), (1, 1));
    assert!(liked_review.label.ends_with(" · liked"));
    let liked_context = s.current_context(liked_review.id).unwrap();
    assert!(liked_context.prompt.contains("\"seedTracks\":[{"));
    assert!(liked_context
        .prompt
        .contains(&format!("\"title\":\"{}\"", owned.title)));
    assert!(liked_context
        .prompt
        .contains("only the tracks the listener liked"));
    // A scoped request sends its own seeds only: no library-wide taste or artist dump.
    assert!(!liked_context.prompt.contains("\"tasteProfile\":"));
    assert!(!liked_context.prompt.contains("alreadyOwnedArtists"));
    assert!(!liked_context.prompt.contains("\"liked\":true"));
    assert!(!liked_context.prompt.contains("\"seedAlbums\":"));
    assert!(s
        .prepare(
            Provider::Openai,
            Scope {
                genre: Some("Ambient".into()),
                distance: "adjacent".into(),
                count: 4,
                want: "singles".into(),
                ..Default::default()
            },
        )
        .is_err());
    let c = Candidate {
        artist: "été".into(),
        title: "Owned".into(),
        kind: "album".into(),
        year: Some(2026),
        edition: None,
        genre: "Ambient".into(),
        connections: vec![Connection {
            owned_key: "a1".into(),
            reason: "Shared textures".into(),
        }],
        key_track: None,
        alt_artist: None,
        album: None,
        reason: None,
    };
    assert!(s.owned(&c).unwrap());
    // A track from an owned album is owned, as is an owned album mislabelled as a track.
    let mut track = c.clone();
    track.kind = "track".into();
    track.title = "Unowned song".into();
    assert!(!s.owned(&track).unwrap());
    track.album = Some("Owned (Deluxe Edition)".into());
    assert!(s.owned(&track).unwrap());
    track.album = None;
    track.title = "Owned".into();
    assert!(s.owned(&track).unwrap());
    assert!(context.prompt.contains("\"seedAlbums\":[{"));
    assert!(!context.prompt.contains("\"seedTracks\":"));
    assert!(!context.prompt.contains(&context.albums[0].key));
    // Year, edition and edition-style title suffixes never hide an owned release.
    let mut reissue = c.clone();
    reissue.edition = Some("Remastered".into());
    reissue.year = Some(1999);
    reissue.title = "Owned (Deluxe Edition)".into();
    assert!(s.owned(&reissue).unwrap());
    reissue.title = "Owned - 2011 Remaster".into();
    assert!(s.owned(&reissue).unwrap());
    let mut different = c.clone();
    different.title = "Owned Again".into();
    assert!(!s.owned(&different).unwrap());
    assert_eq!(
        super::context::core_title("Loveless [2012 Remaster]"),
        super::context::core_title("Loveless - Remastered")
    );
    assert_ne!(
        super::context::core_title("Song - Part Two"),
        super::context::core_title("Song")
    );
    let(_,counts)=s.filter(&context,&json!({"records":[c,{"artist":"X","title":"Y","kind":"album","connections":[],"url":"https://invented.invalid"}]}),true).unwrap();
    assert_eq!(counts.owned, 1);
    assert_eq!(counts.invalid, 1);
    assert!(serde_json::from_value::<api::Action>(
        json!({"kind":"preview","id":"x","url":"https://arbitrary.invalid"})
    )
    .is_err());
    assert!(serde_json::from_value::<api::Action>(json!({"kind":"saveConfig","config":{"provider":"openai","model":"stub","ollamaUrl":"http://127.0.0.1:11434"},"key":null})).is_ok());
    assert_eq!(
        s.credential(Provider::Openai).unwrap().as_deref(),
        Some("dummy-contract-secret")
    );
    assert_eq!(s.credential(Provider::Gemini).unwrap(), None);
}
#[test]
fn m4_usage_counts_subsets_without_invented_totals() {
    let u = providers::usage(
        Provider::Openai,
        &json!({"usage":{"input_tokens":100,"output_tokens":30,"total_tokens":130,"input_tokens_details":{"cached_tokens":60},"output_tokens_details":{"reasoning_tokens":10}}}),
    );
    assert_eq!(u.total, Some(130));
    assert_eq!(u.cached, Some(60));
    let o = providers::usage(
        Provider::Ollama,
        &json!({"prompt_eval_count":8,"eval_count":5}),
    );
    assert_eq!(o.total, None);
    assert_eq!(o.output, Some(5));
    assert!(providers::local_url("http://example.com:11434").is_err());
    assert!(providers::local_url("http://127.0.0.1:11434").is_ok());
}
#[test]
fn added_providers_speak_their_own_wire_formats() {
    let schema = json!({"type":"object","properties":{"year":{"type":["integer","null"]}}});
    let a = providers::body(Provider::Anthropic, "claude-opus-5-5", "hi", &schema);
    assert_eq!(a["max_tokens"], 16000);
    assert_eq!(
        a["output_config"]["format"]["schema"]["properties"]["year"],
        json!({"anyOf":[{"type":"integer"},{"type":"null"}]})
    );
    let strict = providers::body(Provider::Mistral, "m", "hi", &schema);
    assert_eq!(strict["response_format"]["type"], "json_schema");
    assert_eq!(strict["messages"].as_array().unwrap().len(), 1);
    let loose = providers::body(Provider::Deepseek, "m", "hi", &schema);
    assert_eq!(loose["response_format"]["type"], "json_object");
    assert!(loose["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("JSON schema"));
    assert_eq!(
        providers::body(Provider::Openrouter, "x/y", "hi", &schema)["provider"]
            ["require_parameters"],
        true
    );
    let claude = json!({"content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"a\":1}"}],"stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":4,"cache_read_input_tokens":6}});
    assert_eq!(
        providers::content(Provider::Anthropic, &claude).unwrap(),
        "{\"a\":1}"
    );
    let u = providers::usage(Provider::Anthropic, &claude);
    assert_eq!((u.cached, u.total), (Some(6), Some(20)));
    assert!(providers::content(
        Provider::Anthropic,
        &json!({"content":[{"type":"text","text":"no"}],"stop_reason":"refusal"})
    )
    .is_err());
    let chat = json!({"choices":[{"message":{"content":"```json\n{\"a\":1}\n```"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":4,"total_tokens":14,"prompt_cache_hit_tokens":3}});
    assert_eq!(
        providers::content(Provider::Groq, &chat).unwrap(),
        "{\"a\":1}"
    );
    assert_eq!(providers::usage(Provider::Deepseek, &chat).cached, Some(3));
    assert!(providers::content(
        Provider::Xai,
        &json!({"choices":[{"message":{"content":"{\"a\":"},"finish_reason":"length"}]})
    )
    .is_err());
    for p in Provider::ALL {
        assert_eq!(Provider::from_index(Some(p.index())), p);
    }
    assert_eq!(Provider::from_index(Some(99)), Provider::Gemini);
    assert!(serde_json::from_value::<Provider>(json!("lmstudio"))
        .unwrap()
        .local());
}

#[test]
#[ignore = "Explicit public-catalog network and native mpv check; no account or paid provider"]
fn live_discovery_catalog_preview_and_music_links() {
    let lib = isolated("live-discovery");
    let service = Service::new(lib.clone()).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let mut observations=vec![];let mut preview_paths=vec![];
        for (artist,title,year) in [("Loscil","Plume",2006),("Jan Jelinek","Loop-Finding-Jazz-Records",2001),("GAS","Pop",2000)] {
            let candidate=Candidate{artist:artist.into(),title:title.into(),year:Some(year),edition:None,kind:"album".into(),genre:"Ambient".into(),key_track:None,alt_artist:None,connections:vec![],album:None,reason:None};
            let mut record=Record{id:candidate.key(),candidate,origin: None, scope_label:"Public catalog check".into(),context_hash:"public-test".into(),provider:Provider::Ollama,model:"no-model-called".into(),catalog:Catalog::default(),created:timestamp(),state:"available".into()};
            service.store_record(&record).unwrap();
            let(catalog,art)=service.lookup(&record,&AtomicBool::new(false)).await.unwrap();
            assert!(catalog.preview.is_some(),"{artist}/{title}: {}",catalog.detail);
            service.save_catalog(&record.id,&catalog).unwrap();record.catalog=catalog;
            let file=service.preview_file(&record.id).await.unwrap();
            assert!(std::fs::metadata(&file).unwrap().len()>1000);preview_paths.push((title.to_owned(),file.clone()));
            if artist=="Loscil"{let(d,_)=service.deezer_lookup(&record.candidate,&AtomicBool::new(false)).await.unwrap();assert!(d.preview.is_some(),"Live Deezer fallback");service.save_catalog(&record.id,&d).unwrap();let dz=service.preview_file(&record.id).await.unwrap();assert!(std::fs::metadata(&dz).unwrap().len()>1000);preview_paths.push(("Deezer Plume".into(),dz));service.save_catalog(&record.id,&record.catalog).unwrap();}
            let art_ok=if let Some(url)=art {service.artwork_for_test(&url).await.is_ok()}else{false};
            assert!(art_ok,"Real catalog artwork for {artist}/{title}");
            let link=service.resolve_music(&record.id,&AtomicBool::new(false)).await.unwrap();
            assert!(link.url.starts_with("https://music.amazon."));
            observations.push(json!({"artist":artist,"title":title,"catalog":record.catalog,"previewBytes":std::fs::metadata(&file).unwrap().len(),"artwork":art_ok,"amazon":link}));
        }
        std::fs::write(lib.profile.join("catalog-observations.json"),serde_json::to_string_pretty(&observations).unwrap()).unwrap();
        assert!(observations.iter().any(|v|v["amazon"]["exact"]==true),"At least one real direct Amazon Music mapping");
        let audio=lib.profile.with_extension("generated-music").join("local.wav");library::fixtures::create_wav(&audio,6.).unwrap();lib.add_root(audio.parent().unwrap()).unwrap();lib.scan(None).unwrap();
        let binary=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let mut session=crate::session::Session::new(binary);
        session.play(&lib,&library::query::Request::default(),false,None).unwrap();session.transport(&lib,crate::session::Action::Seek{seconds:1.}).unwrap();session.transport(&lib,crate::session::Action::Pause{}).unwrap();let before=session.snapshot().unwrap();
        for (title,file) in preview_paths {session.catalog_preview(&lib,file,title).unwrap();tokio::time::sleep(Duration::from_millis(400)).await;let state=session.snapshot().unwrap();assert!(state.preview&&state.player.running&&!state.player.paused&&state.player.duration>10.);}

        let after=session.transport(&lib,crate::session::Action::Return{}).unwrap();assert!(!after.preview&&after.player.paused&&after.selection_count==before.selection_count&&after.current.as_ref().map(|t|t.id)==before.current.as_ref().map(|t|t.id)&&(after.player.position-before.player.position).abs()<0.15);session.stop().unwrap();
        let report=json!({"passed":true,"noCredentialsOrGeneration":true,"realPreviewSwitchAndReturn":true,"records":observations});std::fs::write(lib.profile.join("live-discovery.json"),serde_json::to_string_pretty(&report).unwrap()).unwrap();println!("LIVE_DISCOVERY_REPORT={}",lib.profile.join("live-discovery.json").display());
    });
}

#[test]
fn progressive_catalog_failure_fallback_and_early_save() {
    let lib = isolated("catalog-progressive");
    let path = lib.profile.join("test-tone.wav");
    library::fixtures::create_wav(&path, 1.).unwrap();
    let stub = scenario::Stub::start(std::fs::read(path).unwrap()).unwrap();
    stub.mode.store(5, Ordering::Relaxed);
    let service = Service::with_test_base(lib.clone(), Some(stub.base.clone())).unwrap();
    let mut ids = vec![];
    for title in ["Broken Lookup", "Northern Lights", "Deezer Only"] {
        let c = Candidate {
            artist: "Stub Ensemble".into(),
            title: title.into(),
            kind: "album".into(),
            year: Some(1999),
            edition: None,
            genre: "Ambient".into(),
            connections: vec![],
            key_track: None,
            alt_artist: None,
            album: None,
            reason: None,
        };
        let r = Record {
            id: c.key(),
            candidate: c,
            origin: None,
            scope_label: "Test".into(),
            context_hash: "test".into(),
            provider: Provider::Ollama,
            model: "not-called".into(),
            catalog: Catalog::default(),
            created: timestamp(),
            state: "available".into(),
        };
        service.store_record(&r).unwrap();
        ids.push(r.id);
    }
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let id = service.hydrate(ids.clone(), true).unwrap();
        service.shelve(vec![ids[1].clone()], "wish").unwrap();
        for _ in 0..200 {
            if service
                .jobs()
                .unwrap()
                .iter()
                .any(|j| j.id == id && !["running", "retrying"].contains(&j.state.as_str()))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let job = service
            .jobs()
            .unwrap()
            .into_iter()
            .find(|j| j.id == id)
            .unwrap();
        assert_eq!(job.state, "success");
        assert_eq!(job.result_ids.len(), 3);
        // A finished lookup no longer points at a record, a store or a slow-search queue.
        assert!(job.current.is_none() && job.source.is_empty() && job.deeper.is_empty());
        let broken = service.record(&ids[0]).unwrap();
        assert_eq!(broken.catalog.status, "error");
        assert!(
            broken.catalog.detail.contains("503"),
            "{}",
            broken.catalog.detail
        );
        let playable = service.record(&ids[1]).unwrap();
        assert!(playable.catalog.preview.is_some());
        assert_eq!(playable.state, "wish");
        assert!(playable
            .catalog
            .artwork
            .as_ref()
            .is_some_and(|s| s.starts_with("data:image/jpeg;base64,")));
        assert!(playable.catalog.detail.contains("2026"));
        let dz = service.record(&ids[2]).unwrap();
        assert_eq!(dz.catalog.provider.as_deref(), Some("Deezer"));
        assert_eq!(dz.catalog.preview_track, Some(9001));
        let mut expired = dz.catalog.clone();
        expired.preview =
            Some("https://cdnt-preview.dzcdn.net/api/1/a.mp3?hdnea=exp=100~hmac=0".into());
        service.save_catalog(&ids[2], &expired).unwrap();
        assert!(service.preview_file(&ids[2]).await.unwrap().is_file());
        let renewed = service.record(&ids[2]).unwrap().catalog;
        assert!(
            renewed
                .preview
                .as_deref()
                .is_some_and(|u| u.ends_with("/preview/9001")),
            "Expired Deezer link is renewed from its track, not rematched"
        );
        assert_eq!(renewed.checked_at, expired.checked_at);
        let page = service.release_tracks(&ids[1], 0, false).await.unwrap();
        assert_eq!(page.total, 3, "Wrong release and edition are excluded");
        assert_eq!(page.tracks[0].title, "First Light");
        assert!(
            page.tracks[2].preview.is_none(),
            "Missing clips remain explicit"
        );
        assert!(service.release_tracks(&ids[1], 201, false).await.is_err());
        let cancel = AtomicBool::new(false);
        let first = service
            .track_preview_file(&ids[1], "Apple:1231", &cancel)
            .await
            .unwrap();
        let second = service
            .track_preview_file(&ids[1], "Apple:1232", &cancel)
            .await
            .unwrap();
        assert_ne!(
            first.0, second.0,
            "Distinct same-release clip cache entries"
        );
        assert!(second.1.contains("Second Light"));
        assert!(service
            .track_preview_file(&ids[1], "Apple:999", &cancel)
            .await
            .is_err());
        assert!(service
            .track_preview_file(&ids[1], "Apple:1233", &cancel)
            .await
            .is_err());
        let dz_page = service.release_tracks(&ids[2], 0, false).await.unwrap();
        assert_eq!(dz_page.total, 2);
        assert_eq!(dz_page.tracks[1].key, "Deezer:9002");
        // Deezer's ranks only show while Show popular tracks is on, and Apple listings have none.
        assert!(!dz_page.popular && dz_page.tracks[1].popularity.is_none());
        crate::library::collection::popular_tracks(&service.lib, true).unwrap();
        let dz_page = service.release_tracks(&ids[2], 0, false).await.unwrap();
        let places: Vec<_> = dz_page
            .tracks
            .iter()
            .map(|t| t.popularity.as_ref().map(|s| s.place))
            .collect();
        assert!(dz_page.popular);
        assert_eq!(places, [Some(2), Some(1)]);
        assert!(
            !service
                .release_tracks(&ids[1], 0, false)
                .await
                .unwrap()
                .popular
        );
        crate::library::collection::popular_tracks(&service.lib, false).unwrap();

        for (album, title, track_id, other_key) in [
            (&playable, "First Light", 1231, "Apple:1232"),
            (&dz, "Real Track", 9001, "Deezer:9002"),
        ] {
            let mut recommendation = album.clone();
            recommendation.candidate.kind = "track".into();
            recommendation.candidate.title = title.into();
            recommendation.candidate.edition = None;
            recommendation.id = recommendation.candidate.key();
            recommendation.catalog.id = Some(track_id);
            service.store_record(&recommendation).unwrap();
            let page = service
                .release_tracks(&recommendation.id, 0, false)
                .await
                .unwrap();
            assert!(
                page.release_title.is_some(),
                "Track recommendations expose their actual containing release"
            );
            assert!(
                page.tracks.iter().any(|t| t.key == other_key),
                "Other tracks from that release are browsable"
            );
            assert!(service
                .track_preview_file(&recommendation.id, other_key, &AtomicBool::new(false))
                .await
                .unwrap()
                .0
                .is_file());
        }
        let audio_cancel = service.begin_preview().unwrap();
        let gate = service.apple_gate.lock().await;
        let first_service = service.clone();
        let first_id = ids[1].clone();
        let first =
            tokio::spawn(async move { first_service.release_tracks(&first_id, 0, true).await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        let second_service = service.clone();
        let second_id = ids[1].clone();
        let second =
            tokio::spawn(async move { second_service.release_tracks(&second_id, 0, true).await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(gate);
        assert!(
            first.await.unwrap().is_err(),
            "New release cancels obsolete listing"
        );
        assert_eq!(second.await.unwrap().unwrap().total, 3);
        assert!(
            !audio_cancel.load(Ordering::Relaxed),
            "Listing cancellation cannot cancel audio"
        );

        assert!(dz.catalog.preview.is_some());
        stub.mode.store(0, Ordering::Relaxed);
        let retry = service.hydrate(vec![ids[0].clone()], true).unwrap();
        for _ in 0..200 {
            if service
                .jobs()
                .unwrap()
                .iter()
                .any(|j| j.id == retry && j.state != "running")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            service.record(&ids[0]).unwrap().catalog.status,
            "unverified"
        );
        let music = service
            .resolve_music(&ids[1], &AtomicBool::new(false))
            .await
            .unwrap();
        assert!(music.exact && music.url == "https://music.amazon.fr/albums/B000000001");
        assert_eq!(service.resolve(&ids[1]).unwrap().url, music.url);
        stub.mode.store(6, Ordering::Relaxed);
        let recover = service.hydrate(vec![ids[1].clone()], true).unwrap();
        for _ in 0..200 {
            if service
                .jobs()
                .unwrap()
                .iter()
                .any(|j| j.id == recover && j.state != "running")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            service.record(&ids[1]).unwrap().catalog.preview.is_some(),
            "Dropped metadata connection retried: {}; mode {}; requests {:?}",
            service.record(&ids[1]).unwrap().catalog.detail,
            stub.mode.load(Ordering::Relaxed),
            stub.requests.lock().unwrap()
        );
        assert_eq!(service.record(&ids[1]).unwrap().state, "wish");
    });
}

#[test]
fn loose_import_reconciles_only_its_newly_published_music() {
    let lib = isolated("loose-import-wishlist");
    let root = lib.profile.join("generated/Music");
    for name in ["Fresh/one.wav", "Older/two.wav"] {
        library::fixtures::create_wav(&root.join(name), 0.2).unwrap();
    }
    let root_id = lib.add_root(&root).unwrap().id;
    lib.scan(None).unwrap();
    let service = Service::new(lib.clone()).unwrap();
    let tracks = library::query::browse(&lib, Default::default())
        .unwrap()
        .tracks;
    for track in &tracks {
        let record = Record {
            id: hash(&track.album),
            candidate: Candidate {
                artist: track.album_artist.clone(),
                title: track.album.clone(),
                kind: "album".into(),
                year: track.year,
                edition: None,
                genre: track.genre.clone(),
                connections: vec![],
                key_track: None,
                alt_artist: None,
                album: None,
                reason: None,
            },
            origin: None,
            scope_label: "Fixture".into(),
            context_hash: hash("fixture"),
            provider: Provider::Openai,
            model: "dummy".into(),
            catalog: Catalog::default(),
            created: timestamp(),
            state: "available".into(),
        };
        service.store_record(&record).unwrap();
        service.shelve(vec![record.id], "wish").unwrap();
    }
    assert_eq!(
        shelf::reconcile_import(
            &lib,
            root_id,
            &[root.canonicalize().unwrap().join("Fresh/one.wav")]
        )
        .unwrap(),
        1
    );
    let db = lib.connect().unwrap();
    assert_eq!(
        db.query_row("SELECT state FROM shelf WHERE id=?", [hash("Fresh")], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "owned"
    );
    assert_eq!(
        db.query_row("SELECT state FROM shelf WHERE id=?", [hash("Older")], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "wish"
    );
    drop(db);
    // Still owned while the album is there; back on the Wishlist once it is deleted.
    assert_eq!(
        service.records(vec![hash("Fresh")]).unwrap()[0].state,
        "owned"
    );
    std::fs::remove_dir_all(root.join("Fresh")).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    assert_eq!(lib.prune_missing(&stop).unwrap(), 1);
    assert_eq!(
        service.records(vec![hash("Fresh")]).unwrap()[0].state,
        "wish"
    );
    assert_eq!(
        service.records(vec![hash("Older")]).unwrap()[0].state,
        "wish"
    );
}
#[test]
fn following_keeps_one_row_per_artist_and_its_first_date() {
    let service = Service::new(isolated("follow-artists")).unwrap();
    assert!(service.follow(0, "Nobody").is_err());
    assert!(service.follow(7, "  ").is_err());
    service.follow(7, "Band").unwrap();
    let first = service.following().unwrap();
    assert_eq!(first.len(), 1);
    service.follow(7, "Band (renamed)").unwrap();
    let again = service.following().unwrap();
    assert_eq!(again.len(), 1, "Following twice keeps one row");
    assert_eq!(again[0].name, "Band (renamed)");
    assert_eq!(
        again[0].added, first[0].added,
        "The first follow date is kept"
    );
    service.follow(9, "Other").unwrap();
    service.unfollow(7).unwrap();
    let left: Vec<_> = service
        .following()
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(left, [9]);
}
#[test]
fn following_announces_only_releases_listed_after_the_first_check() {
    let lib = isolated("follow-releases");
    let path = lib.profile.join("test-tone.wav");
    library::fixtures::create_wav(&path, 1.).unwrap();
    let stub = scenario::Stub::start(std::fs::read(path).unwrap()).unwrap();
    let service = Service::with_test_base(lib.clone(), Some(stub.base.clone())).unwrap();
    service.follow(77, "Stub Band").unwrap();
    tauri::async_runtime::block_on(async {
        service.check_followed(follow::CHECK_EVERY).await.unwrap();
        assert_eq!(
            service.following_new().unwrap(),
            0,
            "The first check is the baseline"
        );
        assert!(service.following().unwrap()[0].checked.is_some());
        assert_eq!(
            service.check_followed(follow::CHECK_EVERY).await.unwrap(),
            0,
            "An artist checked recently is not asked again"
        );
        stub.mode.store(7, Ordering::Relaxed);
        lib.connect()
            .unwrap()
            .execute("UPDATE followed_artists SET checked=1", [])
            .unwrap();
        service.set_singles(77, true).unwrap();
        service.set_auto_wish(true).unwrap();
        assert_eq!(
            service.check_followed(follow::CHECK_EVERY).await.unwrap(),
            3,
            "New Album, Next Album and (singles on) New Single"
        );
        assert_eq!(service.following_new().unwrap(), 3);
        let feed = service.following_feed(false).await.unwrap();
        let mut titles: Vec<_> = feed
            .records
            .iter()
            .map(|r| r.candidate.title.as_str())
            .collect();
        titles.sort();
        assert_eq!(
            titles,
            ["New Album", "New Single", "Next Album"],
            "Old reissues and new editions are not announced"
        );
        assert_eq!(feed.fresh.len(), 3);
        let next = feed
            .records
            .iter()
            .find(|r| r.candidate.title == "Next Album")
            .unwrap();
        assert_eq!(
            feed.upcoming.len(),
            1,
            "Only the release not out yet is upcoming"
        );
        assert!(feed.upcoming.contains_key(&next.id));
        assert!(feed.auto_wish);
        assert!(
            feed.records.iter().all(|r| r.state == "wish"),
            "New releases were saved to the Wishlist"
        );
        assert_eq!(
            service.following_new().unwrap(),
            0,
            "Opening the feed marks it seen"
        );
        let again = service.following_feed(false).await.unwrap();
        assert_eq!(again.records.len(), 3);
        assert!(again.fresh.is_empty());
        service.unfollow(77).unwrap();
        assert!(service
            .following_feed(false)
            .await
            .unwrap()
            .records
            .is_empty());
    });
}
#[test]
fn follow_suggestions_and_follow_by_exact_name() {
    let lib = isolated("follow-suggest");
    let root = lib.profile.join("generated/music");
    for (n, artist) in ["Loved Band", "Stub Band", "Various Artists"]
        .iter()
        .enumerate()
    {
        let wav = root.join(format!("{n}.wav"));
        library::fixtures::create_wav(&wav, 0.1).unwrap();
        library::fixtures::tag(
            &wav,
            library::fixtures::Tags {
                title: "Song",
                artist,
                album: "Record",
                genre: "Ambient",
                year: 2020,
                track: 1,
                disc: 1,
                edition: "",
                picture: None,
            },
        )
        .unwrap();
    }
    lib.add_root(&root).unwrap();
    lib.scan(None).unwrap();
    lib.connect()
        .unwrap()
        .execute(
            "UPDATE library_tracks SET favorite=1 WHERE artist='Loved Band'",
            [],
        )
        .unwrap();
    let path = lib.profile.join("test-tone.wav");
    library::fixtures::create_wav(&path, 1.).unwrap();
    let stub = scenario::Stub::start(std::fs::read(path).unwrap()).unwrap();
    let service = Service::with_test_base(lib.clone(), Some(stub.base.clone())).unwrap();
    let names = |s: &Service| -> Vec<String> {
        s.follow_suggestions()
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect()
    };
    assert_eq!(
        names(&service),
        ["Loved Band", "Stub Band"],
        "Liked first; Various Artists left out"
    );
    tauri::async_runtime::block_on(async {
        assert_eq!(
            service.follow_by_name("stub band").await.unwrap(),
            Some(77),
            "The exact name wins over a more popular near match"
        );
        assert_eq!(service.follow_by_name("Nobody").await.unwrap(), None);
    });
    assert_eq!(
        names(&service),
        ["Loved Band"],
        "Followed artists are not suggested"
    );
}
#[test]
fn unscoped_send_suggests_root_for_artist_folders_and_genre_folder_otherwise() {
    use lofty::{
        file::{AudioFile, TaggedFileExt},
        tag::Accessor,
    };
    let lib = isolated("workflow-layouts");
    let track = |path: PathBuf| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for n in 0..800 {
            w.write_sample((n % 64) as i16).unwrap();
        }
        w.finalize().unwrap();
        let mut parsed = lofty::read_from_path(&path).unwrap();
        if parsed.tags().is_empty() {
            parsed.insert_tag(lofty::tag::Tag::new(parsed.primary_tag_type()));
        }
        parsed
            .primary_tag_mut()
            .unwrap()
            .set_artist("Known Artist".into());
        parsed
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .unwrap();
    };
    let by_artist = lib.profile.join("generated/ByArtist");
    let by_genre = lib.profile.join("generated/ByGenre");
    track(by_artist.join("Known Artist/Old Album/a.wav"));
    track(by_genre.join("Techno/Known Artist/Album/b.wav"));
    let artist_root = lib.add_root(&by_artist).unwrap().id;
    let genre_root = lib.add_root(&by_genre).unwrap().id;
    lib.scan(None).unwrap();
    let service = Service::new(lib.clone()).unwrap();
    let transfers = crate::transfer::Service::new(lib.clone()).unwrap();
    let record = Record {
        id: hash("layouts"),
        origin: None,
        candidate: Candidate {
            artist: "known artist".into(),
            title: "New Release".into(),
            kind: "album".into(),
            year: None,
            edition: None,
            genre: String::new(),
            connections: vec![],
            key_track: None,
            alt_artist: None,
            album: None,
            reason: None,
        },
        scope_label: String::new(),
        context_hash: hash("context"),
        provider: Provider::Ollama,
        model: "dummy".into(),
        catalog: Catalog::default(),
        created: timestamp(),
        state: "available".into(),
    };
    service.store_record(&record).unwrap();
    let choices = service.run_targets(&transfers, &record.id).unwrap();
    let mut found = choices["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["rootId"].as_i64().unwrap(),
                c["destination"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    found.sort();
    let mut expected = vec![(artist_root, String::new()), (genre_root, "Techno".into())];
    expected.sort();
    assert_eq!(
        found, expected,
        "Artist/Album goes in the root, Genre/Artist/Album in the genre folder"
    );
    transfers.shutdown();
}
