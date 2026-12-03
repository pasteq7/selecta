#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod artwork_protocol;
#[cfg(any(test, feature = "harness"))]
mod artwork_scenario;
#[cfg(any(test, feature = "harness"))]
mod catalog;
mod collection_api;
#[cfg(feature = "harness")]
mod collection_scenario;
#[cfg(all(windows, debug_assertions))]
mod crash_trace;
mod discovery;
mod equalizer;
#[cfg(test)]
mod equalizer_tests;
#[cfg(feature = "harness")]
mod fixture;
#[cfg(feature = "harness")]
mod foundation;
mod hotkeys;
#[cfg(feature = "harness")]
mod hotkeys_scenario;
mod instance;
mod library;
mod library_api;
#[cfg(test)]
mod m2_tests;
mod player;
mod portable;
mod profile;
mod push;
mod session;
mod smtc;
mod spectrum;
mod sqlite;
mod thumbbar;
mod transfer;
mod tray;
mod updates;
#[cfg(feature = "harness")]
mod verification;
mod window_state;

use serde::Serialize;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

struct Backend {
    profile: profile::Profile,
    #[cfg(feature = "harness")]
    db: rusqlite::Connection,
    #[cfg(feature = "harness")]
    binary: PathBuf,
    /// The fixture player the harness transport commands drive; library playback stops it first.
    #[cfg(feature = "harness")]
    player: Option<player::Player>,
}
type Shared = Arc<Mutex<Backend>>;
/// Stops the harness fixture player before library playback takes the audio device.
/// Release builds have no such player, so this never touches the lock there.
fn stop_harness_player(shared: &Shared) -> Result<(), String> {
    #[cfg(feature = "harness")]
    if let Some(mut p) = shared
        .lock()
        .map_err(|_| "Player unavailable".to_string())?
        .player
        .take()
    {
        p.shutdown()?;
    }
    #[cfg(not(feature = "harness"))]
    let _ = shared;
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fault {
    code: &'static str,
    message: String,
}
impl From<String> for Fault {
    fn from(message: String) -> Self {
        Self {
            code: "NATIVE",
            message,
        }
    }
}
impl From<library::Error> for Fault {
    fn from(error: library::Error) -> Self {
        Self {
            code: error.code(),
            message: error.into(),
        }
    }
}
fn trusted_origin(url: &tauri::Url, development: bool) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if development {
        url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port() == Some(1420)
    } else {
        url.port().is_none()
            && ((url.scheme() == "http" && url.host_str() == Some("tauri.localhost"))
                || (url.scheme() == "tauri" && url.host_str() == Some("localhost")))
    }
}
fn caller(window: &tauri::WebviewWindow) -> Result<(), Fault> {
    let url = window.url().map_err(|e| Fault::from(e.to_string()))?;
    // The mini player is local too; its capability limits it to a few playback commands.
    if !matches!(window.label(), "main" | tray::MINI)
        || !trusted_origin(&url, cfg!(debug_assertions))
    {
        return Err(Fault {
            code: "FORBIDDEN",
            message: "Only the local app windows may call native commands".into(),
        });
    }
    Ok(())
}
/// Like `caller`, for commands only the main window may use.
fn main_caller(window: &tauri::WebviewWindow) -> Result<(), Fault> {
    caller(window)?;
    if window.label() != "main" {
        return Err(Fault {
            code: "FORBIDDEN",
            message: "Only the main window may use this command".into(),
        });
    }
    Ok(())
}
async fn work<T: Send + 'static>(
    state: Shared,
    f: impl FnOnce(&mut Backend) -> Result<T, String> + Send + 'static,
) -> Result<T, Fault> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut backend = state
            .lock()
            .map_err(|_| "Native state unavailable".to_string())?;
        f(&mut backend)
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}
#[tauri::command]
async fn foundation_info(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, Fault> {
    caller(&window)?;
    work(state.inner().clone(), |b| {
        #[cfg_attr(not(feature = "harness"), allow(unused_mut))]
        let mut info = json!({"identity":profile::IDENTITY,"profile":b.profile.root.display().to_string(),"version":env!("CARGO_PKG_VERSION")});
        #[cfg(feature = "harness")]
        {
            info["rows"] = json!(catalog::count(&b.db)?);
        }
        Ok(info)
    })
    .await
}
macro_rules! commands {
    ($($harness:tt)*) => {
        tauri::generate_handler![
            foundation_info,
            window_state::app_ready,
            push::ui_watch,
            tray::mini_player,
            tray::window_icon,
            library_api::library_roots,
            library_api::choose_music_root,
            library_api::start_library_job,
            library_api::library_job,
            library_api::cancel_library_job,
            library_api::browse_library,
            library_api::library_facets,
            library_api::library_thumbnail,
            library_api::play_library,
            library_api::library_transport,
            hotkeys::global_hotkeys,
            library_api::equalizer_action,
            library_api::library_player,
            library_api::library_spectrum,
            library_api::record_library_trace,
            collection_api::collection_action,
            library_api::track_details,
            library_api::track_lyrics,
            library_api::enqueue_track,
            library_api::save_personal,
            library_api::enqueue_library,
            library_api::queue_page,
            library_api::edit_queue,
            library_api::audio_devices,
            library_api::locate_track,
            transfer::api::transfer_status,
            transfer::api::transfer_action,
            discovery::api::discovery_status,
            discovery::api::discovery_action,
            updates::update_status,
            updates::update_action,
            $($harness)*
        ]
    };
}
#[cfg(not(feature = "harness"))]
fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    commands!()
}
/// The `harness` feature adds the scenario/verification commands used only by generated-profile runs.
#[cfg(feature = "harness")]
fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    commands!(
        foundation::seed_fixture,
        foundation::query_catalog,
        foundation::transport,
        foundation::player_status,
        foundation::verify_m0,
        verification::verification_info,
        verification::verification_run,
        verification::verification_scale_extra,
        verification::verification_phase,
        verification::verification_finish
    )
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("Missing executable directory")?;
    let explicit = std::env::var_os("SELECTA_PROFILE");
    // Installed copies update themselves; portable copies only say a new version exists.
    let layout = match (&explicit, profile::is_portable(exe_dir)) {
        (Some(_), _) => updates::Layout::Custom,
        (None, true) => updates::Layout::Portable {
            writable: portable::writable(exe_dir),
        },
        (None, false) => updates::Layout::Installed,
    };
    let root = match explicit {
        Some(root) => PathBuf::from(root),
        // Portable copies keep `profile` beside the exe; installs use LocalAppData.
        // Harness builds stay explicit.
        None if cfg!(not(feature = "harness")) => {
            profile::default_root(exe_dir, std::env::var_os("LOCALAPPDATA").map(PathBuf::from))?
        }
        None => {
            return Err(
                "Set SELECTA_PROFILE to an explicit isolated directory; see scripts/run.ps1".into(),
            )
        }
    };
    let portable_copy = matches!(layout, updates::Layout::Portable { .. });
    let mut opened = profile::Profile::open(root.clone());
    if let Some(old) = std::env::var_os(updates::AFTER_UPDATE) {
        // Started by a portable update: the old copy may still be shutting down. Wait for it to
        // exit, so this copy never mistakes it for a running instance and quits.
        std::env::remove_var(updates::AFTER_UPDATE);
        let pid = old.to_str().and_then(|pid| pid.parse().ok());
        if let (Some(pid), Err(error)) = (pid, &opened) {
            if error == profile::IN_USE {
                instance::wait_for_exit(pid, std::time::Duration::from_secs(60));
                opened = profile::Profile::open(root.clone());
            }
        }
        for _ in 0..50 {
            if !matches!(&opened, Err(error) if error == profile::IN_USE) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            opened = profile::Profile::open(root.clone());
        }
    }
    let profile = match opened {
        Ok(profile) => profile,
        // Already running on this profile: bring that window forward and quit quietly.
        Err(error) if error == profile::IN_USE && instance::show_running(&root) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if portable_copy {
        portable::cleanup(exe_dir);
    }
    let updated_from = profile::backup_on_upgrade(&profile.root, env!("CARGO_PKG_VERSION"))?;
    let context = tauri::generate_context!();
    let updater_config = context.config().plugins.0.get("updater");
    let update_check = updates::availability(layout, updater_config);
    let updates = updates::Service::new(
        &profile.root,
        exe_dir,
        update_check,
        updates::releases_page(updater_config),
        updated_from,
    );
    let profile_root = profile.root.clone();
    let webview = profile.root.join("webview");
    let mini_place = tray::MiniPlace::open(&profile.root, webview.clone());
    #[cfg(feature = "harness")]
    let db = catalog::open(&profile.root.join("catalog.sqlite3"))?;
    let binary = exe_dir.join("selecta-mpv.exe");
    let runtime = library_api::Runtime::new(&profile.root, &binary)?;
    player::prewarm(&binary);
    let transfers = transfer::Service::new(runtime.lib.clone())?;
    #[cfg(feature = "harness")]
    let (discoveries, discovery_stub) = verification::discovery_service(runtime.lib.clone())?;
    #[cfg(feature = "harness")]
    let hidden = verification::hidden(&runtime.lib)?;
    #[cfg(not(feature = "harness"))]
    let discoveries = discovery::Service::new(runtime.lib.clone())?;
    #[cfg(not(feature = "harness"))]
    let hidden = false;
    let shared = Arc::new(Mutex::new(Backend {
        profile,
        #[cfg(feature = "harness")]
        db,
        #[cfg(feature = "harness")]
        binary,
        #[cfg(feature = "harness")]
        player: None,
    }));
    let shutdown = shared.clone();
    let window_store = Arc::new(window_state::Store::open(&profile_root));
    let (track_store, setup_store, exit_store) =
        (window_store.clone(), window_store.clone(), window_store);
    let hotkeys = hotkeys::Service::start(&runtime, shared.clone());
    let builder = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("selecta-art", |ctx, request, responder| {
            use tauri::Manager;
            let window = ctx.app_handle().get_webview_window(ctx.webview_label());
            if !window.as_ref().is_some_and(|w| caller(w).is_ok()) {
                responder.respond(artwork_protocol::failure(403));
                return;
            }
            let origin = if cfg!(debug_assertions) {
                "http://127.0.0.1:1420"
            } else {
                "http://tauri.localhost"
            };
            let lib = ctx.app_handle().state::<library_api::Runtime>().lib.clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(artwork_protocol::response(&lib, request, origin));
            });
        })
        .manage(shared)
        .manage(mini_place)
        .manage(tray::ThemeIcon::default())
        .on_window_event(move |window, event| {
            track_store.track(window, event);
            tray::track(window, event);
            if let tauri::WindowEvent::Destroyed = event {
                use tauri::Manager;
                window
                    .state::<library_api::Runtime>()
                    .push
                    .watch(window.label(), false);
            }
        })
        .manage(hotkeys)
        .manage(runtime)
        .manage(transfers)
        .manage(discoveries)
        .manage(updates);
    #[cfg(feature = "harness")]
    let builder = builder.manage(discovery_stub);
    // The updater plugin exists only in release builds that check; its own commands stay
    // unreachable because no capability grants them.
    let builder = if update_check.is_ok() {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        builder
    };
    let app = builder
        .on_webview_event(|webview, event| {
            use tauri::Manager;
            if webview.label() == "main"
                && webview
                    .url()
                    .is_ok_and(|url| trusted_origin(&url, cfg!(debug_assertions)))
            {
                if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) =
                    event
                {
                    let runtime = webview.state::<library_api::Runtime>();
                    if collection_api::artwork_drop(&runtime, paths) {
                        return;
                    }
                    let service = webview.state::<Arc<transfer::Service>>().inner().clone();
                    let paths = paths.clone();
                    std::thread::spawn(move || service.dropped(paths));
                }
            }
        })
        .invoke_handler(handler())
        .setup(move |app| {
            let window = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Selecta · Your music")
            .decorations(false)
            .inner_size(1360., 900.)
            .min_inner_size(880., 650.)
            .visible(false)
            .focused(false)
            .background_color(tauri::window::Color(30, 29, 42, 255))
            .data_directory(webview)
            .on_navigation(|url| trusted_origin(url, cfg!(debug_assertions)))
            .build()?;
            {
                use tauri::Manager;
                let hotkeys = app.state::<Arc<hotkeys::Service>>();
                hotkeys.attach(app.handle().clone());
                thumbbar::install(&window, hotkeys.inner().clone());
                smtc::install(&window, hotkeys.inner().clone());
                tray::install(app, hotkeys.inner().clone())?;
                let handle = app.handle().clone();
                instance::listen(&profile_root, move || {
                    if window_state::HIDDEN.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let app = handle.clone();
                    let _ = handle.run_on_main_thread(move || tray::show_main(&app));
                });
                let runtime = app.state::<library_api::Runtime>();
                runtime.push.attach(app.handle().clone());
                runtime.push.start(
                    runtime.lib.clone(),
                    app.state::<Arc<transfer::Service>>().inner().clone(),
                    runtime.stop.clone(),
                );
                app.state::<Arc<updates::Service>>()
                    .start(app.handle().clone());
            }
            window_state::HIDDEN.store(hidden, std::sync::atomic::Ordering::Relaxed);
            setup_store.restore(&window);
            if !hidden {
                window_state::reveal_fallback(app.handle().clone());
            }
            Ok(())
        })
        .build(context)?;
    app.run(move |app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            use tauri::Manager;
            exit_store.flush();
            app.state::<tray::MiniPlace>().save();
            app.state::<Arc<hotkeys::Service>>().shutdown();
            app.state::<library_api::Runtime>().shutdown();
            app.state::<Arc<transfer::Service>>().shutdown();
            app.state::<Arc<discovery::Service>>().shutdown();
            let _ = stop_harness_player(&shutdown);
            // Last, with playback stopped: a downloaded update installs now.
            app.state::<Arc<updates::Service>>().install_pending();
        }
    });
    Ok(())
}
fn main() {
    #[cfg(all(windows, debug_assertions))]
    crash_trace::install();
    if let Err(error) = run() {
        eprintln!("Selecta: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_origin_is_exact_and_local() {
        for origin in [
            "https://example.com",
            "http://tauri.localhost:9000",
            "tauri://untrusted",
            "http://user@tauri.localhost",
            "http://127.0.0.1:1420",
        ] {
            assert!(!trusted_origin(&origin.parse().unwrap(), false));
        }
        assert!(trusted_origin(
            &"http://tauri.localhost/index.html".parse().unwrap(),
            false
        ));
        assert!(trusted_origin(
            &"http://127.0.0.1:1420/".parse().unwrap(),
            true
        ));
        assert!(!trusted_origin(
            &"http://127.0.0.1:1421/".parse().unwrap(),
            true
        ));
    }
}
