//! Change notifications from Rust to the windows, so the UI listens instead of polling.
//!
//! Windows say whether they are visible (`ui_watch`); nothing is sent, and nothing is
//! checked, while none is. Player status comes from `library_api::PlayerStatus`, which owns
//! the mpv round trips. This module's worker watches the library job, the library revision
//! and the transfer (imports/programs) revision, all in-process reads, and sends a ping when
//! one changes; the window then fetches what it needs once.
//!
//! Events are emitted on the main thread: window lookups clone Tauri state that is not
//! thread-safe (see `hotkeys`), so workers never touch it themselves.
use crate::{caller, library, transfer, Fault};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
    time::Duration,
};

pub const PLAYER_STATUS: &str = "player-status";
pub const LIBRARY_CHANGED: &str = "library-changed";
pub const TRANSFERS_CHANGED: &str = "transfers-changed";
/// Sent by `device::service` itself.
pub const DEVICES_CHANGED: &str = "devices-changed";
/// Playlist files are held over the main window (true) or left it (false).
pub const PLAYLISTS_HELD: &str = "playlists-held";
/// Playlist files were dropped on it: their review, or an error.
pub const PLAYLISTS_DROPPED: &str = "playlists-dropped";
/// How often the worker compares the watched state while a window is visible.
const TICK: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Push {
    app: Arc<OnceLock<tauri::AppHandle>>,
    /// Labels of windows that are currently visible.
    watchers: Mutex<HashSet<String>>,
    changed: Condvar,
    /// Set when a window became visible: resend player status and ping for library/transfers.
    resend_player: AtomicBool,
    resend_changes: AtomicBool,
}
impl Push {
    pub fn attach(&self, app: tauri::AppHandle) {
        let _ = self.app.set(app);
    }
    pub fn visible(&self) -> bool {
        self.watchers.lock().is_ok_and(|w| !w.is_empty())
    }
    pub fn watch(&self, label: &str, visible: bool) {
        let Ok(mut watchers) = self.watchers.lock() else {
            return;
        };
        let changed = if visible {
            watchers.insert(label.to_owned())
        } else {
            watchers.remove(label)
        };
        if changed && visible {
            self.resend_player.store(true, Ordering::Relaxed);
            self.resend_changes.store(true, Ordering::Relaxed);
        }
        self.changed.notify_all();
    }
    /// True once after a window became visible, so the player worker sends a fresh status.
    pub fn take_player_resend(&self) -> bool {
        self.resend_player.swap(false, Ordering::Relaxed)
    }
    /// Sends `event` to every window, from the main thread. Any thread.
    pub fn emit<S: serde::Serialize + Clone + Send + 'static>(
        &self,
        event: &'static str,
        payload: S,
    ) {
        let Some(app) = self.app.get() else { return };
        let handle = self.app.clone();
        let _ = app.run_on_main_thread(move || {
            use tauri::Emitter;
            if let Some(app) = handle.get() {
                let _ = app.emit(event, payload);
            }
        });
    }
    /// Watches the library job, library revision and transfer revision while a window is
    /// visible and pings the windows when one changes.
    pub fn start(
        self: &Arc<Self>,
        lib: Arc<library::Library>,
        transfers: Arc<transfer::Service>,
        stop: Arc<AtomicBool>,
    ) {
        let push = self.clone();
        std::thread::spawn(move || {
            let mut db = None;
            let mut last_library: Option<(serde_json::Value, i64)> = None;
            let mut last_transfers: Option<u64> = None;
            while !stop.load(Ordering::Relaxed) {
                {
                    let Ok(watchers) = push.watchers.lock() else {
                        return;
                    };
                    if watchers.is_empty() {
                        let _ = push.changed.wait_timeout(watchers, Duration::from_secs(1));
                        continue;
                    }
                }
                // A window came back: let it catch up on whatever changed while it was hidden.
                if push.resend_changes.swap(false, Ordering::Relaxed) {
                    push.emit(LIBRARY_CHANGED, ());
                    push.emit(TRANSFERS_CHANGED, ());
                    push.emit(DEVICES_CHANGED, ());
                }
                if db.is_none() {
                    db = lib.connect().ok();
                }
                let revision = db.as_ref().and_then(|db| {
                    db.query_row(
                        "SELECT value FROM library_meta WHERE key='revision'",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .ok()
                });
                if revision.is_none() {
                    db = None;
                }
                let job = lib.status().ok().and_then(|j| serde_json::to_value(j).ok());
                if let (Some(job), Some(revision)) = (job, revision) {
                    let next = Some((job, revision));
                    if last_library.is_some() && last_library != next {
                        push.emit(LIBRARY_CHANGED, ());
                    }
                    last_library = next;
                }
                if let Ok(revision) = transfers.revision() {
                    if last_transfers.is_some_and(|r| r != revision) {
                        push.emit(TRANSFERS_CHANGED, ());
                    }
                    last_transfers = Some(revision);
                }
                std::thread::sleep(TICK);
            }
        });
    }
}

/// The calling window says whether it is visible; only visible windows get pushed changes.
#[tauri::command]
pub fn ui_watch(
    window: tauri::WebviewWindow,
    runtime: tauri::State<'_, crate::library_api::Runtime>,
    visible: bool,
) -> Result<(), Fault> {
    caller(&window)?;
    runtime.push.watch(window.label(), visible);
    Ok(())
}
