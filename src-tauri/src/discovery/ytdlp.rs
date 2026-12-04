//! yt-dlp for Discover's YouTube fallback: where it stands, and installing, updating or removing it.
//! winget does the work (the package is portable: per user, no admin prompt); a yt-dlp that didn't come
//! from winget updates itself with `yt-dlp -U` and is left for the user to remove. The UI asks first.
use super::fallback::{find_exe, yt_dlp};
use super::*;
use std::process::{Command, Stdio};

const PACKAGE: &str = "yt-dlp.yt-dlp";
/// winget's "no applicable update" exit code (APPINSTALLER_CLI_ERROR_UPDATE_NOT_APPLICABLE).
const NO_UPDATE: i32 = 0x8A15002B_u32 as i32;
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    installed: bool,
    version: Option<String>,
    /// Installed through winget, so Selecta can update and uninstall it.
    winget: bool,
    path: Option<String>,
    /// winget is on this PC, so Selecta can install yt-dlp.
    can_install: bool,
}

pub(super) fn status() -> Status {
    let path = yt_dlp();
    Status {
        installed: path.is_some(),
        version: path.as_deref().and_then(version),
        winget: path.as_deref().is_some_and(from_winget),
        path: path.map(|p| p.display().to_string()),
        can_install: winget().is_ok(),
    }
}

pub(super) fn install() -> Result<Status> {
    if yt_dlp().is_none() {
        let _busy = Busy::take()?;
        run(winget_command("install")?, "Installing yt-dlp")?;
        if yt_dlp().is_none() {
            return Err(
                "winget couldn't install yt-dlp. Try it yourself: winget install yt-dlp".into(),
            );
        }
    }
    Ok(status())
}

/// Update yt-dlp; the flag says whether the version changed.
pub(super) fn update() -> Result<(Status, bool)> {
    let path = yt_dlp().ok_or("yt-dlp isn't installed")?;
    let _busy = Busy::take()?;
    let before = version(&path);
    if from_winget(&path) {
        let code = run(winget_command("upgrade")?, "Updating yt-dlp")?;
        if code != 0 && code != NO_UPDATE {
            return Err(
                "winget couldn't update yt-dlp. Close anything using it and try again.".into(),
            );
        }
    } else {
        let mut command = hidden(&path);
        command.arg("-U");
        if run(command, "Updating yt-dlp")? != 0 {
            return Err(
                "yt-dlp couldn't update itself. Update it the way you installed it.".into(),
            );
        }
    }
    let now = status();
    let changed = now.version.is_some() && now.version != before;
    Ok((now, changed))
}

pub(super) fn uninstall() -> Result<Status> {
    let path = yt_dlp().ok_or("yt-dlp isn't installed")?;
    if !from_winget(&path) {
        return Err(format!(
            "This yt-dlp wasn't installed with winget, so Selecta leaves it alone. It's at {}",
            path.display()
        )
        .into());
    }
    let _busy = Busy::take()?;
    run(winget_command("uninstall")?, "Uninstalling yt-dlp")?;
    if yt_dlp().as_deref() == Some(path.as_path()) {
        return Err(
            "winget couldn't uninstall yt-dlp. Stop any YouTube clip and try again.".into(),
        );
    }
    Ok(status())
}

/// One change at a time: install, update and uninstall would trip over each other.
struct Busy;
impl Busy {
    fn take() -> Result<Busy> {
        if BUSY.swap(true, Ordering::SeqCst) {
            Err("yt-dlp is already being changed".into())
        } else {
            Ok(Busy)
        }
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn winget() -> Result<PathBuf> {
    find_exe("winget.exe", &["WindowsApps"])
        .ok_or_else(|| "winget isn't available on this PC".into())
}
fn winget_command(verb: &str) -> Result<Command> {
    let mut command = hidden(&winget()?);
    command.args([
        verb,
        "--id",
        PACKAGE,
        "--exact",
        "--source",
        "winget",
        "--silent",
        "--disable-interactivity",
        "--accept-source-agreements",
    ]);
    if verb != "uninstall" {
        command.arg("--accept-package-agreements");
    }
    Ok(command)
}
/// winget keeps portable packages, and their links, under a `WinGet` folder.
fn from_winget(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("WinGet"))
}
fn hidden(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}
fn version(path: &Path) -> Option<String> {
    let mut command = hidden(path);
    command.arg("--version").stdout(Stdio::piped());
    let out = command.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v = text.lines().next()?.trim();
    (out.status.success() && !v.is_empty() && v.len() <= 40).then(|| v.to_owned())
}
/// Run a hidden command for up to five minutes; returns its exit code.
fn run(mut command: Command, what: &str) -> Result<i32> {
    let mut child = command
        .spawn()
        .map_err(|_| format!("{what}: the program could not start"))?;
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(err)? {
            return Ok(status.code().unwrap_or(-1));
        }
        if began.elapsed() > Duration::from_secs(300) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{what} timed out").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
