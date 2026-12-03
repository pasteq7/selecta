//! Self-update for portable copies. The verified release zip is staged in `.update` beside the
//! exe, then swapped in when Selecta quits. Windows lets a running exe be renamed but not
//! deleted, so replaced files become `*.old` and are removed on the next start. Any failure puts
//! the old files back. The `profile` folder is never touched.

use crate::profile::reject_reparse;
use std::{
    ffi::OsString,
    fs,
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
};

const STAGE: &str = ".update";
const OLD_LIST: &str = ".update-old.txt";
const PROBE: &str = ".update-probe";
/// The files every portable release has; the first is the one relaunched.
const REQUIRED: [&str; 2] = ["Selecta.exe", "selecta-mpv.exe"];
const MAX_ENTRIES: usize = 200;
const MAX_BYTES: u64 = 1 << 30;

/// Whether Selecta may write beside its exe (not in Program Files or on read-only media).
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(PROBE);
    let ok = fs::File::create_new(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Removes what an earlier update left: replaced files that were still running, and a staged
/// update that was never swapped in. Best effort; a failure leaves them for the next start.
pub fn cleanup(dir: &Path) {
    let list = dir.join(OLD_LIST);
    if reject_reparse(&list).is_err() {
        return;
    }
    if let Ok(text) = fs::read_to_string(&list) {
        let left: Vec<&str> = text
            .lines()
            .filter(|line| {
                let path = Path::new(line);
                let safe = line.ends_with(".old")
                    && path.components().all(|c| matches!(c, Component::Normal(_)));
                safe && fs::remove_file(dir.join(path)).is_err() && dir.join(path).exists()
            })
            .collect();
        let _ = if left.is_empty() {
            fs::remove_file(&list)
        } else {
            fs::write(&list, left.join("\n"))
        };
    }
    let stage = dir.join(STAGE);
    if stage.is_dir() && reject_reparse(&stage).is_ok() {
        let _ = fs::remove_dir_all(stage);
    }
}

/// Extracts a verified release zip into `.update`, replacing any earlier staging.
pub fn stage(dir: &Path, zip: &[u8]) -> Result<(), String> {
    let stage = dir.join(STAGE);
    reject_reparse(&stage)?;
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;
    }
    fs::create_dir(&stage).map_err(|e| e.to_string())?;
    let result = extract(&stage, zip);
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

fn extract(stage: &Path, zip: &[u8]) -> Result<(), String> {
    let err = |e: zip::result::ZipError| format!("Update zip: {e}");
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(err)?;
    if archive.len() > MAX_ENTRIES {
        return Err("Update zip has too many entries".into());
    }
    let mut total = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(err)?;
        let relative = entry
            .enclosed_name()
            .filter(|p| p.components().all(|c| matches!(c, Component::Normal(_))))
            .ok_or("Update zip has an unsafe path")?;
        if entry.is_symlink() {
            return Err("Update zip has a link".into());
        }
        let top = relative
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ["profile", STAGE, OLD_LIST, PROBE].contains(&top.as_str()) || top.ends_with(".old") {
            return Err(format!("Update zip must not contain {top}"));
        }
        total = total.saturating_add(entry.size());
        if total > MAX_BYTES {
            return Err("Update zip is too large".into());
        }
        let target = stage.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create_new(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry.take(MAX_BYTES), &mut out).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
    }
    for name in REQUIRED {
        if !stage.join(name).is_file() {
            return Err(format!("Update zip is missing {name}"));
        }
    }
    Ok(())
}

/// Whether a staged update is waiting.
pub fn staged(dir: &Path) -> bool {
    REQUIRED
        .iter()
        .all(|name| dir.join(STAGE).join(name).is_file())
}

/// Moves the staged files over the copy's files. On any error every file is put back and the
/// staging is kept for the next try.
pub fn swap(dir: &Path) -> Result<(), String> {
    let stage = dir.join(STAGE);
    reject_reparse(&stage)?;
    if !staged(dir) {
        return Err("No staged update".into());
    }
    let mut files = vec![];
    list(&stage, Path::new(""), &mut files)?;
    let mut replaced: Vec<PathBuf> = vec![];
    let mut placed: Vec<PathBuf> = vec![];
    let result = (|| -> Result<(), String> {
        for relative in &files {
            let target = dir.join(relative);
            reject_reparse(&target)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if target.exists() {
                let old = old_path(&target);
                if old.exists() {
                    fs::remove_file(&old).map_err(|e| e.to_string())?;
                }
                fs::rename(&target, &old).map_err(|e| e.to_string())?;
                replaced.push(target.clone());
            }
            fs::rename(stage.join(relative), &target).map_err(|e| e.to_string())?;
            placed.push(target);
        }
        Ok(())
    })();
    if let Err(error) = result {
        // Put the staged copies back where they came from, then restore the originals.
        for target in placed.iter().rev() {
            if let Ok(relative) = target.strip_prefix(dir) {
                let _ = fs::rename(target, stage.join(relative));
            }
        }
        for target in replaced.iter().rev() {
            let _ = fs::rename(old_path(target), target);
        }
        return Err(format!("Update could not replace the files: {error}"));
    }
    // Running files can't be deleted until Selecta exits; list them for the next start.
    let left: Vec<String> = replaced
        .iter()
        .map(|target| old_path(target))
        .filter(|old| fs::remove_file(old).is_err())
        .filter_map(|old| {
            old.strip_prefix(dir)
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .collect();
    if !left.is_empty() {
        fs::write(dir.join(OLD_LIST), left.join("\n")).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_dir_all(&stage);
    placed.iter().for_each(|target| refresh_shell(target));
    Ok(())
}

/// Tells Explorer a file was replaced. A file renamed over an existing path otherwise keeps the
/// old file's cached icon, so a portable copy kept showing the previous release's icon.
fn refresh_shell(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call; the second item is unused.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM as i32,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            wide.as_ptr().cast(),
            std::ptr::null(),
        );
    }
}

/// The exe to start after an update.
pub fn relaunch_target(dir: &Path) -> PathBuf {
    dir.join(REQUIRED[0])
}

fn list(root: &Path, relative: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(root.join(relative)).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let path = relative.join(entry.file_name());
        if kind.is_symlink() {
            return Err("Staged update has a link".into());
        } else if kind.is_dir() {
            list(root, &path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

fn old_path(target: &Path) -> PathBuf {
    let mut name = OsString::from(target.as_os_str());
    name.push(".old");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fresh(label: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(body.as_bytes()).unwrap();
        }
        out.finish().unwrap().into_inner()
    }
    fn copy(dir: &Path) {
        fs::write(dir.join("Selecta.exe"), "old app").unwrap();
        fs::write(dir.join("selecta-mpv.exe"), "old mpv").unwrap();
        fs::write(dir.join("portable.txt"), "portable").unwrap();
        fs::create_dir_all(dir.join("profile")).unwrap();
        fs::write(dir.join("profile/library.sqlite3"), "library").unwrap();
    }
    const RELEASE: [(&str, &str); 4] = [
        ("Selecta.exe", "new app"),
        ("selecta-mpv.exe", "new mpv"),
        ("portable.txt", "portable"),
        // Windows PowerShell writes backslash separators.
        (r"licenses\mpv\LICENSE.GPL", "gpl"),
    ];

    #[test]
    fn swap_replaces_files_keeps_profile_and_cleans_up() {
        let dir = fresh("portable-swap");
        copy(&dir);
        assert!(writable(&dir));
        stage(&dir, &zip_of(&RELEASE)).unwrap();
        assert!(staged(&dir));
        swap(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("Selecta.exe")).unwrap(),
            "new app"
        );
        assert_eq!(
            fs::read_to_string(dir.join("selecta-mpv.exe")).unwrap(),
            "new mpv"
        );
        assert_eq!(
            fs::read_to_string(dir.join("licenses/mpv/LICENSE.GPL")).unwrap(),
            "gpl"
        );
        assert_eq!(
            fs::read_to_string(dir.join("profile/library.sqlite3")).unwrap(),
            "library"
        );
        assert!(!dir.join(STAGE).exists());
        assert!(!dir.join("Selecta.exe.old").exists());
        // A list left by an update whose exe was still running; unsafe lines are ignored.
        fs::write(dir.join("Selecta.exe.old"), "still running").unwrap();
        fs::write(dir.join(OLD_LIST), "Selecta.exe.old\n..\\escape.old").unwrap();
        cleanup(&dir);
        assert!(!dir.join("Selecta.exe.old").exists());
        assert!(!dir.join(OLD_LIST).exists());
    }

    #[test]
    fn running_exe_is_renamed_and_removed_on_next_start() {
        let dir = fresh("portable-running");
        copy(&dir);
        // A real running exe: renaming it works, deleting it does not.
        let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap();
        fs::copy(system.join("System32/cmd.exe"), dir.join("Selecta.exe")).unwrap();
        let mut running = std::process::Command::new(dir.join("Selecta.exe"))
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        stage(&dir, &zip_of(&RELEASE)).unwrap();
        let swapped = swap(&dir);
        let listed = fs::read_to_string(dir.join(OLD_LIST)).unwrap_or_default();
        let _ = running.kill();
        let _ = running.wait();
        swapped.unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("Selecta.exe")).unwrap(),
            "new app"
        );
        assert_eq!(listed, "Selecta.exe.old");
        cleanup(&dir);
        assert!(!dir.join("Selecta.exe.old").exists());
        assert!(!dir.join(OLD_LIST).exists());
    }

    #[test]
    fn failed_swap_restores_the_old_files() {
        let dir = fresh("portable-rollback");
        copy(&dir);
        stage(&dir, &zip_of(&RELEASE)).unwrap();
        // portable.txt can't be renamed while held without delete sharing.
        use std::os::windows::fs::OpenOptionsExt;
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1)
            .open(dir.join("portable.txt"))
            .unwrap();
        assert!(swap(&dir).is_err());
        drop(held);
        assert_eq!(
            fs::read_to_string(dir.join("Selecta.exe")).unwrap(),
            "old app"
        );
        assert_eq!(
            fs::read_to_string(dir.join("selecta-mpv.exe")).unwrap(),
            "old mpv"
        );
        assert!(!dir.join("Selecta.exe.old").exists());
        assert!(staged(&dir), "staging is kept for the next try");
        swap(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("Selecta.exe")).unwrap(),
            "new app"
        );
    }

    #[test]
    fn unsafe_or_incomplete_zips_are_refused() {
        let dir = fresh("portable-refuse");
        copy(&dir);
        for bad in [
            zip_of(&[("Selecta.exe", "x")]),
            zip_of(&[
                ("Selecta.exe", "x"),
                ("selecta-mpv.exe", "x"),
                ("profile/library.sqlite3", "wipe"),
            ]),
            zip_of(&[
                ("Selecta.exe", "x"),
                ("selecta-mpv.exe", "x"),
                ("../outside.txt", "x"),
            ]),
            b"not a zip".to_vec(),
        ] {
            assert!(stage(&dir, &bad).is_err());
            assert!(!dir.join(STAGE).exists());
        }
        assert!(!dir.parent().unwrap().join("outside.txt").exists());
        assert_eq!(
            fs::read_to_string(dir.join("profile/library.sqlite3")).unwrap(),
            "library"
        );
        assert!(swap(&dir).is_err());
    }
}
