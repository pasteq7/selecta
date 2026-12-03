//! Fixed-key OS-input scenario inside the existing opt-in generated-profile harness.
use crate::{
    hotkeys::{Binding, Config, Service},
    library::{self, query},
    session::{Action, Session, Snapshot},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, MOD_NOREPEAT,
};

struct ProbeKeys(Vec<i32>);
impl Drop for ProbeKeys {
    fn drop(&mut self) {
        for id in &self.0 {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), *id);
            }
        }
    }
}
fn conflict(service: &Service, config: &Config) -> Result<(), String> {
    let mut probe = ProbeKeys(vec![]);
    check(
        unsafe { RegisterHotKey(std::ptr::null_mut(), 501, 7 | MOD_NOREPEAT, 0x83) } != 0,
        "reserve fixed conflict-test key",
    )?;
    probe.0.push(501);
    let mut rejected = config.clone();
    rejected.bindings[0] = Some(Binding {
        modifiers: 7,
        key: "F21".into(),
    });
    rejected.bindings[1] = Some(Binding {
        modifiers: 7,
        key: "F20".into(),
    });
    check(
        service.request(Some(rejected)).is_err(),
        "OS conflict is reported",
    )?;
    check(
        service.request(None)?.config == *config,
        "OS conflict retains saved working keys",
    )?;
    check(
        unsafe { RegisterHotKey(std::ptr::null_mut(), 502, 7 | MOD_NOREPEAT, 0x84) } != 0,
        "partially acquired keys released after conflict",
    )?;
    probe.0.push(502);
    Ok(())
}

fn check(ok: bool, label: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("Global hotkeys: {label}"))
    }
}
type FixtureState = Vec<(std::path::PathBuf, Vec<u8>, std::time::SystemTime)>;
fn fixture_state(lib: &library::Library) -> Result<FixtureState, String> {
    let mut files = std::fs::read_dir(lib.profile.join("generated/Reference session"))
        .map_err(|e| e.to_string())?
        .map(|entry| {
            let path = entry.map_err(|e| e.to_string())?.path();
            let hash = Sha256::digest(std::fs::read(&path).map_err(|e| e.to_string())?).to_vec();
            let modified = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .map_err(|e| e.to_string())?;
            Ok((path, hash, modified))
        })
        .collect::<Result<Vec<_>, String>>()?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}
fn snapshot(session: &Mutex<Session>) -> Result<Snapshot, String> {
    Ok(session
        .lock()
        .map_err(|_| "Player unavailable")?
        .snapshot()?)
}
fn wait(
    session: &Mutex<Session>,
    label: &str,
    predicate: impl Fn(&Snapshot) -> bool,
) -> Result<Snapshot, String> {
    let start = Instant::now();
    loop {
        let s = snapshot(session)?;
        if predicate(&s) {
            return Ok(s);
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err(format!(
                "Global hotkeys timed out: {label}; errors={:?}",
                s.errors
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}
fn press(index: u16) -> Result<(), String> {
    // Only Ctrl+Alt+Shift+F13..F19, after successful exclusive OS registration.
    let keys = [0x11, 0x12, 0x10, 0x7c + index];
    let input: Vec<INPUT> = keys
        .iter()
        .map(|key| (*key, 0))
        .chain(keys.iter().rev().map(|key| (*key, KEYEVENTF_KEYUP)))
        .map(|(key, flags)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
        .collect();
    let sent = unsafe {
        SendInput(
            input.len() as u32,
            input.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    check(
        sent == input.len() as u32,
        "Windows rejected fixed test input",
    )
}
pub fn verify(
    window: &tauri::WebviewWindow,
    lib: &Arc<library::Library>,
    session: &Mutex<Session>,
    service: &Service,
    restore: bool,
) -> Result<Value, String> {
    let config = Config {
        enabled: true,
        bindings: std::array::from_fn(|i| {
            Some(Binding {
                modifiers: 7,
                key: format!("F{}", 13 + i),
            })
        }),
    };
    if restore {
        let status = service.request(None)?;
        check(
            status.active && status.config == config,
            "saved custom bindings restored and registered",
        )?;
        let s = snapshot(session)?;
        check(
            s.muted && s.volume == 40. && !s.player.running,
            "saved mute/volume and paused restore",
        )?;
        press(6)?;
        wait(session, "restored mute shortcut", |s| {
            !s.muted && s.volume == 40.
        })?;
        service.request(Some(Config {
            enabled: false,
            ..config
        }))?;
        return Ok(
            json!({"passed":true,"restoredBindings":true,"restoredMute":true,"disabledAndReleased":true}),
        );
    }
    check(
        !service.request(None)?.config.enabled,
        "global shortcuts default to opt-in",
    )?;
    let original = fixture_state(lib)?;
    service.request(Some(config.clone()))?;
    conflict(service, &config)?;
    let mut duplicate = config.clone();
    duplicate.bindings[1] = duplicate.bindings[0].clone();
    check(
        service.request(Some(duplicate)).is_err() && service.request(None)?.config == config,
        "duplicate rejection preserves old settings",
    )?;
    let request = query::Request {
        request_id: 191,
        filter: query::Filter::default(),
        view: query::View::Tracks,
        sort: query::Sort::Album,
        descending: false,
        offset: 0,
        limit: 50,
        revision: None,
    };
    {
        let mut s = session.lock().map_err(|_| "Player unavailable")?;
        s.play(lib, &request, false, None)?;
        s.transport(lib, Action::Volume { value: 35. })?;
    }
    check(
        !window.is_focused().map_err(|e| e.to_string())?,
        "background window is unfocused",
    )?;
    press(0)?;
    wait(session, "background pause", |s| {
        s.player.running && s.player.paused
    })?;
    press(0)?;
    wait(session, "background resume", |s| {
        s.player.running && !s.player.paused
    })?;
    let mut stages = vec!["background play/pause"];
    window.minimize().map_err(|e| e.to_string())?;
    check(
        window.is_minimized().map_err(|e| e.to_string())?,
        "window minimized",
    )?;
    press(0)?;
    wait(session, "minimized pause", |s| s.player.paused)?;
    press(0)?;
    wait(session, "minimized resume", |s| !s.player.paused)?;
    let index = snapshot(session)?.selection_index;
    press(1)?;
    wait(session, "next", |s| s.selection_index == index + 1)?;
    press(2)?;
    wait(session, "previous", |s| s.selection_index == index)?;
    press(4)?;
    wait(session, "volume up", |s| s.volume == 40.)?;
    press(5)?;
    wait(session, "volume down", |s| s.volume == 35.)?;
    press(6)?;
    wait(session, "mute retains volume", |s| {
        s.muted && s.volume == 35.
    })?;
    press(6)?;
    wait(session, "unmute restores volume", |s| {
        !s.muted && s.volume == 35.
    })?;
    press(6)?;
    wait(session, "mute again", |s| s.muted)?;
    press(4)?;
    wait(session, "volume adjustment unmutes", |s| {
        !s.muted && s.volume == 40.
    })?;
    press(3)?;
    wait(session, "stop", |s| !s.player.running)?;
    stages.push("all seven actions with actual Windows input while minimized");
    // Disable must release every chord. The fixed input is never sent unregistered.
    service.request(Some(Config {
        enabled: false,
        ..config.clone()
    }))?;
    check(!service.request(None)?.active, "disabled status")?;
    service.request(Some(config.clone()))?;
    let mut changed = config.clone();
    changed.bindings.swap(4, 5);
    service.request(Some(changed))?;
    press(4)?;
    wait(session, "reassigned chord uses new action", |s| {
        s.volume == 35.
    })?;
    service.request(Some(config))?;
    press(4)?;
    wait(session, "restored assignment", |s| s.volume == 40.)?;
    press(6)?;
    wait(session, "saved mute for restart", |s| {
        s.muted && s.volume == 40.
    })?;
    stages.push("disable/re-enable, reassignment and persisted muted session");
    check(
        fixture_state(lib)? == original,
        "generated source bytes and mtimes unchanged",
    )?;
    Ok(
        json!({"passed":true,"checks":stages,"minimized":window.is_minimized().map_err(|e|e.to_string())?,"config":service.request(None)?.config,"readOnlyGeneratedMusic":true}),
    )
}
