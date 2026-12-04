//! yt-dlp for Discover's YouTube fallback: where it stands, and installing, updating or removing it.
//! winget does the work (the package is portable: per user, no admin prompt); a yt-dlp that didn't come
//! from winget updates itself with `yt-dlp -U` and is left for the user to remove. The UI asks first.
use super::fallback::{find_exe, yt_dlp};
use super::*;
use std::{
    io::Read,
    process::{Command, Stdio},
};

const PACKAGE: &str = "yt-dlp.yt-dlp";
const INSTALL_COMMAND: &str = "winget install --id yt-dlp.yt-dlp --exact --source winget";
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

enum UpdateCheck {
    Winget(bool),
    Release {
        installed: String,
        repository: String,
    },
}

/// A read-only check, kept separate from local status so settings can show the installed version
/// immediately. A failed or unsupported check never advertises an update.
pub(super) async fn update_available(service: &Service) -> Result<bool> {
    let check = library::blocking(|| {
        if BUSY.load(Ordering::SeqCst) {
            return Err("yt-dlp is already being changed".into());
        }
        let path = yt_dlp().ok_or("yt-dlp isn't installed")?;
        if from_winget(&path) {
            let installed = version(&path).ok_or("Cannot read the installed yt-dlp version")?;
            let mut command = hidden(&winget()?);
            command.args([
                "list",
                "--id",
                PACKAGE,
                "--exact",
                "--source",
                "winget",
                "--upgrade-available",
                "--disable-interactivity",
                "--accept-source-agreements",
            ]);
            let output =
                run_with_timeout(command, "Checking yt-dlp updates", Duration::from_secs(30))?;
            return Ok(UpdateCheck::Winget(winget_has_update(&output, &installed)));
        }
        // Debug metadata identifies the release channel and whether this binary can self-update.
        // No URL, user configuration, update or download is executed.
        let mut command = hidden(&path);
        command.args(["--ignore-config", "--no-update", "--verbose"]);
        let output = run_with_timeout(command, "Checking yt-dlp version", Duration::from_secs(10))?;
        let (installed, repository) = release_source(&output.detail)
            .ok_or("This yt-dlp build cannot check for self-updates")?;
        Ok(UpdateCheck::Release {
            installed: installed.to_owned(),
            repository: repository.to_owned(),
        })
    })
    .await?;
    let (installed, repository) = match check {
        UpdateCheck::Winget(available) => return Ok(available),
        UpdateCheck::Release {
            installed,
            repository,
        } => (installed, repository),
    };
    let url = format!("https://api.github.com/repos/{repository}/releases/latest");
    let (code, body) = service
        .request(
            service.client.get(url).timeout(Duration::from_secs(15)),
            &AtomicBool::new(false),
            1024 * 1024,
        )
        .await?;
    if code != 200 {
        return Ok(false);
    }
    let release: Value = serde_json::from_slice(&body).map_err(err)?;
    Ok(release["tag_name"]
        .as_str()
        .is_some_and(|latest| newer_version(&installed, latest)))
}

fn winget_has_update(output: &RunOutput, installed: &str) -> bool {
    // winget can return success even when the filtered list is empty; check for the exact ID.
    // The package ID is independent of the localized table headings and messages.
    output.code == 0
        && output.detail.lines().any(|line| {
            let mut cells = line.split_whitespace().skip_while(|cell| *cell != PACKAGE);
            // The row is name, ID, registered version, available version, source.
            cells.next().is_some()
                && cells.next().is_some()
                && cells
                    .next()
                    .is_some_and(|latest| newer_version(installed, latest))
        })
}

fn release_source(output: &str) -> Option<(&str, &str)> {
    let line = output
        .lines()
        .find_map(|line| line.strip_prefix("[debug] yt-dlp version "))?;
    if !["(win_exe)", "(win_x86_exe)", "(win_arm64_exe)"]
        .iter()
        .any(|variant| line.ends_with(variant))
    {
        return None;
    }
    let mut fields = line.split_whitespace();
    let (channel, installed) = fields.next()?.split_once('@')?;
    if fields.next()? != "from" {
        return None;
    }
    let repository = fields.next()?;
    let official = match channel {
        "stable" => "yt-dlp/yt-dlp",
        "nightly" => "yt-dlp/yt-dlp-nightly-builds",
        "master" => "yt-dlp/yt-dlp-master-builds",
        _ => return None,
    };
    (repository == official).then_some((installed, repository))
}

fn newer_version(installed: &str, latest: &str) -> bool {
    fn parts(version: &str) -> Option<[u64; 4]> {
        let values = version
            .split('.')
            .map(|part| {
                if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                part.parse::<u64>().ok()
            })
            .collect::<Option<Vec<_>>>()?;
        if !(3..=4).contains(&values.len()) {
            return None;
        }
        let mut result = [0; 4];
        result[..values.len()].copy_from_slice(&values);
        Some(result)
    }
    parts(installed)
        .zip(parts(latest))
        .is_some_and(|(installed, latest)| latest > installed)
}

pub(super) fn install() -> Result<Status> {
    if yt_dlp().is_none() {
        let _busy = Busy::take()?;
        let output = run(winget_command("install")?, "Installing yt-dlp")?;
        if output.code != 0 && output.code != NO_UPDATE {
            return Err(output.failure(&format!(
                "winget couldn't install yt-dlp. Try it yourself: {INSTALL_COMMAND}"
            )));
        }
        if yt_dlp().is_none() {
            return Err(output.failure(&format!(
                "winget finished, but Selecta couldn't find yt-dlp. Try it yourself: {INSTALL_COMMAND}"
            )));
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
        let output = run(winget_command("upgrade")?, "Updating yt-dlp")?;
        if output.code != 0 && output.code != NO_UPDATE {
            return Err(output
                .failure("winget couldn't update yt-dlp. Close anything using it and try again."));
        }
    } else {
        let mut command = hidden(&path);
        command.arg("-U");
        let output = run(command, "Updating yt-dlp")?;
        if output.code != 0 {
            return Err(output
                .failure("yt-dlp couldn't update itself. Update it the way you installed it."));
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
    let output = run(winget_command("uninstall")?, "Uninstalling yt-dlp")?;
    if output.code != 0 || yt_dlp().as_deref() == Some(path.as_path()) {
        return Err(output
            .failure("winget couldn't uninstall yt-dlp. Stop any YouTube clip and try again."));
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
struct RunOutput {
    code: i32,
    detail: String,
}
impl RunOutput {
    fn failure(&self, message: &str) -> Error {
        let code = self.code as u32;
        format!("{message} (exit code 0x{code:08X})\n{}", self.detail)
            .trim()
            .to_owned()
            .into()
    }
}
/// Drain both pipes while the process runs, keeping only their last 4 KiB for errors.
fn capture(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut tail = Vec::new();
        let mut buffer = [0; 1024];
        while let Ok(count) = pipe.read(&mut buffer) {
            if count == 0 {
                break;
            }
            tail.extend_from_slice(&buffer[..count]);
            if tail.len() > 4096 {
                tail.drain(..tail.len() - 4096);
            }
        }
        String::from_utf8_lossy(&tail)
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect::<String>()
            .trim()
            .to_owned()
    })
}
/// Run a hidden command for up to five minutes, retaining its exit code and bounded output.
fn run(command: Command, what: &str) -> Result<RunOutput> {
    run_with_timeout(command, what, Duration::from_secs(300))
}
fn run_with_timeout(mut command: Command, what: &str, timeout: Duration) -> Result<RunOutput> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| format!("{what}: the program could not start"))?;
    let stdout = capture(child.stdout.take().ok_or("Missing installer stdout")?);
    let stderr = capture(child.stderr.take().ok_or("Missing installer stderr")?);
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(err)? {
            let detail = [
                stdout.join().unwrap_or_default(),
                stderr.join().unwrap_or_default(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
            return Ok(RunOutput {
                code: status.code().unwrap_or(-1),
                detail,
            });
        }
        if began.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{what} timed out").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn update_button_requires_a_confirmed_winget_update() {
        for detail in [
            "No installed package found matching input criteria.",
            "Aucun package installé ne correspond aux critères saisis.",
            "yt-dlp other.yt-dlp 2026.01.01 2026.02.01 winget",
            "No updates found for yt-dlp.yt-dlp",
        ] {
            assert!(!winget_has_update(
                &RunOutput {
                    code: 0,
                    detail: detail.into()
                },
                "2026.01.01"
            ));
        }
        let detail =
            "Nom ID Version Disponible Source\nyt-dlp yt-dlp.yt-dlp 2026.01.01 2026.02.01 winget";
        assert!(winget_has_update(
            &RunOutput {
                code: 0,
                detail: detail.into()
            },
            "2026.01.01"
        ));
        assert!(!winget_has_update(
            &RunOutput {
                code: -1,
                detail: detail.into()
            },
            "2026.01.01"
        ));
        assert!(
            !winget_has_update(
                &RunOutput {
                    code: 0,
                    detail: detail.into()
                },
                "2026.03.01"
            ),
            "The binary can be newer than winget's registered version"
        );
    }

    #[test]
    fn standalone_update_check_uses_the_installed_official_channel() {
        for (channel, repository) in [
            ("stable", "yt-dlp/yt-dlp"),
            ("nightly", "yt-dlp/yt-dlp-nightly-builds"),
            ("master", "yt-dlp/yt-dlp-master-builds"),
        ] {
            let detail = format!(
                "[debug] yt-dlp version {channel}@2026.11.23 from {repository} [abc] (win_exe)"
            );
            assert_eq!(release_source(&detail), Some(("2026.11.23", repository)));
        }
        for detail in [
            "[debug] yt-dlp version stable@2026.11.23 from someone/fork [abc] (win_exe)",
            "[debug] yt-dlp version stable@2026.11.23 from yt-dlp/yt-dlp [abc] (pip)",
            "no version metadata",
        ] {
            assert!(release_source(detail).is_none());
        }
    }

    #[test]
    fn only_a_strictly_newer_numeric_release_enables_update() {
        assert!(newer_version("2026.9.9", "2026.10.1"));
        assert!(newer_version("2026.11.23.123456", "2026.11.23.234567"));
        for (installed, latest) in [
            ("2026.11.23", "2026.11.23"),
            ("2026.11.23", "2026.11.23.0"),
            ("2026.11.23.234567", "2026.11.23.123456"),
            ("2026.11.23", "2026.11.22"),
            ("unknown", "2026.11.23"),
            ("2026.11.23", "latest"),
            ("2026.11.23", "2026.11.24-rc1"),
        ] {
            assert!(!newer_version(installed, latest), "{installed} -> {latest}");
        }
    }

    #[test]
    fn installer_failure_retains_exit_code_and_diagnostics_without_blocking() {
        let mut command = hidden(Path::new("cmd.exe"));
        command.args([
            "/D",
            "/C",
            "(for /L %i in (1,1,4000) do @echo installer progress output) & echo install failed 1>&2 & exit /b 42",
        ]);
        let output = run(command, "Test installer").unwrap();
        assert_eq!(output.code, 42);
        assert!(output.detail.contains("install failed"));
        assert!(output.detail.len() < 8192);
        let error = output.failure("Could not install").to_string();
        assert!(error.contains("0x0000002A"));
        assert!(error.contains("install failed"));
    }
}
