//! Windows owns registration; this worker owns its message queue and registrations.
//! No renderer event, focus, timer, or visibility is needed to control playback.
use crate::{library_api, session, Fault};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    sync::{mpsc, Arc, OnceLock},
    time::Duration,
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT},
    WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY},
};

const LABELS: [&str; 10] = [
    "Play/Pause",
    "Next Track",
    "Previous Track",
    "Stop",
    "Volume Up",
    "Volume Down",
    "Mute",
    "Like Current Track",
    "Toggle Theater",
    "Toggle Lyrics",
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Binding {
    pub modifiers: u32, // Win32: Alt=1, Ctrl=2, Shift=4, Win=8.
    pub key: String,    // A small allowlist of KeyboardEvent.code values.
}
impl Binding {
    fn vk(&self) -> Result<u32, String> {
        let key = self.key.as_str();
        if key.len() > 24 {
            return Err("Choose a supported shortcut key".into());
        }
        let vk = match key {
            "Space" => 0x20,
            "Enter" => 0x0d,
            "End" => 0x23,
            "Home" => 0x24,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "ArrowLeft" => 0x25,
            "ArrowUp" => 0x26,
            "ArrowRight" => 0x27,
            "ArrowDown" => 0x28,
            "Insert" => 0x2d,
            "Delete" => 0x2e,
            "AudioVolumeMute" => 0xad,
            "AudioVolumeDown" => 0xae,
            "AudioVolumeUp" => 0xaf,
            "MediaTrackNext" => 0xb0,
            "MediaTrackPrevious" => 0xb1,
            "MediaStop" => 0xb2,
            "MediaPlayPause" => 0xb3,
            _ if key.len() == 4
                && key.starts_with("Key")
                && key.as_bytes()[3].is_ascii_uppercase() =>
            {
                key.as_bytes()[3] as u32
            }
            _ if key.len() == 6
                && key.starts_with("Digit")
                && key.as_bytes()[5].is_ascii_digit() =>
            {
                key.as_bytes()[5] as u32
            }
            _ => {
                let n = key
                    .strip_prefix('F')
                    .and_then(|s| s.parse::<u32>().ok())
                    .filter(|n| (1..=24).contains(n) && key == format!("F{n}"))
                    .ok_or("Choose a supported shortcut key")?;
                if n == 12 {
                    return Err("F12 is reserved by Windows for debugging".into());
                }
                0x6f + n
            }
        };
        if self.modifiers > 15
            || (self.modifiers & 11 == 0
                && !(0x70..=0x87).contains(&vk)
                && !(0xad..=0xb3).contains(&vk))
        {
            return Err("Use Ctrl, Alt or Win with ordinary keys; function and media keys can be used alone".into());
        }
        Ok(vk)
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    #[serde(deserialize_with = "bindings_compat")]
    pub bindings: [Option<Binding>; 10],
}
// Older profiles hold seven to nine bindings; later actions start unassigned.
fn bindings_compat<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<[Option<Binding>; 10], D::Error> {
    let mut v = Vec::<Option<Binding>>::deserialize(d)?;
    if (7..10).contains(&v.len()) {
        v.resize(10, None);
    }
    v.try_into()
        .map_err(|_| serde::de::Error::custom("Expected seven to ten shortcut slots"))
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            bindings: [
                "Space",
                "ArrowRight",
                "ArrowLeft",
                "End",
                "ArrowUp",
                "ArrowDown",
                "KeyM",
                "KeyL",
                "KeyV",
                "KeyY",
            ]
            .map(|key| {
                Some(Binding {
                    modifiers: 3,
                    key: key.into(),
                })
            }),
        }
    }
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        let mut used = HashSet::new();
        for (i, binding) in self.bindings.iter().enumerate() {
            if let Some(b) = binding {
                let vk = b.vk().map_err(|e| format!("{}: {e}", LABELS[i]))?;
                if !used.insert((b.modifiers, vk)) {
                    return Err(format!("{} uses a duplicate shortcut", LABELS[i]));
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub config: Config,
    pub active: bool,
    pub error: Option<String>,
}
type Reply = mpsc::SyncSender<Result<Status, String>>;
enum Request {
    Status(Reply),
    Save(Box<Config>, Reply),
    /// A taskbar thumbnail button: run the action with this index.
    Action(usize),
    /// Windows media controls asked to jump to this many seconds into the track.
    Seek(f64),
    Stop,
}
pub struct Service {
    tx: mpsc::SyncSender<Request>,
    app: Arc<OnceLock<tauri::AppHandle>>,
}
/// Event the main window handles by toggling Theater.
pub const TOGGLE_THEATER_EVENT: &str = "global-hotkey-toggle-theater";
/// Event the main window handles by showing or hiding lyrics in Theater.
pub const TOGGLE_LYRICS_EVENT: &str = "global-hotkey-toggle-lyrics";

struct Registrations(Vec<(i32, Binding)>);
impl Drop for Registrations {
    fn drop(&mut self) {
        for (id, _) in &self.0 {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), *id);
            }
        }
    }
}
impl Registrations {
    // Acquire every new chord before saving/releasing the old set. Conflicts and
    // persistence failures leave all previous registrations and settings intact.
    fn replace(
        &mut self,
        config: &Config,
        persist: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        config.validate()?;
        let desired: Vec<Binding> = if config.enabled {
            config.bindings.iter().flatten().cloned().collect()
        } else {
            vec![]
        };
        let mut added = Registrations(vec![]);
        for binding in &desired {
            if self.0.iter().any(|(_, b)| b == binding) {
                continue;
            }
            let id = (1..=14)
                .find(|id| !self.0.iter().chain(&added.0).any(|(used, _)| used == id))
                .ok_or("Too many shortcuts")?;
            if unsafe {
                RegisterHotKey(
                    std::ptr::null_mut(),
                    id,
                    binding.modifiers | MOD_NOREPEAT,
                    binding.vk()?,
                )
            } == 0
            {
                return Err(format!("Shortcut {} + {} is unavailable (Windows error {}). Choose another combination; it may be reserved or used by another application.", binding.modifiers, binding.key, std::io::Error::last_os_error()));
            }
            added.0.push((id, binding.clone()));
        }
        persist()?;
        self.0.retain(|(id, binding)| {
            if desired.contains(binding) {
                true
            } else {
                unsafe {
                    UnregisterHotKey(std::ptr::null_mut(), *id);
                }
                false
            }
        });
        self.0.append(&mut added.0);
        Ok(())
    }
}
fn database(profile: &std::path::Path) -> Result<rusqlite::Connection, String> {
    let path = profile.join("preferences.sqlite3");
    crate::profile::reject_reparse(&path)?;
    let db = crate::sqlite::open(&path)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS global_hotkeys(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL)").map_err(|e| e.to_string())?;
    Ok(db)
}
fn load(profile: &std::path::Path) -> Result<Config, String> {
    let raw: Option<String> = database(profile)?
        .query_row("SELECT json FROM global_hotkeys WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let config: Config = raw
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or_default();
    config.validate()?;
    Ok(config)
}
fn save(profile: &std::path::Path, config: &Config) -> Result<(), String> {
    database(profile)?
        .execute(
            "INSERT OR REPLACE INTO global_hotkeys VALUES(1,?1)",
            [serde_json::to_string(config).map_err(|e| e.to_string())?],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
impl Service {
    pub fn start(runtime: &library_api::Runtime, foundation: crate::Shared) -> Arc<Self> {
        let (tx, rx) = mpsc::sync_channel(8);
        let lib = runtime.lib.clone();
        let session = runtime.session.clone();
        let gate = runtime.gate.clone();
        let app = Arc::new(OnceLock::<tauri::AppHandle>::new());
        let handle = app.clone();
        std::thread::spawn(move || {
            let mut registrations = Registrations(vec![]);
            let loaded = load(&lib.profile);
            let mut status = Status {
                config: loaded.as_ref().cloned().unwrap_or_default(),
                active: false,
                error: loaded.err(),
            };
            if status.error.is_none() {
                match registrations.replace(&status.config, || Ok(())) {
                    Ok(()) => status.active = status.config.enabled,
                    Err(e) => status.error = Some(e),
                }
            }
            if let Some(error) = &status.error {
                if let Ok(mut s) = session.lock() {
                    s.report(format!(
                        "Global shortcuts could not start: {error}. Review Playback settings."
                    ));
                }
            }
            let perform = |action: usize, seek: Option<f64>, source: &str| {
                if seek.is_none() && (action == 8 || action == 9) {
                    let event = if action == 8 {
                        TOGGLE_THEATER_EVENT
                    } else {
                        TOGGLE_LYRICS_EVENT
                    };
                    // The view lives in the main window: bring it up and let it toggle Theater or lyrics.
                    use tauri::{Emitter, Manager};
                    // Window lookups clone Tauri's main-thread-only state, so do them there.
                    if let Some(app) = handle.get() {
                        let main = handle.clone();
                        let _ = app.run_on_main_thread(move || {
                            if let Some(w) = main.get().and_then(|a| a.get_webview_window("main")) {
                                let _ = w.unminimize();
                                let _ = w.show();
                                let _ = w.emit(event, ());
                            }
                        });
                    }
                    return;
                }
                let result = (|| {
                    let _guard = gate
                        .lock()
                        .map_err(|_| "Playback unavailable".to_string())?;
                    library_api::check_playback_job(&lib)?;
                    crate::stop_harness_player(&foundation)?;
                    let mut s = session
                        .lock()
                        .map_err(|_| "Player unavailable".to_string())?;
                    if let Some(seconds) = seek {
                        // A restored, never-started session has no engine to seek yet.
                        if !s.snapshot()?.player.running {
                            return Ok(());
                        }
                        return s
                            .transport(&lib, session::Action::Seek { seconds })
                            .map(|_| ());
                    }
                    let snapshot = s.snapshot()?;
                    if action == 7 {
                        let track = snapshot
                            .current
                            .as_ref()
                            .filter(|_| !snapshot.preview)
                            .ok_or("No library track is playing to like")?;
                        let (id, liked) = (track.id, !track.favorite);
                        crate::library::collection::like(&lib, id, liked)?;
                        s.refresh_metadata(&lib, id);
                        return Ok(());
                    }
                    let action = match action {
                        0 if snapshot.player.running && !snapshot.player.paused => {
                            session::Action::Pause {}
                        }
                        0 => session::Action::Play {},
                        1 => session::Action::Next {},
                        2 => session::Action::Previous {},
                        3 => session::Action::Stop {},
                        4 => session::Action::Volume {
                            value: (snapshot.volume + 5.).min(100.),
                        },
                        5 => session::Action::Volume {
                            value: (snapshot.volume - 5.).max(0.),
                        },
                        _ => session::Action::Mute {},
                    };
                    s.transport(&lib, action).map(|_| ())
                })();
                if let Err(e) = result {
                    if let Ok(mut s) = session.lock() {
                        s.report(format!("{source}: {e}"));
                    }
                }
            };
            let mut playing = false;
            let mut polled = std::time::Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(Request::Status(reply)) => {
                        let _ = reply.send(Ok(status.clone()));
                    }
                    Ok(Request::Save(config, reply)) => {
                        let config = *config;
                        let result = registrations.replace(&config, || save(&lib.profile, &config));
                        let result = result.map(|()| {
                            status = Status {
                                active: config.enabled,
                                config,
                                error: None,
                            };
                            status.clone()
                        });
                        let _ = reply.send(result);
                    }
                    Ok(Request::Action(action)) => perform(action, None, "Media control"),
                    Ok(Request::Seek(seconds)) => perform(0, Some(seconds), "Media control"),
                    Ok(Request::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                // Keep the taskbar Play/Pause button and Windows media controls in step;
                // skip a busy session.
                if polled.elapsed() >= Duration::from_millis(400) {
                    polled = std::time::Instant::now();
                    let state = session
                        .try_lock()
                        .ok()
                        .map(|mut s| (s.playing(), s.media(), s.timeline()));
                    if let Some((now, media, timeline)) = state {
                        if now != playing {
                            playing = now;
                            crate::thumbbar::set_playing(now);
                        }
                        crate::smtc::update(now, media, timeline, &lib.art_dir);
                    }
                }
                for _ in 0..32 {
                    let mut msg: MSG = unsafe { std::mem::zeroed() };
                    if unsafe {
                        PeekMessageW(
                            &mut msg,
                            std::ptr::null_mut(),
                            WM_HOTKEY,
                            WM_HOTKEY,
                            PM_REMOVE,
                        )
                    } == 0
                    {
                        break;
                    }
                    let Some((_, binding)) = registrations
                        .0
                        .iter()
                        .find(|(id, _)| *id == msg.wParam as i32)
                    else {
                        continue;
                    };
                    // Ignore stale messages after a configuration replacement.
                    if msg.lParam as u32 != ((binding.vk().unwrap_or(0) << 16) | binding.modifiers)
                    {
                        continue;
                    }
                    let Some(action) = status
                        .config
                        .bindings
                        .iter()
                        .position(|b| b.as_ref() == Some(binding))
                    else {
                        continue;
                    };
                    perform(action, None, "Global shortcut");
                }
            }
        });
        Arc::new(Self { tx, app })
    }
    /// Gives the worker the app handle once Tauri has built it.
    pub fn attach(&self, app: tauri::AppHandle) {
        let _ = self.app.set(app);
    }
    /// Runs a playback action without waiting; dropped if the worker is busy.
    pub fn trigger(&self, action: usize) {
        let _ = self.tx.try_send(Request::Action(action));
    }
    /// Jumps to a position in the current track without waiting; dropped if the worker is busy.
    pub fn seek(&self, seconds: f64) {
        let _ = self.tx.try_send(Request::Seek(seconds));
    }
    pub(crate) fn request(&self, config: Option<Config>) -> Result<Status, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.tx
            .try_send(match config {
                Some(config) => Request::Save(Box::new(config), tx),
                None => Request::Status(tx),
            })
            .map_err(|_| "Global shortcuts are busy or unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "Global shortcuts unavailable".to_string())?
    }
    pub fn shutdown(&self) {
        let _ = self.tx.send(Request::Stop);
    }
}
#[tauri::command]
pub async fn global_hotkeys(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Service>>,
    config: Option<Config>,
) -> Result<Status, Fault> {
    crate::caller(&window)?;
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.request(config))
        .await
        .map_err(|e| Fault::from(e.to_string()))?
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hotkeys_validate_bounds_duplicates_and_safe_keys() {
        let mut c = Config::default();
        assert!(c.validate().is_ok());
        c.bindings[1] = c.bindings[0].clone();
        assert!(c.validate().unwrap_err().contains("duplicate"));
        for (modifiers, key) in [
            (0, "KeyA"),
            (4, "Space"),
            (16, "F1"),
            (3, "F12"),
            (3, "F01"),
            (3, "F25"),
            (3, "cmd.exe"),
        ] {
            assert!(
                Binding {
                    modifiers,
                    key: key.into()
                }
                .vk()
                .is_err(),
                "{modifiers} {key}"
            );
        }
        assert!(Binding {
            modifiers: 0,
            key: "MediaPlayPause".into()
        }
        .vk()
        .is_ok());
        assert!(serde_json::from_value::<Config>(
            serde_json::json!({"enabled":true,"bindings":[]})
        )
        .is_err());
        for n in [7, 8, 9] {
            let old: Config = serde_json::from_value(
                serde_json::json!({"enabled":true,"bindings":vec![serde_json::Value::Null; n]}),
            )
            .unwrap();
            assert!(old.bindings[n..].iter().all(Option::is_none));
        }
    }
    #[test]
    fn hotkeys_persist_in_isolated_preferences() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/hotkeys-{}-{}",
            std::process::id(),
            crate::library::now()
        ));
        std::fs::create_dir_all(&path).unwrap();
        let mut c = load(&path).unwrap();
        assert!(!c.enabled);
        c.enabled = true;
        c.bindings[6] = None;
        save(&path, &c).unwrap();
        assert_eq!(load(&path).unwrap(), c);
    }
    #[test]
    fn hotkeys_failed_save_keeps_old_registrations() {
        let mut r = Registrations(vec![]);
        let mut old = Config {
            enabled: true,
            bindings: std::array::from_fn(|_| None),
        };
        old.bindings[0] = Some(Binding {
            modifiers: 7,
            key: "F22".into(),
        });
        r.replace(&old, || Ok(())).unwrap();
        let before = r.0.clone();
        let mut next = old.clone();
        next.bindings[0] = Some(Binding {
            modifiers: 7,
            key: "F23".into(),
        });
        assert!(r.replace(&next, || Err("disk full".into())).is_err());
        assert_eq!(r.0, before);
        // A second Windows thread confirms the old chord stays owned while the
        // newly acquired chord was released by the failed transaction.
        std::thread::spawn(|| unsafe {
            assert_eq!(
                RegisterHotKey(std::ptr::null_mut(), 101, 7 | MOD_NOREPEAT, 0x85),
                0
            );
            assert_ne!(
                RegisterHotKey(std::ptr::null_mut(), 102, 7 | MOD_NOREPEAT, 0x86),
                0
            );
            UnregisterHotKey(std::ptr::null_mut(), 102);
        })
        .join()
        .unwrap();
    }
}
