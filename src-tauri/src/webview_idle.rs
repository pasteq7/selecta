//! Lets WebView2 rest while the main window can't be seen: minimized, or hidden behind the mini
//! player. Tauri only hides or minimizes the native window; the page inside kept painting and
//! running its timers at full rate and held on to its caches. Marking the webview not visible
//! stops painting and throttles the page (`document.hidden` turns true), and the Low memory target
//! asks WebView2 to release what it can. Both are undone as soon as the window is shown again.
//!
//! The window's own visibility is not used: main starts hidden until the UI has painted its splash,
//! and a hidden webview would never paint it.
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::WebviewWindow;

static MINIMIZED: AtomicBool = AtomicBool::new(false);
static BEHIND_MINI: AtomicBool = AtomicBool::new(false);
/// What WebView2 was last told, so repeated resize events don't repeat the calls.
static RESTING: AtomicBool = AtomicBool::new(false);

/// The main window was minimized or restored.
pub fn minimized(window: &WebviewWindow, minimized: bool) {
    MINIMIZED.store(minimized, Ordering::SeqCst);
    apply(window);
}

/// The mini player hid the main window, or the main window was shown again.
pub fn behind_mini(window: &WebviewWindow, hidden: bool) {
    BEHIND_MINI.store(hidden, Ordering::SeqCst);
    apply(window);
}

fn apply(window: &WebviewWindow) {
    if window.label() != "main" {
        return;
    }
    let rest = MINIMIZED.load(Ordering::SeqCst) || BEHIND_MINI.load(Ordering::SeqCst);
    if RESTING.swap(rest, Ordering::SeqCst) == rest {
        return;
    }
    let _ = window.with_webview(move |webview| {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        let controller = webview.controller();
        let level = if rest {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: COM calls on the WebView2 controller and its webview, made on the main thread
        // where `with_webview` runs; both stay alive for the closure.
        unsafe {
            let _ = controller.SetIsVisible(!rest);
            // ICoreWebView2_19 needs WebView2 Runtime 114 or later; older ones just keep Normal.
            if let Ok(view) = controller
                .CoreWebView2()
                .and_then(|view| view.cast::<ICoreWebView2_19>())
            {
                let _ = view.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}
