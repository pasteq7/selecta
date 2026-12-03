//! Opt-out write-back of explicit tag edits into the audio files.
//!
//! Setting `write_tags_to_files` (default on). Only fields the user explicitly edited are
//! written, never likes, ratings, tags or notes. Each file is backed up into the profile first,
//! written in place (keeping its Windows file identity), re-read and compared; any failure
//! restores the original bytes and leaves the edit as a database-only change.
use super::*;
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey, Tag},
};
use personal::Edits;
use rusqlite::OptionalExtension;
#[cfg(test)]
use std::os::windows::fs::OpenOptionsExt;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// Setting was off, so every edit stayed in the database.
    pub off: bool,
    pub written: usize,
    /// Edits kept only in Selecta because the file could not be changed.
    pub kept_in_app: usize,
    pub reason: Option<String>,
}

pub fn enabled(db: &Connection) -> Result<bool> {
    Ok(db
        .query_row(
            "SELECT value FROM library_meta WHERE key='write_tags_to_files'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(err)?
        .unwrap_or(1)
        != 0)
}

fn has_fields(e: &Edits) -> bool {
    e.title.is_some()
        || e.artist.is_some()
        || e.album.is_some()
        || e.album_artist.is_some()
        || e.genre.is_some()
        || e.year.is_some()
        || e.track.is_some()
        || e.disc.is_some()
}

/// Write the edited fields of these tracks into their files, then fold the written fields out of
/// the edits so the database and the files agree. Call after the edit transaction has committed.
pub fn write_back(lib: &Library, ids: &[i64]) -> Result<Outcome> {
    let mut out = Outcome::default();
    let db = lib.connect()?;
    if !enabled(&db)? {
        out.off = true;
        return Ok(out);
    }
    let mut done = Vec::new();
    for &id in ids {
        let e = personal::edits(&db, id)?;
        if !has_fields(&e) {
            continue;
        }
        match write_one(lib, &db, id, &e) {
            Ok(()) => done.push((id, e)),
            Err(m) => {
                out.kept_in_app += 1;
                out.reason.get_or_insert(m.to_string());
            }
        }
    }
    out.written = done.len();
    if done.is_empty() {
        return Ok(out);
    }
    drop(db);
    // The files are already written, so only this database step may be retried (a scan can
    // hold the writer briefly).
    crate::sqlite::retry_busy(|| fold_written(lib, &done))?;
    Ok(out)
}

fn fold_written(lib: &Library, done: &[(i64, Edits)]) -> Result<()> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    for (id, e) in done {
        let (id, mut e) = (*id, e.clone());
        // The file now holds these values: remember them as the file's own metadata.
        personal::capture(&tx, id)?;
        e.title = None;
        e.artist = None;
        e.album = None;
        e.album_artist = None;
        e.genre = None;
        e.year = None;
        e.track = None;
        e.disc = None;
        personal::write_edits(&tx, id, &e)?;
    }
    tx.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)
}

fn write_one(lib: &Library, db: &Connection, id: i64, e: &Edits) -> Result<()> {
    let (root, relative, cue): (String, String, i64) = db
        .query_row(
            "SELECT r.path,t.relative,t.cue_index FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.id=?1 AND t.removed=0",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    if cue > 0 {
        return Err("CUE tracks share one audio file, so they stay Selecta-only".into());
    }
    let root = Path::new(&root);
    let path = root.join(&relative);
    // Same root/reparse validation as reading; the handle is dropped before writing.
    drop(safe_fs::open(root, &path)?);
    let before = std::fs::metadata(&path).map_err(err)?;
    let folder = lib.profile.join("tag-backups");
    std::fs::create_dir_all(&folder).map_err(err)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let backup = folder.join(format!("{id}-{stamp}.bak"));
    std::fs::copy(&path, &backup).map_err(err)?;
    let result = write_tags(&path, e).and_then(|()| verify(&path, e));
    let Err(message) = result else {
        let _ = std::fs::remove_file(&backup);
        return Ok(());
    };
    let after = std::fs::metadata(&path).ok();
    let untouched = after
        .as_ref()
        .is_some_and(|m| m.len() == before.len() && m.modified().ok() == before.modified().ok());
    if untouched || std::fs::copy(&backup, &path).is_ok() {
        let _ = std::fs::remove_file(&backup);
        return Err(friendly(&message).into());
    }
    Err(format!(
        "{} The original was kept at {}",
        friendly(&message),
        display_path(&backup)
    )
    .into())
}

/// Windows `ERROR_ACCESS_DENIED` and `ERROR_SHARING_VIOLATION`.
const ACCESS_DENIED: i32 = 5;
const SHARING_VIOLATION: i32 = 32;

fn friendly(error: &Error) -> String {
    match error.os_error() {
        Some(SHARING_VIOLATION) => {
            "The file is in use (is it playing?), so only Selecta's copy was changed.".into()
        }
        Some(ACCESS_DENIED) => "The file is read-only, so only Selecta's copy was changed.".into(),
        _ => format!("Tags could not be written ({error}), so only Selecta's copy was changed."),
    }
}

fn write_tags(path: &Path, e: &Edits) -> Result<()> {
    let mut tagged = lofty::read_from_path(path).map_err(|e| Error::file(&e))?;
    if tagged.primary_tag().is_none() {
        let kind = tagged.primary_tag_type();
        tagged.insert_tag(Tag::new(kind));
    }
    let tag = tagged
        .primary_tag_mut()
        .ok_or("This format has no writable tag")?;
    if let Some(v) = &e.title {
        tag.set_title(v.clone());
    }
    if let Some(v) = &e.artist {
        tag.set_artist(v.clone());
    }
    if let Some(v) = &e.album {
        tag.set_album(v.clone());
    }
    if let Some(v) = &e.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, v.clone());
    }
    if let Some(v) = &e.genre {
        tag.set_genre(v.clone());
    }
    if let Some(v) = e.year {
        let mut date = tag.date().unwrap_or_default();
        date.year = u16::try_from(v).map_err(err)?;
        tag.set_date(date);
    }
    if let Some(v) = e.track {
        tag.set_track(v);
    }
    if let Some(v) = e.disc {
        tag.set_disk(v);
    }
    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| Error::file(&e))
}

fn verify(path: &Path, e: &Edits) -> Result<()> {
    let tagged = lofty::read_from_path(path).map_err(|e| Error::file(&e))?;
    let tag = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .ok_or("Written tag could not be read back")?;
    let same = |v: &Option<String>, got: Option<std::borrow::Cow<str>>| {
        v.as_deref().is_none_or(|v| got.is_some_and(|g| g == v))
    };
    let ok = same(&e.title, tag.title())
        && same(&e.artist, tag.artist())
        && same(&e.album, tag.album())
        && same(&e.genre, tag.genre())
        && e.album_artist
            .as_deref()
            .is_none_or(|v| tag.get_string(ItemKey::AlbumArtist) == Some(v))
        && e.year
            .is_none_or(|v| tag.date().is_some_and(|d| u32::from(d.year) == v))
        && e.track.is_none_or(|v| tag.track() == Some(v))
        && e.disc.is_none_or(|v| tag.disk() == Some(v));
    if ok {
        Ok(())
    } else {
        Err("Written tags did not read back correctly".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use query::{Filter, Request, View};
    use std::fs;

    fn id_of(lib: &Library, name: &str) -> i64 {
        query::browse(
            lib,
            Request {
                view: View::Tracks,
                ..Default::default()
            },
        )
        .unwrap()
        .tracks
        .iter()
        .find(|t| t.relative.ends_with(name))
        .unwrap()
        .id
    }
    fn album_artist(path: &Path) -> Option<String> {
        let tagged = lofty::read_from_path(path).unwrap();
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
        tag.get_string(ItemKey::AlbumArtist).map(str::to_owned)
    }

    #[test]
    fn tag_edits_reach_files_unless_switched_off() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "tagwrite-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let lib = Library::new(&profile).unwrap();
        let root = lib.profile.join("generated/music");
        for (name, artist) in [("a.wav", "Stella"), ("b.wav", "Stella; Guest")] {
            let path = root.join("Album").join(name);
            fixtures::create_wav(&path, 0.01).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title: name,
                    artist,
                    album: "Up and Away",
                    genre: "Soul",
                    year: 2022,
                    track: 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        }
        lib.add_root(&root).unwrap();
        lib.scan(None).unwrap();
        let (a, b) = (id_of(&lib, "a.wav"), id_of(&lib, "b.wav"));
        let edit = |year| personal::Edits {
            favorite: true,
            album_artist: Some("Stella".into()),
            year,
            ..Default::default()
        };

        // Switched off: edit stays in the database and the file is byte-identical.
        lib.connect()
            .unwrap()
            .execute(
                "UPDATE library_meta SET value=0 WHERE key='write_tags_to_files'",
                [],
            )
            .unwrap();
        let before = fs::read(root.join("Album/b.wav")).unwrap();
        personal::save(&lib, b, edit(None)).unwrap();
        let off = write_back(&lib, &[b]).unwrap();
        assert!(off.off && off.written == 0);
        assert_eq!(fs::read(root.join("Album/b.wav")).unwrap(), before);
        assert_eq!(
            album_artist(&root.join("Album/b.wav")).unwrap(),
            "Stella; Guest"
        );

        // Switched on: file changes, edit is folded into the file's own metadata, backup is gone.
        lib.connect()
            .unwrap()
            .execute(
                "UPDATE library_meta SET value=1 WHERE key='write_tags_to_files'",
                [],
            )
            .unwrap();
        personal::save(&lib, b, edit(Some(2023))).unwrap();
        let on = write_back(&lib, &[b]).unwrap();
        assert_eq!((on.written, on.kept_in_app), (1, 0), "{:?}", on.reason);
        assert_eq!(album_artist(&root.join("Album/b.wav")).unwrap(), "Stella");
        let db = lib.connect().unwrap();
        let e = personal::edits(&db, b).unwrap();
        assert!(e.album_artist.is_none() && e.year.is_none() && e.favorite);
        assert_eq!(query::track(&lib, b).unwrap().album_artist, "Stella");
        assert_eq!(query::track(&lib, b).unwrap().year, Some(2023));
        assert_eq!(
            fs::read_dir(lib.profile.join("tag-backups"))
                .unwrap()
                .count(),
            0
        );
        // Untouched sibling keeps its own tags.
        assert_eq!(album_artist(&root.join("Album/a.wav")).unwrap(), "Stella");
        let _ = (a, Filter::default());

        // A locked file falls back to Selecta only and is left unchanged.
        let locked = root.join("Album/a.wav");
        let hold = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&locked)
            .unwrap();
        let bytes = fs::read(&locked).unwrap();
        personal::save(
            &lib,
            a,
            personal::Edits {
                album_artist: Some("Someone else".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let kept = write_back(&lib, &[a]).unwrap();
        drop(hold);
        assert_eq!((kept.written, kept.kept_in_app), (0, 1));
        assert_eq!(fs::read(&locked).unwrap(), bytes);
        assert_eq!(query::track(&lib, a).unwrap().album_artist, "Someone else");
        assert_eq!(
            fs::read_dir(lib.profile.join("tag-backups"))
                .unwrap()
                .count(),
            0
        );
    }
}
