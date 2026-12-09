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
    ChooseSources {
        source_kind: String,
    },
    Dismiss {
        id: u64,
    },
    Destinations {
        root_id: i64,
        search: String,
        offset: usize,
    },
    GenreFolders {},
    Import {
        options: ImportOptions,
    },
    Retry {
        id: u64,
    },
    FreshPlan {
        id: u64,
    },
    StartFresh {
        id: u64,
    },
    ChooseProgram {
        choice_kind: String,
    },
    SaveCommand {
        draft: super::command_line::CommandDraft,
    },
    CheckCommand {
        command_line: String,
    },
    SaveProgram {
        draft: ProgramDraft,
    },
    DeleteProgram {
        id: u64,
    },
    Run {
        program_id: u64,
        url: String,
        root_id: Option<i64>,
    },
    Cancel {
        id: u64,
    },
    Remove {
        id: u64,
    },
    ClearFinished {},
    RemoveImported {
        id: u64,
    },
    Log {
        id: u64,
    },
    Watch {
        id: u64,
    },
    OpenLink {
        id: u64,
    },
    Handoff {
        id: u64,
    },
    SkipHandoff {
        id: u64,
    },
}
#[tauri::command]
pub fn transfer_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
) -> std::result::Result<Overview, Fault> {
    caller(&window)?;
    state.overview().map_err(Into::into)
}
#[tauri::command]
pub async fn transfer_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
    discovery: tauri::State<'_, Arc<crate::discovery::Service>>,
    action: Action,
) -> std::result::Result<serde_json::Value, Fault> {
    caller(&window)?;
    let service = state.inner().clone();
    let discovery = discovery.inner().clone();
    let session = runtime.session.clone();
    let gate = runtime.gate.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value> {
        let value = match action {
            Action::ChooseSources { source_kind } => {
                let picker = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Choose import sources; originals stay until a verified import");
                let paths = match source_kind.as_str() {
                    "folder" => picker.pick_folder().map(|p| vec![p]),
                    "zip" => picker.add_filter("ZIP archives", &["zip"]).pick_files(),
                    _ => return Err("Choose folder or zip".into()),
                };
                if let Some(paths) = paths {
                    serde_json::to_value(service.sources(paths, None)?).map_err(err)?
                } else {
                    serde_json::Value::Null
                }
            }
            Action::Dismiss { id } => {
                service.dismiss(id)?;
                serde_json::Value::Null
            }
            Action::Destinations {
                root_id,
                search,
                offset,
            } => {
                serde_json::to_value(service.destinations(root_id, search, offset)?).map_err(err)?
            }
            Action::GenreFolders {} => {
                serde_json::to_value(service.genre_folders()?).map_err(err)?
            }
            Action::Import { options } => serde_json::json!(service.import(options)?),
            Action::Retry { id } => {
                if service.is_program(id)? {
                    service.retry_run(id)?;
                    serde_json::Value::Null
                } else {
                    serde_json::to_value(service.retry(id)?).map_err(err)?
                }
            }
            Action::FreshPlan { id } => {
                serde_json::to_value(service.fresh_plan(id)?).map_err(err)?
            }
            Action::StartFresh { id } => {
                service.start_fresh(id)?;
                serde_json::Value::Null
            }
            Action::ChooseProgram { choice_kind } => {
                let picker = rfd::FileDialog::new().set_parent(&window);
                let path = match choice_kind.as_str() {
                    "executable" => picker
                        .set_title("Choose the external executable")
                        .add_filter("Windows executable", &["exe"])
                        .pick_file(),
                    "directory" => picker
                        .set_title("Choose the program working directory")
                        .pick_folder(),
                    _ => return Err("Unknown program choice".into()),
                };
                if let Some(path) = path {
                    let (id, label) = service.choice(path, &choice_kind)?;
                    serde_json::json!({"id":id,"label":label})
                } else {
                    serde_json::Value::Null
                }
            }
            Action::SaveCommand { draft } => {
                serde_json::to_value(service.save_command(draft)?).map_err(err)?
            }
            Action::CheckCommand { command_line } => {
                let mut words = super::command_line::parse(&command_line)?;
                let path = super::command_line::resolve(&words.remove(0))?;
                serde_json::json!({"executable":library::display_path(&path),"arguments":words.len(),"detail":"Executable found and arguments parsed. No process was started."})
            }
            Action::SaveProgram { draft } => {
                serde_json::to_value(service.save_program(draft)?).map_err(err)?
            }
            Action::DeleteProgram { id } => {
                service.delete_program(id)?;
                serde_json::Value::Null
            }
            Action::Run {
                program_id,
                url,
                root_id,
            } => {
                let run = service.enqueue_run(program_id, url.clone(), root_id)?;
                discovery.describe_link_run(service.clone(), url, run);
                serde_json::json!(run)
            }
            Action::Cancel { id } => {
                service.cancel(id)?;
                serde_json::Value::Null
            }
            Action::OpenLink { id } => {
                service.open_run_link(id)?;
                serde_json::Value::Null
            }
            Action::Remove { id } => {
                service.remove(id)?;
                serde_json::Value::Null
            }
            Action::ClearFinished {} => serde_json::json!(service.clear_finished()?),
            Action::RemoveImported { id } => {
                service.remove_imported_guarded(id, |job| {
                    let gate_guard = gate.lock().map_err(|_| "Playback unavailable")?;
                    let mut player = session.lock().map_err(|_| "Player unavailable")?;
                    let snapshot = player.snapshot()?;
                    if !snapshot.preview {
                        if let Some(track) = snapshot.current {
                            if job.root_id == Some(track.root_id) {
                                let path = service.root(track.root_id)?.join(&track.relative);
                                if job.published.iter().any(|p| fs::within(&path, p)) {
                                    player.stop()?;
                                }
                            }
                        }
                    }
                    Ok((gate_guard, player))
                })?;
                serde_json::Value::Null
            }
            Action::Log { id } => serde_json::json!(service.log(id)?),
            Action::Watch { id } => serde_json::to_value(service.watch(id)?).map_err(err)?,
            Action::Handoff { id } => serde_json::to_value(service.handoff(id)?).map_err(err)?,
            Action::SkipHandoff { id } => {
                service.skip_handoff(id)?;
                serde_json::Value::Null
            }
        };
        Ok(value)
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}
