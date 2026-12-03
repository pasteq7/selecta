use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub const IDENTITY: &str = "dev.selecta.a1e48c8e";
pub struct Profile {
    pub root: PathBuf,
    _lock: File,
}

pub fn reject_reparse(path: &Path) -> Result<(), String> {
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err("Profile/fixture path contains a junction or symlink".into());
            }
        }
    }
    Ok(())
}

/// Marker file that makes a copy portable: data stays in `profile` beside the exe.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Default profile folder when `SELECTA_PROFILE` is unset. Portable when the marker or an
/// existing `profile` folder sits beside the exe; otherwise the installed layout under
/// `%LOCALAPPDATA%\<identity>\profile`, which the uninstaller's "delete app data" option covers.
pub fn default_root(exe_dir: &Path, local_app_data: Option<PathBuf>) -> Result<PathBuf, String> {
    if is_portable(exe_dir) {
        return Ok(exe_dir.join("profile"));
    }
    local_app_data
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(IDENTITY).join("profile"))
        .ok_or_else(|| "LOCALAPPDATA is not set to an absolute folder".into())
}

/// A portable copy has the marker or an existing `profile` folder beside the exe.
pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join(PORTABLE_MARKER).is_file() || exe_dir.join("profile").is_dir()
}

const VERSION_FILE: &str = "app-version.txt";
const DATABASES: [&str; 2] = ["library.sqlite3", "preferences.sqlite3"];
const KEEP_BACKUPS: usize = 2;

/// Before another app version first uses this profile, copies its databases to
/// `backups/before-<version>/` (newest two kept). Migrations only go forward, so this is the way
/// back after an update. A new profile, with no databases yet, only records the version.
pub fn backup_on_upgrade(root: &Path, version: &str) -> Result<(), String> {
    let marker = root.join(VERSION_FILE);
    let backups = root.join("backups");
    reject_reparse(&marker)?;
    reject_reparse(&backups)?;
    let previous = match fs::read_to_string(&marker) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    if previous.trim() == version {
        return Ok(());
    }
    let sources: Vec<_> = DATABASES
        .iter()
        .map(|name| (name, root.join(name)))
        .filter(|(_, path)| path.is_file())
        .collect();
    if !sources.is_empty() {
        let target = backups.join(format!("before-{version}"));
        // A folder left by an earlier failed attempt is replaced, never mixed.
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        for (name, source) in sources {
            let copy = target.join(name);
            let copy = copy.to_str().ok_or("Backup path is not valid Unicode")?;
            rusqlite::Connection::open(&source)
                .and_then(|db| db.execute("VACUUM INTO ?1", [copy]))
                .map_err(|e| format!("Could not back up {name} before the update: {e}"))?;
        }
        prune_backups(&backups)?;
    }
    fs::write(&marker, version).map_err(|e| e.to_string())
}

fn prune_backups(backups: &Path) -> Result<(), String> {
    let mut folders: Vec<_> = fs::read_dir(backups)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("before-"))
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    folders.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in folders.into_iter().skip(KEEP_BACKUPS) {
        fs::remove_dir_all(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The error when another process holds the profile lock.
pub const IN_USE: &str = "Profile is already in use or cannot be locked";

impl Profile {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        if !path.is_absolute()
            || path.parent().is_none()
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("SELECTA_PROFILE must be an explicit absolute isolated directory".into());
        }
        reject_reparse(&path)?;
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        let marker = path.join(".selecta-profile");
        if marker.exists() {
            reject_reparse(&marker)?;
            if fs::read_to_string(&marker).map_err(|e| e.to_string())? != IDENTITY {
                return Err("Unrecognized profile identity".into());
            }
        } else {
            if fs::read_dir(&path)
                .map_err(|e| e.to_string())?
                .next()
                .is_some()
            {
                return Err(
                    "Refusing a nonempty directory without this app's profile marker".into(),
                );
            }
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(marker)
                .and_then(|mut f| f.write_all(IDENTITY.as_bytes()))
                .map_err(|e| e.to_string())?;
        }
        let lock_path = path.join("session.lock");
        reject_reparse(&lock_path)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(lock_path)
            .map_err(|_| IN_USE)?;
        for name in [
            "catalog.sqlite3",
            "fixtures",
            "webview",
            "native-report.json",
        ] {
            reject_reparse(&path.join(name))?;
        }
        Ok(Self {
            root: fs::canonicalize(path).map_err(|e| e.to_string())?,
            _lock: lock,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh(label: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "{}-{}-{}",
                label,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
    }
    #[test]
    fn explicit_profile_is_marked_and_exclusive() {
        assert!(Profile::open(PathBuf::from("relative")).is_err());
        let path = fresh("isolation");
        let first = Profile::open(path.clone()).unwrap();
        assert_eq!(
            fs::read_to_string(path.join(".selecta-profile")).unwrap(),
            IDENTITY
        );
        assert!(Profile::open(path.clone()).is_err());
        drop(first);
        assert!(Profile::open(path).is_ok());
    }
    #[test]
    fn refuses_foreign_nonempty_directories() {
        let path = fresh("foreign");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("unrelated.txt"), "dummy").unwrap();
        assert!(Profile::open(path.clone()).is_err());
        assert_eq!(
            fs::read_to_string(path.join("unrelated.txt")).unwrap(),
            "dummy"
        );
        assert!(!path.join(".selecta-profile").exists());
    }
    #[test]
    fn default_root_prefers_portable_then_local_app_data() {
        let exe = fresh("default-root");
        let local = fresh("default-root-local");
        fs::create_dir_all(&exe).unwrap();
        let installed = local.join(IDENTITY).join("profile");
        assert_eq!(default_root(&exe, Some(local.clone())).unwrap(), installed);
        assert!(default_root(&exe, None).is_err());
        assert!(default_root(&exe, Some(PathBuf::from("relative"))).is_err());
        fs::write(exe.join(PORTABLE_MARKER), "portable").unwrap();
        assert_eq!(default_root(&exe, None).unwrap(), exe.join("profile"));
        fs::remove_file(exe.join(PORTABLE_MARKER)).unwrap();
        fs::create_dir_all(exe.join("profile")).unwrap();
        assert_eq!(
            default_root(&exe, Some(local)).unwrap(),
            exe.join("profile")
        );
    }
    #[test]
    fn upgrade_backs_up_databases_and_keeps_two() {
        let root = fresh("upgrade-backup");
        fs::create_dir_all(&root).unwrap();
        // A new profile only records the version.
        backup_on_upgrade(&root, "0.1.0").unwrap();
        assert!(!root.join("backups").exists());
        let db = rusqlite::Connection::open(root.join("library.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE t(v); INSERT INTO t VALUES ('kept');")
            .unwrap();
        drop(db);
        backup_on_upgrade(&root, "0.1.0").unwrap();
        assert!(!root.join("backups").exists());
        for version in ["0.2.0", "0.3.0", "0.4.0"] {
            backup_on_upgrade(&root, version).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            fs::read_to_string(root.join(VERSION_FILE)).unwrap(),
            "0.4.0"
        );
        let copy = root.join("backups/before-0.4.0/library.sqlite3");
        let value: String = rusqlite::Connection::open(copy)
            .unwrap()
            .query_row("SELECT v FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(value, "kept");
        assert!(root.join("backups/before-0.3.0").is_dir());
        assert!(!root.join("backups/before-0.2.0").exists());
        assert!(!root
            .join("backups/before-0.4.0/preferences.sqlite3")
            .exists());
    }
}
