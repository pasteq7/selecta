//! Playlists are database-only ordered lists of library track ids. Music files stay untouched.
use super::*;
use serde_json::{json, Value};

const MAX_NAME: usize = 80;
const MAX_ADD: usize = 100_000;

fn clean(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err("Playlist names must be 1–80 characters".into());
    }
    Ok(name.to_owned())
}
pub(super) fn bump(db: &Connection) -> Result<()> {
    db.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    db.execute("UPDATE library_meta SET value=(SELECT value FROM library_meta WHERE key='revision') WHERE key='summary_revision' AND value=(SELECT value-1 FROM library_meta WHERE key='revision')", []).map_err(err)?;
    Ok(())
}
fn exists(db: &Connection, id: i64) -> Result<()> {
    let found: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM playlists WHERE id=?)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if found {
        Ok(())
    } else {
        Err("That playlist no longer exists".into())
    }
}
fn unused(db: &Connection, name: &str, except: i64) -> Result<()> {
    let taken: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM playlists WHERE name=?1 COLLATE NOCASE AND id<>?2)",
            params![name, except],
            |r| r.get(0),
        )
        .map_err(err)?;
    if taken {
        Err("A playlist with that name already exists".into())
    } else {
        Ok(())
    }
}
pub fn list(lib: &Library) -> Result<Value> {
    // Smart playlists catch up first; if the library is busy they show their last tracks.
    let _ = crate::sqlite::retry_busy(|| super::smart::refresh_stale(lib));
    let db = lib.connect()?;
    let mut statement = db
        .prepare(
            "SELECT p.id,p.name,count(t.id),EXISTS(SELECT 1 FROM mix_playlists m WHERE m.playlist_id=p.id),EXISTS(SELECT 1 FROM smart_playlists s WHERE s.playlist_id=p.id),coalesce(sum(t.duration),0),
             (SELECT json_object('image',nullif(image,''),'style',nullif(style,''),'lead',nullif(lead,'')) FROM playlist_looks c WHERE c.playlist_id=p.id),(SELECT json FROM mix_playlists m WHERE m.playlist_id=p.id),(SELECT json FROM smart_playlists s WHERE s.playlist_id=p.id) FROM playlists p
             LEFT JOIN playlist_tracks pt ON pt.playlist_id=p.id
             LEFT JOIN library_tracks t ON t.id=pt.track_id AND t.removed=0
             GROUP BY p.id ORDER BY p.name COLLATE NOCASE,p.id",
        )
        .map_err(err)?;
    // Up to four distinct covers, in playlist order: the stack of a playlist, the colours of a smart one.
    let mut covers = db
        .prepare(
            "SELECT t.art_key FROM playlist_tracks pt JOIN library_tracks t ON t.id=pt.track_id
             WHERE pt.playlist_id=? AND t.removed=0 AND t.art_key IS NOT NULL
             GROUP BY t.art_key ORDER BY min(pt.position) LIMIT 4",
        )
        .map_err(err)?;
    let mut rows = statement
        .query_map([], |r| {
            let look = r
                .get::<_, Option<String>>(6)?
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            // What it fills itself from, in the form the playlist maker edits: it decides the cover's shape.
            let saved = |kind: &str, field: &str, text: Option<String>| {
                text.and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .map(|v| json!({"kind":kind,field:v}))
            };
            let recipe = saved("mix", "request", r.get(7)?).or(saved("smart", "rules", r.get(8)?));
            Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"count":r.get::<_,i64>(2)?,"mix":r.get::<_,bool>(3)?,"smart":r.get::<_,bool>(4)?,"seconds":r.get::<_,f64>(5)?,"look":look,"recipe":recipe}))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    for row in &mut rows {
        let id = row["id"].as_i64().unwrap_or_default();
        let keys = covers
            .query_map([id], |r| r.get::<_, String>(0))
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        row["covers"] = json!(keys);
    }
    Ok(Value::Array(rows))
}
pub fn create(lib: &Library, name: &str) -> Result<i64> {
    let name = clean(name)?;
    let db = lib.connect()?;
    unused(&db, &name, 0)?;
    db.execute(
        "INSERT INTO playlists(name,created) VALUES(?1,strftime('%s','now'))",
        [&name],
    )
    .map_err(err)?;
    Ok(db.last_insert_rowid())
}
pub fn rename(lib: &Library, id: i64, name: &str) -> Result<()> {
    let name = clean(name)?;
    let db = lib.connect()?;
    exists(&db, id)?;
    unused(&db, &name, id)?;
    db.execute(
        "UPDATE playlists SET name=?1 WHERE id=?2",
        params![name, id],
    )
    .map_err(err)?;
    Ok(())
}
/// How a playlist's cover looks, where it differs from the usual (the default style in Settings,
/// led by the first album). The user's own image wins over a style.
#[derive(serde::Deserialize, serde::Serialize, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Look {
    /// Artwork key of the user's own image.
    pub image: Option<String>,
    /// One of `STYLES`; None follows Settings.
    pub style: Option<String>,
    /// Artwork key of the album cover that comes first. It stays when its track leaves.
    pub lead: Option<String>,
}
const STYLES: [&str; 5] = ["stack", "sleeve", "grid", "strip", "single"];

/// Copies an image to the artwork cache, so the original file can move or go. Returns its key.
pub fn cover_image(lib: &Library, bytes: &[u8]) -> Result<String> {
    const UNUSABLE: &str =
        "That file is not a usable image (JPEG, PNG, WebP or similar, up to 10 MB)";
    Ok(artwork::cache(&lib.art_dir, bytes)
        .map_err(|_| UNUSABLE)?
        .ok_or(UNUSABLE)?)
}
pub fn set_look(lib: &Library, id: i64, look: &Look) -> Result<()> {
    if look.style.as_deref().is_some_and(|s| !STYLES.contains(&s)) {
        return Err("Unknown cover style".into());
    }
    for key in [&look.image, &look.lead].into_iter().flatten() {
        if !artwork::valid_key(key) || artwork::read(&lib.art_dir, key)?.is_none() {
            return Err("That cover is no longer available".into());
        }
    }
    let db = lib.connect()?;
    exists(&db, id)?;
    if *look == Look::default() {
        db.execute("DELETE FROM playlist_looks WHERE playlist_id=?", [id])
    } else {
        db.execute(
            "INSERT INTO playlist_looks(playlist_id,image,style,lead) VALUES(?1,coalesce(?2,''),coalesce(?3,''),coalesce(?4,''))
             ON CONFLICT(playlist_id) DO UPDATE SET image=excluded.image,style=excluded.style,lead=excluded.lead",
            params![id, look.image, look.style, look.lead],
        )
    }
    .map_err(err)?;
    Ok(())
}
/// The distinct album covers to choose a main cover from, in track order: of a playlist, or of
/// the `ids` of one that is not saved yet.
pub fn cover_choices(lib: &Library, playlist: Option<i64>, ids: &[i64]) -> Result<Value> {
    const MOST: usize = 300;
    let tracks = match playlist {
        Some(_) => "SELECT track_id AS id,position AS at FROM playlist_tracks WHERE playlist_id=?1",
        None => "SELECT value AS id,key AS at FROM json_each(?1)",
    };
    let from: rusqlite::types::Value = match playlist {
        Some(id) => id.into(),
        None => serde_json::to_string(ids).map_err(err)?.into(),
    };
    let db = lib.connect()?;
    let mut statement = db
        .prepare(&format!(
            "SELECT t.art_key,t.album,t.album_artist,min(p.at) FROM ({tracks}) p JOIN library_tracks t ON t.id=p.id
             WHERE t.removed=0 AND t.art_key IS NOT NULL GROUP BY t.art_key ORDER BY min(p.at) LIMIT {MOST}"
        ))
        .map_err(err)?;
    let rows = statement
        .query_map([from], |r| {
            Ok(json!({"key":r.get::<_,String>(0)?,"album":r.get::<_,String>(1)?,"artist":r.get::<_,String>(2)?}))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(Value::Array(rows))
}
pub fn delete(lib: &Library, id: i64) -> Result<()> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute("DELETE FROM playlist_tracks WHERE playlist_id=?", [id])
        .map_err(err)?;
    tx.execute("DELETE FROM playlists WHERE id=?", [id])
        .map_err(err)?;
    tx.execute("DELETE FROM mix_playlists WHERE playlist_id=?", [id])
        .map_err(err)?;
    tx.execute("DELETE FROM smart_playlists WHERE playlist_id=?", [id])
        .map_err(err)?;
    bump(&tx)?;
    tx.commit().map_err(err)
}
/// Appends tracks that are not already present. Returns (added, already present).
pub fn add(lib: &Library, playlist: i64, ids: &[i64]) -> Result<(usize, usize)> {
    if ids.len() > MAX_ADD {
        return Err("Too many tracks to add at once".into());
    }
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    exists(&tx, playlist)?;
    super::smart::guard(&tx, playlist)?;
    let (added, present) = append(&tx, playlist, ids)?;
    if added > 0 {
        bump(&tx)?;
    }
    tx.commit().map_err(err)?;
    Ok((added, present))
}
/// Appends the live tracks among `ids` after the last position, skipping ones already
/// present. Returns (added, already present).
fn append(tx: &Connection, playlist: i64, ids: &[i64]) -> Result<(usize, usize)> {
    let mut next: i64 = tx
        .query_row(
            "SELECT coalesce(max(position),0) FROM playlist_tracks WHERE playlist_id=?",
            [playlist],
            |r| r.get(0),
        )
        .map_err(err)?;
    let (mut added, mut present) = (0, 0);
    let mut live = tx
        .prepare("SELECT EXISTS(SELECT 1 FROM library_tracks WHERE id=? AND removed=0)")
        .map_err(err)?;
    let mut insert = tx
        .prepare(
            "INSERT OR IGNORE INTO playlist_tracks(playlist_id,track_id,position) VALUES(?1,?2,?3)",
        )
        .map_err(err)?;
    for id in ids {
        if !live.query_row([id], |r| r.get::<_, bool>(0)).map_err(err)? {
            continue;
        }
        if insert
            .execute(params![playlist, id, next + 1])
            .map_err(err)?
            == 1
        {
            next += 1;
            added += 1;
        } else {
            present += 1;
        }
    }
    Ok((added, present))
}
/// A playlist name from an imported file's name: control characters dropped, trimmed and
/// shortened so a " (999)" suffix still fits; "Imported playlist" when nothing is left.
fn file_name(stem: &str) -> String {
    let name: String = stem.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(MAX_NAME - 6).collect();
    match name.trim() {
        "" => "Imported playlist".into(),
        name => name.into(),
    }
}
/// Creates a playlist from an M3U/M3U8 file, in the file's order, named after the file
/// ("Name (2)" and so on when taken). Entries that match no library track, or more than one,
/// are skipped and counted in the result. Music files and the playlist file stay untouched.
pub fn import(lib: &Library, path: &Path) -> Result<Value> {
    let found = collection::read_m3u(lib, path)?;
    if found.ids.is_empty() {
        return Err("None of this playlist's tracks were found in your library".into());
    }
    let base = file_name(&path.file_stem().unwrap_or_default().to_string_lossy());
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut name = None;
    for n in 1..1000 {
        let candidate = if n == 1 {
            base.clone()
        } else {
            format!("{base} ({n})")
        };
        let taken: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM playlists WHERE name=? COLLATE NOCASE)",
                [&candidate],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !taken {
            name = Some(candidate);
            break;
        }
    }
    let name = name.ok_or("Too many playlists already have this name")?;
    tx.execute(
        "INSERT INTO playlists(name,created) VALUES(?1,strftime('%s','now'))",
        [&name],
    )
    .map_err(err)?;
    let playlist = tx.last_insert_rowid();
    let (added, _) = append(&tx, playlist, &found.ids)?;
    if added == 0 {
        // Every match left the library since it was read; keep nothing.
        return Err("None of this playlist's tracks were found in your library".into());
    }
    bump(&tx)?;
    tx.commit().map_err(err)?;
    let mut result = found.summary;
    result["playlist"] = json!(playlist);
    result["name"] = json!(name);
    result["added"] = json!(added);
    Ok(result)
}
/// Moves one track so it sits just before `before`, or last when `before` is None.
pub fn move_track(lib: &Library, playlist: i64, id: i64, before: Option<i64>) -> Result<()> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    super::smart::guard(&tx, playlist)?;
    let mut order: Vec<i64> = tx
        .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
        .map_err(err)?
        .query_map([playlist], |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    let from = order
        .iter()
        .position(|t| *t == id)
        .ok_or("That track is no longer in the playlist")?;
    order.remove(from);
    let to = match before {
        Some(target) => order
            .iter()
            .position(|t| *t == target)
            .ok_or("The drop target is no longer in the playlist")?,
        None => order.len(),
    };
    order.insert(to, id);
    {
        let mut set = tx
            .prepare("UPDATE playlist_tracks SET position=?1 WHERE playlist_id=?2 AND track_id=?3")
            .map_err(err)?;
        for (n, track) in order.iter().enumerate() {
            set.execute(params![n as i64 + 1, playlist, track])
                .map_err(err)?;
        }
    }
    bump(&tx)?;
    tx.commit().map_err(err)
}
pub fn export(lib: &Library, playlist: i64, path: &Path) -> Result<Value> {
    exists(&*lib.connect()?, playlist)?;
    collection::export_m3u(
        lib,
        path,
        "SELECT t.artist,t.title,t.duration,r.path,t.relative FROM playlist_tracks pt JOIN library_tracks t ON t.id=pt.track_id JOIN roots r ON r.id=t.root_id WHERE pt.playlist_id=?1 AND t.removed=0 ORDER BY pt.position",
        [playlist],
        "This playlist has no tracks to export",
    )
}
/// The playlists that already hold a track, for the ticks in its "Add to playlist" menu.
pub fn holding(lib: &Library, id: i64) -> Result<Value> {
    let db = lib.connect()?;
    let ids = db
        .prepare("SELECT playlist_id FROM playlist_tracks WHERE track_id=?")
        .map_err(err)?
        .query_map([id], |r| r.get::<_, i64>(0))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(json!(ids))
}
pub fn remove(lib: &Library, playlist: i64, id: i64) -> Result<()> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    super::smart::guard(&tx, playlist)?;
    tx.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id=?1 AND track_id=?2",
        params![playlist, id],
    )
    .map_err(err)?;
    bump(&tx)?;
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_validated_and_unique() {
        assert!(clean("  ").is_err());
        assert!(clean(&"x".repeat(81)).is_err());
        assert_eq!(clean("  Road trip ").unwrap(), "Road trip");
    }
    #[test]
    fn playlists_keep_order_and_skip_duplicates() {
        let dir =
            std::env::temp_dir().join(format!("selecta-playlist-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = Library::new(&dir).unwrap();
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f')",
            [],
        )
        .unwrap();
        for id in 1..=3 {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed) VALUES(?1,1,1,?2,?2,'',0,'','','t','a','b','a','g','wav','ok','k','','t','a','b','g','t',1,?3)", params![id, format!("{id}.wav"), i64::from(id == 3)]).unwrap();
        }
        let first = create(&lib, "Mix").unwrap();
        assert!(create(&lib, "mix").is_err());
        assert_eq!(add(&lib, first, &[2, 1, 2, 3, 99]).unwrap(), (2, 1));
        assert_eq!(add(&lib, first, &[1]).unwrap(), (0, 1));
        let listed = list(&lib).unwrap();
        assert_eq!(listed[0]["count"], 2);
        assert_eq!(listed[0]["covers"], json!([]));
        db.execute(
            "UPDATE library_tracks SET art_key=CASE id WHEN 1 THEN 'a1' ELSE 'a2' END,duration=60.5",
            [],
        )
        .unwrap();
        // Distinct covers in playlist order (track 2 comes first); removed track 3 is skipped.
        let listed = list(&lib).unwrap();
        assert_eq!(listed[0]["covers"], json!(["a2", "a1"]));
        let choices = |playlist, ids: &[i64]| -> Vec<Value> {
            let found = cover_choices(&lib, playlist, ids).unwrap();
            let all = found.as_array().unwrap();
            all.iter().map(|c| c["key"].clone()).collect()
        };
        assert_eq!(choices(Some(first), &[]), ["a2", "a1"]);
        assert_eq!(choices(None, &[1, 3, 2, 1]), ["a1", "a2"]);
        // Total length counts only tracks still in the library (removed track 3 is skipped).
        assert_eq!(listed[0]["seconds"], json!(121.0));
        let ordered: Vec<i64> = db
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
            .unwrap()
            .query_map([first], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(ordered, vec![2, 1]);
        add(&lib, first, &[3]).unwrap_or_default();
        move_track(&lib, first, 1, None).unwrap();
        move_track(&lib, first, 1, Some(2)).unwrap();
        let moved: Vec<i64> = db
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
            .unwrap()
            .query_map([first], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(moved, vec![1, 2]);
        remove(&lib, first, 2).unwrap();
        rename(&lib, first, "Drive").unwrap();
        delete(&lib, first).unwrap();
        assert_eq!(list(&lib).unwrap().as_array().unwrap().len(), 0);
    }
    #[test]
    fn a_look_stays_until_reset_and_goes_with_its_playlist() {
        let dir =
            std::env::temp_dir().join(format!("selecta-playlist-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = Library::new(&dir).unwrap();
        let picture = |shade: u8, format| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_pixel(64, 48, image::Rgb([shade, 40, 90]))
                .write_to(&mut out, format)
                .unwrap();
            cover_image(&lib, &out.into_inner()).unwrap()
        };
        // Every format the picker offers.
        use image::ImageFormat::{Bmp, Gif, Jpeg, Png, WebP};
        let keys = [(10, Png), (40, Jpeg), (80, WebP), (120, Gif), (160, Bmp)]
            .map(|(shade, format)| picture(shade, format));
        assert!(cover_image(&lib, b"not an image").is_err());
        assert!(cover_image(&lib, b"").is_err());

        let id = create(&lib, "Drive").unwrap();
        let look = || list(&lib).unwrap()[0]["look"].clone();
        assert_eq!(look(), Value::Null);
        assert_eq!(list(&lib).unwrap()[0]["recipe"], Value::Null);
        let own = Look {
            image: Some(keys[0].clone()),
            ..Look::default()
        };
        set_look(&lib, id, &own).unwrap();
        assert_eq!(look(), serde_json::to_value(&own).unwrap());
        let styled = Look {
            style: Some("grid".into()),
            lead: Some(keys[1].clone()),
            image: None,
        };
        set_look(&lib, id, &styled).unwrap();
        assert_eq!(look(), serde_json::to_value(&styled).unwrap());
        // A refused look leaves the saved one alone.
        for (style, image) in [
            (Some("spiral".to_owned()), None),
            (None, Some("../x".to_owned())),
            (None, Some("0".repeat(64))),
        ] {
            let bad = Look {
                style,
                image,
                lead: None,
            };
            assert!(set_look(&lib, id, &bad).is_err());
        }
        assert_eq!(look(), serde_json::to_value(&styled).unwrap());
        set_look(&lib, id, &Look::default()).unwrap();
        assert_eq!(look(), Value::Null);
        assert!(set_look(&lib, id + 1, &own).is_err());

        set_look(&lib, id, &own).unwrap();
        delete(&lib, id).unwrap();
        let left: i64 = lib
            .connect()
            .unwrap()
            .query_row("SELECT count(*) FROM playlist_looks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn imported_file_names_are_cleaned() {
        assert_eq!(file_name("  Road\ttrip  "), "Roadtrip");
        assert_eq!(file_name(" \u{7} "), "Imported playlist");
        assert_eq!(file_name(&"x".repeat(200)).chars().count(), MAX_NAME - 6);
    }
    #[test]
    fn import_keeps_file_order_and_counts_what_it_skips() {
        let dir =
            std::env::temp_dir().join(format!("selecta-playlist-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = Library::new(&dir).unwrap();
        let root = dir.join("music");
        let root_text = root.to_string_lossy().into_owned();
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,?1,?1,'m','ok')",
            [&root_text],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f')",
            [],
        )
        .unwrap();
        // 1.wav exists in two folders, so a bare "1.wav" is ambiguous.
        for (id, relative) in [(1, "a/1.wav"), (2, "a/2.wav"), (3, "b/1.wav")] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed) VALUES(?1,1,1,?2,?2,'',0,'','','t','a','b','a','g','wav','ok','k','','t','a','b','g','t',1,0)", params![id, relative]).unwrap();
        }
        let file = dir.join("Road trip.m3u8");
        std::fs::write(
            &file,
            format!(
                "\u{feff}#EXTM3U\n#EXTINF:60,a - two\n{root_text}\\a\\2.wav\n..\\elsewhere\\a\\1.wav\n{root_text}\\a\\2.wav\nhttps://example.com/x.mp3\nother\\1.wav\nmissing.flac\n"
            ),
        )
        .unwrap();
        create(&lib, "road trip").unwrap();
        let result = import(&lib, &file).unwrap();
        assert_eq!(result["name"], "Road trip (2)");
        assert_eq!(result["added"], 2);
        assert_eq!(result["entries"], 6);
        assert_eq!(result["duplicates"], 1);
        assert_eq!(result["remote"], 1);
        assert_eq!(result["ambiguous"], 1);
        assert_eq!(result["unmatched"], 1);
        let id = result["playlist"].as_i64().unwrap();
        let ordered: Vec<i64> = db
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
            .unwrap()
            .query_map([id], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(ordered, vec![2, 1]);
        // A file with nothing in the library creates no playlist.
        let empty = dir.join("Nothing here.m3u");
        std::fs::write(&empty, "missing.flac\n").unwrap();
        assert!(import(&lib, &empty).is_err());
        assert_eq!(list(&lib).unwrap().as_array().unwrap().len(), 2);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
