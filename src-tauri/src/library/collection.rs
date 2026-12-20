//! Collection preferences and likes are database-only. Music files remain read-only.
use super::*;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
};

#[derive(Default)]
pub struct LikePlans {
    next: u64,
    plans: HashMap<u64, LikePlan>,
}
struct LikePlan {
    revision: i64,
    ids: Vec<i64>,
    summary: Value,
}
fn revision(db: &Connection) -> Result<i64> {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='revision'",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}
fn bump(db: &Connection) -> Result<()> {
    db.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    Ok(())
}
pub fn info(lib: &Library) -> Result<Value> {
    let db = lib.connect()?;
    let (tracks, liked): (i64, i64) = db
        .query_row(
            "SELECT count(*),coalesce(sum(favorite),0) FROM library_tracks WHERE removed=0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let strict: bool = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='strict_album_grouping'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let save_artwork: bool = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='save_artwork_to_folders'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let replace_artwork: bool = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='replace_folder_artwork'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let write_tags = super::tagwrite::enabled(&db)?;
    let online_lyrics = super::lyrics::online_enabled(&db)?;
    let popular_tracks = super::popularity::enabled(&db)?;
    let varied:i64=db.query_row("SELECT count(*) FROM (SELECT album_key FROM library_tracks WHERE removed=0 GROUP BY album_key HAVING count(DISTINCT lower(trim(album_artist)))>1)",[],|r|r.get(0)).map_err(err)?;
    Ok(
        json!({"tracks":tracks,"liked":liked,"strictGrouping":strict,"saveArtwork":save_artwork,"replaceArtwork":replace_artwork,"writeTags":write_tags,"onlineLyrics":online_lyrics,"popularTracks":popular_tracks,"mixedArtistAlbums":varied}),
    )
}
/// Availability for one bounded page of genre controls, independent of browsing filters.
pub fn genre_likes(lib: &Library, genres: Vec<String>) -> Result<Value> {
    if genres.len() > 50 || genres.iter().any(|genre| genre.chars().count() > 1024) {
        return Err("Invalid bounded genre likes request".into());
    }
    let db = lib.connect()?;
    db.execute_batch("BEGIN").map_err(err)?;
    let total: i64 = db
        .query_row(
            "SELECT count(*) FROM library_tracks WHERE removed=0 AND favorite=1",
            [],
            |row| row.get(0),
        )
        .map_err(err)?;
    let mut query = db.prepare("SELECT EXISTS(SELECT 1 FROM library_tracks WHERE removed=0 AND favorite=1 AND genre_sort=?)").map_err(err)?;
    let mut available = Vec::new();
    for genre in genres {
        if query
            .query_row([fold(&genre)], |row| row.get::<_, bool>(0))
            .map_err(err)?
        {
            available.push(genre);
        }
    }
    Ok(json!({"total":total,"genres":available}))
}
pub fn save_artwork(lib: &Library, enabled: bool) -> Result<Value> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='save_artwork_to_folders'",
            [enabled],
        )
        .map_err(err)?;
    info(lib)
}
pub fn replace_artwork(lib: &Library, enabled: bool) -> Result<Value> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='replace_folder_artwork'",
            [enabled],
        )
        .map_err(err)?;
    info(lib)
}
pub fn write_tags(lib: &Library, enabled: bool) -> Result<Value> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='write_tags_to_files'",
            [enabled],
        )
        .map_err(err)?;
    info(lib)
}
pub fn online_lyrics(lib: &Library, enabled: bool) -> Result<Value> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='online_lyrics'",
            [enabled],
        )
        .map_err(err)?;
    info(lib)
}
pub fn popular_tracks(lib: &Library, enabled: bool) -> Result<Value> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='popular_tracks'",
            [enabled],
        )
        .map_err(err)?;
    info(lib)
}
pub fn grouping(lib: &Library, strict: bool) -> Result<Value> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute(
        "UPDATE library_meta SET value=? WHERE key='strict_album_grouping'",
        [strict],
    )
    .map_err(err)?;
    bump(&tx)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)?;
    info(lib)
}
pub fn like(lib: &Library, id: i64, liked: bool) -> Result<Value> {
    set_personal(
        lib,
        id,
        personal::Edits {
            favorite: liked,
            ..Default::default()
        },
        "favorite",
        json!(liked),
    )
}
/// Sets a track's rating, 0 (unrated) to 5 stars, the same way Track Details would.
pub fn rate(lib: &Library, id: i64, rating: u8) -> Result<Value> {
    if rating > 5 {
        return Err("Rating must be 0 to 5 stars".into());
    }
    set_personal(
        lib,
        id,
        personal::Edits {
            rating,
            ..Default::default()
        },
        "rating",
        json!(rating),
    )
}
/// Writes one personal field to the track's annotation (creating it from `default` when the
/// track has none) and to its library row, then returns the updated track.
fn set_personal(
    lib: &Library,
    id: i64,
    default: personal::Edits,
    field: &'static str,
    value: Value,
) -> Result<Value> {
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM library_tracks WHERE id=? AND removed=0)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        return Err("Track is no longer indexed".into());
    }
    let default = serde_json::to_string(&default).map_err(err)?;
    // `field` is one of the fixed column names above, never user input.
    tx.execute(&format!("INSERT INTO annotations(track_id,json) VALUES(?1,?2) ON CONFLICT(track_id) DO UPDATE SET json=json_set(annotations.json,'$.{field}',json(?3))"),params![id,default,value.to_string()]).map_err(err)?;
    let column = match value {
        Value::Bool(b) => rusqlite::types::Value::Integer(b.into()),
        Value::Number(n) => rusqlite::types::Value::Integer(n.as_i64().unwrap_or(0)),
        _ => return Err("Unsupported personal value".into()),
    };
    tx.execute(
        &format!("UPDATE library_tracks SET {field}=? WHERE id=?"),
        params![column, id],
    )
    .map_err(err)?;
    bump(&tx)?;
    let rev = revision(&tx)?;
    tx.commit().map_err(err)?;
    Ok(json!({"track":query::track(lib,id)?,"revision":rev}))
}
/// Liked tracks newest like first. Tracks liked before like times were kept have `at` 0 and
/// come last. `before` is the previous page's last (at, id).
pub fn recent_likes(lib: &Library, before: Option<(i64, i64)>, limit: i64) -> Result<Value> {
    let limit = limit.clamp(1, 200);
    let db = lib.connect()?;
    let (at, id) = before.unwrap_or((i64::MAX, i64::MAX));
    let rows = db
        .prepare(
            "SELECT id,liked_at,title,artist,album,art_key,album_key,album_artist FROM library_tracks
             WHERE removed=0 AND favorite=1 AND (liked_at<?1 OR (liked_at=?1 AND id<?2))
             ORDER BY liked_at DESC,id DESC LIMIT ?3",
        )
        .map_err(err)?
        .query_map(params![at, id, limit + 1], |r| {
            Ok(json!({"id":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"title":r.get::<_,String>(2)?,
                "artist":r.get::<_,String>(3)?,"album":r.get::<_,String>(4)?,
                "artKey":r.get::<_,Option<String>>(5)?,"albumKey":r.get::<_,String>(6)?,"albumArtist":r.get::<_,String>(7)?}))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let more = rows.len() as i64 > limit;
    let tracks: Vec<_> = rows.into_iter().take(limit as usize).collect();
    let total: i64 = db
        .query_row(
            "SELECT count(*) FROM library_tracks WHERE removed=0 AND favorite=1",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    Ok(json!({"tracks":tracks,"more":more,"total":total}))
}
fn path_text(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"');
    let path = if raw.to_ascii_lowercase().starts_with("file:") {
        tauri::Url::parse(raw)
            .ok()?
            .to_file_path()
            .ok()?
            .to_string_lossy()
            .into_owned()
    } else {
        if raw.contains("://") {
            return None;
        }
        raw.to_owned()
    };
    Some(path_key(path.trim_start_matches("\\\\?\\")).replace('\\', "/"))
}
/// What an M3U calls a track.
fn m3u_label(artist: &str, title: &str) -> String {
    let label = if artist.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{artist} - {title}")
    };
    label.replace(['\r', '\n'], " ").trim().to_owned()
}
fn add_index(index: &mut HashMap<String, Option<i64>>, key: String, id: i64) {
    index
        .entry(key)
        .and_modify(|value| {
            if *value != Some(id) {
                *value = None;
            }
        })
        .or_insert(Some(id));
}
fn decode(bytes: Vec<u8>) -> Result<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        if !(bytes.len() - 2).is_multiple_of(2) {
            return Err("Incomplete UTF-16 playlist".into());
        }
        let words = bytes[2..].as_chunks::<2>().0.iter().map(|v| {
            if little {
                u16::from_le_bytes([v[0], v[1]])
            } else {
                u16::from_be_bytes([v[0], v[1]])
            }
        });
        char::decode_utf16(words)
            .collect::<std::result::Result<String, _>>()
            .map_err(err)
    } else {
        String::from_utf8(bytes)
            .map(|s| s.trim_start_matches('\u{feff}').to_owned())
            .map_err(|_| "Export the playlist as UTF-8 M3U8 (or Unicode M3U) and try again".into())
    }
}
/// Writes every liked, still-indexed track as an M3U8 playlist (absolute paths,
/// UTF-8). Only the file the user chose in the save dialog is created; the
/// result imports back through `LikePlans::prepare`.
pub fn export_likes(lib: &Library, path: &Path) -> Result<Value> {
    export_m3u(lib,path,"SELECT t.artist,t.title,t.duration,r.path,t.relative FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.removed=0 AND t.favorite=1 ORDER BY t.artist_sort,t.album_sort,t.disc,t.track,t.id",[],"No liked tracks to export")
}
/// Writes an M3U8 of absolute paths. `sql` selects (artist,title,duration,root,relative) in playlist order.
pub fn export_m3u(
    lib: &Library,
    path: &Path,
    sql: &str,
    params: impl rusqlite::Params,
    empty: &str,
) -> Result<Value> {
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("m3u") || v.eq_ignore_ascii_case("m3u8"))
    {
        return Err("Save the playlist as .m3u8 or .m3u".into());
    }
    let db = lib.connect()?;
    let mut stmt = db.prepare(sql).map_err(err)?;
    let rows = stmt
        .query_map(params, |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(err)?;
    let mut out = String::from("#EXTM3U\n");
    let mut count = 0u64;
    for row in rows {
        let (artist, title, duration, root, relative) = row.map_err(err)?;
        let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
        let full =
            format!("{}\\{}", root.trim_end_matches(['\\', '/']), relative).replace('/', "\\");
        let label = m3u_label(&artist, &title);
        out.push_str(&format!(
            "#EXTINF:{},{}\n{}\n",
            duration.round() as i64,
            label,
            full
        ));
        count += 1;
    }
    drop(stmt);
    if count == 0 {
        return Err(empty.into());
    }
    crate::profile::reject_reparse(path)?;
    std::fs::write(path, out).map_err(err)?;
    Ok(json!({"count":count,"name":path.file_name().unwrap_or_default().to_string_lossy()}))
}
/// What an M3U/M3U8 file matched in the library.
pub(super) struct M3uMatch {
    /// Library revision the matches were read at.
    pub revision: i64,
    /// Matched track ids in file order, each once.
    pub ids: Vec<i64>,
    /// File name and counts (entries, matched, unmatched, ambiguous, duplicates, remote) with up to 20 examples.
    pub summary: Value,
}
/// Reads an M3U/M3U8 playlist (UTF-8 or UTF-16, at most 8 MiB and 100,000 entries) and matches
/// each entry to an indexed track: by full path, then relative to the playlist, then by the
/// last folders of the path, then by file name. A key that fits more than one track is ambiguous
/// and skipped; web addresses are counted as remote.
pub(super) fn read_m3u(lib: &Library, path: &Path) -> Result<M3uMatch> {
    M3uIndex::read(lib)?.find(path)
}
/// Where every indexed track can be found by a playlist entry. Reading several playlists needs it once.
pub(super) struct M3uIndex {
    revision: i64,
    exact: HashMap<String, Option<i64>>,
    suffix: HashMap<String, Option<i64>>,
    names: HashMap<String, Option<i64>>,
    /// By file name and "Artist - Title": the tracks of a CUE sheet share one file.
    labels: HashMap<(String, String), Option<i64>>,
}
impl M3uIndex {
    pub fn read(lib: &Library) -> Result<Self> {
        let db = lib.connect()?;
        // One read snapshot for the revision and the index; rolled back when dropped.
        let tx = db.unchecked_transaction().map_err(err)?;
        let revision = revision(&tx)?;
        let mut exact = HashMap::new();
        let mut suffix = HashMap::new();
        let mut names = HashMap::new();
        let mut labels = HashMap::new();
        let mut stmt = tx
            .prepare("SELECT t.id,r.path,t.relative,t.artist,t.title FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.removed=0")
            .map_err(err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    m3u_label(&r.get::<_, String>(3)?, &r.get::<_, String>(4)?),
                ))
            })
            .map_err(err)?;
        for row in rows {
            let (id, root, relative, label) = row.map_err(err)?;
            let full = path_text(&format!("{root}/{relative}")).ok_or("Invalid indexed path")?;
            add_index(&mut exact, full, id);
            let relative = path_text(&relative).ok_or("Invalid relative path")?;
            let parts: Vec<_> = relative.split('/').filter(|p| !p.is_empty()).collect();
            for start in parts.len().saturating_sub(5)..parts.len().saturating_sub(1) {
                add_index(&mut suffix, parts[start..].join("/"), id);
            }
            if let Some(name) = parts.last() {
                add_index(&mut names, (*name).into(), id);
                labels
                    .entry(((*name).to_owned(), label.to_lowercase()))
                    .and_modify(|value| *value = None)
                    .or_insert(Some(id));
            }
        }
        drop(stmt);
        drop(tx);
        Ok(Self {
            revision,
            exact,
            suffix,
            names,
            labels,
        })
    }
    pub fn find(&self, path: &Path) -> Result<M3uMatch> {
        if !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("m3u") || v.eq_ignore_ascii_case("m3u8"))
        {
            return Err("Choose an M3U or M3U8 playlist".into());
        }
        crate::profile::reject_reparse(path)?;
        let file = std::fs::File::open(path).map_err(err)?;
        if file.metadata().map_err(err)?.len() > 8 * 1024 * 1024 {
            return Err("Playlist exceeds 8 MiB".into());
        }
        let mut bytes = Vec::new();
        file.take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err("Playlist exceeds 8 MiB".into());
        }
        let content = decode(bytes)?;
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        let (mut entries, mut unmatched, mut ambiguous, mut duplicates, mut remote) =
            (0, 0, 0, 0, 0);
        let mut examples = Vec::new();
        let mut label = None;
        for raw in content.lines() {
            let raw = raw.trim();
            if let Some(info) = raw.strip_prefix("#EXTINF:") {
                label = info.split_once(',').map(|(_, text)| text.trim());
            }
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            // The label belongs to this entry alone.
            let label = label.take().filter(|l| !l.is_empty());
            entries += 1;
            if entries > 100_000 || raw.len() > 32768 {
                return Err("Playlist exceeds 100,000 entries or a path is too long".into());
            }
            let Some(key) = path_text(raw) else {
                remote += 1;
                if examples.len() < 20 {
                    examples.push(json!({"file":raw,"label":label,"status":"remote"}));
                }
                continue;
            };
            let based = path.parent().unwrap_or(Path::new("")).join(raw);
            let absolute = path_text(&based.to_string_lossy());
            let mut found = self
                .exact
                .get(&key)
                .copied()
                .or_else(|| absolute.as_ref().and_then(|s| self.exact.get(s).copied()));
            let parts: Vec<_> = key
                .split('/')
                .filter(|p| !p.is_empty() && *p != ".")
                .collect();
            if found.is_none() {
                for start in parts.len().saturating_sub(5)..parts.len().saturating_sub(1) {
                    if let Some(value) = self.suffix.get(&parts[start..].join("/")) {
                        found = Some(*value);
                        break;
                    }
                }
            }
            if found.is_none() {
                found = parts.last().and_then(|name| self.names.get(*name).copied());
            }
            // Several tracks fit: the label says which.
            if let (Some(None), Some(name), Some(label)) = (found, parts.last(), label) {
                found = self
                    .labels
                    .get(&((*name).to_owned(), label.to_lowercase()))
                    .copied()
                    .or(found);
            }
            match found {
                Some(Some(id)) => {
                    if seen.insert(id) {
                        ids.push(id);
                    } else {
                        duplicates += 1;
                    }
                }
                Some(None) => {
                    ambiguous += 1;
                    if examples.len() < 20 {
                        examples
                            .push(json!({"file":parts.last(),"label":label,"status":"ambiguous"}));
                    }
                }
                None => {
                    unmatched += 1;
                    if examples.len() < 20 {
                        examples
                            .push(json!({"file":parts.last(),"label":label,"status":"unmatched"}));
                    }
                }
            }
        }
        let summary = json!({"name":path.file_name().unwrap_or_default().to_string_lossy(),"entries":entries,"matched":ids.len(),"unmatched":unmatched,"ambiguous":ambiguous,"duplicates":duplicates,"remote":remote,"examples":examples});
        Ok(M3uMatch {
            revision: self.revision,
            ids,
            summary,
        })
    }
}
impl LikePlans {
    pub fn prepare(&mut self, lib: &Library, path: &Path) -> Result<Value> {
        let found = read_m3u(lib, path)?;
        self.next += 1;
        let id = self.next;
        let mut summary = found.summary;
        summary["id"] = json!(id);
        if self.plans.len() >= 8 {
            self.plans.clear();
        }
        self.plans.insert(
            id,
            LikePlan {
                revision: found.revision,
                ids: found.ids,
                summary: summary.clone(),
            },
        );
        Ok(summary)
    }
    pub fn apply(&mut self, lib: &Library, id: u64, replace: bool) -> Result<Value> {
        let plan = self.plans.get(&id).ok_or("Review the playlist again")?;
        let mut db = lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        if revision(&tx)? != plan.revision {
            return Err("Library or likes changed; review the playlist again".into());
        }
        if plan.ids.is_empty() {
            return Err("No unambiguous library matches; existing likes were kept".into());
        }
        tx.execute_batch("CREATE TEMP TABLE chosen_likes(id INTEGER PRIMARY KEY)")
            .map_err(err)?;
        {
            let mut stmt = tx
                .prepare("INSERT INTO chosen_likes VALUES(?)")
                .map_err(err)?;
            for id in &plan.ids {
                stmt.execute([id]).map_err(err)?;
            }
        }
        if replace {
            tx.execute("UPDATE annotations SET json=json_set(json,'$.favorite',json('false')) WHERE track_id IN(SELECT id FROM library_tracks WHERE removed=0 AND favorite=1)",[]).map_err(err)?;
            tx.execute(
                "UPDATE library_tracks SET favorite=0 WHERE removed=0 AND favorite=1",
                [],
            )
            .map_err(err)?;
        }
        let default = serde_json::to_string(&personal::Edits {
            favorite: true,
            ..Default::default()
        })
        .map_err(err)?;
        tx.execute("INSERT INTO annotations(track_id,json) SELECT id,?1 FROM chosen_likes WHERE true ON CONFLICT(track_id) DO UPDATE SET json=json_set(annotations.json,'$.favorite',json('true'))",[default]).map_err(err)?;
        tx.execute(
            "UPDATE library_tracks SET favorite=1 WHERE id IN(SELECT id FROM chosen_likes)",
            [],
        )
        .map_err(err)?;
        bump(&tx)?;
        // TEMP tables outlive the transaction on a pooled connection.
        tx.execute_batch("DROP TABLE temp.chosen_likes")
            .map_err(err)?;
        tx.commit().map_err(err)?;
        let summary = plan.summary.clone();
        self.plans.remove(&id);
        Ok(json!({"matched":summary["matched"],"replaced":replace,"library":info(lib)?}))
    }
}
