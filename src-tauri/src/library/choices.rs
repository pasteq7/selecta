//! Genres, artists and albums to choose from, found together by typed text.
use super::*;

/// Rows per request.
pub const PAGE: usize = 50;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Genre,
    Artist,
    Album,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    /// An album's key; a genre's or artist's name.
    pub key: String,
    pub name: String,
    /// An album's artist.
    pub artist: String,
    pub tracks: i64,
}

/// A page of the choices of one kind, or of all of them, whose name has every typed word. An
/// album is also found by its artist, after those found by name. What is liked most comes first, then
/// what is played most.
pub fn find(lib: &Library, kind: Option<Kind>, text: &str, offset: usize) -> Result<Vec<Choice>> {
    if text.chars().count() > 128 {
        return Err("That text is too long to look for".into());
    }
    let db = lib.connect()?;
    let words = search::words(text);
    let start = search::normalize(text.trim());
    let mut found = Vec::new();
    for (of, sql) in [
        (Kind::Genre, "SELECT '',min(genre),'',count(*),sum(favorite) AS liked FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id WHERE removed=0 GROUP BY genre_sort ORDER BY liked DESC,sum(s.plays) DESC,count(*) DESC,genre_sort"),
        (Kind::Artist, "SELECT '',min(artist),'',count(*),sum(favorite) AS liked FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id WHERE removed=0 GROUP BY artist_sort ORDER BY liked DESC,sum(s.plays) DESC,count(*) DESC,artist_sort"),
        (Kind::Album, "SELECT album_key,min(album),CASE WHEN json_extract(album_key,'$[2]')='various artists' THEN 'Various artists' ELSE min(album_artist) END,count(*),sum(favorite) AS liked FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id WHERE removed=0 GROUP BY album_key ORDER BY liked DESC,sum(s.plays) DESC,min(album_sort),album_key"),
    ] {
        if kind.is_some_and(|k| k != of) {
            continue;
        }
        let mut statement = db.prepare(sql).map_err(err)?;
        let mut rows = statement.query([]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let (key, mut name): (String, String) = (row.get(0).map_err(err)?, row.get(1).map_err(err)?);
            if of == Kind::Album {
                name = scan::album_title(&name).to_owned();
            }
            let artist: String = row.get(2).map_err(err)?;
            let rank = if words.is_empty() {
                0
            } else {
                let own = search::normalize(&name);
                if own.starts_with(&start) {
                    0
                } else if words.iter().all(|w| own.contains(w)) {
                    1
                } else {
                    let all = format!("{own} {}", search::normalize(&artist));
                    if of != Kind::Album || !words.iter().all(|w| all.contains(w)) {
                        continue;
                    }
                    2
                }
            };
            let key = if of == Kind::Album { key } else { name.clone() };
            let tracks = row.get(3).map_err(err)?;
            found.push((rank, Choice { kind: of, key, name, artist, tracks }));
        }
    }
    found.sort_by_key(|(rank, _)| *rank); // Keeps the order of equals.
    Ok(found
        .into_iter()
        .map(|(_, choice)| choice)
        .skip(offset)
        .take(PAGE)
        .collect())
}

/// The keys an album chosen earlier has now. A key changes when the album's folder, year or
/// edition does, so one that is gone stands for the albums with its title and artist.
pub fn album_keys(db: &Connection, key: &str) -> Result<Vec<String>> {
    let keys = |sql: &str, values: &[&str]| -> Result<Vec<String>> {
        db.prepare(sql)
            .map_err(err)?
            .query_map(rusqlite::params_from_iter(values), |r| r.get(0))
            .map_err(err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(err)
    };
    let same = keys(
        "SELECT album_key FROM library_tracks WHERE removed=0 AND album_key=?1 LIMIT 1",
        &[key],
    )?;
    let parts: Vec<serde_json::Value> = serde_json::from_str(key).unwrap_or_default();
    let part = |at: usize| parts.get(at).and_then(|p| p.as_str());
    match (part(2), part(3)) {
        (Some(artist), Some(title)) if same.is_empty() => keys(
            "SELECT DISTINCT album_key FROM library_tracks WHERE removed=0 AND json_extract(album_key,'$[2]')=?1 AND json_extract(album_key,'$[3]')=?2",
            &[artist, title],
        ),
        _ => Ok(same),
    }
}
