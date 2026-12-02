//! Previous / Play-Pause / Next buttons under the taskbar window preview.
//! Clicks go to the hotkeys worker, which runs the same playback actions as the
//! global shortcuts. All taskbar COM calls stay on the window's (main) thread.
use crate::hotkeys;
use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{
        atomic::{AtomicIsize, AtomicU32, Ordering},
        Arc, OnceLock,
    },
};
use windows_sys::{
    core::{GUID, HRESULT},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{
                DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
                THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
            },
            WindowsAndMessaging::{
                CreateIcon, GetSystemMetrics, PostMessageW, RegisterWindowMessageW, HICON,
                SM_CXSMICON, WM_APP, WM_COMMAND, WM_NCDESTROY,
            },
        },
    },
};

const IID_ITASKBARLIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);
const SUBCLASS_ID: usize = 0x4352_5442; // "CRTB"
const WM_PLAY_STATE: u32 = WM_APP + 0x4c1;
// Button id -> hotkeys action index (2 = Previous, 0 = Play/Pause, 1 = Next).
const ACTIONS: [usize; 3] = [2, 0, 1];

#[repr(C)]
struct Vtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    _taskbar_list: [usize; 4],
    _taskbar_list2: usize,
    _taskbar_list3: [usize; 6],
    add_buttons: unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> HRESULT,
    update_buttons:
        unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> HRESULT,
}

struct Taskbar(*mut c_void);
impl Taskbar {
    fn vtbl(&self) -> &Vtbl {
        unsafe { &**(self.0 as *const *const Vtbl) }
    }
    fn create() -> Option<Self> {
        let mut ptr = std::ptr::null_mut();
        unsafe {
            // Already initialised by the webview on this thread; this only adds a reference.
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            if CoCreateInstance(
                &TaskbarList,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBARLIST3,
                &mut ptr,
            ) < 0
                || ptr.is_null()
            {
                return None;
            }
        }
        let list = Self(ptr);
        (unsafe { (list.vtbl().hr_init)(list.0) } >= 0).then_some(list)
    }
}
impl Drop for Taskbar {
    fn drop(&mut self) {
        unsafe { (self.vtbl().release)(self.0) };
    }
}

struct State {
    list: Option<Taskbar>,
    icons: [HICON; 4], // previous, play, pause, next
    playing: bool,
}
thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}
static HOTKEYS: OnceLock<Arc<hotkeys::Service>> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static BUTTON_CREATED: AtomicU32 = AtomicU32::new(0);

/// Subclasses the main window; buttons are added once Windows creates its taskbar button.
/// Must run on the main thread.
pub fn install(window: &tauri::WebviewWindow, service: Arc<hotkeys::Service>) {
    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = hwnd.0 as HWND;
    let _ = HOTKEYS.set(service);
    let name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
    BUTTON_CREATED.store(
        unsafe { RegisterWindowMessageW(name.as_ptr()) },
        Ordering::Relaxed,
    );
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    let icons = [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next].map(|g| icon(g, size));
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            list: None,
            icons,
            playing: false,
        })
    });
    if unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0) } != 0 {
        WINDOW.store(hwnd as isize, Ordering::Relaxed);
    }
}

/// Swaps the Play/Pause button; safe to call from any thread.
pub fn set_playing(playing: bool) {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd as HWND, WM_PLAY_STATE, playing as usize, 0) };
    }
}

fn buttons(state: &State) -> [THUMBBUTTON; 3] {
    let tips = [
        "Previous",
        if state.playing { "Pause" } else { "Play" },
        "Next",
    ];
    let icons = [
        state.icons[0],
        state.icons[if state.playing { 2 } else { 1 }],
        state.icons[3],
    ];
    std::array::from_fn(|i| {
        let mut b = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: i as u32,
            hIcon: icons[i],
            dwFlags: THBF_ENABLED,
            ..Default::default()
        };
        for (dst, src) in b.szTip.iter_mut().zip(tips[i].encode_utf16()) {
            *dst = src;
        }
        b
    })
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == BUTTON_CREATED.load(Ordering::Relaxed) && msg != 0 {
        // Also sent again after Explorer restarts; a new list gets a fresh set of buttons.
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                state.list = Taskbar::create().filter(|list| {
                    let b = buttons(state);
                    unsafe { (list.vtbl().add_buttons)(list.0, hwnd, 3, b.as_ptr()) >= 0 }
                });
            }
        });
    } else if msg == WM_PLAY_STATE {
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                let playing = wparam != 0;
                if state.playing != playing {
                    state.playing = playing;
                    if let Some(list) = &state.list {
                        let b = buttons(state);
                        unsafe { (list.vtbl().update_buttons)(list.0, hwnd, 3, b.as_ptr()) };
                    }
                }
            }
        });
        return 0;
    } else if msg == WM_COMMAND && (wparam >> 16) as u32 & 0xffff == THBN_CLICKED {
        if let (Some(action), Some(service)) = (ACTIONS.get(wparam & 0xffff), HOTKEYS.get()) {
            service.trigger(*action);
        }
        return 0;
    } else if msg == WM_NCDESTROY {
        WINDOW.store(0, Ordering::Relaxed);
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                state.list = None;
            }
        });
        RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[derive(Clone, Copy)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}
fn triangle(p: [(f32, f32); 3], x: f32, y: f32) -> bool {
    let edge = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let (d0, d1, d2) = (edge(p[0], p[1]), edge(p[1], p[2]), edge(p[2], p[0]));
    (d0 >= 0. && d1 >= 0. && d2 >= 0.) || (d0 <= 0. && d1 <= 0. && d2 <= 0.)
}
fn rect(x0: f32, x1: f32, y0: f32, y1: f32, x: f32, y: f32) -> bool {
    (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
}
fn hit(glyph: Glyph, x: f32, y: f32) -> bool {
    match glyph {
        Glyph::Play => triangle([(0.26, 0.14), (0.26, 0.86), (0.86, 0.5)], x, y),
        Glyph::Pause => rect(0.22, 0.42, 0.16, 0.84, x, y) || rect(0.58, 0.78, 0.16, 0.84, x, y),
        Glyph::Next => {
            triangle([(0.16, 0.18), (0.16, 0.82), (0.68, 0.5)], x, y)
                || rect(0.7, 0.84, 0.18, 0.82, x, y)
        }
        Glyph::Previous => hit(Glyph::Next, 1. - x, y),
    }
}
/// White glyph with anti-aliased alpha, drawn at the small-icon size.
fn icon(glyph: Glyph, size: i32) -> HICON {
    let n = size as usize;
    let mut color = vec![0u8; n * n * 4];
    for py in 0..n {
        for px in 0..n {
            let mut cover = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f32 + (sx as f32 + 0.5) / 4.) / n as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / 4.) / n as f32;
                    cover += hit(glyph, x, y) as u32;
                }
            }
            let i = (py * n + px) * 4;
            color[i..i + 4].copy_from_slice(&[255, 255, 255, (cover * 255 / 16) as u8]);
        }
    }
    let mask = vec![0u8; n.div_ceil(16) * 2 * n];
    unsafe {
        CreateIcon(
            std::ptr::null_mut(),
            size,
            size,
            1,
            32,
            mask.as_ptr(),
            color.as_ptr(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumbbar_glyphs_are_distinct_and_mirrored() {
        assert!(hit(Glyph::Play, 0.5, 0.5) && !hit(Glyph::Pause, 0.5, 0.5));
        assert!(hit(Glyph::Next, 0.78, 0.5) && hit(Glyph::Previous, 0.22, 0.5));
        assert!(!hit(Glyph::Next, 0.05, 0.05));
    }
}
