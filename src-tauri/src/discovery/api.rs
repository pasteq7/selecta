use super::*;
use crate::{caller, Fault};
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    SelectProvider {
        provider: Provider,
    },
    DiscoveryPreferences {
        preferences: preferences::DiscoveryPreferences,
    },
    PromptInstructions {},
    SavePromptInstructions {
        instructions: preferences::PromptInstructions,
    },
    SaveConfig {
        config: Config,
        key: Option<String>,
    },
    Check {
        provider: Provider,
    },
    Prepare {
        provider: Provider,
        scope: Scope,
    },
    Context {
        id: u64,
        offset: usize,
    },
    Generate {
        context_id: u64,
        fresh: bool,
        explain: Option<String>,
    },
    Cancel {
        id: u64,
    },
    ClearFinished {},
    YtDlpStatus {},
    YtDlpStep {},
    YtDlpUpdateAvailable {},
    InstallYtDlp {},
    UpdateYtDlp {},
    UninstallYtDlp {},
    CancelGeneration {},
    CancelPreview {},
    Records {
        ids: Vec<String>,
    },
    Hydrate {
        ids: Vec<String>,
        retry: bool,
    },
    Shelve {
        ids: Vec<String>,
        state: String,
    },
    Undo {
        token: String,
    },
    Shelf {
        state: String,
        group: String,
        offset: usize,
    },
    Export {
        csv: bool,
    },
    Inspect {
        id: u64,
        offset: usize,
    },
    Appearance {
        appearance: shelf::Appearance,
    },
    Resolve {
        id: String,
    },
    ConfirmLink {
        id: String,
        url: String,
    },
    ClearLink {
        id: String,
    },
    Copy {
        id: String,
    },
    Open {
        id: String,
        link_kind: String,
    },
    PreviewSources {
        id: String,
        #[serde(default)]
        retry: bool,
    },
    ChoosePreview {
        id: String,
        source: String,
    },
    StoreLinks {
        id: String,
        #[serde(default)]
        retry: bool,
    },
    OpenStore {
        id: String,
        store: String,
    },
    CopyStore {
        id: String,
        store: String,
    },
    Run {
        id: String,
        program_id: u64,
        root_id: Option<i64>,
    },
    Preview {
        id: String,
        #[serde(default)]
        track_key: Option<String>,
    },
    ReleaseTracks {
        id: String,
        offset: usize,
        #[serde(default)]
        retry: bool,
    },
    RunTargets {
        id: String,
    },
    SearchCatalog {
        query: String,
    },
    ArtistAlbums {
        id: i64,
        name: String,
        #[serde(default)]
        release_type: Option<String>,
    },
    Follow {
        id: i64,
        name: String,
    },
    Unfollow {
        id: i64,
    },
    Following {},
    FollowingFeed {
        #[serde(default)]
        check: bool,
    },
    FollowSingles {
        id: i64,
        on: bool,
    },
    FollowAutoWish {
        on: bool,
    },
    FollowSuggestions {},
    FollowByName {
        name: String,
    },
    Send {
        id: String,
        program_id: u64,
        root_id: i64,
        destination: String,
    },
    Folders {
        root_id: Option<i64>,
        offset: usize,
        #[serde(default)]
        prefix: String,
    },
}
#[tauri::command]
pub async fn discovery_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
) -> std::result::Result<Value, Fault> {
    caller(&window)?;
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        Ok(json!({"providers":s.configurations()?,"activeProvider":s.active_provider()?,"jobs":s.jobs()?,"generation":s.current_generation()?,"appearance":s.appearance()?,"discoveryPreferences":s.discovery_preferences()?,"youtubeReady":super::fallback::youtube_ready(),"followNew":s.following_new()?}))
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn discovery_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
    transfers: tauri::State<'_, Arc<crate::transfer::Service>>,
    action: Action,
) -> std::result::Result<Value, Fault> {
    caller(&window)?;
    let s = state.inner().clone();
    let music_action = match &action {
        Action::Resolve { id } | Action::Copy { id } => Some(id.clone()),
        Action::Open { id, link_kind } if link_kind == "amazon" => Some(id.clone()),
        _ => None,
    };
    if let Action::YtDlpUpdateAvailable {} = action {
        return super::ytdlp::update_available(&s)
            .await
            .map(|available| json!(available))
            .map_err(Into::into);
    }
    let kind_is_open = matches!(action, Action::OpenStore { .. });
    match action {
        Action::PreviewSources { id, retry } => {
            return s
                .preview_sources(&id, retry)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(err))
                .map_err(Into::into)
        }
        Action::ChoosePreview { id, source } => {
            return s
                .choose_preview(&id, &source)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(err))
                .map_err(Into::into)
        }
        Action::StoreLinks { id, retry } => {
            return s
                .store_links(&id, retry)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(err))
                .map_err(Into::into)
        }
        Action::OpenStore { id, store } | Action::CopyStore { id, store } => {
            let open = kind_is_open;
            let link = s.store_link(&id, &store).await.map_err(Fault::from)?;
            return tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
                if open {
                    catalog::open_browser(&link.url)?;
                } else {
                    catalog::clipboard(&link.url)?;
                }
                serde_json::to_value(link).map_err(err)
            })
            .await
            .map_err(|e| Fault::from(e.to_string()))?
            .map_err(Into::into);
        }
        _ => (),
    }
    if let Some(id) = music_action {
        let link = s
            .resolve_music(&id, &AtomicBool::new(false))
            .await
            .map_err(Fault::from)?;
        return tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
            match action {
                Action::Copy { .. } => catalog::clipboard(&link.url)?,
                Action::Open { .. } => catalog::open_browser(&link.url)?,
                _ => (),
            }
            serde_json::to_value(link).map_err(err)
        })
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into);
    }
    if let Action::ReleaseTracks { id, offset, retry } = action {
        return s
            .release_tracks(&id, offset, retry)
            .await
            .and_then(|v| serde_json::to_value(v).map_err(err))
            .map_err(Into::into);
    }
    if let Action::SearchCatalog { query } = &action {
        return s
            .search_catalog(query)
            .await
            .and_then(|v| serde_json::to_value(v).map_err(err))
            .map_err(Into::into);
    }
    if let Action::ArtistAlbums {
        id,
        name,
        release_type,
    } = &action
    {
        return s
            .artist_albums(*id, name, release_type.as_deref())
            .await
            .and_then(|v| serde_json::to_value(v).map_err(err))
            .map_err(Into::into);
    }
    if let Action::FollowingFeed { check } = action {
        return s
            .following_feed(check)
            .await
            .and_then(|v| serde_json::to_value(v).map_err(err))
            .map_err(Into::into);
    }
    if let Action::FollowByName { name } = &action {
        let id = s.follow_by_name(name).await.map_err(Fault::from)?;
        return s
            .following()
            .map(|artists| json!({ "followed": id, "artists": artists }))
            .map_err(Into::into);
    }
    if let Action::Follow { id, name } = &action {
        s.follow(*id, name).map_err(Fault::from)?;
        s.baseline_followed();
        return s
            .following()
            .and_then(|v| serde_json::to_value(v).map_err(err))
            .map_err(Into::into);
    }
    if let Action::Preview { id, track_key } = action {
        let cancel = s.begin_preview().map_err(Fault::from)?;
        let (path, label) = if let Some(key) = track_key {
            super::urgent(s.track_preview_file(&id, &key, &cancel))
                .await
                .map_err(Fault::from)?
        } else {
            let path = super::urgent(s.preview_file_for(&id, &cancel))
                .await
                .map_err(Fault::from)?;
            let r = s.record(&id).map_err(Fault::from)?;
            (
                path,
                format!(
                    "{} · {}",
                    r.candidate.artist,
                    r.catalog
                        .preview_title
                        .as_deref()
                        .unwrap_or(&r.candidate.title)
                ),
            )
        };
        let lib = runtime.lib.clone();
        let session = runtime.session.clone();
        let gate = runtime.gate.clone();
        return tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
            let _guard = gate.lock().map_err(|_| "Playback unavailable")?;
            s.cancelled(&cancel)?;
            let snapshot = session
                .lock()
                .map_err(|_| "Playback unavailable")?
                .catalog_preview(&lib, path, label)?;
            serde_json::to_value(snapshot).map_err(err)
        })
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into);
    }
    let transfers = transfers.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        Ok(match action {
            Action::DiscoveryPreferences { preferences } => {
                s.save_discovery_preferences(preferences)?;
                Value::Null
            }
            Action::PromptInstructions {} => {
                json!({"own":s.prompt_instructions()?,"defaults":{"discovery":super::context::INSTRUCTIONS,"memory":super::context::MEMORY_INSTRUCTIONS}})
            }
            Action::SavePromptInstructions { instructions } => {
                s.save_prompt_instructions(instructions)?;
                Value::Null
            }
            Action::SelectProvider { provider } => {
                s.select_provider(provider)?;
                Value::Null
            }
            Action::SaveConfig { config, key } => {
                s.save_config(config, key)?;
                Value::Null
            }
            Action::Check { provider } => json!(s.check(provider)?),
            Action::Prepare { provider, scope } => {
                serde_json::to_value(s.prepare(provider, scope)?).map_err(err)?
            }
            Action::Context { id, offset } => s.context_page(id, offset)?,
            Action::Generate {
                context_id,
                fresh,
                explain,
            } => json!(s.generate(context_id, fresh, explain)?),
            Action::ClearFinished {} => json!(s.clear_finished()?),
            Action::YtDlpStatus {} => json!(super::ytdlp::status()),
            Action::YtDlpStep {} => json!(super::ytdlp::step()),
            Action::InstallYtDlp {} => json!(super::ytdlp::install()?),
            Action::UpdateYtDlp {} => {
                let (status, updated) = super::ytdlp::update()?;
                json!({"status": status, "updated": updated})
            }
            Action::UninstallYtDlp {} => json!(super::ytdlp::uninstall()?),
            Action::Cancel { id } => {
                s.cancel(id)?;
                Value::Null
            }
            Action::CancelPreview {} => {
                s.cancel_preview();
                Value::Null
            }
            Action::CancelGeneration {} => {
                s.cancel_discovery();
                Value::Null
            }
            Action::Records { ids } => serde_json::to_value(s.records(ids)?).map_err(err)?,
            Action::Hydrate { ids, retry } => json!(s.hydrate(ids, retry)?),
            Action::Shelve { ids, state } => json!(s.shelve(ids, &state)?),
            Action::Undo { token } => json!(s.undo(&token)?),
            Action::Shelf {
                state,
                group,
                offset,
            } => s.shelf_page(&state, &group, offset)?,
            Action::Inspect { id, offset } => s.job_detail(id, offset)?,
            Action::Appearance { appearance } => {
                s.save_appearance(appearance)?;
                Value::Null
            }
            Action::Resolve { id } => serde_json::to_value(s.resolve(&id)?).map_err(err)?,
            Action::ConfirmLink { id, url } => {
                s.confirm_link(&id, &url)?;
                Value::Null
            }
            Action::ClearLink { id } => {
                s.clear_link(&id)?;
                Value::Null
            }
            Action::Copy { id } => {
                let link = s.resolve(&id)?;
                catalog::clipboard(&link.url)?;
                serde_json::to_value(link).map_err(err)?
            }
            Action::Open { id, link_kind } => {
                let url = s.browser_link(&id, &link_kind)?;
                catalog::open_browser(&url)?;
                Value::Null
            }
            Action::Run {
                id,
                program_id,
                root_id,
            } => json!(s.run_record(transfers, id, program_id, root_id)?),
            Action::RunTargets { id } => s.run_targets(&transfers, &id)?,
            Action::Send {
                id,
                program_id,
                root_id,
                destination,
            } => {
                let run = s.send_record(&transfers, &id, program_id, root_id, &destination)?;
                s.count_run_tracks(transfers, id, run);
                json!(run)
            }
            Action::Preview { .. }
            | Action::PreviewSources { .. }
            | Action::ChoosePreview { .. }
            | Action::StoreLinks { .. }
            | Action::OpenStore { .. }
            | Action::CopyStore { .. }
            | Action::YtDlpUpdateAvailable {}
            | Action::ReleaseTracks { .. }
            | Action::SearchCatalog { .. }
            | Action::ArtistAlbums { .. }
            | Action::Follow { .. }
            | Action::FollowByName { .. }
            | Action::FollowingFeed { .. } => unreachable!(),
            Action::Export { csv } => export_wishlist(&s, &window, csv)?,
            Action::Unfollow { id } => {
                s.unfollow(id)?;
                serde_json::to_value(s.following()?).map_err(err)?
            }
            Action::Following {} => serde_json::to_value(s.following()?).map_err(err)?,
            Action::FollowSingles { id, on } => {
                s.set_singles(id, on)?;
                serde_json::to_value(s.following()?).map_err(err)?
            }
            Action::FollowAutoWish { on } => {
                s.set_auto_wish(on)?;
                json!(on)
            }
            Action::FollowSuggestions {} => {
                serde_json::to_value(s.follow_suggestions()?).map_err(err)?
            }
            Action::Folders {
                root_id,
                offset,
                prefix,
            } => list_folders(&s, root_id, offset, prefix)?,
        })
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}

fn export_wishlist(s: &super::Service, window: &tauri::WebviewWindow, csv: bool) -> Result<Value> {
    let text = s.export(csv)?;
    let picker = rfd::FileDialog::new()
        .set_parent(window)
        .set_file_name(if csv {
            "Selecta-Wishlist.csv"
        } else {
            "Selecta-Wishlist.txt"
        });
    if let Some(path) = picker.save_file() {
        crate::profile::reject_reparse(&path)?;
        let parent = path
            .parent()
            .ok_or("Missing export parent")?
            .canonicalize()
            .map_err(err)?;
        if !path
            .extension()
            .is_some_and(|e| e == if csv { "csv" } else { "txt" })
            || s.lib
                .roots()?
                .iter()
                .any(|r| std::fs::canonicalize(&r.path).is_ok_and(|root| parent.starts_with(root)))
        {
            return Err("Export as text/CSV outside all music roots".into());
        }
        std::fs::write(path, text).map_err(err)?;
        Ok(json!("Wishlist exported"))
    } else {
        Ok(Value::Null)
    }
}

fn list_folders(
    s: &super::Service,
    root_id: Option<i64>,
    offset: usize,
    prefix: String,
) -> Result<Value> {
    if prefix.len() > 256 || offset > 100000 {
        return Err("Folder offset too large".into());
    }
    let db = s.lib.connect()?;
    let mut stmt = db.prepare(FOLDERS_SQL).map_err(err)?;
    let rows = stmt
        .query_map(params![root_id, offset as i64, prefix], |r| {
            let label: String = r.get(2)?;
            let folder: String = r.get(1)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "label": format!("{label} · {folder}")}))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(json!(rows))
}

const FOLDERS_SQL: &str =
    "SELECT f.id,CASE WHEN f.relative='' THEN f.name ELSE f.relative END,r.label FROM folders f JOIN roots r ON r.id=f.root_id WHERE f.removed=0 AND (?1 IS NULL OR f.root_id=?1) AND instr(lower(f.relative || f.name || r.label),lower(?3))>0 ORDER BY r.label,f.path_key LIMIT 50 OFFSET ?2";
