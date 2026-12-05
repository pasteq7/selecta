//! Albums that look split: one folder indexed as several albums. Detection is read-only; the fix
//! is an ordinary virtual album edit (written into the files only when Tag edits is on).
use super::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Splits returned per page.
pub const PAGE: usize = 30;
/// Folders with more tracks than this are boxes, not one split album.
const MAX_TRACKS: usize = 400;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub album_key: String,
    pub tracks: usize,
    pub album: String,
    pub album_artist: String,
    pub year: Option<u32>,
    /// Cover shown for this part, as in the album grid.
    pub art_key: Option<String>,
    /// A few titles, so the user recognises which tracks went where.
    pub sample: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// Raw tag text ("" = none).
    pub value: String,
    pub count: usize,
    /// Non-ASCII characters with their code points, to expose look-alikes.
    pub codes: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// `album`, `albumArtist` or `year`. Most common value first.
    pub name: &'static str,
    pub choices: Vec<Choice>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    /// Stable identity of the folder, for hiding a false alarm.
    pub id: String,
    pub root_label: String,
    pub folder: String,
    pub tracks: usize,
    pub ids: Vec<i64>,
    pub parts: Vec<Part>,
    /// The fields whose differences keep the parts apart and that an edit can change.
    pub fields: Vec<Field>,
    /// Set when the only difference is one metadata cannot fix here (edition tag, strict mode).
    pub unfixable: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub splits: Vec<Split>,
    pub total: usize,
    pub offset: usize,
}

struct Row {
    id: i64,
    key: Vec<Value>,
    raw_key: String,
    album: String,
    album_artist: String,
    year: Option<u32>,
    title: String,
    art_key: Option<String>,
    root_label: String,
    relative: String,
}

fn codes(value: &str) -> String {
    let mut seen = HashSet::new();
    value
        .chars()
        .filter(|c| !c.is_ascii() && seen.insert(*c))
        .take(6)
        .map(|c| format!("{c} U+{:04X}", c as u32))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Title with punctuation, case and edition-like suffixes removed, for "same title" hints.
fn loose(album: &str) -> String {
    fold(naming::album_title(album))
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn candidates(db: &Connection) -> Result<Vec<Split>> {
    let mut stmt = db
        .prepare(
            "SELECT t.id,t.album_key,t.album,t.album_artist,t.year,t.title,t.art_key,r.label,f.relative
             FROM library_tracks t JOIN roots r ON r.id=t.root_id JOIN folders f ON f.id=t.folder_id
             WHERE t.removed=0 AND (json_extract(t.album_key,'$[0]'),json_extract(t.album_key,'$[1]')) IN (
               SELECT json_extract(album_key,'$[0]'),json_extract(album_key,'$[1]') FROM library_tracks
               WHERE removed=0 GROUP BY 1,2 HAVING count(DISTINCT album_key)>1)
             ORDER BY t.id",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            let raw_key: String = r.get(1)?;
            Ok(Row {
                id: r.get(0)?,
                key: serde_json::from_str(&raw_key).unwrap_or_default(),
                raw_key,
                album: r.get(2)?,
                album_artist: r.get(3)?,
                year: r.get(4)?,
                title: r.get(5)?,
                art_key: r.get(6)?,
                root_label: r.get(7)?,
                relative: r.get(8)?,
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;

    let mut folders: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for row in rows {
        if row.key.len() == 6 {
            let id = format!("{}|{}", row.key[0], row.key[1]);
            folders.entry(id).or_default().push(row);
        }
    }

    let mut out = Vec::new();
    for (id, rows) in folders {
        if rows.len() > MAX_TRACKS {
            continue;
        }
        let mut parts: Vec<(&str, Vec<&Row>)> = Vec::new();
        {
            let mut at: HashMap<&str, usize> = HashMap::new();
            for row in &rows {
                let i = *at.entry(&row.raw_key).or_insert_with(|| {
                    parts.push((&row.raw_key, Vec::new()));
                    parts.len() - 1
                });
                parts[i].1.push(row);
            }
        }
        parts.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
        let largest = parts[0].1.len();
        let same_title = (0..parts.len()).any(|i| {
            (i + 1..parts.len()).any(|j| loose(&parts[i].1[0].album) == loose(&parts[j].1[0].album))
        });
        // A folder of unrelated singles is not one album that came apart.
        if largest * 2 < rows.len() && !same_title {
            continue;
        }
        // Indices of the album key that differ between parts: artist, title, year, edition.
        let differs = |i: usize| parts.iter().any(|p| p.1[0].key[i] != parts[0].1[0].key[i]);
        let mut fields = Vec::new();
        for (name, index) in [("album", 3), ("albumArtist", 2), ("year", 4)] {
            if !differs(index) {
                continue;
            }
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for row in &rows {
                let value = match name {
                    "album" => row.album.clone(),
                    "albumArtist" => row.album_artist.clone(),
                    _ => row.year.map(|y| y.to_string()).unwrap_or_default(),
                };
                *counts.entry(value).or_default() += 1;
            }
            let mut choices: Vec<Choice> = counts
                .into_iter()
                .map(|(value, count)| Choice {
                    codes: codes(&value),
                    value,
                    count,
                })
                .collect();
            choices.sort_by(|a, b| b.count.cmp(&a.count).then(a.value.cmp(&b.value)));
            fields.push(Field { name, choices });
        }
        let unfixable = if fields.is_empty() {
            Some(if differs(5) {
                "Their edition tags differ. Folder-based album grouping (Library settings) keeps them together.".to_owned()
            } else {
                "Nothing in their tags tells them apart; rescan this folder.".to_owned()
            })
        } else {
            None
        };
        let relative = rows
            .iter()
            .map(|r| r.relative.as_str())
            .min_by_key(|r| r.len())
            .unwrap_or_default();
        out.push(Split {
            id,
            root_label: rows[0].root_label.clone(),
            folder: scan::edition_folder(relative),
            tracks: rows.len(),
            ids: rows.iter().map(|r| r.id).collect(),
            parts: parts
                .iter()
                .map(|(key, members)| Part {
                    album_key: (*key).to_owned(),
                    tracks: members.len(),
                    album: members[0].album.clone(),
                    album_artist: members[0].album_artist.clone(),
                    year: members[0].year,
                    art_key: members.iter().filter_map(|r| r.art_key.clone()).min(),
                    sample: members.iter().take(3).map(|r| r.title.clone()).collect(),
                })
                .collect(),
            fields,
            unfixable,
        });
    }
    // Fixable splits first, then by folder name.
    out.sort_by(|a, b| {
        a.unfixable
            .is_some()
            .cmp(&b.unfixable.is_some())
            .then(a.folder.to_lowercase().cmp(&b.folder.to_lowercase()))
    });
    Ok(out)
}

pub fn find(lib: &Library, offset: usize) -> Result<Page> {
    if offset > 1_000_000 {
        return Err("Invalid page".into());
    }
    let db = lib.connect()?;
    let all = candidates(&db)?;
    let total = all.len();
    Ok(Page {
        splits: all.into_iter().skip(offset).take(PAGE).collect(),
        total,
        offset,
    })
}

/// Applies the chosen album fields to the listed tracks, which must all share one folder.
/// The caller writes the edits into the files.
pub fn fix(lib: &Library, mut ids: Vec<i64>, patch: personal::AlbumPatch) -> Result<Value> {
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > MAX_TRACKS {
        return Err("Choose between 1 and 400 tracks".into());
    }
    personal::check_patch(&patch)?;
    if patch.genre.is_some() {
        return Err("Only album, album artist and year can be fixed here".into());
    }
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut folders = HashSet::new();
    for id in &ids {
        let folder: String = tx
            .query_row(
                "SELECT json_extract(album_key,'$[0]')||'|'||json_extract(album_key,'$[1]') FROM library_tracks WHERE id=? AND removed=0",
                [id],
                |r| r.get(0),
            )
            .map_err(|_| "A track is no longer indexed. Reload and try again.".to_owned())?;
        folders.insert(folder);
    }
    if folders.len() != 1 {
        return Err("These tracks are not in one folder".into());
    }
    personal::apply_patch(&tx, &ids, &patch)?;
    tx.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)?;
    Ok(json!({"count":ids.len(),"ids":ids}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_folder_split_by_album_artist_and_fix_joins_it() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "split-{}-{}",
                std::process::id(),
                crate::library::now()
            ));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        let tagged = |name: &str, title: &str| {
            let path = music.join("Artist - Album (2022)").join(name);
            fixtures::create_wav(&path, 1.).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title,
                    artist: "Artist",
                    album: "Album",
                    genre: "Generated",
                    year: 2022,
                    track: 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        };
        tagged("1.wav", "One");
        tagged("2.wav", "Two");
        tagged("3.wav", "Three");
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        // Fixtures cannot tag a separate album artist, so split the folder by an album edit.
        let db = lib.connect().unwrap();
        let ids: Vec<i64> = db
            .prepare("SELECT id FROM library_tracks ORDER BY relative")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        drop(db);
        assert_eq!(find(&lib, 0).unwrap().total, 0);
        let patch = |value: &str| personal::AlbumPatch {
            album: Some(personal::AlbumField {
                value: Some(value.to_owned()),
            }),
            ..Default::default()
        };
        // Edit via the folder-level fix: two tracks keep a different title, so the folder splits.
        let mut db = lib.connect().unwrap();
        let tx = db.transaction().unwrap();
        personal::apply_patch(&tx, &ids[..1], &patch("Album (other)")).unwrap();
        groups::rebuild(&tx).unwrap();
        tx.commit().unwrap();
        drop(db);
        let page = find(&lib, 0).unwrap();
        assert_eq!(
            page.total,
            1,
            "{}",
            serde_json::to_string(&page).unwrap_or_default()
        );
        let split = &page.splits[0];
        assert_eq!(split.tracks, 3);
        assert_eq!(split.parts.len(), 2);
        assert_eq!(split.fields[0].name, "album");
        assert_eq!(split.fields[0].choices[0].value, "Album");
        assert!(fix(&lib, split.ids.clone(), patch("Album")).is_ok());
        assert_eq!(find(&lib, 0).unwrap().total, 0);
        assert!(fix(&lib, vec![], patch("Album")).is_err());

        drop(lib);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&music);
    }
}
