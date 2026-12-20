//! Opt-out write-back of explicit tag edits into the audio files.
//!
//! Setting `write_tags_to_files` (default on). Only fields the user explicitly edited are
//! written, never likes, ratings, tags or notes; whatever else the file's tag holds stays. The bytes about to change (the whole file when
//! the tag does not fit where it was, see `tagpatch`) are backed up into the profile first. The
//! file is written in place (keeping its Windows file identity), re-read and compared; any
//! failure restores the original bytes and leaves the edit as a database-only change.
use super::*;
use lofty::{
    file::TaggedFileExt,
    tag::{Accessor, ItemKey},
};
use personal::Edits;
use rusqlite::OptionalExtension;
#[cfg(test)]
use std::os::windows::fs::OpenOptionsExt;
use tagedit::Native;
use tagpatch::Plan;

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
    let ids: Vec<i64> = done.iter().map(|(id, _)| *id).collect();
    groups::edit_tracks(&tx, &ids, || {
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
        Ok(())
    })?;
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
    write_file(&lib.profile.join("tag-backups"), id, &path, e)
}

/// Writes a track's edits that only Selecta holds into a copy of its file.
pub(crate) fn edit_copy(db: &Connection, id: i64, copy: &Path) -> Result<()> {
    let e = personal::edits(db, id)?;
    if !has_fields(&e) {
        return Ok(());
    }
    let backups = copy.with_extension("tag-backup");
    let written = write_file(&backups, id, copy, &e);
    let _ = std::fs::remove_dir_all(backups);
    written
}

/// Writes the edits into one file, with a backup in `folder` until they have been read back.
fn write_file(folder: &Path, id: i64, path: &Path, e: &Edits) -> Result<()> {
    let mut tag = Native::read(path).map_err(|m| friendly(&m))?;
    tag.edit(e).map_err(|m| friendly(&m))?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| friendly(&err(e)))?;
    let plan = tagpatch::plan(&mut file, &tag).map_err(|m| friendly(&m))?;
    std::fs::create_dir_all(folder).map_err(err)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    // The bytes about to be replaced, or the whole file when all of it is written again.
    let backup = match &plan {
        Plan::Patch(patch) => {
            let backup = folder.join(format!("{id}-{stamp}-from-byte-{}.bak", patch.at));
            std::fs::write(&backup, &patch.old).map_err(err)?;
            backup
        }
        _ => {
            let backup = folder.join(format!("{id}-{stamp}.bak"));
            std::fs::copy(path, &backup).map_err(err)?;
            backup
        }
    };
    let written = match &plan {
        Plan::Patch(patch) => patch.apply(&mut file).map_err(err),
        Plan::Grow { head, audio } => {
            tagpatch::rewrite(&mut file, head, *audio, &backup).map_err(err)
        }
        Plan::Other => {
            drop(file);
            tag.save(path)
        }
    };
    let Err(message) = written.and_then(|()| verify(path, e)) else {
        let _ = std::fs::remove_file(&backup);
        return Ok(());
    };
    let restored = match &plan {
        Plan::Patch(patch) => std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .and_then(|mut file| patch.revert(&mut file)),
        _ => std::fs::copy(&backup, path).map(|_| ()),
    };
    if restored.is_ok() {
        let _ = std::fs::remove_file(&backup);
        return Err(friendly(&message).into());
    }
    let kept = match &plan {
        Plan::Patch(_) => "The replaced part of the file was kept at",
        _ => "The original was kept at",
    };
    Err(format!("{} {kept} {}", friendly(&message), display_path(&backup)).into())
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

    /// A FLAC with these metadata blocks, then bytes standing for audio.
    fn flac(blocks: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut info = vec![16, 0, 16, 0, 0, 0, 0, 0, 0, 0];
        info.extend((44_100u64 << 44 | 1 << 41 | 15 << 36 | 441_000).to_be_bytes());
        info.extend([0; 16]);
        let mut out = b"fLaC".to_vec();
        let blocks = [&[(0, info)], blocks].concat();
        for (n, (kind, body)) in blocks.iter().enumerate() {
            let last = if n + 1 == blocks.len() { 0x80 } else { 0 };
            out.push(kind | last);
            out.extend(&(body.len() as u32).to_be_bytes()[1..]);
            out.extend(body);
        }
        out.extend(audio());
        out
    }
    fn audio() -> Vec<u8> {
        (0..200_000u32).map(|n| (n * 7 % 251) as u8).collect()
    }
    fn folder(name: &str) -> PathBuf {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("tagwrite-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }
    fn genre(name: &str) -> personal::Edits {
        personal::Edits {
            genre: Some(name.into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_flac_edit_keeps_custom_comments_covers_and_audio() {
        let folder = folder("flac");
        let path = folder.join("a.flac");
        let list = |lines: &[&str]| -> Vec<Vec<u8>> {
            lines.iter().map(|l| l.as_bytes().to_vec()).collect()
        };
        let comments = tagedit::Comments {
            vendor: b"encoder".to_vec(),
            entries: list(&["TOTALTRACKS=12", "Genre=Rock", "LOVE RATING=L", "GENRE=Pop"]),
        };
        let expected = tagedit::Comments {
            vendor: b"encoder".to_vec(),
            entries: list(&["TOTALTRACKS=12", "GENRE=Soul", "LOVE RATING=L"]),
        };
        // Every amount of padding either fits exactly or makes the file grow: never a broken block.
        for padding in (0..40).map(Some).chain([None]) {
            let mut blocks = vec![(2, b"application".to_vec()), (4, comments.encode())];
            blocks.extend(padding.map(|size| (1, vec![0; size])));
            // Some files have an ID3v2 tag before the FLAC itself.
            for before in [vec![], b"ID3\x03\0\0\0\0\0\x05\0\0\0\0\0".to_vec()] {
                let original = [before.clone(), flac(&blocks)].concat();
                fs::write(&path, &original).unwrap();
                write_file(&folder.join("bak"), 1, &path, &genre("Soul")).unwrap();
                let written = fs::read(&path).unwrap();
                assert!(written.starts_with(&before) && written.ends_with(&audio()));
                let mut file = fs::File::open(&path).unwrap();
                let read = tagpatch::flac_comments(&mut file).unwrap().unwrap();
                assert_eq!(read, expected, "padding {padding:?}");
                assert!(written.windows(11).any(|w| w == b"application"));
                if padding.is_some() {
                    assert_eq!(written.len(), original.len(), "padding {padding:?}");
                }
                // A longer value makes it grow once, with room for the next one.
                write_file(&folder.join("bak"), 1, &path, &genre(&"x".repeat(200))).unwrap();
                let grown = fs::metadata(&path).unwrap().len();
                write_file(&folder.join("bak"), 1, &path, &genre(&"y".repeat(400))).unwrap();
                assert_eq!(fs::metadata(&path).unwrap().len(), grown);
                assert!(fs::read(&path).unwrap().ends_with(&audio()));
            }
        }
        assert_eq!(fs::read_dir(folder.join("bak")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn an_mp3_with_only_id3v1_keeps_its_other_fields() {
        let folder = folder("id3v1");
        let path = folder.join("a.mp3");
        let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
        frame.resize(417, 0);
        let mut old = b"TAG".to_vec();
        for (text, size) in [("Title", 30), ("Artist", 30), ("Album", 30), ("2001", 4)] {
            old.extend(text.bytes().chain(std::iter::repeat(0)).take(size));
        }
        old.resize(127, 0);
        old.push(17);
        fs::write(&path, [frame.repeat(20), old].concat()).unwrap();
        write_file(&folder.join("bak"), 1, &path, &genre("Soul")).unwrap();
        let tagged = lofty::read_from_path(&path).unwrap();
        let tag = tagged.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("Title"));
        assert_eq!(tag.artist().as_deref(), Some("Artist"));
        assert_eq!(tag.album().as_deref(), Some("Album"));
        assert_eq!(tag.genre().as_deref(), Some("Soul"));
        let _ = fs::remove_dir_all(folder);
    }
}
