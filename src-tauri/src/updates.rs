//! In-app updates. Rust checks a signed `latest.json` on the release repository and downloads
//! and verifies the new version. Installed copies run the installer when Selecta quits (or on
//! "Restart now"); portable copies swap in the new files then (see `portable`), or only say a
//! version is out when their folder is read-only. The UI gets a bounded status and a few
//! actions, never the updater plugin's own commands. Local and test builds don't check.

use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

const FIRST_CHECK: Duration = Duration::from_secs(30);
const RECHECK: Duration = Duration::from_secs(24 * 60 * 60);
const NOTES_LIMIT: usize = 4000;
const PREFS_FILE: &str = "updates.json";
/// The `latest.json` entry for the portable zip.
const PORTABLE_TARGET: &str = "windows-x86_64-portable";
/// Set on the copy started after a portable update to the old copy's process id, so it waits
/// for that process to exit.
pub const AFTER_UPDATE: &str = "SELECTA_AFTER_UPDATE";
/// Event the main window receives whenever the status changes.
pub const EVENT: &str = "update-status";

/// Where this copy keeps its profile, which decides how it updates.
pub enum Layout {
    /// `%LOCALAPPDATA%` profile from the installer.
    Installed,
    /// `profile` beside the exe; `writable` when Selecta may replace its own files.
    Portable { writable: bool },
    /// `SELECTA_PROFILE` (development and tests).
    Custom,
}

/// How a copy that checks for updates handles a new version.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Download, verify and run the installer.
    Install,
    /// Portable copy: download, verify and swap in the new files.
    Portable,
    /// Portable copy in a read-only folder: say so and link to the releases page.
    Notify,
}

/// How this copy handles updates, or why it doesn't. Only release builds carry
/// `plugins.updater` (the release workflow fills `tauri.release.conf.json` with the public key
/// and endpoint), so local builds never check.
pub fn availability(
    layout: Layout,
    updater: Option<&serde_json::Value>,
) -> Result<Mode, &'static str> {
    if cfg!(feature = "harness") {
        return Err("Updates are off in test builds.");
    }
    if matches!(layout, Layout::Custom) {
        return Err("This copy uses its own profile folder (SELECTA_PROFILE), so it does not check for updates.");
    }
    settings(updater)?;
    Ok(match layout {
        Layout::Installed => Mode::Install,
        Layout::Portable { writable: true } => Mode::Portable,
        _ => Mode::Notify,
    })
}

/// The GitHub releases page behind the update endpoint, for portable copies.
pub fn releases_page(updater: Option<&serde_json::Value>) -> Option<String> {
    let config = tauri_plugin_updater::Config::deserialize(updater?).ok()?;
    let endpoint = config.endpoints.first()?;
    let mut parts = endpoint.path_segments()?;
    let (owner, repo) = (parts.next()?, parts.next()?);
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (endpoint.scheme() == "https"
        && endpoint.host_str() == Some("github.com")
        && parts.next() == Some("releases")
        && valid(owner)
        && valid(repo))
    .then(|| format!("https://github.com/{owner}/{repo}/releases/latest"))
}

fn settings(updater: Option<&serde_json::Value>) -> Result<(), &'static str> {
    let config = updater
        .and_then(|value| tauri_plugin_updater::Config::deserialize(value).ok())
        .ok_or("This build was made without update settings.")?;
    if config.pubkey.trim().is_empty()
        || config.endpoints.is_empty()
        || config.endpoints.iter().any(|url| url.scheme() != "https")
        // The signed installer must carry the announced version: no forced downgrades.
        || !config.require_signed_version
    {
        return Err("This build has incomplete update settings.");
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    auto_check: bool,
    auto_download: bool,
    skipped: Option<String>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            auto_check: true,
            auto_download: true,
            skipped: None,
        }
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    /// Verified; extracting (portable) and backing up the databases.
    Preparing,
    Ready,
    Failed,
}

#[derive(Default)]
struct Inner {
    prefs: Prefs,
    phase: Phase,
    update: Option<Update>,
    /// The verified installer, run when Selecta quits.
    bytes: Option<Arc<Vec<u8>>>,
    /// A portable update extracted beside the exe, swapped in when Selecta quits.
    staged: bool,
    downloaded: u64,
    total: Option<u64>,
    checked_at: Option<u64>,
    error: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    current: &'static str,
    unavailable: Option<&'static str>,
    mode: Option<Mode>,
    can_open_releases: bool,
    phase: Phase,
    version: Option<String>,
    notes: Option<String>,
    date: Option<String>,
    downloaded: u64,
    total: Option<u64>,
    checked_at: Option<u64>,
    error: Option<String>,
    auto_check: bool,
    auto_download: bool,
    skipped: bool,
    /// The version that last opened this profile, when this start is the first of a new one.
    updated_from: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Check,
    Download,
    Skip,
    /// Quit now; the installer runs and reopens Selecta.
    Restart,
    /// Open the releases page in the browser (portable copies).
    OpenReleases,
    #[serde(rename_all = "camelCase")]
    Prefs {
        auto_check: bool,
        auto_download: bool,
    },
}

pub struct Service {
    unavailable: Option<&'static str>,
    mode: Option<Mode>,
    releases: Option<String>,
    exe_dir: PathBuf,
    profile: PathBuf,
    prefs_path: PathBuf,
    updated_from: Option<String>,
    inner: Mutex<Inner>,
    busy: AtomicBool,
    restart: AtomicBool,
    app: OnceLock<AppHandle>,
}

impl Service {
    /// Update state stays usable after a panic elsewhere: every write leaves it consistent.
    fn state(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn new(
        profile: &Path,
        exe_dir: &Path,
        availability: Result<Mode, &'static str>,
        releases: Option<String>,
        updated_from: Option<String>,
    ) -> Arc<Self> {
        let prefs_path = profile.join(PREFS_FILE);
        let prefs = std::fs::read(&prefs_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Arc::new(Self {
            unavailable: availability.err(),
            mode: availability.ok(),
            releases,
            exe_dir: exe_dir.to_owned(),
            profile: profile.to_owned(),
            prefs_path,
            updated_from,
            inner: Mutex::new(Inner {
                prefs,
                ..Inner::default()
            }),
            busy: AtomicBool::new(false),
            restart: AtomicBool::new(false),
            app: OnceLock::new(),
        })
    }

    /// Starts the background schedule: a first check shortly after launch, then daily.
    pub fn start(self: &Arc<Self>, app: AppHandle) {
        let _ = self.app.set(app);
        if self.unavailable.is_some() {
            return;
        }
        let service = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                let due = {
                    let inner = service.state();
                    inner.prefs.auto_check
                        && !matches!(
                            inner.phase,
                            Phase::Downloading | Phase::Preparing | Phase::Ready
                        )
                };
                if due {
                    service.clone().check(true).await;
                }
                tokio::time::sleep(RECHECK).await;
            }
        });
    }

    pub fn status(&self) -> Status {
        let inner = self.state();
        let update = inner.update.as_ref();
        Status {
            current: env!("CARGO_PKG_VERSION"),
            unavailable: self.unavailable,
            mode: self.mode,
            can_open_releases: self.mode == Some(Mode::Notify) && self.releases.is_some(),
            phase: inner.phase,
            version: update.map(|u| u.version.clone()),
            notes: update
                .and_then(|u| u.body.as_deref())
                .map(|notes| notes.chars().take(NOTES_LIMIT).collect()),
            date: update.and_then(|u| u.date).map(|d| d.date().to_string()),
            downloaded: inner.downloaded,
            total: inner.total,
            checked_at: inner.checked_at,
            error: inner.error.clone(),
            auto_check: inner.prefs.auto_check,
            auto_download: inner.prefs.auto_download,
            skipped: update
                .is_some_and(|u| inner.prefs.skipped.as_deref() == Some(u.version.as_str())),
            updated_from: self.updated_from.clone(),
        }
    }

    pub async fn act(self: Arc<Self>, action: Action) -> Result<Status, String> {
        if let Some(reason) = self.unavailable {
            if !matches!(action, Action::Prefs { .. }) {
                return Err(reason.into());
            }
        }
        if self.mode == Some(Mode::Notify) && matches!(action, Action::Download | Action::Restart) {
            return Err(
                "Selecta can't write to its folder, so it can't update itself here. Download the new zip from the releases page."
                    .into(),
            );
        }
        match action {
            Action::OpenReleases => {
                let page = self
                    .releases
                    .as_deref()
                    .filter(|_| self.mode == Some(Mode::Notify))
                    .ok_or("No releases page for this copy")?;
                crate::discovery::open_browser(page).map_err(|e| e.to_string())?;
            }
            Action::Check => {
                tauri::async_runtime::spawn(self.clone().check(false));
            }
            Action::Download => {
                tauri::async_runtime::spawn(self.clone().download());
            }
            Action::Skip => {
                self.change(|inner| {
                    inner.prefs.skipped = inner.update.as_ref().map(|u| u.version.clone());
                });
                self.save_prefs()?;
            }
            Action::Restart => {
                let ready = {
                    let inner = self.state();
                    inner.bytes.is_some() || inner.staged
                };
                if !ready {
                    return Err("No downloaded update to install".into());
                }
                self.restart.store(true, Ordering::SeqCst);
                if let Some(app) = self.app.get() {
                    // The normal exit path shuts playback down, then installs the update.
                    app.exit(0);
                }
            }
            Action::Prefs {
                auto_check,
                auto_download,
            } => {
                self.change(|inner| {
                    inner.prefs.auto_check = auto_check;
                    inner.prefs.auto_download = auto_download;
                });
                self.save_prefs()?;
            }
        }
        Ok(self.status())
    }

    /// Runs on app exit, with playback stopped: installs a downloaded update and, after
    /// "Restart now", opens Selecta again. Does not return when an installer starts.
    pub fn install_pending(&self) {
        let restart = self.restart.load(Ordering::SeqCst);
        if self.mode == Some(Mode::Portable) {
            if !self.state().staged {
                return;
            }
            match crate::portable::swap(&self.exe_dir) {
                Ok(()) if restart => {
                    let started =
                        std::process::Command::new(crate::portable::relaunch_target(&self.exe_dir))
                            .env(AFTER_UPDATE, std::process::id().to_string())
                            .spawn();
                    if let Err(error) = started {
                        eprintln!("Selecta: could not restart after the update: {error}");
                    }
                }
                Ok(()) => {}
                Err(error) => eprintln!("Selecta: {error}"),
            }
            return;
        }
        let (update, bytes) = {
            let inner = self.state();
            match (&inner.update, &inner.bytes) {
                (Some(update), Some(bytes)) => (update.clone(), bytes.clone()),
                _ => return,
            }
        };
        if let Err(error) = update
            .restart_after_install(restart)
            .install(bytes.as_slice())
        {
            eprintln!("Selecta: update install failed: {error}");
        }
    }

    async fn check(self: Arc<Self>, automatic: bool) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if matches!(self.state().phase, Phase::Preparing | Phase::Ready) {
            self.busy.store(false, Ordering::SeqCst);
            return;
        }
        self.change(|inner| {
            inner.phase = Phase::Checking;
            inner.error = None;
        });
        let result = match self.app.get() {
            Some(app) => {
                let mut builder = app.updater_builder();
                if self.mode != Some(Mode::Install) {
                    builder = builder.target(PORTABLE_TARGET);
                }
                match builder.build() {
                    Ok(updater) => updater.check().await.map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                }
            }
            None => Err("Updates are not ready yet".into()),
        };
        let mut download = false;
        self.change(|inner| {
            inner.checked_at = Some(now());
            match result {
                Ok(Some(update)) => {
                    let skipped = inner.prefs.skipped.as_deref() == Some(update.version.as_str());
                    download = automatic
                        && matches!(self.mode, Some(Mode::Install | Mode::Portable))
                        && inner.prefs.auto_download
                        && !skipped;
                    inner.update = Some(update);
                    inner.phase = Phase::Available;
                }
                Ok(None) => {
                    inner.update = None;
                    inner.phase = Phase::UpToDate;
                }
                Err(error) => {
                    inner.phase = Phase::Failed;
                    inner.error = Some(error);
                }
            }
        });
        self.busy.store(false, Ordering::SeqCst);
        if download {
            self.download().await;
        }
    }

    async fn download(self: Arc<Self>) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(update) = self.state().update.clone() else {
            self.busy.store(false, Ordering::SeqCst);
            return;
        };
        self.change(|inner| {
            inner.phase = Phase::Downloading;
            inner.downloaded = 0;
            inner.total = None;
            inner.error = None;
        });
        let progress = self.clone();
        let mut last_percent = 0;
        // `download` verifies the signature before returning the bytes.
        let result = update
            .download(
                move |chunk, total| {
                    let mut inner = progress.state();
                    inner.downloaded += chunk as u64;
                    inner.total = total;
                    let percent = total.map_or(0, |t| inner.downloaded * 100 / t.max(1));
                    drop(inner);
                    if percent != last_percent {
                        last_percent = percent;
                        progress.emit();
                    }
                },
                || {},
            )
            .await
            .map_err(|e| e.to_string());
        if result.is_ok() {
            self.change(|inner| inner.phase = Phase::Preparing);
        }
        // Done now, so quitting only has to move files: a portable update is extracted, and the
        // databases are backed up so the new version's first start doesn't wait on that copy.
        let (mode, dir, profile, version) = (
            self.mode,
            self.exe_dir.clone(),
            self.profile.clone(),
            update.version.clone(),
        );
        let result = match result {
            Ok(bytes) => tauri::async_runtime::spawn_blocking(move || {
                let bytes = match mode {
                    Some(Mode::Portable) => crate::portable::stage(&dir, &bytes).map(|()| None),
                    _ => Ok(Some(bytes)),
                }?;
                // Best effort: without it the new version backs up on its first start instead.
                if let Err(error) =
                    crate::profile::backup_before(&profile, &version, env!("CARGO_PKG_VERSION"))
                {
                    eprintln!("Selecta: {error}");
                }
                Ok(bytes)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|prepared| prepared),
            Err(error) => Err(error),
        };
        self.change(|inner| match result {
            Ok(bytes) => {
                inner.staged = bytes.is_none();
                inner.bytes = bytes.map(Arc::new);
                inner.phase = Phase::Ready;
            }
            Err(error) => {
                inner.phase = Phase::Failed;
                inner.error = Some(error);
            }
        });
        self.busy.store(false, Ordering::SeqCst);
    }

    fn change(&self, f: impl FnOnce(&mut Inner)) {
        f(&mut self.state());
        self.emit();
    }

    fn emit(&self) {
        if let Some(app) = self.app.get() {
            let _ = app.emit_to("main", EVENT, self.status());
        }
    }

    fn save_prefs(&self) -> Result<(), String> {
        let prefs = self.state().prefs.clone();
        let bytes = serde_json::to_vec_pretty(&prefs).map_err(|e| e.to_string())?;
        crate::profile::reject_reparse(&self.prefs_path)?;
        std::fs::write(&self.prefs_path, bytes).map_err(|e| e.to_string())
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[tauri::command]
pub async fn update_status(
    window: tauri::WebviewWindow,
    service: tauri::State<'_, Arc<Service>>,
) -> Result<Status, crate::Fault> {
    crate::main_caller(&window)?;
    Ok(service.status())
}

#[tauri::command]
pub async fn update_action(
    window: tauri::WebviewWindow,
    service: tauri::State<'_, Arc<Service>>,
    action: Action,
) -> Result<Status, crate::Fault> {
    crate::main_caller(&window)?;
    service
        .inner()
        .clone()
        .act(action)
        .await
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_without_settings_or_with_own_profile_do_not_check() {
        assert!(availability(Layout::Custom, None).is_err());
        assert!(availability(Layout::Installed, None).is_err());
        assert!(availability(Layout::Portable { writable: true }, None).is_err());
        assert!(settings(None).is_err());
    }
    #[test]
    fn releases_page_comes_only_from_a_github_endpoint() {
        let page = |endpoint: &str| {
            releases_page(Some(&serde_json::json!({
                "pubkey": "dummy-public-key",
                "endpoints": [endpoint],
            })))
        };
        assert_eq!(
            page("https://github.com/someone/selecta/releases/latest/download/latest.json")
                .as_deref(),
            Some("https://github.com/someone/selecta/releases/latest")
        );
        assert_eq!(
            page("https://example.com/someone/selecta/releases/latest.json"),
            None
        );
        assert_eq!(page("https://github.com/someone/selecta/latest.json"), None);
        assert_eq!(releases_page(None), None);
    }
    #[test]
    fn release_config_template_is_complete_once_filled() {
        // The committed template the release workflow fills in.
        let release: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.release.conf.json")).unwrap();
        let mut updater = release["plugins"]["updater"].clone();
        assert_eq!(release["bundle"]["createUpdaterArtifacts"], true);
        assert!(settings(Some(&updater)).is_err(), "template has no key");
        updater["pubkey"] = "dummy-public-key".into();
        updater["endpoints"] = serde_json::json!(["https://example.invalid/latest.json"]);
        assert_eq!(settings(Some(&updater)), Ok(()));
        let config = tauri_plugin_updater::Config::deserialize(&updater).unwrap();
        assert!(config.windows.is_some());
        updater["endpoints"] = serde_json::json!(["http://example.invalid/latest.json"]);
        assert!(settings(Some(&updater)).is_err());
        updater["endpoints"] = serde_json::json!(["https://example.invalid/latest.json"]);
        updater["requireSignedVersion"] = false.into();
        assert!(settings(Some(&updater)).is_err());
    }
    #[test]
    fn prefs_default_on_and_survive_partial_files() {
        assert_eq!(
            serde_json::from_str::<Prefs>("{}").unwrap(),
            Prefs::default()
        );
        let prefs: Prefs = serde_json::from_str(r#"{"autoDownload":false}"#).unwrap();
        assert!(prefs.auto_check && !prefs.auto_download);
    }
    #[test]
    fn actions_parse_from_the_ui_shape() {
        let action: Action =
            serde_json::from_str(r#"{"kind":"prefs","autoCheck":false,"autoDownload":true}"#)
                .unwrap();
        assert!(matches!(
            action,
            Action::Prefs {
                auto_check: false,
                auto_download: true
            }
        ));
        assert!(serde_json::from_str::<Action>(r#"{"kind":"install"}"#).is_err());
    }
}
