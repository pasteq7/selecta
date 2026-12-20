//! Importing and exporting several playlists at once as M3U/M3U8 files. An import is reviewed
//! first: the files are read and matched once, and only what the user then picks is created.
//! Music files and the playlist files read stay untouched.
use super::*;
use crate::device::select::component;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

/// Most files one import reads.
const MAX_FILES: usize = 500;

/// The import being reviewed. A new one replaces it.
#[derive(Default)]
pub struct Reviews {
    id: u64,
    files: Vec<File>,
}
struct File {
    name: String,
    ids: Vec<i64>,
}
/// One reviewed file the user keeps.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pick {
    /// Its place in the review.
    file: usize,
    /// Puts its tracks in the playlist that has its name, instead of making another.
    replace: bool,
}

pub fn is_playlist(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
}

impl Reviews {
    /// Reads the files and matches them to the library. A file that cannot be read is listed with
    /// its error. `taken` says what already has the name: a `playlist`, or a `smart` one.
    pub fn prepare(&mut self, lib: &Library, paths: &[PathBuf]) -> Result<Value> {
        if paths.len() > MAX_FILES {
            return Err(format!("Choose at most {MAX_FILES} playlists at once").into());
        }
        let index = collection::M3uIndex::read(lib)?;
        let db = lib.connect()?;
        let mut files = Vec::new();
        let mut rows = Vec::new();
        for path in paths {
            let name =
                playlists::file_name(&path.file_stem().unwrap_or_default().to_string_lossy());
            let (ids, row) = match index.find(path) {
                Ok(found) => {
                    let s = &found.summary;
                    let count = |key: &str| s[key].as_u64().unwrap_or(0);
                    let missing = count("unmatched") + count("ambiguous") + count("remote");
                    let taken = owner(&db, &name)?
                        .map(|(_, smart)| if smart { "smart" } else { "playlist" });
                    let row = json!({"name":name,"found":found.ids.len(),"missing":missing,"examples":s["examples"],"taken":taken});
                    (found.ids, row)
                }
                Err(e) => (
                    Vec::new(),
                    json!({"name":name,"found":0,"missing":0,"examples":[],"taken":null,"error":e.to_string()}),
                ),
            };
            files.push(File { name, ids });
            rows.push(row);
        }
        self.id += 1;
        self.files = files;
        Ok(json!({"id":self.id,"files":rows}))
    }

    /// Creates the picked playlists, all or none.
    pub fn apply(&mut self, lib: &Library, id: u64, picks: &[Pick]) -> Result<Value> {
        if id != self.id || self.files.is_empty() {
            return Err("Choose the playlists to import again".into());
        }
        let mut db = lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let mut made = Vec::new();
        let mut replaced = HashSet::new();
        let mut tracks = 0;
        for pick in picks {
            let file = self
                .files
                .get(pick.file)
                .ok_or("Choose the playlists to import again")?;
            let existing = match owner(&tx, &file.name)? {
                // Of two files with one name, the second does not undo the first.
                Some((id, false)) if pick.replace && replaced.insert(id) => Some(id),
                _ => None,
            };
            let (playlist, name) = match existing {
                Some(id) => {
                    tx.execute("DELETE FROM playlist_tracks WHERE playlist_id=?", [id])
                        .map_err(err)?;
                    (id, file.name.clone())
                }
                None => {
                    let name = free_name(&tx, &file.name)?;
                    tx.execute(
                        "INSERT INTO playlists(name,created) VALUES(?1,strftime('%s','now'))",
                        [&name],
                    )
                    .map_err(err)?;
                    (tx.last_insert_rowid(), name)
                }
            };
            let (added, _) = playlists::append(&tx, playlist, &file.ids)?;
            if added == 0 {
                // Every match left the library since the review; keep things as they were.
                return Err(format!("None of the tracks of “{name}” are in your library").into());
            }
            tracks += added;
            made.push(json!({"id":playlist,"name":name}));
        }
        playlists::bump(&tx)?;
        tx.commit().map_err(err)?;
        self.files.clear();
        Ok(json!({"playlists":made,"tracks":tracks}))
    }
}

/// The playlist with this name, and whether it fills itself.
fn owner(db: &Connection, name: &str) -> Result<Option<(i64, bool)>> {
    db.query_row(
        "SELECT id,EXISTS(SELECT 1 FROM mix_playlists WHERE playlist_id=id) OR EXISTS(SELECT 1 FROM smart_playlists WHERE playlist_id=id) FROM playlists WHERE name=? COLLATE NOCASE",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(err)
}

/// `base`, or "base (2)" and so on while another playlist has it.
fn free_name(db: &Connection, base: &str) -> Result<String> {
    for n in 1..1000 {
        let name = if n == 1 {
            base.to_owned()
        } else {
            format!("{base} ({n})")
        };
        if owner(db, &name)?.is_none() {
            return Ok(name);
        }
    }
    Err("Too many playlists already have this name".into())
}

/// What to do with files that are already in the folder.
#[derive(Clone, Copy, PartialEq)]
pub enum Existing {
    Replace,
    KeepBoth,
}

/// The files these playlists would get, by playlist. Playlists with one name on disk are numbered.
fn targets(lib: &Library, ids: &[i64], folder: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let db = lib.connect()?;
    let mut used = HashSet::new();
    let mut targets = Vec::new();
    for id in ids {
        let name: Option<String> = db
            .query_row("SELECT name FROM playlists WHERE id=?", [id], |r| r.get(0))
            .optional()
            .map_err(err)?;
        let name = name.ok_or("That playlist no longer exists")?;
        let stem = component(&name, "Playlist");
        let path = (1..)
            .map(|n| numbered(folder, &stem, n))
            .find(|p| used.insert(p.to_string_lossy().to_lowercase()))
            .ok_or("Too many playlists already have this name")?;
        targets.push((*id, path));
    }
    Ok(targets)
}
fn numbered(folder: &Path, stem: &str, n: usize) -> PathBuf {
    folder.join(if n == 1 {
        format!("{stem}.m3u8")
    } else {
        format!("{stem} ({n}).m3u8")
    })
}
/// How many of these playlists already have a file in the folder.
pub fn existing(lib: &Library, ids: &[i64], folder: &Path) -> Result<usize> {
    Ok(targets(lib, ids, folder)?
        .iter()
        .filter(|(_, path)| path.symlink_metadata().is_ok())
        .count())
}
/// Writes one M3U8 per playlist into `folder`. No file is overwritten unless `existing` says so.
pub fn export(lib: &Library, ids: &[i64], folder: &Path, existing: Existing) -> Result<Value> {
    if ids.is_empty() {
        return Err("Choose a playlist to export".into());
    }
    let targets = targets(lib, ids, folder)?;
    let mut used: HashSet<String> = targets
        .iter()
        .map(|(_, p)| p.to_string_lossy().to_lowercase())
        .collect();
    for (done, (id, path)) in targets.iter().enumerate() {
        let mut path = path.clone();
        if existing == Existing::KeepBoth && path.symlink_metadata().is_ok() {
            let stem = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            path = (2..)
                .map(|n| numbered(folder, &stem, n))
                .find(|p| {
                    p.symlink_metadata().is_err() && used.insert(p.to_string_lossy().to_lowercase())
                })
                .ok_or("Too many files already have this name")?;
        }
        playlists::export(lib, *id, &path).map_err(|e| {
            format!(
                "{} was not exported: {e} ({done} of {} done)",
                path.file_name().unwrap_or_default().to_string_lossy(),
                targets.len()
            )
        })?;
    }
    Ok(
        json!({"count":targets.len(),"folder":folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library with a/1, a/2 and b/1 (a bare "1.wav" is ambiguous), and its folder.
    fn library(tag: &str) -> (Arc<Library>, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "selecta-playlist-files-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = Library::new(&dir).unwrap();
        let root = dir.join("music").to_string_lossy().into_owned();
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,?1,?1,'m','ok')",
            [&root],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f')",
            [],
        )
        .unwrap();
        for (id, relative) in [(1, "a/1.wav"), (2, "a/2.wav"), (3, "b/1.wav")] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed) VALUES(?1,1,1,?2,?2,'',0,'','','t','a','b','a','g','wav','ok','k','','t','a','b','g','t',1,0)", params![id, relative]).unwrap();
        }
        (lib, dir)
    }
    fn tracks(lib: &Library, playlist: &Value) -> Vec<i64> {
        lib.connect()
            .unwrap()
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
            .unwrap()
            .query_map([playlist.as_i64().unwrap()], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    }
    fn pick(file: usize, replace: bool) -> Pick {
        Pick { file, replace }
    }

    #[test]
    fn import_keeps_file_order_and_counts_what_it_skips() {
        let (lib, dir) = library("order");
        let root = dir.join("music").to_string_lossy().into_owned();
        let file = dir.join("Road trip.m3u8");
        std::fs::write(
            &file,
            format!(
                "\u{feff}#EXTM3U\n#EXTINF:60,a - two\n{root}\\a\\2.wav\n..\\elsewhere\\a\\1.wav\n{root}\\a\\2.wav\nhttps://example.com/x.mp3\nother\\1.wav\n#EXTINF:60,Toto - Africa\nmissing.flac\nbare.flac\n"
            ),
        )
        .unwrap();
        let empty = dir.join("Nothing here.m3u");
        std::fs::write(&empty, "missing.flac\n").unwrap();
        let broken = dir.join("Broken.m3u");
        std::fs::write(&broken, [0xe9, 0x0a]).unwrap();
        let taken = playlists::create(&lib, "road trip").unwrap();
        playlists::add(&lib, taken, &[3]).unwrap();

        let mut reviews = Reviews::default();
        let review = reviews
            .prepare(&lib, &[file.clone(), empty, broken])
            .unwrap();
        let files = &review["files"];
        assert_eq!(files[0]["name"], "Road trip");
        assert_eq!(files[0]["found"], 2);
        assert_eq!(files[0]["missing"], 4);
        assert_eq!(files[0]["taken"], "playlist");
        // The label before an entry names it, not the one before a track that was found.
        let labels: Vec<&str> = files[0]["examples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["label"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(labels, ["", "", "Toto - Africa", ""]);
        assert_eq!(
            (&files[1]["found"], &files[1]["missing"]),
            (&json!(0), &json!(1))
        );
        assert!(files[2]["error"].is_string());

        let id = review["id"].as_u64().unwrap();
        assert!(reviews.apply(&lib, id + 1, &[pick(0, false)]).is_err());
        // A file with nothing in the library creates nothing, nor does what is picked with it.
        assert!(reviews
            .apply(&lib, id, &[pick(0, false), pick(1, false)])
            .is_err());
        assert_eq!(playlists::list(&lib).unwrap().as_array().unwrap().len(), 1);

        let made = reviews.apply(&lib, id, &[pick(0, false)]).unwrap();
        assert_eq!(made["playlists"][0]["name"], "Road trip (2)");
        assert_eq!(tracks(&lib, &made["playlists"][0]["id"]), [2, 1]);
        // A review is used once.
        assert!(reviews.apply(&lib, id, &[pick(0, false)]).is_err());

        // Replacing keeps the playlist and changes its tracks; a second file with its name is numbered.
        let review = reviews.prepare(&lib, &[file.clone(), file]).unwrap();
        let made = reviews
            .apply(
                &lib,
                review["id"].as_u64().unwrap(),
                &[pick(0, true), pick(1, true)],
            )
            .unwrap();
        assert_eq!(made["playlists"][0]["id"], taken);
        assert_eq!(tracks(&lib, &json!(taken)), [2, 1]);
        assert_eq!(made["playlists"][1]["name"], "Road trip (3)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tracks_that_share_a_file_are_told_apart_by_their_label() {
        let (lib, dir) = library("cue");
        let db = lib.connect().unwrap();
        for (id, title) in [(4, "One"), (5, "Two"), (6, "Two")] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,cue_index) VALUES(?1,1,1,'c/Disc.ape',?2,'',0,'','',?3,'Al','b','a','g','ape','ok','k','','t','a','b','g','t',1,0,?1)", params![id, format!("c/disc.ape#{id}"), title]).unwrap();
        }
        let id = playlists::create(&lib, "Disc").unwrap();
        playlists::add(&lib, id, &[4, 1, 5]).unwrap();
        let file = dir.join("Disc.m3u8");
        playlists::export(&lib, id, &file).unwrap();
        let mut reviews = Reviews::default();
        let review = reviews.prepare(&lib, &[file]).unwrap();
        let row = &review["files"][0];
        // Two tracks of the file have the same name; neither is guessed.
        assert_eq!((&row["found"], &row["missing"]), (&json!(2), &json!(1)));
        let made = reviews
            .apply(&lib, review["id"].as_u64().unwrap(), &[pick(0, false)])
            .unwrap();
        assert_eq!(tracks(&lib, &made["playlists"][0]["id"]), [4, 1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_smart_playlist_is_never_replaced() {
        let (lib, dir) = library("smart");
        let smart = smart::save(&lib, "Mine", &smart::Rules::default()).unwrap();
        let file = dir.join("Mine.m3u");
        std::fs::write(&file, "a\\2.wav\n").unwrap();
        let mut reviews = Reviews::default();
        let review = reviews.prepare(&lib, &[file]).unwrap();
        assert_eq!(review["files"][0]["taken"], "smart");
        let made = reviews
            .apply(&lib, review["id"].as_u64().unwrap(), &[pick(0, true)])
            .unwrap();
        assert_eq!(made["playlists"][0]["name"], "Mine (2)");
        assert_eq!(tracks(&lib, &smart["playlist"]).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_writes_one_file_each_and_overwrites_only_when_told() {
        let (lib, dir) = library("export");
        let folder = dir.join("out");
        std::fs::create_dir(&folder).unwrap();
        // Two names that become the same file name.
        let ids: Vec<i64> = [("A/B", 1), ("A:B", 2), ("Calm", 3)]
            .iter()
            .map(|(name, track)| {
                let id = playlists::create(&lib, name).unwrap();
                playlists::add(&lib, id, &[*track]).unwrap();
                id
            })
            .collect();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(&folder)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        assert_eq!(existing(&lib, &ids, &folder).unwrap(), 0);
        let done = export(&lib, &ids, &folder, Existing::KeepBoth).unwrap();
        assert_eq!(
            (&done["count"], &done["folder"]),
            (&json!(3), &json!("out"))
        );
        assert_eq!(names(), ["A_B (2).m3u8", "A_B.m3u8", "Calm.m3u8"]);
        let calm = folder.join("Calm.m3u8");
        std::fs::write(&calm, "mine").unwrap();
        assert_eq!(existing(&lib, &ids[2..], &folder).unwrap(), 1);
        export(&lib, &ids[2..], &folder, Existing::KeepBoth).unwrap();
        assert_eq!(std::fs::read_to_string(&calm).unwrap(), "mine");
        assert!(folder.join("Calm (2).m3u8").exists());
        export(&lib, &ids[2..], &folder, Existing::Replace).unwrap();
        // What was written imports back as it was.
        let review = Reviews::default().prepare(&lib, &[calm]).unwrap();
        assert_eq!(review["files"][0]["found"], 1);
        assert!(export(&lib, &[], &folder, Existing::Replace).is_err());
        assert!(export(&lib, &[999], &folder, Existing::Replace).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
