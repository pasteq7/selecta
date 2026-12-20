//! The commands of the Phone page. None waits for the phone: the service's worker does, and
//! `devices-changed` says when to read the status again.
use super::{
    service::{Change, Service, Status},
    *,
};
use crate::{library::choices, main_caller, Fault};
use std::{sync::Arc, time::Duration};

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    Look {},
    Save {
        target: i64,
        settings: Settings,
    },
    Check {
        target: i64,
    },
    Folders {
        target: i64,
        folder: String,
    },
    Sync {
        target: i64,
    },
    Cancel {},
    Dismiss {},
    Changes {
        target: i64,
        change: Change,
        offset: usize,
    },
    /// Genres, artists and albums of the library to choose from.
    Find {
        of: Option<choices::Kind>,
        text: String,
        offset: usize,
    },
    /// How many songs each of these has.
    Count {
        sources: Vec<Source>,
    },
}

#[tauri::command]
pub fn device_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
) -> std::result::Result<Status, Fault> {
    main_caller(&window)?;
    state.status().map_err(Into::into)
}

#[tauri::command]
pub async fn device_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
    action: Action,
) -> std::result::Result<serde_json::Value, Fault> {
    main_caller(&window)?;
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value> {
        match action {
            Action::Look {} => service.look(Duration::ZERO),
            Action::Save { target, settings } => service.save(target, settings)?,
            Action::Check { target } => service.check(target),
            Action::Sync { target } => service.sync(target)?,
            Action::Cancel {} => service.cancel(),
            Action::Dismiss {} => service.dismiss(),
            Action::Folders { target, folder } => {
                return serde_json::to_value(service.folders(target, &folder)?).map_err(err)
            }
            Action::Changes {
                target,
                change,
                offset,
            } => {
                return serde_json::to_value(service.changes(target, change, offset)?).map_err(err)
            }
            Action::Find { of, text, offset } => {
                return serde_json::to_value(service.choices(of, &text, offset)?).map_err(err)
            }
            Action::Count { sources } => {
                return serde_json::to_value(service.count(&sources)?).map_err(err)
            }
        }
        Ok(serde_json::Value::Null)
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}
