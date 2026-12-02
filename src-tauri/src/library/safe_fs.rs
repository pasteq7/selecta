use super::*;
use std::{
    fs::{File, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
};
use windows_sys::Win32::Storage::FileSystem::*;

pub fn handle_path(file: &File) -> Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    };
    if n == 0 || n as usize >= buffer.len() {
        return Err("Cannot resolve the opened file's Windows path".into());
    }
    Ok(PathBuf::from(
        String::from_utf16(&buffer[..n as usize]).map_err(err)?,
    ))
}
pub fn validate_root(path: &Path, profile: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Choose an absolute music directory".into());
    }
    crate::profile::reject_reparse(path)?;
    let path = std::fs::canonicalize(path).map_err(err)?;
    if !path.is_dir() || path.parent().is_none() || path.components().count() < 3 {
        return Err("Choose a music folder, not a drive".into());
    }
    let pk = path_key(&profile.to_string_lossy());
    let key = path_key(&path.to_string_lossy());
    if pk == key
        || pk.starts_with(&(key.clone() + "\\"))
        || (key.starts_with(&(pk.clone() + "\\")) && !key.starts_with(&(pk + "\\generated\\")))
    {
        return Err("Music roots cannot contain application data; only this profile's explicit generated fixtures are allowed inside it".into());
    }
    Ok(path)
}
pub fn open(root: &Path, path: &Path) -> Result<File> {
    if !path.starts_with(root) {
        return Err("File escaped its music root".into());
    }
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("Only regular music files are readable".into());
    }
    if !path_key(&handle_path(&file)?.to_string_lossy())
        .starts_with(&(path_key(&root.to_string_lossy()) + "\\"))
    {
        return Err("Opened file escaped its music root".into());
    }
    Ok(file)
}
pub struct PlaybackFile {
    pub path: PathBuf,
    /// (start, length) in seconds when this is one track of a CUE-sheet image.
    pub cue: Option<(f64, f64)>,
    /// Selecta's own loudness measurement of the track and its album; None when the file has
    /// ReplayGain tags or is not measured yet.
    pub gains: Option<super::loudness::Gains>,
    _guards: Vec<File>,
    pub(super) _file: File,
}
impl PlaybackFile {
    /// DSD header, for files the tag library can't read.
    fn dsd(&self) -> Option<super::dsd::Info> {
        let extension = self.path.extension()?.to_string_lossy().to_lowercase();
        if !super::dsd::is_dsd(&extension) {
            return None;
        }
        let mut f = self._file.try_clone().ok()?;
        super::dsd::probe(&mut f).ok()
    }
    /// Sample rate the decoder delivers, from the file header if it can be read cheaply
    /// (for DSD, the PCM rate mpv converts it to).
    pub fn sample_rate(&self) -> Option<f64> {
        use lofty::file::AudioFile;
        use std::io::{Seek, SeekFrom};
        if let Some(info) = self.dsd() {
            return Some(f64::from(info.pcm_rate()));
        }
        // A cloned handle shares the cursor, so rewind: a second call would read from the end.
        let mut f = self._file.try_clone().ok()?;
        f.seek(SeekFrom::Start(0)).ok()?;
        let tagged = lofty::probe::Probe::new(&mut f)
            .guess_file_type()
            .ok()?
            .read()
            .ok()?;
        tagged.properties().sample_rate().map(f64::from)
    }
    /// Channel count from the file header, if it can be read cheaply.
    pub fn channels(&self) -> Option<u8> {
        use lofty::file::AudioFile;
        use std::io::{Seek, SeekFrom};
        if let Some(info) = self.dsd() {
            return u8::try_from(info.channels).ok();
        }
        let mut f = self._file.try_clone().ok()?;
        f.seek(SeekFrom::Start(0)).ok()?;
        let tagged = lofty::probe::Probe::new(&mut f)
            .guess_file_type()
            .ok()?
            .read()
            .ok()?;
        tagged.properties().channels()
    }
}
pub fn for_playback(root: &Path, relative: &str) -> Result<PlaybackFile> {
    crate::profile::reject_reparse(root)?;
    let path = root.join(relative);
    let file = open(root, &path)?;
    let mut guards = Vec::new();
    let mut p = PathBuf::new();
    for part in path
        .parent()
        .ok_or("Missing parent directory")?
        .components()
    {
        p.push(part);
        if !p.is_dir() {
            continue;
        }
        crate::profile::reject_reparse(&p)?;
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&p)
            .map_err(err)?;
        if guard.metadata().map_err(err)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("Playback path contains a junction".into());
        }
        guards.push(guard);
    }
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(handle_path(&file)?)
        .map_err(err)?;
    let final_path = handle_path(&file)?;
    if !path_key(&final_path.to_string_lossy())
        .starts_with(&(path_key(&root.to_string_lossy()) + "\\"))
    {
        return Err("Playback file escaped its root".into());
    }
    Ok(PlaybackFile {
        path: final_path,
        cue: None,
        gains: None,
        _guards: guards,
        _file: file,
    })
}
