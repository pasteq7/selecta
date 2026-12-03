//! M0 foundation commands (fixture catalog, transport, regression check). Harness builds only.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
#[tauri::command]
pub async fn seed_fixture(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
) -> Result<u32, Fault> {
    caller(&window)?;
    work(state.inner().clone(), |b| {
        fixture::wav(&b.profile.root)?;
        catalog::seed(&mut b.db)?;
        catalog::count(&b.db)
    })
    .await
}
#[tauri::command]
pub async fn query_catalog(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
    genre: String,
    after: u32,
    limit: u32,
) -> Result<catalog::Page, Fault> {
    caller(&window)?;
    work(state.inner().clone(), move |b| {
        catalog::query(&b.db, &genre, after, limit)
    })
    .await
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Play {},
    Pause {},
    Seek { seconds: f64 },
    Stop {},
}
impl Backend {
    fn transport(&mut self, action: Action) -> Result<player::Snapshot, String> {
        if matches!(action, Action::Stop {}) {
            if let Some(mut player) = self.player.take() {
                player.shutdown()?;
            }
            return Ok(player::Snapshot::default());
        }
        if self.player.is_none() {
            if !matches!(action, Action::Play {}) {
                return Err("Play the generated fixture first".into());
            }
            let path = self.profile.root.join("fixtures/foundation.wav");
            profile::reject_reparse(&path)?;
            if !path.is_file() {
                return Err("Generate the isolated fixture first".into());
            }
            let canonical = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
            if !canonical.starts_with(&self.profile.root) {
                return Err("Fixture escaped isolated profile".into());
            }
            self.player = Some(player::Player::start(&self.binary, &canonical)?);
        }
        let player = self.player.as_mut().ok_or("Player unavailable")?;
        match action {
            Action::Play {} => player.pause(false)?,
            Action::Pause {} => player.pause(true)?,
            Action::Seek { seconds } => player.seek(seconds)?,
            Action::Stop {} => {}
        }
        player.snapshot()
    }
}
#[tauri::command]
pub async fn transport(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
    action: Action,
    runtime: tauri::State<'_, library_api::Runtime>,
) -> Result<player::Snapshot, Fault> {
    caller(&window)?;
    library_api::foundation_work(state.inner().clone(), &runtime, move |b| {
        Ok(b.transport(action)?)
    })
    .await
}
#[tauri::command]
pub async fn player_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
) -> Result<player::Snapshot, Fault> {
    caller(&window)?;
    work(state.inner().clone(), |b| match b.player.as_mut() {
        Some(p) => p.snapshot(),
        None => Ok(player::Snapshot::default()),
    })
    .await
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    passed: bool,
    rows: u32,
    query_p50_ms: f64,
    query_p95_ms: f64,
    first_query_ms: f64,
    query_plan: String,
    pages_checked: u32,
    play_position: f64,
    paused_drift: f64,
    seek_position: f64,
    output: String,
    audio_params: serde_json::Value,
    engine_version: String,
    graceful_shutdown: bool,
    fixture_unchanged: bool,
}
fn verify(b: &mut Backend) -> Result<Verification, String> {
    if b.player.is_some() {
        b.transport(Action::Stop {})?;
    }
    catalog::seed(&mut b.db)?;
    let wav = fixture::wav(&b.profile.root)?;
    let bytes_before = std::fs::read(&wav).map_err(|e| e.to_string())?;
    let modified_before = std::fs::metadata(&wav)
        .and_then(|m| m.modified())
        .map_err(|e| e.to_string())?;
    let first = catalog::query(&b.db, "Ambient", 0, 50)?;
    let mut times = Vec::new();
    for i in 0..100 {
        let p = catalog::query(&b.db, "Ambient", i * 300, 50)?;
        if p.rows.len() != 50 {
            return Err("Query returned an unexpected page size".into());
        }
        times.push(p.elapsed_ms);
    }
    times.sort_by(f64::total_cmp);
    let mut cursor = 0;
    let mut total = 0;
    let mut pages = 0;
    loop {
        let page = catalog::query(&b.db, "Ambient", cursor, 50)?;
        total += page.rows.len();
        pages += 1;
        match page.next_after {
            Some(next) if next > cursor => cursor = next,
            None => break,
            _ => return Err("Nonadvancing catalog cursor".into()),
        }
    }
    if total != 16667
        || !first.plan.contains("idx_tracks_genre_id")
        || catalog::query(&b.db, "Ambient", 0, 51).is_ok()
    {
        return Err("Catalog bounds/index verification failed".into());
    }
    b.transport(Action::Play {})?;
    std::thread::sleep(Duration::from_millis(800));
    let played = b.player.as_mut().ok_or("Player unavailable")?.snapshot()?;
    if played.position < 0.2 || played.paused || played.output != "wasapi" {
        return Err(format!(
            "Native audio did not advance on WASAPI: {}",
            serde_json::to_string(&played).unwrap_or_default()
        ));
    }
    b.transport(Action::Pause {})?;
    std::thread::sleep(Duration::from_millis(100));
    let paused = b.player.as_mut().unwrap().snapshot()?;
    std::thread::sleep(Duration::from_millis(400));
    let paused_after = b.player.as_mut().unwrap().snapshot()?;
    let drift = (paused_after.position - paused.position).abs();
    if !paused_after.paused || drift > 0.05 {
        return Err("Pause verification failed".into());
    }
    b.transport(Action::Seek { seconds: 12. })?;
    std::thread::sleep(Duration::from_millis(150));
    let sought = b.player.as_mut().unwrap().snapshot()?;
    if (sought.position - 12.).abs() > 0.15 {
        return Err(format!("Seek verification failed: {}", sought.position));
    }
    let engine_version = b
        .player
        .as_mut()
        .unwrap()
        .get("mpv-version")?
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    b.transport(Action::Play {})?;
    std::thread::sleep(Duration::from_millis(300));
    if b.player.as_mut().unwrap().snapshot()?.position <= sought.position + 0.1 {
        return Err("Resume failed".into());
    }
    let graceful = b.player.take().unwrap().shutdown()?;
    let unchanged = std::fs::read(&wav).map_err(|e| e.to_string())? == bytes_before
        && std::fs::metadata(&wav)
            .and_then(|m| m.modified())
            .map_err(|e| e.to_string())?
            == modified_before;
    if !graceful || !unchanged {
        return Err("Graceful exit or read-only fixture verification failed".into());
    }
    Ok(Verification {
        passed: true,
        rows: catalog::count(&b.db)?,
        query_p50_ms: times[49],
        query_p95_ms: times[94],
        first_query_ms: first.elapsed_ms,
        query_plan: first.plan,
        pages_checked: pages,
        play_position: played.position,
        paused_drift: drift,
        seek_position: sought.position,
        output: played.output,
        audio_params: played.audio_params,
        engine_version,
        graceful_shutdown: graceful,
        fixture_unchanged: unchanged,
    })
}
#[tauri::command]
pub async fn verify_m0(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
    runtime: tauri::State<'_, library_api::Runtime>,
) -> Result<Verification, Fault> {
    caller(&window)?;
    library_api::foundation_work(state.inner().clone(), &runtime, |b| {
        let result = verify(b);
        if result.is_err() {
            if let Some(mut p) = b.player.take() {
                let _ = p.shutdown();
            }
        }
        let report = match &result {
            Ok(v) => serde_json::to_value(v).map_err(|e| e.to_string())?,
            Err(e) => json!({"passed":false,"error":e}),
        };
        let report_path = b.profile.root.join("native-report.json");
        profile::reject_reparse(&report_path)?;
        std::fs::write(
            report_path,
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(result?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_cannot_supply_paths_or_engine_commands() {
        assert!(serde_json::from_value::<Action>(
            json!({"kind":"play","path":"C:/other/music.wav"})
        )
        .is_err());
        assert!(
            serde_json::from_value::<Action>(json!({"kind":"raw","command":["run","cmd"]}))
                .is_err()
        );
        assert!(serde_json::from_value::<Action>(json!({"kind":"seek","seconds":12})).is_ok());
    }
}
