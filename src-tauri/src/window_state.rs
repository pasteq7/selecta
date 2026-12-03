//! Remembers the main window's monitor, position, size and maximized state in the profile.
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
struct Saved {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}
pub static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub struct Store {
    path: PathBuf,
    state: Mutex<Option<Saved>>,
}
impl Store {
    /// The saved geometry is a plain value, so a panic elsewhere never leaves it half-written.
    fn saved(&self) -> MutexGuard<'_, Option<Saved>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn open(root: &std::path::Path) -> Self {
        let path = root.join("window-state.json");
        let state = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
            .filter(|s| s.width >= 400 && s.height >= 300 && s.width < 20000 && s.height < 20000);
        Self {
            path,
            state: Mutex::new(state),
        }
    }
    /// Apply the saved geometry (only if it is still on a connected monitor) before the window is shown.
    pub fn restore(&self, window: &WebviewWindow) {
        let Some(saved) = *self.saved() else {
            let _ = window.center();
            return;
        };
        let monitors = window.available_monitors().unwrap_or_default();
        let (cx, cy) = (saved.x + (saved.width / 2) as i32, saved.y + 24);
        let visible = monitors.iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32
        });
        if !visible {
            let _ = window.center();
            return;
        }
        let _ = window.set_position(PhysicalPosition::new(saved.x, saved.y));
        let _ = window.set_size(PhysicalSize::new(saved.width, saved.height));
        if saved.maximized {
            let _ = window.maximize();
        }
    }
    pub fn track(&self, window: &tauri::Window, event: &WindowEvent) {
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => self.capture(window),
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                self.capture(window);
                self.flush();
            }
            _ => {}
        }
    }
    fn capture(&self, window: &tauri::Window) {
        if window.label() != "main" || window.is_minimized().unwrap_or(true) {
            return;
        }
        let maximized = window.is_maximized().unwrap_or(false);
        let mut guard = self.saved();
        if maximized {
            // Keep the last normal geometry so un-maximizing after a restart lands where it was.
            let mut s = guard.unwrap_or_default();
            if s.width == 0 {
                if let (Ok(p), Ok(z)) = (window.outer_position(), window.inner_size()) {
                    s = Saved {
                        x: p.x,
                        y: p.y,
                        width: z.width,
                        height: z.height,
                        maximized,
                    };
                }
            }
            s.maximized = true;
            *guard = Some(s);
        } else if let (Ok(p), Ok(z)) = (window.outer_position(), window.inner_size()) {
            if z.width > 0 && z.height > 0 {
                *guard = Some(Saved {
                    x: p.x,
                    y: p.y,
                    width: z.width,
                    height: z.height,
                    maximized: false,
                });
            }
        }
    }
    pub fn flush(&self) {
        if let Some(s) = *self.saved() {
            if let Ok(bytes) = serde_json::to_vec(&s) {
                let tmp = self.path.with_extension("tmp");
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &self.path);
                }
            }
        }
    }
}
/// Called by the UI once its splash is painted; reveals the window.
#[tauri::command]
pub fn app_ready(window: WebviewWindow) {
    if window.label() == "main" && !HIDDEN.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
/// The timer thread only queues the check: window lookups and the handle's drop clone or release
/// Tauri's main-thread-only state, so both happen on the main thread.
pub fn reveal_fallback(app: tauri::AppHandle) {
    let slot = std::sync::Arc::new(std::sync::Mutex::new(Some(app)));
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(6));
        let main = slot.clone();
        if let Ok(guard) = slot.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.run_on_main_thread(move || {
                    let app = main.lock().ok().and_then(|mut s| s.take());
                    if let Some(w) = app.as_ref().and_then(|a| a.get_webview_window("main")) {
                        if !w.is_visible().unwrap_or(true) {
                            let _ = w.show();
                        }
                    }
                });
            }
        }
    });
}
