//! Virtual edits live in SQLite. This module never opens a music file for writing; `tagwrite` does that afterwards when the user's setting allows.
use super::*;
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::ItemKey,
};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edits {
    pub favorite: bool,
    pub rating: u8,
    pub tags: Vec<String>,
    pub notes: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub track: query::Track,
    pub edits: Edits,
    pub source: Value,
    pub technical: Value,
    pub location: String,
    /// Summaries of the rip logs in the track's folder (`riplog::RipLog`), or [].
    pub rip_logs: Value,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlbumField<T> {
    pub value: Option<T>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AlbumPatch {
    pub album: Option<AlbumField<String>>,
    pub album_artist: Option<AlbumField<String>>,
    pub genre: Option<AlbumField<String>>,
    pub year: Option<AlbumField<u32>>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AlbumReview {
    members: String,
    album: String,
    album_artist: String,
    genre: String,
    year: String,
}

// Compare album membership and only the fields being saved. Global revisions
// include artwork, likes and unrelated albums; they are not editing conflicts.
pub(super) fn album_review(db: &Connection, key: &str) -> Result<AlbumReview> {
    use sha2::{Digest, Sha256};
    let mut hashes: [Sha256; 5] = std::array::from_fn(|_| Sha256::new());
    let mut stmt = db.prepare("SELECT id,album,album_artist,genre,year FROM library_tracks WHERE removed=0 AND album_key=? ORDER BY id").map_err(err)?;
    let mut rows = stmt.query([key]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        hashes[0].update(row.get::<_, i64>(0).map_err(err)?.to_le_bytes());
        for (column, hash) in hashes.iter_mut().enumerate().skip(1) {
            let value = if column == 4 {
                json!(row.get::<_, Option<u32>>(column).map_err(err)?)
            } else {
                json!(row.get::<_, String>(column).map_err(err)?)
            };
            let bytes = value.to_string();
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes.as_bytes());
        }
    }
    let [members, album, album_artist, genre, year] = hashes.map(|hash| {
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    });
    Ok(AlbumReview {
        members,
        album,
        album_artist,
        genre,
        year,
    })
}

/// A bounded summary of the complete album, independent of renderer filters/pages.
pub fn album_details(lib: &Library, key: &str) -> Result<Value> {
    let mut db = lib.connect()?;
    let tx = db.transaction().map_err(err)?;
    let revision: i64 = tx
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut result = json!({"revision":revision,"count":0,"fields":{}});
    for (field, column) in [
        ("album", "album"),
        ("albumArtist", "album_artist"),
        ("genre", "genre"),
        ("year", "year"),
    ] {
        // Column names are fixed above, never renderer input. JSON counts NULL as a value.
        let sql = format!("SELECT count(*),min({column}),count(DISTINCT json_quote({column})) FROM library_tracks WHERE removed=0 AND album_key=?");
        let (count, value, variants): (i64, Value, i64) = tx
            .query_row(&sql, [key], |r| {
                let value = if field == "year" {
                    json!(r.get::<_, Option<u32>>(1)?)
                } else {
                    json!(r.get::<_, Option<String>>(1)?)
                };
                Ok((r.get(0)?, value, r.get(2)?))
            })
            .map_err(err)?;
        if count == 0 {
            return Err("Album is no longer indexed. Reopen it from the library.".into());
        }
        result["count"] = json!(count);
        result["fields"][field] =
            json!({"value":if variants > 1 { Value::Null } else {value},"mixed":variants > 1});
    }
    result["review"] = json!(album_review(&tx, key)?);
    Ok(result)
}

pub(super) fn check_patch(patch: &AlbumPatch) -> Result<()> {
    if patch.album.is_none()
        && patch.album_artist.is_none()
        && patch.genre.is_none()
        && patch.year.is_none()
    {
        return Err("Choose at least one album field to change".into());
    }
    if [&patch.album, &patch.album_artist, &patch.genre]
        .iter()
        .any(|field| {
            field
                .as_ref()
                .and_then(|f| f.value.as_ref())
                .is_some_and(|s| {
                    s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control)
                })
        })
        || patch
            .year
            .as_ref()
            .and_then(|f| f.value)
            .is_some_and(|n| n > 9999)
    {
        return Err("Album fields exceed their limits".into());
    }
    Ok(())
}

/// Applies an album patch as virtual edits to each track (caller commits and regroups).
pub(super) fn apply_patch(tx: &Connection, ids: &[i64], patch: &AlbumPatch) -> Result<()> {
    for id in ids {
        let mut e = edits(tx, *id)?;
        if let Some(field) = &patch.album {
            e.album.clone_from(&field.value);
        }
        if let Some(field) = &patch.album_artist {
            e.album_artist.clone_from(&field.value);
        }
        if let Some(field) = &patch.genre {
            e.genre.clone_from(&field.value);
        }
        if let Some(field) = &patch.year {
            e.year = field.value;
        }
        write_edits(tx, *id, &e)?;
    }
    Ok(())
}

/// True when the album's members and the fields `patch` touches are unchanged since `review`.
pub(super) fn review_matches(
    db: &Connection,
    key: &str,
    review: &AlbumReview,
    patch: &AlbumPatch,
) -> Result<bool> {
    let current = album_review(db, key)?;
    Ok(review.members == current.members
        && (patch.album.is_none() || review.album == current.album)
        && (patch.album_artist.is_none() || review.album_artist == current.album_artist)
        && (patch.genre.is_none() || review.genre == current.genre)
        && (patch.year.is_none() || review.year == current.year))
}

pub fn save_album(
    lib: &Library,
    key: &str,
    review: AlbumReview,
    patch: AlbumPatch,
) -> Result<Value> {
    check_patch(&patch)?;
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if !review_matches(&tx, key, &review, &patch)? {
        return Err("This album's tracks or selected metadata changed while you were editing. Reload metadata to review those changes; your draft is kept.".into());
    }
    let ids = tx
        .prepare("SELECT id FROM library_tracks WHERE removed=0 AND album_key=? ORDER BY id")
        .map_err(err)?
        .query_map([key], |r| r.get::<_, i64>(0))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    if ids.is_empty() {
        return Err("Album is no longer indexed".into());
    }
    apply_patch(&tx, &ids, &patch)?;
    tx.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)?;
    // `ids` lets the caller write the edits into the files; this function stays database-only.
    Ok(json!({"count":ids.len(),"ids":ids}))
}

pub(super) fn edits(db: &Connection, id: i64) -> Result<Edits> {
    db.query_row("SELECT json FROM annotations WHERE track_id=?", [id], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map_err(err)?
    .map(|s| serde_json::from_str(&s).map_err(err))
    .transpose()
    .map(|e| e.unwrap_or_default())
}
pub fn capture(db: &Connection, id: i64) -> Result<()> {
    let source: String=db.query_row("SELECT json_object('title',title,'artist',artist,'album',album,'albumArtist',album_artist,'genre',genre,'year',year,'track',track,'disc',disc,'albumKey',album_key) FROM library_tracks WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    db.execute("INSERT INTO source_metadata VALUES(?1,?2) ON CONFLICT(track_id) DO UPDATE SET json=excluded.json",params![id,source]).map_err(err)?;
    Ok(())
}
pub fn apply(db: &Connection, id: i64) -> Result<()> {
    let e = edits(db, id)?;
    let source: String = db
        .query_row(
            "SELECT json FROM source_metadata WHERE track_id=?",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    let s: Value = serde_json::from_str(&source).map_err(err)?;
    let value = |key: &str, v: &Option<String>| {
        v.clone()
            .unwrap_or_else(|| s[key].as_str().unwrap_or_default().to_owned())
    };
    let title = value("title", &e.title);
    let artist = value("artist", &e.artist);
    let album = value("album", &e.album);
    let aa = value("albumArtist", &e.album_artist);
    let genre = value("genre", &e.genre);
    let year = e.year.or_else(|| s["year"].as_u64().map(|n| n as u32));
    let track = e.track.unwrap_or(s["track"].as_u64().unwrap_or(0) as u32);
    let disc = e.disc.unwrap_or(s["disc"].as_u64().unwrap_or(0) as u32);
    // Preserve the physical edition/root tuple; replace only its virtual identity fields.
    let physical: String = db
        .query_row(
            "SELECT album_key FROM library_tracks WHERE id=?",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut key: Value = serde_json::from_str(&physical).map_err(err)?;
    key[2] = json!(fold(&aa));
    key[3] = json!(fold(&album));
    key[4] = json!(year);
    let (relative, classical): (String, String) = db
        .query_row(
            "SELECT relative,composer||' '||work||' '||movement||' '||conductor||' '||performer FROM library_tracks WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let search = fold(&format!(
        "{title} {artist} {album} {aa} {genre} {relative} {classical} {} {}",
        e.tags.join(" "),
        e.notes
    ));
    db.execute("UPDATE library_tracks SET title=?1,artist=?2,album=?3,album_artist=?4,genre=?5,year=?6,track=?7,disc=?8,title_sort=?9,artist_sort=?10,album_sort=?11,genre_sort=?12,album_key=?13,search_text=?14,favorite=?15,rating=?16 WHERE id=?17",params![title,artist,album,aa,genre,year,track,disc,fold(&title),fold(&artist),fold(&album),fold(&genre),key.to_string(),search,e.favorite,e.rating,id]).map_err(err)?;
    Ok(())
}
pub fn save(lib: &Library, id: i64, e: Edits) -> Result<query::Track> {
    if e.rating > 5
        || e.tags.len() > 32
        || e.tags
            .iter()
            .any(|s| s.len() > 128 || s.chars().any(char::is_control))
        || e.notes.len() > 8192
        || e.year.is_some_and(|n| n > 9999)
        || e.track.is_some_and(|n| n > 9999)
        || e.disc.is_some_and(|n| n > 9999)
        || [&e.title, &e.artist, &e.album, &e.album_artist, &e.genre]
            .iter()
            .any(|s| {
                s.as_ref().is_some_and(|s| {
                    s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control)
                })
            })
    {
        return Err("Personal fields exceed their limits".into());
    }
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let exists: i64 = tx
        .query_row(
            "SELECT count(*) FROM library_tracks WHERE id=? AND removed=0",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if exists != 1 {
        return Err("Track is no longer indexed".into());
    }
    write_edits(&tx, id, &e)?;
    tx.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)?;
    query::track(lib, id)
}
pub(super) fn write_edits(tx: &Connection, id: i64, e: &Edits) -> Result<()> {
    if !tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM source_metadata WHERE track_id=?)",
            [id],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        capture(tx, id)?;
    }
    tx.execute("INSERT INTO annotations VALUES(?1,?2) ON CONFLICT(track_id) DO UPDATE SET json=excluded.json",params![id,serde_json::to_string(&e).map_err(err)?]).map_err(err)?;
    apply(tx, id)
}
pub fn details(lib: &Library, id: i64) -> Result<Details> {
    let db = lib.connect()?;
    let track = query::track(lib, id)?;
    let e = edits(&db, id)?;
    let source: Option<String> = db
        .query_row(
            "SELECT json FROM source_metadata WHERE track_id=?",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let rip_logs: String = db
        .query_row(
            "SELECT coalesce((SELECT f.rip_json FROM folders f WHERE f.id=t.folder_id),'') FROM library_tracks t WHERE t.id=?",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    let file = query::playback_file(lib, id);
    let (location, technical) = match file {
        Ok(f) => {
            let location = display_path(&f.path);
            let parsed = (|| -> Result<Value> {
                let mut reader = f._file.try_clone().map_err(err)?;
                let extension = f
                    .path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if super::dsd::is_dsd(&extension) {
                    let d = super::dsd::probe(&mut reader)?;
                    return Ok(
                        json!({"format":d.label(),"sampleRate":d.rate,"channels":d.channels,"bitDepth":1,"audioBitrate":d.bitrate(),"duration":d.duration,"compressed":d.compressed,"bytes":reader.metadata().map_err(err)?.len()}),
                    );
                }
                let tagged = lofty::probe::Probe::new(&mut reader)
                    .guess_file_type()
                    .map_err(err)?
                    .read()
                    .map_err(err)?;
                let p = tagged.properties();
                let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
                Ok(
                    json!({"sampleRate":p.sample_rate(),"channels":p.channels(),"bitDepth":p.bit_depth(),"audioBitrate":p.audio_bitrate(),"duration":p.duration().as_secs_f64(),"bytes":reader.metadata().map_err(err)?.len(),"replayGainTrack":tag.and_then(|t|t.get_string(ItemKey::ReplayGainTrackGain)),"replayGainAlbum":tag.and_then(|t|t.get_string(ItemKey::ReplayGainAlbumGain))}),
                )
            })();
            (location, parsed.unwrap_or_else(|e| json!({"error":e})))
        }
        Err(e) => (
            format!("{} / {}", track.root_label, track.relative),
            json!({"error":e}),
        ),
    };
    Ok(Details {
        track,
        edits: e,
        source: source
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null),
        technical,
        location,
        rip_logs: serde_json::from_str(&rip_logs).unwrap_or_else(|_| json!([])),
    })
}
