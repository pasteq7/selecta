//! Indexed summaries, rebuilt atomically with scan results. Filtered views still use canonical rows.
use super::*;
pub fn rebuild(db: &Connection) -> Result<()> {
    regroup(db)?;
    db.execute_batch("DELETE FROM library_groups;
    INSERT INTO library_groups(view,root_scope,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort)
      SELECT 'albums',t.root_id,t.album_key,min(t.album),(CASE WHEN json_extract(t.album_key,'$[2]')='various artists' THEN 'Various artists' ELSE min(t.album_artist) END)||CASE WHEN min(t.edition)='' THEN '' ELSE ' · '||min(t.edition) END||' · '||min(r.label)||' / '||min(f.relative),count(*),min(t.year),min(t.art_key),min(t.album_sort),min(t.artist_sort),min(r.path)||'/'||min(f.relative)
      FROM library_tracks t JOIN roots r ON r.id=t.root_id JOIN folders f ON f.id=t.folder_id WHERE t.removed=0 GROUP BY t.album_key;
    INSERT INTO library_groups SELECT view,0,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort,album_count FROM library_groups WHERE view='albums' AND root_scope<>0;
    INSERT INTO library_groups(view,root_scope,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort,album_count)
      SELECT 'artists',t.root_id,t.artist_sort,min(t.artist),count(DISTINCT t.album_key)||' albums · 1 root',count(*),NULL,min(t.art_key),t.artist_sort,t.artist_sort,t.artist_sort,count(DISTINCT t.album_key)
      FROM library_tracks t WHERE t.removed=0 GROUP BY t.root_id,t.artist_sort;
    INSERT INTO library_groups(view,root_scope,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort,album_count)
      SELECT 'artists',0,group_key,min(label),sum(album_count)||' albums · '||count(*)||' roots',sum(amount),NULL,min(art_key),min(sort_key),min(artist_sort),min(path_sort),sum(album_count)
      FROM library_groups WHERE view='artists' AND root_scope<>0 GROUP BY group_key;
    INSERT INTO library_groups(view,root_scope,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort)
      SELECT 'folders',f.root_id,CAST(f.id AS TEXT),f.name,r.label||' · '||r.path||CASE WHEN f.relative='' THEN '' ELSE ' / '||f.relative END,count(t.id),NULL,coalesce(f.art_key,min(t.art_key)),r.path||'/'||f.path_key,'',r.path||'/'||f.path_key
      FROM folders f JOIN roots r ON r.id=f.root_id LEFT JOIN library_tracks t ON t.folder_id=f.id AND t.removed=0 WHERE f.removed=0 GROUP BY f.id;
    INSERT INTO library_groups SELECT view,0,group_key,label,detail,amount,year,art_key,sort_key,artist_sort,path_sort,album_count FROM library_groups WHERE view='folders' AND root_scope<>0;
    INSERT OR REPLACE INTO library_meta(key,value) SELECT 'summary_revision',value FROM library_meta WHERE key='revision';
    ").map_err(err)
}
pub fn ensure(db: &Connection) -> Result<()> {
    let version: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='album_grouping_version'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if version < 6 {
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        db.execute(
            "UPDATE library_meta SET value=value+1 WHERE key='revision'",
            [],
        )
        .map_err(err)?;
        rebuild(db)?;
        db.execute(
            "UPDATE library_meta SET value=6 WHERE key='album_grouping_version'",
            [],
        )
        .map_err(err)?;
        db.execute_batch("COMMIT").map_err(err)?;
    }
    let ready:bool=db.query_row("SELECT (SELECT value FROM library_meta WHERE key='summary_revision')=(SELECT value FROM library_meta WHERE key='revision')",[],|r|r.get(0)).map_err(err)?;
    if !ready {
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        rebuild(db)?;
        db.execute_batch("COMMIT").map_err(err)?;
    }
    Ok(())
}

fn identity(raw: &str) -> String {
    fold(&raw.split_whitespace().collect::<Vec<_>>().join(" "))
}
fn regroup(db: &Connection) -> Result<()> {
    use std::collections::HashMap;
    let strict: bool = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='strict_album_grouping'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut stmt=db.prepare("SELECT t.id,t.album_key,t.album_artist,t.album,t.year,t.edition,t.root_id,f.relative,t.artist,t.disc,json_extract(s.json,'$.disc'),json_extract(a.json,'$.disc') FROM library_tracks t JOIN folders f ON f.id=t.folder_id LEFT JOIN source_metadata s ON s.track_id=t.id LEFT JOIN annotations a ON a.track_id=t.id WHERE t.removed=0").map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<u32>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, u32>(9)?,
                r.get::<_, Option<u32>>(10)?,
                r.get::<_, Option<u32>>(11)?,
            ))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    // Artists present in each folder: a folder named after an artist is only dropped from the
    // key when every track in it belongs to that artist, so one folder never splits per track.
    let mut folder_artists = HashMap::<(i64, String), Vec<(String, String)>>::new();
    for row in &rows {
        folder_artists
            .entry((row.6, scan::edition_folder(&row.7)))
            .or_default()
            .push((identity(&row.8), identity(&row.2)));
    }
    let mut identities = HashMap::<String, Option<String>>::new();
    let mut editions = HashMap::<String, Option<String>>::new();
    let mut records = Vec::with_capacity(rows.len());
    for (
        id,
        old,
        artist,
        album,
        year,
        edition,
        root,
        folder,
        track_artist,
        indexed_disc,
        source_disc,
        edited_disc,
    ) in rows
    {
        let Ok(mut key) = serde_json::from_str::<serde_json::Value>(&old) else {
            continue;
        };
        if key.as_array().is_none_or(|a| a.len() != 6) {
            continue;
        }
        // Folder grouping uses the explicit physical part number. Keep the raw
        // tag in source_metadata, and always respect an explicit virtual edit.
        let disc = edited_disc.unwrap_or_else(|| {
            if strict {
                source_disc.unwrap_or(indexed_disc)
            } else {
                scan::folder_disc_number(&folder)
                    .or(source_disc)
                    .unwrap_or(indexed_disc)
            }
        });
        let title = scan::album_title(&album);
        let mut physical_folder = scan::edition_folder(&folder);
        let siblings = &folder_artists[&(root, physical_folder.clone())];
        // Some compilation layouts put each performer below the album directory.
        if let Some((parent, leaf)) = physical_folder.rsplit_once('/') {
            if identity(leaf) == identity(&track_artist)
                && parent
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| identity(name) == identity(title))
            {
                physical_folder = parent.to_owned();
            }
        }
        if !strict {
            // Artist/Album storage must not turn a compilation into one release
            // per performer. Preserve the other path components and edition tag.
            let parts: Vec<_> = physical_folder.split('/').collect();
            physical_folder = parts
                .iter()
                .enumerate()
                .filter(|(at, part)| {
                    *at + 1 == parts.len()
                        || !siblings
                            .iter()
                            .all(|(t, a)| identity(part) == *t || identity(part) == *a)
                })
                .map(|(_, part)| *part)
                .collect::<Vec<_>>()
                .join("/");
            if let Some(leaf) = physical_folder.rsplit('/').next() {
                let base = scan::album_title(leaf);
                if base != leaf && identity(base) == identity(title) {
                    physical_folder = format!(
                        "{}{}",
                        &physical_folder[..physical_folder.len() - leaf.len()],
                        base
                    );
                }
            }
        }
        key[0] = serde_json::json!(root);
        key[1] = serde_json::json!(path_key(&physical_folder));
        key[3] = serde_json::json!(identity(title));
        key[5] = serde_json::json!(identity(&edition));
        let artist = identity(&artist);
        // Box sets often tag each disc with its own catalog number; outside strict mode
        // one folder + title is one release, so conflicting catalog numbers are dropped.
        let physical = if strict {
            serde_json::json!([key[0], key[1], key[3], key[5]])
        } else {
            serde_json::json!([key[0], key[1], key[3]])
        }
        .to_string();
        let edition = identity(&edition);
        editions
            .entry(physical.clone())
            .and_modify(|value| {
                if value.as_deref() != Some(&edition) {
                    *value = None;
                }
            })
            .or_insert(Some(edition));
        identities
            .entry(physical.clone())
            .and_modify(|value| {
                if value.as_deref() != Some(&artist) {
                    *value = None;
                }
            })
            .or_insert(Some(artist.clone()));
        records.push((id, old, key, artist, year, physical, indexed_disc, disc));
    }
    let mut update = db
        .prepare("UPDATE library_tracks SET album_key=?,disc=? WHERE id=?")
        .map_err(err)?;
    for (id, old, mut key, artist, year, physical, indexed_disc, disc) in records {
        let canonical = if strict {
            artist
        } else {
            identities
                .get(&physical)
                .and_then(|v| v.clone())
                .unwrap_or_else(|| "various artists".into())
        };
        key[2] = serde_json::json!(canonical);
        if !strict {
            key[5] = serde_json::json!(editions
                .get(&physical)
                .and_then(|v| v.clone())
                .unwrap_or_default());
        }
        key[4] = serde_json::json!(if strict { year } else { None });
        let next = key.to_string();
        if next != old || disc != indexed_disc {
            update.execute(params![next, disc, id]).map_err(err)?;
        }
    }
    Ok(())
}
