//! A second launch on the same profile shows the running window instead of failing.
//!
//! The running instance owns a per-profile named auto-reset event (session namespace) and
//! waits on it; a launch that cannot lock the profile signals it and exits. The event only
//! carries "show yourself", so anything else in the session that signals it can at most
//! bring Selecta's window forward.
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

fn name(profile: &Path) -> Option<Vec<u16>> {
    let canonical = std::fs::canonicalize(profile).ok()?;
    let id = crate::discovery::hash(&canonical.to_string_lossy().to_lowercase());
    let name = format!("Local\\dev.selecta.a1e48c8e.show.{}", &id[..32]);
    Some(
        std::ffi::OsStr::new(&name)
            .encode_wide()
            .chain([0])
            .collect(),
    )
}

/// Starts waiting for show requests; `show` runs on a background thread once per request.
pub fn listen(profile: &Path, show: impl Fn() + Send + 'static) {
    let Some(name) = name(profile) else { return };
    // SAFETY: valid NUL-terminated name; default security; auto-reset, initially unset.
    let event: HANDLE = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return;
    }
    let event = event as usize;
    std::thread::Builder::new()
        .name("selecta-instance".into())
        .spawn(move || loop {
            // SAFETY: the handle stays open for the life of the process.
            if unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } != 0 {
                return;
            }
            show();
        })
        .ok();
}

/// Asks a running instance on `profile` to show itself. False when none answers.
pub fn show_running(profile: &Path) -> bool {
    let Some(name) = name(profile) else {
        return false;
    };
    // The instance may still be starting: give it up to 2 s to create its event.
    for _ in 0..20 {
        // SAFETY: valid NUL-terminated name; the handle is closed below.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if !event.is_null() {
            // SAFETY: plain Win32 calls on a handle we own. Passing on our foreground
            // right lets the running window come to the front instead of only flashing.
            let ok = unsafe {
                AllowSetForegroundWindow(ASFW_ANY);
                let ok = SetEvent(event) != 0;
                CloseHandle(event);
                ok
            };
            return ok;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn instance_second_launch_signals_the_first() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("instance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let other = dir.join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert_ne!(name(&dir), name(&other));
        let (tx, rx) = mpsc::channel();
        listen(&dir, move || tx.send(()).unwrap());
        assert!(show_running(&dir));
        rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert!(show_running(&dir));
        rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
