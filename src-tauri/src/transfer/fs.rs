//! Restrictive Windows paths/handles shared by imports and output inventory.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*};
pub const MAX_FILES: usize = 10000;
pub const MAX_BYTES: u64 = 20 * 1024 * 1024 * 1024;
pub fn key(p: &Path) -> String {
    library::display_path(p).replace('/', "\\").to_lowercase()
}
pub fn within(p: &Path, root: &Path) -> bool {
    key(p) == key(root) || key(p).starts_with(&(key(root) + "\\"))
}
pub fn canonical(p: &Path) -> Result<PathBuf> {
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Choose an absolute, non-traversing path".into());
    }
    crate::profile::reject_reparse(p)?;
    std::fs::canonicalize(p).map_err(err)
}
pub fn component(s: &str) -> Result<()> {
    let stem = s.split('.').next().unwrap_or("").to_uppercase();
    if s.is_empty()
        || s.len() > 180
        || s == "."
        || s == ".."
        || s.ends_with([' ', '.'])
        || s.chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.chars().count() == 4
            && stem.ends_with(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³']))
    {
        return Err(format!("Unsafe or ambiguous Windows name: {s}").into());
    }
    Ok(())
}
pub fn relative(s: &str) -> Result<PathBuf> {
    if s.len() > 2048 || s.contains('\\') || s.starts_with('/') || s.contains('\0') {
        return Err("Unsafe archive path".into());
    }
    let name = s.trim_end_matches('/');
    if name.is_empty() {
        return Err("Empty archive path".into());
    }
    let mut p = PathBuf::new();
    for c in name.split('/') {
        component(c)?;
        p.push(c);
    }
    Ok(p)
}
pub fn pin_dirs(path: &Path) -> Result<Vec<File>> {
    crate::profile::reject_reparse(path)?;
    let mut guards = vec![];
    let mut p = PathBuf::new();
    for c in path.components() {
        p.push(c);
        if matches!(c, std::path::Component::Prefix(_)) {
            continue;
        }
        if !p.is_dir() {
            return Err("Directory is unavailable".into());
        }
        let f = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&p)
            .map_err(err)?;
        if f.metadata().map_err(err)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("Reparse directories are not allowed".into());
        }
        guards.push(f);
    }
    Ok(guards)
}
pub fn read(path: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    let m = f.metadata().map_err(err)?;
    if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("Only regular files are allowed".into());
    }
    Ok(f)
}
pub fn digest(f: &mut File) -> Result<String> {
    digest_checked(f, None)
}
pub fn digest_checked(f: &mut File, cancel: Option<&AtomicBool>) -> Result<String> {
    f.seek(SeekFrom::Start(0)).map_err(err)?;
    let mut hash = Sha256::new();
    let mut b = [0; 65536];
    loop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err("Cancelled while verifying files; source retained".into());
        }
        let n = f.read(&mut b).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&b[..n]);
    }
    f.seek(SeekFrom::Start(0)).map_err(err)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
pub fn hash(path: &Path) -> Result<String> {
    digest(&mut read(path)?)
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Entry {
    pub relative: String,
    pub directory: bool,
    pub bytes: u64,
    pub sha256: String,
    pub identity: String,
}
pub fn inventory(root: &Path, cancel: &AtomicBool) -> Result<Vec<Entry>> {
    walk(root, cancel, true, true)
}
pub fn snapshot(root: &Path, cancel: &AtomicBool) -> Result<Vec<Entry>> {
    walk(root, cancel, false, false)
}
/// Strict like `inventory` (links rejected, size limits) but without hashing; hashes come from the copy.
pub fn listing(root: &Path, cancel: &AtomicBool) -> Result<Vec<Entry>> {
    walk(root, cancel, false, true)
}
fn walk(root: &Path, cancel: &AtomicBool, hash: bool, hash_files: bool) -> Result<Vec<Entry>> {
    let root = canonical(root)?;
    let _guards = pin_dirs(&root)?;
    let mut stack = vec![(root.clone(), 0)];
    let mut out = vec![];
    let mut total = 0u64;
    let mut names = std::collections::HashSet::new();
    while let Some((dir, depth)) = stack.pop() {
        if depth > 64 {
            return Err("Directory depth exceeds 64".into());
        }
        let _pin = pin_dirs(&dir)?;
        for item in std::fs::read_dir(&dir).map_err(err)? {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled; source and recovery copies retained".into());
            }
            let item = item.map_err(err)?;
            let p = item.path();
            component(&item.file_name().to_string_lossy())?;
            let m = std::fs::symlink_metadata(&p).map_err(err)?;
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                if !hash_files {
                    continue;
                }
                return Err("Symlinks and junctions are not importable".into());
            }
            let rel = p
                .strip_prefix(&root)
                .map_err(err)?
                .to_string_lossy()
                .replace('\\', "/");
            if !names.insert(rel.to_lowercase()) {
                return Err("Ambiguous Windows path collision".into());
            }
            if m.is_dir() {
                out.push(Entry {
                    relative: rel,
                    directory: true,
                    bytes: 0,
                    sha256: String::new(),
                    identity: String::new(),
                });
                stack.push((p, depth + 1));
            } else if m.is_file() {
                total = total.checked_add(m.len()).ok_or("File sizes overflow")?;
                if hash_files && total > MAX_BYTES {
                    return Err("Import exceeds 20 GiB".into());
                }
                let _parent = pin_dirs(&dir)?;
                let mut f = read(&p)?;
                let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
                if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
                    return Err(err(std::io::Error::last_os_error()));
                }
                out.push(Entry {
                    relative: rel,
                    directory: false,
                    bytes: m.len(),
                    sha256: if hash {
                        digest_checked(&mut f, Some(cancel))?
                    } else {
                        String::new()
                    },
                    identity: format!(
                        "{}:{}:{}",
                        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
                    ),
                });
            } else {
                return Err("Special files are not importable".into());
            }
            if out.len() > if hash_files { MAX_FILES } else { 200000 } {
                return Err("Filesystem inventory exceeds its entry limit".into());
            }
        }
    }
    out.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(out)
}
pub fn same_content(a: &[Entry], b: &[Entry]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.relative == b.relative
                && a.directory == b.directory
                && a.bytes == b.bytes
                && a.sha256 == b.sha256
        })
}
pub fn copy_tree(source: &Path, dest: &Path, entries: &[Entry], cancel: &AtomicBool) -> Result<()> {
    copy_entries(source, dest, &mut entries.to_vec(), true, cancel, &|| {}).map(|_| ())
}
/// Copy a whole tree in one read of the source, hashing while copying. The copy's shape (names,
/// kinds, sizes) is checked; reading it back would mostly hit the OS cache and prove little.
/// Files are not flushed here: callers run one `flush` pass before anything depends on them.
/// Returns (source entries, copy inventory carrying the copied hashes).
pub fn copy_new(
    source: &Path,
    dest: &Path,
    mut entries: Vec<Entry>,
    cancel: &AtomicBool,
    on_file: &dyn Fn(),
) -> Result<(Vec<Entry>, Vec<Entry>)> {
    let copied = copy_entries(source, dest, &mut entries, false, cancel, on_file)?;
    Ok((entries, copied))
}
/// Copy files whose hashes are already known, each checked against its hash as it is read, so a
/// file changed since it was listed stops the copy. Returns (the listed entries, the copy's inventory).
pub fn copy_known(
    source: &Path,
    dest: &Path,
    mut entries: Vec<Entry>,
    cancel: &AtomicBool,
    on_file: &dyn Fn(),
) -> Result<(Vec<Entry>, Vec<Entry>)> {
    let copied = copy_entries(source, dest, &mut entries, true, cancel, on_file)?;
    Ok((entries, copied))
}
fn copy_entries(
    source: &Path,
    dest: &Path,
    entries: &mut [Entry],
    expect_hashes: bool,
    cancel: &AtomicBool,
    on_file: &dyn Fn(),
) -> Result<Vec<Entry>> {
    std::fs::create_dir(dest).map_err(err)?;
    let _source = pin_dirs(source)?;
    let _dest = pin_dirs(dest)?;
    for entry in entries.iter_mut() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled; recovery copies retained".into());
        }
        let rel = relative(&entry.relative)?;
        let target = dest.join(&rel);
        if entry.directory {
            std::fs::create_dir_all(&target).map_err(err)?;
        } else {
            std::fs::create_dir_all(target.parent().ok_or("Missing parent")?).map_err(err)?;
            let _src_parent = pin_dirs(source.join(&rel).parent().ok_or("Missing source parent")?)?;
            let _parent = pin_dirs(target.parent().ok_or("Missing parent")?)?;
            let mut src = read(&source.join(&rel))?;
            let mut dst = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(err)?;
            let mut hash = Sha256::new();
            let mut bytes = vec![0u8; 1 << 20];
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelled while copying; recovery output retained".into());
                }
                let n = src.read(&mut bytes).map_err(err)?;
                if n == 0 {
                    break;
                }
                hash.update(&bytes[..n]);
                use std::io::Write;
                dst.write_all(&bytes[..n]).map_err(err)?;
            }
            let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if expect_hashes && digest != entry.sha256 {
                return Err(format!(
                    "{} changed since it was listed; nothing was imported or removed",
                    entry.relative
                )
                .into());
            }
            entry.sha256 = digest;
            on_file();
        }
    }
    let actual = with_hashes(listing(dest, cancel)?, entries)?;
    if !same_content(entries, &actual) {
        return Err("Staged file verification failed".into());
    }
    Ok(actual)
}
/// Fill a hash-free listing with hashes taken while the files were written. Every file must have one.
pub fn with_hashes(mut listed: Vec<Entry>, hashed: &[Entry]) -> Result<Vec<Entry>> {
    let known: HashMap<&str, &str> = hashed
        .iter()
        .filter(|e| !e.directory)
        .map(|e| (e.relative.as_str(), e.sha256.as_str()))
        .collect();
    for e in listed.iter_mut().filter(|e| !e.directory) {
        e.sha256 = known
            .get(e.relative.as_str())
            .filter(|h| !h.is_empty())
            .ok_or("Staged file appeared that was never written")?
            .to_string();
    }
    Ok(listed)
}
/// Make staged files durable in one pass right before publication, instead of after each write.
/// Flushes run in parallel so the device can batch them.
pub fn flush(root: &Path, entries: &[Entry]) -> Result<()> {
    let files: Vec<PathBuf> = entries
        .iter()
        .filter(|e| !e.directory)
        .map(|e| relative(&e.relative).map(|r| root.join(r)))
        .collect::<Result<_>>()?;
    let workers = 8.min(files.len().max(1));
    let chunk = files.len().div_ceil(workers).max(1);
    std::thread::scope(|s| {
        let jobs: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || -> Result<()> {
                    for p in part {
                        OpenOptions::new()
                            .write(true)
                            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                            .open(p)
                            .and_then(|f| f.sync_all())
                            .map_err(err)?;
                    }
                    Ok(())
                })
            })
            .collect();
        jobs.into_iter()
            .try_for_each(|j| j.join().map_err(|_| "Flush worker failed".to_string())?)
    })
}
pub fn publish(source: &Path, target: &Path) -> Result<()> {
    let _src = pin_dirs(source.parent().ok_or("Missing stage parent")?)?;
    let _dest = pin_dirs(target.parent().ok_or("Missing destination parent")?)?;
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    use std::os::windows::ffi::OsStrExt;
    if unsafe {
        MoveFileExW(
            wide(source).as_ptr(),
            wide(target).as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(format!(
            "No-overwrite publication failed: {}",
            std::io::Error::last_os_error()
        )
        .into());
    }
    Ok(())
}
// Delete only verified regular objects through their opened handles. Never recursive deletion.
pub fn cleanup(source: &Path, expected: &[Entry], cancel: &AtomicBool) -> Result<()> {
    // Shape check only (names, kinds, sizes): every file is hashed once below, right before it is
    // deleted, so a full hashing pass here would just read the whole source twice.
    let actual = listing(source, cancel)?;
    if actual.len() != expected.len()
        || actual.iter().zip(expected).any(|(a, e)| {
            a.relative != e.relative || a.directory != e.directory || a.bytes != e.bytes
        })
    {
        return Err("Source changed; originals retained".into());
    }
    let parent = source.parent().ok_or("Missing source parent")?;
    let _ancestors = pin_dirs(parent)?;
    let mut dirs = expected
        .iter()
        .filter(|e| e.directory)
        .map(|e| source.join(&e.relative))
        .collect::<Vec<_>>();
    dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for entry in expected.iter().filter(|e| !e.directory) {
        if cancel.load(Ordering::Relaxed) {
            return Err(
                "Cleanup interrupted; verified published album and recovery originals retained"
                    .into(),
            );
        }
        if !delete_verified(
            &source.join(relative(&entry.relative)?),
            &entry.sha256,
            cancel,
        )? {
            return Err("Source changed during cleanup; remaining files retained".into());
        }
    }
    for dir in dirs.into_iter().chain(Some(source.to_owned())) {
        crate::profile::reject_reparse(&dir)?;
        let _parent = pin_dirs(dir.parent().ok_or("Missing parent")?)?;
        std::fs::remove_dir(dir).map_err(err)?;
    }
    Ok(())
}
// Delete one regular file through its opened handle, only while its bytes still hash to `sha256`.
// Ok(false): the file changed or became a link, and was left alone.
fn delete_verified(path: &Path, sha256: &str, cancel: &AtomicBool) -> Result<bool> {
    let _parents = pin_dirs(path.parent().ok_or("Missing parent")?)?;
    let mut f = OpenOptions::new()
        .read(true)
        .access_mode(GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    if f.metadata().map_err(err)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || digest_checked(&mut f, Some(cancel))? != sha256
    {
        return Ok(false);
    }
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            &info as *const _ as _,
            std::mem::size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(err(std::io::Error::last_os_error()));
    }
    Ok(true)
}
/// Delete what a program run created in its working folder, after its output was imported: each
/// new file only while unchanged, then each new folder only once empty. Anything that predates the
/// run, changed since, or was added to those folders later stays, and so does anything inside or
/// above a `protected` path (what the import published). Returns how many items were kept.
pub fn remove_working(
    working: &Working,
    protected: &[PathBuf],
    cancel: &AtomicBool,
) -> Result<usize> {
    let guarded = |p: &Path| protected.iter().any(|q| within(p, q) || within(q, p));
    crate::profile::reject_reparse(&working.folder)?;
    let mut kept = 0;
    for entry in &working.files {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cleanup interrupted; the rest of the program output was kept".into());
        }
        let path = working.folder.join(relative(&entry.relative)?);
        if guarded(&path) {
            kept += 1;
            continue;
        }
        match delete_verified(&path, &entry.sha256, cancel) {
            Ok(true) => {}
            Err(_) if !path.exists() => {}
            _ => kept += 1,
        }
    }
    let mut dirs = working.dirs.clone();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    for dir in dirs {
        let path = working.folder.join(relative(&dir)?);
        if !path.exists() {
            continue;
        }
        if guarded(&path) {
            kept += 1;
            continue;
        }
        // remove_dir never recurses: a folder that still holds anything is kept.
        let _parent = pin_dirs(path.parent().ok_or("Missing parent")?)?;
        if crate::profile::reject_reparse(&path).is_err() || std::fs::remove_dir(&path).is_err() {
            kept += 1;
        }
    }
    Ok(kept)
}
/// Delete one file only while it is still the very file a listing saw: same volume and file index,
/// same size, a single name, not a link. Unlike `delete_verified` it reads no content, so clearing
/// gigabytes of partial downloads stays instant.
fn delete_identified(path: &Path, expected: &Entry) -> Result<bool> {
    let _parents = pin_dirs(path.parent().ok_or("Missing parent")?)?;
    let f = OpenOptions::new()
        .access_mode(GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    let m = f.metadata().map_err(err)?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err(err(std::io::Error::last_os_error()));
    }
    let identity = format!(
        "{}:{}:{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    );
    if !m.is_file()
        || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || info.nNumberOfLinks != 1
        || identity != expected.identity
        || m.len() != expected.bytes
    {
        return Ok(false);
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            &disposition as *const _ as _,
            std::mem::size_of_val(&disposition) as u32,
        )
    } == 0
    {
        return Err(err(std::io::Error::last_os_error()));
    }
    Ok(true)
}
/// Clear what a stopped program run left in its working folder so it can start over: each listed
/// file only while it is still the same file at the same size, then each listed folder only once
/// empty, deepest first. Returns how many entries were deleted and how many were kept.
pub fn clear_created(
    folder: &Path,
    entries: &[Entry],
    cancel: &AtomicBool,
) -> Result<(usize, usize)> {
    crate::profile::reject_reparse(folder)?;
    let (mut deleted, mut kept) = (0, 0);
    for entry in entries.iter().filter(|e| !e.directory) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped while clearing; the rest of the run's files were kept".into());
        }
        let path = folder.join(relative(&entry.relative)?);
        match delete_identified(&path, entry) {
            Ok(true) => deleted += 1,
            Err(_) if !path.exists() => {}
            _ => kept += 1,
        }
    }
    let mut dirs = entries
        .iter()
        .filter(|e| e.directory)
        .map(|e| e.relative.clone())
        .collect::<Vec<_>>();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    for dir in dirs {
        let path = folder.join(relative(&dir)?);
        if !path.exists() {
            continue;
        }
        // remove_dir never recurses: a folder that still holds anything is kept.
        let _parent = pin_dirs(path.parent().ok_or("Missing parent")?)?;
        if crate::profile::reject_reparse(&path).is_err() || std::fs::remove_dir(&path).is_err() {
            kept += 1;
        } else {
            deleted += 1;
        }
    }
    Ok((deleted, kept))
}
pub fn writable_stage(path: &Path, expected_identity: &str) -> Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err(err(std::io::Error::last_os_error()));
    }
    let identity = format!(
        "{}:{}:{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    );
    if f.metadata().map_err(err)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || info.nNumberOfLinks != 1
        || identity != expected_identity
    {
        return Err("Staged file changed identity or became a link; no tag write performed".into());
    }
    Ok(f)
}
