//! Notification-area (tray) icon and the mini player window.
//!
//! The tray menu shows Selecta, switches to the mini player, runs Play/Pause, Next and Previous
//! (through the hotkeys worker, like the taskbar buttons and media keys), keeps the main window
//! on top, and quits. The mini player is a small always-on-top window (`mini.html`) that hides
//! the main window while it is open; closing it in any way brings the main window back.
//! The mini window may call only the few commands in `capabilities/mini.json`.
use crate::{caller, hotkeys, library_api, Fault};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

pub const MINI: &str = "mini";
const WIDTH: f64 = 400.;
const HEIGHT: f64 = 120.;

/// The theme-coloured window icon the main window last sent, applied to the mini player too.
#[derive(Default)]
pub struct ThemeIcon(Mutex<Option<(Vec<u8>, u32)>>);
impl ThemeIcon {
    fn apply(&self, window: &tauri::WebviewWindow) {
        if let Some((rgba, size)) = self.0.lock().ok().and_then(|i| i.clone()) {
            let _ = window.set_icon(tauri::image::Image::new_owned(rgba, size, size));
        }
    }
}

/// Recolours the taskbar/window icon to the current theme. The UI draws the mark itself and
/// sends a small square RGBA image; anything else is refused.
#[tauri::command]
pub async fn window_icon(
    window: tauri::WebviewWindow,
    rgba: Vec<u8>,
    size: u32,
) -> Result<(), Fault> {
    caller(&window)?;
    if !(16..=256).contains(&size) || rgba.len() != (size * size * 4) as usize {
        return Err(Fault::from(
            "Icon must be a square RGBA image, 16 to 256 px".to_string(),
        ));
    }
    let app = window.app_handle();
    let icon = app.state::<ThemeIcon>();
    if let Ok(mut last) = icon.0.lock() {
        *last = Some((rgba, size));
    }
    for label in ["main", MINI] {
        if let Some(w) = app.get_webview_window(label) {
            icon.apply(&w);
        }
    }
    Ok(())
}

/// Where the mini player was last placed, kept in the profile.
pub struct MiniPlace {
    path: PathBuf,
    webview: PathBuf,
    at: Mutex<Option<(i32, i32)>>,
}
impl MiniPlace {
    pub fn open(profile: &std::path::Path, webview: PathBuf) -> Self {
        let path = profile.join("mini-window.json");
        let at = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<(i32, i32)>(&b).ok());
        Self {
            path,
            webview,
            at: Mutex::new(at),
        }
    }
    pub fn save(&self) {
        if let Some(at) = self.at.lock().ok().and_then(|a| *a) {
            if let Ok(bytes) = serde_json::to_vec(&at) {
                let _ = std::fs::write(&self.path, bytes);
            }
        }
    }
}

/// Window events that matter here: the mini player's position, and the main window coming
/// back when the mini player closes (or going away with it).
pub fn track(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        (MINI, WindowEvent::Moved(at)) => {
            if !window.is_minimized().unwrap_or(true) {
                if let Ok(mut place) = app.state::<MiniPlace>().at.lock() {
                    *place = Some((at.x, at.y));
                }
            }
        }
        (MINI, WindowEvent::Destroyed) => {
            app.state::<MiniPlace>().save();
            reveal_main(app);
        }
        ("main", WindowEvent::Resized(_)) => {
            if let Some(main) = app.get_webview_window("main") {
                crate::webview_idle::minimized(&main, window.is_minimized().unwrap_or(false));
            }
        }
        ("main", WindowEvent::Destroyed) => {
            if let Some(mini) = app.get_webview_window(MINI) {
                let _ = mini.destroy();
            }
        }
        _ => {}
    }
}

fn reveal_main(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        crate::webview_idle::behind_mini(&main, false);
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
        app.state::<library_api::Runtime>().push.watch("main", true);
    }
}

/// Shows the main window; closes the mini player if it is open (which also shows main).
pub fn show_main(app: &AppHandle) {
    match app.get_webview_window(MINI) {
        Some(mini) => {
            let _ = mini.close();
        }
        None => reveal_main(app),
    }
}

/// Opens (or focuses) the mini player and hides the main window. Main thread only.
fn open_mini(app: &AppHandle) {
    if let Some(mini) = app.get_webview_window(MINI) {
        let _ = mini.unminimize();
        let _ = mini.show();
        let _ = mini.set_focus();
        return;
    }
    let place = app.state::<MiniPlace>();
    let mut builder = WebviewWindowBuilder::new(app, MINI, WebviewUrl::App("mini.html".into()))
        .title("Selecta mini player")
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .inner_size(WIDTH, HEIGHT)
        .visible(false)
        .background_color(tauri::window::Color(30, 29, 42, 255))
        .data_directory(place.webview.clone())
        .on_navigation(|url| crate::trusted_origin(url, cfg!(debug_assertions)));
    let saved = place.at.lock().ok().and_then(|a| *a);
    if saved.is_none() {
        builder = builder.center();
    }
    let Ok(mini) = builder.build() else { return };
    app.state::<ThemeIcon>().apply(&mini);
    // A saved spot counts only while it is still on a connected monitor.
    if let Some((x, y)) = saved {
        let on_screen = mini
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .any(|m| {
                let (p, s) = (m.position(), m.size());
                x + 40 >= p.x
                    && x < p.x + s.width as i32
                    && y >= p.y
                    && y + 20 < p.y + s.height as i32
            });
        if on_screen {
            let _ = mini.set_position(PhysicalPosition::new(x, y));
        } else {
            let _ = mini.center();
        }
    }
    let _ = mini.show();
    let _ = mini.set_focus();
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
        crate::webview_idle::behind_mini(&main, true);
        app.state::<library_api::Runtime>()
            .push
            .watch("main", false);
    }
}

/// Opens the mini player (`open`) or goes back to the main window.
/// Async on purpose: a sync command runs on the main thread, where `run_on_main_thread` runs the
/// closure inline, so the window would be built inside the IPC callback and WebView2 deadlocks.
#[tauri::command]
pub async fn mini_player(window: tauri::WebviewWindow, open: bool) -> Result<(), Fault> {
    caller(&window)?;
    // Building a window inside an IPC callback can deadlock WebView2: queue it on the event loop.
    let app = window.app_handle().clone();
    window
        .app_handle()
        .run_on_main_thread(move || {
            if open {
                open_mini(&app);
            } else {
                show_main(&app);
            }
        })
        .map_err(|e| Fault::from(e.to_string()))
}

/// Adds the tray icon. Called from `setup` (main thread).
pub fn install(app: &tauri::App, hotkeys: Arc<hotkeys::Service>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Selecta", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "Mini player", true, None::<&str>)?;
    let play = MenuItem::with_id(app, "play", "Play/Pause", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
    let previous = MenuItem::with_id(app, "previous", "Previous", true, None::<&str>)?;
    let on_top =
        CheckMenuItem::with_id(app, "top", "Keep Selecta on top", true, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Selecta", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &mini,
            &PredefinedMenuItem::separator(app)?,
            &play,
            &next,
            &previous,
            &PredefinedMenuItem::separator(app)?,
            &on_top,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("selecta")
        .tooltip("Selecta")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "mini" => open_mini(app),
            "play" => hotkeys.trigger(0),
            "next" => hotkeys.trigger(1),
            "previous" => hotkeys.trigger(2),
            "top" => {
                let checked = on_top.is_checked().unwrap_or(false);
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.set_always_on_top(checked);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
