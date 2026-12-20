//! Phone sync: keeps a folder on a device in step with chosen parts of the library.
//!
//! [`select`] turns the chosen sources into one list of tracks, [`compare`] works out what the
//! device lacks or no longer needs, [`lists`] writes playlist files, [`convert`] makes the files in a staging folder and [`sync`]
//! runs it all. What was copied is recorded per device and storage by [`store`], so a sync can
//! stop anywhere and continue later, and files Selecta did not put there are never touched.
//! [`phone`] is the device itself, over USB, and [`watch`] notices when one is plugged in.
//! [`service`] ties it together for the Phone page, which talks to it through [`api`].
//! The library's own music files are only ever read.
pub mod api;
pub mod compare;
pub mod convert;
pub mod lists;
pub mod phone;
#[cfg(test)]
mod phone_tests;
pub mod select;
pub mod service;
#[cfg(test)]
mod service_tests;
pub mod store;
pub mod sync;
#[cfg(test)]
mod tests;
pub mod watch;
mod wpd;

use crate::library::{err, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A part of the library to keep on the device. A track stays while any source contains it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Source {
    /// Every track, also those added later.
    Library,
    Liked,
    Playlist {
        id: i64,
    },
    Genre {
        name: String,
    },
    Artist {
        name: String,
    },
    /// Named by its key; `name` and `artist` are for showing it once it is gone.
    Album {
        key: String,
        name: String,
        artist: String,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    #[default]
    Opus,
    Vorbis,
    Mp3,
    Aac,
    /// Files are copied as they are.
    Original,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub sources: Vec<Source>,
    pub format: Format,
    /// Bitrate of a converted stereo track.
    pub kbps: u32,
    /// Also converts files that are compressed already, which loses quality a second time.
    pub convert_lossy: bool,
    /// Where the artists' folders go, as a path on the storage.
    #[serde(default = "default_folder")]
    pub folder: String,
}
/// Selecta's own folder: players find music below `Music`, and nothing else is in it.
pub const FOLDER: &str = "Music/Selecta";
fn default_folder() -> String {
    FOLDER.into()
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            format: Format::Opus,
            kbps: 128,
            convert_lossy: false,
            folder: default_folder(),
        }
    }
}
const BITRATES: [u32; 6] = [96, 128, 160, 192, 256, 320];
const MAX_SOURCES: usize = 500;
impl Settings {
    pub fn check(&self) -> Result<()> {
        if !BITRATES.contains(&self.kbps) {
            return Err("Choose one of the listed bitrates".into());
        }
        if folder(&self.folder)? != self.folder {
            return Err("Choose a folder on the phone".into());
        }
        if self.sources.len() > MAX_SOURCES {
            return Err("Too many sources for one device".into());
        }
        Ok(())
    }
}

/// A typed folder path as it is stored: names joined by `/`.
pub fn folder(typed: &str) -> Result<String> {
    let names: Vec<_> = typed
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    let Some(first) = names.first() else {
        return Err("Choose a folder on the phone, such as Music".into());
    };
    if first.eq_ignore_ascii_case("Android") {
        return Err("Android keeps that folder for itself. Choose another one.".into());
    }
    if let Some(bad) = names.iter().find(|n| !select::allowed(n)) {
        return Err(format!("A folder cannot be named “{bad}”").into());
    }
    if names.len() > 8 || names.iter().map(|n| n.len()).sum::<usize>() > 200 {
        return Err("That folder path is too long".into());
    }
    Ok(names.join("/"))
}

/// A file on a storage of the device. Paths start at the storage, with `/` between names.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
}

/// A storage of a device. Names are matched without case, as phones do.
pub trait Target {
    /// Every file in these folders and below, whoever put it there. Folders may not exist.
    fn list(&self, folders: &[String]) -> Result<Vec<Entry>>;
    /// The names of the folders in a folder ('' is the storage), or None when it does not exist.
    fn folders(&self, folder: &str) -> Result<Option<Vec<String>>>;
    fn free(&self) -> Result<u64>;
    /// Copies a file to a path that is not in use, making its folders. Returns the size the
    /// device reports for it.
    fn put(&self, path: &str, from: &Path) -> Result<u64>;
    /// Deletes these files, then the artist and album folders this leaves empty. An error does not mean nothing
    /// was deleted: a phone can do the work and never answer.
    fn remove(&self, paths: &[&str]) -> Result<()>;
}
