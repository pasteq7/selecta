use crate::{caller, library, session, Fault};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub struct Runtime {
    pub like_plans: Arc<Mutex<library::collection::LikePlans>>,
    pub lib: Arc<library::Library>,
    pub session: Arc<Mutex<session::Session>>,
    pub stop: Arc<AtomicBool>,
    pub gate: Arc<Mutex<()>>,
    /// Album the artwork picker is open for; image drops go there, not to music import.
    pub artwork_target: Arc<Mutex<Option<String>>>,
    pub artwork_drop: Arc<Mutex<Option<serde_json::Value>>>,
    pub status: Arc<PlayerStatus>,
    pub push: Arc<crate::push::Push>,
}

/// Owns the player status. The mpv round trips stay on this worker, which refreshes the snapshot
/// every `REFRESH` while a window is visible (or something read it in the last `WARM`) and pushes it
/// to the windows (`push::PLAYER_STATUS`): at once when anything but the position changed, and
/// every `PROGRESS` while playing so the position moves. Nothing is sent while paused and idle.
///
/// `library_player` stays as a synchronous one-off read (on show, and for the harness). Async Tauri
/// commands drop their webview on a worker thread, which races Tauri's non-thread-safe `Rc` and can
/// crash the app (STATUS_ILLEGAL_INSTRUCTION). Only a stale snapshot waits at most `STATUS_WAIT`
/// for a fresh one. Position is advanced by the snapshot's age while playing, so lyrics and the
/// spectrum stay in time.
pub struct PlayerStatus {
    state: Mutex<StatusState>,
    changed: std::sync::Condvar,
}
#[derive(Default)]
struct StatusState {
    asked: u64,
    done: u64,
    latest: Option<Result<serde_json::Value, String>>,
    /// When `latest` was taken.
    at: Option<Instant>,
    /// Last UI read; the worker stays warm for `WARM` after it.
    polled: Option<Instant>,
}
const STATUS_WAIT: Duration = Duration::from_millis(150);
const REFRESH: Duration = Duration::from_millis(250);
const FRESH: Duration = Duration::from_millis(400);
const WARM: Duration = Duration::from_secs(2);
const IDLE: Duration = Duration::from_millis(500);
const PROGRESS: Duration = Duration::from_millis(500);
impl PlayerStatus {
    fn start(
        session: Arc<Mutex<session::Session>>,
        lib: Arc<library::Library>,
        stop: Arc<AtomicBool>,
        push: Arc<crate::push::Push>,
    ) -> Arc<Self> {
        let status = Arc::new(Self {
            state: Mutex::new(StatusState::default()),
            changed: std::sync::Condvar::new(),
        });
        let worker = status.clone();
        let mut sent: Option<(serde_json::Value, Instant)> = None;
        std::thread::spawn(move || loop {
            let target = {
                let Ok(mut state) = worker.state.lock() else {
                    return;
                };
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let warm = push.visible() || state.polled.is_some_and(|t| t.elapsed() < WARM);
                    let age = state.at.map_or(REFRESH, |t| t.elapsed());
                    if state.asked != state.done || (warm && age >= REFRESH) {
                        break;
                    }
                    let wait = if warm { REFRESH - age } else { IDLE };
                    state = match worker.changed.wait_timeout(state, wait) {
                        Ok((state, _)) => state,
                        Err(_) => return,
                    };
                }
                state.asked
            };
            let mut taken = Instant::now();
            let result = session
                .lock()
                .map_err(|_| "Player unavailable".to_string())
                .and_then(|mut player| {
                    player.refresh_current_metadata(&lib);
                    taken = Instant::now();
                    player.snapshot()
                })
                .and_then(|s| serde_json::to_value(s).map_err(|e| e.to_string()));
            if let (true, Ok(value)) = (push.visible(), &result) {
                let key = without_position(value);
                let playing = value["player"]["running"].as_bool() == Some(true)
                    && value["player"]["paused"].as_bool() == Some(false);
                let due = match &sent {
                    None => true,
                    Some((last, at)) => *last != key || (playing && at.elapsed() >= PROGRESS),
                };
                let resend = push.take_player_resend();
                if due || resend {
                    push.emit(
                        crate::push::PLAYER_STATUS,
                        advanced(value.clone(), taken.elapsed()),
                    );
                    sent = Some((key, Instant::now()));
                }
            } else {
                sent = None;
            }
            if let Ok(mut state) = worker.state.lock() {
                state.done = target;
                state.latest = Some(result);
                state.at = Some(taken);
            }
            worker.changed.notify_all();
        });
        status
    }
    /// Refreshes (and so pushes) the status now instead of on the next tick, e.g. after a
    /// transport action changed it.
    pub fn nudge(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.asked += 1;
        }
        self.changed.notify_all();
    }
    fn read(&self) -> Result<serde_json::Value, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Player unavailable".to_string())?;
        state.polled = Some(Instant::now());
        if !state.at.is_some_and(|t| t.elapsed() <= FRESH) {
            state.asked += 1;
            let wanted = state.asked;
            self.changed.notify_all();
            state = self
                .changed
                .wait_timeout_while(state, STATUS_WAIT, |s| s.done < wanted)
                .map_err(|_| "Player unavailable".to_string())?
                .0;
        } else {
            // Wakes a worker that was idling so it starts its warm refresh cycle.
            self.changed.notify_all();
        }
        let age = state.at.map_or(Duration::ZERO, |t| t.elapsed());
        state
            .latest
            .clone()
            .unwrap_or_else(|| Err("Player is starting".into()))
            .map(|value| advanced(value, age))
    }
}
/// The snapshot without the position, to tell a real change from playback moving on.
fn without_position(value: &serde_json::Value) -> serde_json::Value {
    let mut key = value.clone();
    if let Some(player) = key.get_mut("player").and_then(|p| p.as_object_mut()) {
        player.remove("position");
    }
    key
}
/// Moves a playing snapshot's position forward by its age, capped at the track's duration.
fn advanced(mut value: serde_json::Value, age: Duration) -> serde_json::Value {
    let Some(player) = value.get_mut("player") else {
        return value;
    };
    let playing =
        player["running"].as_bool() == Some(true) && player["paused"].as_bool() == Some(false);
    if let (true, Some(position)) = (playing, player["position"].as_f64()) {
        let duration = player["duration"].as_f64().unwrap_or(0.);
        let mut next = position + age.as_secs_f64();
        if duration > 0. {
            next = next.min(duration);
        }
        player["position"] = next.into();
    }
    value
}
#[cfg(test)]
mod status_tests {
    use super::advanced;
    use serde_json::json;
    use std::time::Duration;
    fn at(running: bool, paused: bool, position: f64) -> f64 {
        let value = json!({ "player": { "running": running, "paused": paused, "position": position, "duration": 10.0 } });
        advanced(value, Duration::from_millis(300))["player"]["position"]
            .as_f64()
            .unwrap()
    }
    #[test]
    fn status_position_follows_snapshot_age() {
        assert!((at(true, false, 4.0) - 4.3).abs() < 1e-9);
        assert_eq!(at(true, true, 4.0), 4.0);
        assert_eq!(at(false, false, 4.0), 4.0);
        assert_eq!(at(true, false, 9.9), 10.0);
    }
}
impl Runtime {
    pub fn new(profile: &Path, binary: &Path) -> library::Result<Self> {
        let lib = library::Library::new(profile)?;
        let mut restored = session::Session::new(binary.to_owned());
        restored.restore(&lib)?;
        let session = Arc::new(Mutex::new(restored));
        let stop = Arc::new(AtomicBool::new(false));
        session::Session::pump(session.clone(), lib.clone(), stop.clone());
        lib.start_sync(stop.clone());
        library::features::start(&lib, stop.clone());
        library::loudness::start(&lib, stop.clone());
        library::scrobble::start(&lib, stop.clone());
        let push = Arc::new(crate::push::Push::default());
        let status = PlayerStatus::start(session.clone(), lib.clone(), stop.clone(), push.clone());
        Ok(Self {
            status,
            push,
            like_plans: Arc::new(Mutex::new(library::collection::LikePlans::default())),
            lib,
            session,
            stop,
            gate: Arc::new(Mutex::new(())),
            artwork_target: Arc::new(Mutex::new(None)),
            artwork_drop: Arc::new(Mutex::new(None)),
        })
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.lib.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut s) = self.session.lock() {
            s.end_listen(false);
            let _ = s.persist(&self.lib);
            let _ = s.stop();
        }
    }
}

#[tauri::command]
pub async fn track_details(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    id: i64,
) -> Result<library::personal::Details, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || library::personal::details(&lib, id)).await
}
#[tauri::command]
pub async fn track_lyrics(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    id: i64,
) -> Result<library::lyrics::Lyrics, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let (found, query) = {
        let lib = lib.clone();
        blocking(move || library::lyrics::local(&lib, id)).await?
    };
    // Online only when nothing timed is on disk, the setting is on and no fresh answer is cached.
    let Some(query) = query else {
        return Ok(found);
    };
    let client = library::lyrics::client()?;
    // Offline or LRCLIB unreachable: show what there is now and ask again next time (nothing cached).
    let Ok(answer) = library::lyrics::fetch(&client, library::lyrics::LRCLIB, &query).await else {
        return Ok(found);
    };
    blocking(move || {
        library::lyrics::store(&lib, id, &query, &answer)?;
        Ok(library::lyrics::prefer(id, found, answer))
    })
    .await
}
#[tauri::command]
pub async fn save_personal(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    id: i64,
    edits: library::personal::Edits,
) -> Result<serde_json::Value, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let session = state.session.clone();
    blocking(move || {
        let track = crate::sqlite::retry_busy(|| library::personal::save(&lib, id, edits.clone()))?;
        let files = library::tagwrite::write_back(&lib, &[id])?;
        session
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .refresh_metadata(&lib, id);
        Ok(serde_json::json!({"track":track,"files":files}))
    })
    .await
}
#[tauri::command]
pub async fn enqueue_library(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    request: library::query::Request,
) -> Result<session::Snapshot, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let s = state.session.clone();
    blocking(move || {
        s.lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .enqueue(&lib, &request)
    })
    .await
}
#[tauri::command]
pub async fn queue_page(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    offset: usize,
) -> Result<session::QueuePage, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let s = state.session.clone();
    blocking(move || {
        s.lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .queue(&lib, offset)
    })
    .await
}
#[tauri::command]
pub async fn edit_queue(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    foundation: tauri::State<'_, crate::Shared>,
    revision: u64,
    action: session::QueueAction,
) -> Result<session::Snapshot, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let s = state.session.clone();
    let gate = state.gate.clone();
    let foundation = foundation.inner().clone();
    blocking(move || {
        let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
        check_playback_job(&lib)?;
        if let Some(mut p) = foundation
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .player
            .take()
        {
            p.shutdown()?;
        }
        s.lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .edit_queue(&lib, revision, action)
    })
    .await
}
#[tauri::command]
pub async fn audio_devices(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<serde_json::Value, Fault> {
    caller(&window)?;
    let s = state.session.clone();
    blocking(move || {
        s.lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .devices()
    })
    .await
}
#[tauri::command]
pub async fn locate_track(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    request: library::query::Request,
    id: i64,
) -> Result<Option<library::query::Location>, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || library::query::locate(&lib, request, id)).await
}
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> library::Result<T> + Send + 'static,
) -> Result<T, Fault> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into)
}
#[tauri::command]
pub async fn enqueue_track(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    id: i64,
) -> Result<session::Snapshot, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let s = state.session.clone();
    blocking(move || {
        s.lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .enqueue_track(&lib, id)
    })
    .await
}
#[tauri::command]
pub async fn library_roots(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<Vec<library::Root>, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || lib.roots()).await
}
#[tauri::command]
pub async fn choose_music_root(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<Option<library::Root>, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || {
        if lib.busy.load(Ordering::Relaxed) {
            return Err("Wait for the current library job before adding a root".into());
        }
        let selected = rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("Choose a read-only music root for Selecta")
            .pick_folder();
        if let Some(path) = selected {
            if lib.busy.load(Ordering::Relaxed) {
                return Err("Library became busy; choose the root again after it finishes".into());
            }
            lib.add_root(&path).map(Some)
        } else {
            Ok(None)
        }
    })
    .await
}
#[tauri::command]
pub async fn start_library_job(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    foundation: tauri::State<'_, crate::Shared>,
    kind: String,
    root_id: Option<i64>,
) -> Result<u64, Fault> {
    caller(&window)?;
    if kind == "verify" {
        let s = state.session.clone();
        let gate = state.gate.clone();
        let lib = state.lib.clone();
        let foundation = foundation.inner().clone();
        return blocking(move || {
            let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
            if let Some(mut p) = foundation
                .lock()
                .map_err(|_| "Player unavailable".to_owned())?
                .player
                .take()
            {
                p.shutdown()?;
            }
            s.lock()
                .map_err(|_| "Player unavailable".to_string())?
                .stop()?;
            lib.start("verify", root_id)
        })
        .await;
    }
    state.lib.start(&kind, root_id).map_err(Into::into)
}
#[tauri::command]
pub fn library_job(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<JobPoll, Fault> {
    caller(&window)?;
    Ok(JobPoll {
        job: state.lib.status()?,
        revision: state.lib.revision()?,
    })
}
/// The job poll also carries the library revision, so the UI needs one call per tick, not two.
#[derive(serde::Serialize)]
pub struct JobPoll {
    #[serde(flatten)]
    job: library::Job,
    revision: i64,
}
#[tauri::command]
pub fn cancel_library_job(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    id: u64,
) -> Result<(), Fault> {
    caller(&window)?;
    state.lib.stop_job(id).map_err(Into::into)
}
#[tauri::command]
pub async fn browse_library(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    request: library::query::Request,
) -> Result<library::query::Page, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || {
        let page = library::query::browse(&lib, request)?;
        // Browser image-cache hits never reach the custom image protocol.
        for key in page
            .tracks
            .iter()
            .filter_map(|t| t.art_key.as_deref())
            .chain(page.groups.iter().filter_map(|g| g.art_key.as_deref()))
        {
            lib.queue_artwork_upgrade(key);
        }
        Ok(page)
    })
    .await
}
#[tauri::command]
pub async fn library_facets(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    request: library::query::FacetRequest,
) -> Result<Vec<String>, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || library::query::facets(&lib, request)).await
}
#[tauri::command]
pub async fn library_thumbnail(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    key: String,
) -> Result<Option<String>, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    blocking(move || lib.thumbnail(&key)).await
}
#[tauri::command]
pub async fn play_library(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    foundation: tauri::State<'_, crate::Shared>,
    request: library::query::Request,
    shuffle: bool,
    start_id: Option<i64>,
    ids: Option<Vec<i64>>,
) -> Result<session::Snapshot, Fault> {
    caller(&window)?;
    let foundation = foundation.inner().clone();
    let gate = state.gate.clone();
    let lib = state.lib.clone();
    let session = state.session.clone();
    blocking(move || {
        let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
        check_playback_job(&lib)?;
        if let Some(mut p) = foundation
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .player
            .take()
        {
            p.shutdown()?;
        }
        let mut s = session
            .lock()
            .map_err(|_| "Player unavailable".to_string())?;
        match ids {
            // A fixed list (a mood mix) plays in its own order.
            Some(ids) => s.play_mix(&lib, ids, start_id),
            None => s.play(&lib, &request, shuffle, start_id),
        }
    })
    .await
}
#[tauri::command]
pub async fn library_transport(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    action: session::Action,
    foundation: tauri::State<'_, crate::Shared>,
) -> Result<session::Snapshot, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let s = state.session.clone();
    let gate = state.gate.clone();
    let foundation = foundation.inner().clone();
    let result = blocking(move || {
        let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
        check_playback_job(&lib)?;
        if let Some(mut p) = foundation
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .player
            .take()
        {
            p.shutdown()?;
        }
        s.lock()
            .map_err(|_| "Player unavailable".to_string())?
            .transport(&lib, action)
    })
    .await;
    state.status.nudge();
    result
}
#[tauri::command]
pub async fn equalizer_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    action: crate::equalizer::Action,
) -> Result<crate::equalizer::View, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let session = state.session.clone();
    let gate = state.gate.clone();
    blocking(move || {
        let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
        check_playback_job(&lib)?;
        session
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .equalizer_action(&lib, action)
    })
    .await
}
pub fn check_playback_job(lib: &library::Library) -> library::Result<()> {
    let job = lib.status()?;
    if job.kind == "verify" && job.state == "running" {
        Err("Wait for native verification audio checks to finish".into())
    } else {
        Ok(())
    }
}
#[cfg(feature = "harness")]
pub async fn foundation_work<T: Send + 'static>(
    shared: crate::Shared,
    runtime: &Runtime,
    f: impl FnOnce(&mut crate::Backend) -> library::Result<T> + Send + 'static,
) -> Result<T, Fault> {
    let gate = runtime.gate.clone();
    let session = runtime.session.clone();
    let lib = runtime.lib.clone();
    blocking(move || {
        let _guard = gate.lock().map_err(|_| "Playback unavailable".to_owned())?;
        check_playback_job(&lib)?;
        let mut b = shared.lock().map_err(|_| "Player unavailable".to_owned())?;
        session
            .lock()
            .map_err(|_| "Player unavailable".to_owned())?
            .stop()?;
        f(&mut b)
    })
    .await
}
#[tauri::command]
pub fn library_player(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<serde_json::Value, Fault> {
    caller(&window)?;
    state.status.read().map_err(Into::into)
}
/// Frequency bands of the current track for Theater's visualizer, as raw bytes (see `spectrum::for_track`).
/// Holds the player lock only to read which file is current; analysis runs outside it.
#[tauri::command]
pub async fn library_spectrum(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
) -> Result<tauri::ipc::Response, Fault> {
    caller(&window)?;
    let s = state.session.clone();
    let lib = state.lib.clone();
    let cache_dir = state.lib.profile.join("spectrum");
    blocking(move || {
        let (binary, file, segment, id, next) = {
            let player = s.lock().map_err(|_| "Player unavailable".to_string())?;
            let (binary, file, segment, id) =
                player.spectrum_source().ok_or("Nothing is playing")?;
            (binary, file, segment, id, player.spectrum_next(&lib))
        };
        let out = crate::spectrum::for_track(&binary, &file, segment, id, &cache_dir)?;
        // Prepare the next track quietly, so it opens with its spectrum already there.
        if let Some((next, segment)) = next {
            crate::spectrum::warm(next, segment, cache_dir);
        }
        Ok(out)
    })
    .await
    .map(tauri::ipc::Response::new)
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TraceSample {
    action: String,
    elapsed_ms: f64,
    backend_ms: f64,
    rows: u32,
    matches: u32,
}
#[tauri::command]
pub async fn record_library_trace(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    samples: Vec<TraceSample>,
) -> Result<(), Fault> {
    caller(&window)?;
    if samples.is_empty()
        || samples.len() > 128
        || samples.iter().any(|s| {
            s.action.len() > 64
                || !s.elapsed_ms.is_finite()
                || !s.backend_ms.is_finite()
                || s.elapsed_ms < 0.
                || s.elapsed_ms > 1_000_000.
                || s.backend_ms < 0.
                || s.rows > 100
        })
    {
        return Err(Fault::from("Invalid bounded interaction trace".to_owned()));
    }
    let lib = state.lib.clone();
    blocking(move || {
        let path = lib.profile.join("m1-ui-trace.json");
        crate::profile::reject_reparse(&path)?;
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&samples).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    })
    .await
}
