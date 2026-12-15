//! Standout tracks of an open album, from Deezer's track scores. Opt-in (`popular_tracks`): the
//! artist and album name go to the fixed Deezer endpoints, and the scores are kept per album.
//! Scores only rank an album's tracks against each other; nothing here changes the library.
use super::*;
use metadata_match::{
    album_summary, candidate_fit, deezer_search, deezer_tracks, locals, pair, similarity,
    track_review, Local, RemoteTrack,
};
use rusqlite::OptionalExtension;

/// Scores drift slowly, and an album Deezer lacks may appear later: ask again after a month.
const FRESH_SECS: i64 = 30 * 24 * 3600;
/// With fewer scored tracks than this, "the popular ones" says little.
const MIN_TRACKS: usize = 5;
const MAX_MARKS: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    pub id: i64,
    pub place: usize,
    pub of: usize,
}
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Popularity {
    pub marks: Vec<Mark>,
    /// Nothing saved, or it is out of date: worth asking Deezer.
    pub ask: bool,
}

pub fn enabled(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='popular_tracks'",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
    .map(|v| v.unwrap_or(false))
}
fn unix() -> i64 {
    now().parse().unwrap_or(0)
}

/// Up to three tracks clearly above the album's middle score, and never more than a third of it.
fn marks(scores: &[(i64, u32)]) -> Vec<Mark> {
    let mut sorted: Vec<(i64, u32)> = scores.iter().copied().filter(|s| s.1 > 0).collect();
    let of = sorted.len();
    if of < MIN_TRACKS {
        return vec![];
    }
    sorted.sort_by_key(|s| std::cmp::Reverse(s.1));
    let middle = f64::from(sorted[of / 2].1 + sorted[(of - 1) / 2].1) / 2.0;
    let top = f64::from(sorted[0].1);
    let least = (middle * 1.1).max(middle + (top - middle) / 3.0);
    sorted
        .iter()
        .take(MAX_MARKS.min(of / 3))
        .take_while(|s| f64::from(s.1) >= least)
        .enumerate()
        .map(|(i, s)| Mark {
            id: s.0,
            place: i + 1,
            of,
        })
        .collect()
}

/// A title without bracketed notes or a "- Remastered" tail, which catalogs add and drop freely.
fn plain(title: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    if let Some((head, tail)) = out.rsplit_once(" - ") {
        if fold(tail).contains("remaster") {
            out = head.to_owned();
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        title.trim().to_owned()
    } else {
        out
    }
}
fn same(a: &str, b: &str) -> bool {
    similarity(&plain(a), &plain(b)) >= 0.6
}

/// Each local track's score, or None when the release is not clearly this album: nobody reviews
/// this match, so position and length alone never count, the titles have to agree too.
fn scores(locals: &[Local], remote: &[RemoteTrack]) -> Option<Vec<(i64, u32)>> {
    let matched: Vec<(i64, u32)> = locals
        .iter()
        .zip(pair(locals, remote))
        .filter_map(|(l, p)| {
            let r = &remote[p?];
            same(&l.title, &r.title).then_some((l.id, r.popularity.unwrap_or(0)))
        })
        .collect();
    (!matched.is_empty() && matched.len() * 5 >= locals.len() * 4).then_some(matched)
}

/// The saved answer for an album. `ask` is set when there is none, when the album's tracks changed
/// since, or when it is a month old (the old marks still show meanwhile).
pub fn saved(lib: &Library, key: &str) -> Result<Popularity> {
    let db = lib.connect()?;
    if !enabled(&db)? {
        return Ok(Popularity::default());
    }
    album_summary(&db, key)?;
    let row: Option<(String, i64, String)> = db
        .query_row(
            "SELECT review,fetched,scores FROM album_popularity WHERE album_key=?",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(err)?;
    let Some((review, fetched, body)) = row else {
        return Ok(Popularity {
            marks: vec![],
            ask: true,
        });
    };
    if review != track_review(&db, key)? {
        return Ok(Popularity {
            marks: vec![],
            ask: true,
        });
    }
    let scores: Vec<(i64, u32)> = serde_json::from_str(&body).unwrap_or_default();
    Ok(Popularity {
        marks: marks(&scores),
        ask: unix() - fetched > FRESH_SECS,
    })
}

fn store(lib: &Library, key: &str, review: &str, scores: &[(i64, u32)]) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT OR REPLACE INTO album_popularity VALUES(?1,?2,?3,?4)",
            params![
                key,
                review,
                unix(),
                serde_json::to_string(scores).map_err(err)?
            ],
        )
        .map_err(err)?;
    Ok(())
}

/// Asks Deezer about one album and saves the answer, also when the album is not there. A failed
/// request saves nothing, so the next opening asks again.
pub async fn fetch(lib: Arc<Library>, key: &str) -> Result<Popularity> {
    let (artist, album, review, locals) = {
        let db = lib.connect()?;
        if !enabled(&db)? {
            return Ok(Popularity::default());
        }
        let (artist, album, _) = album_summary(&db, key)?;
        (artist, album, track_review(&db, key)?, locals(&db, key)?)
    };
    let mut found = vec![];
    // Too few tracks to mark any: don't send the album's name for nothing.
    if locals.len() >= MIN_TRACKS {
        let client = artwork_search::client()?;
        let query = format!("{artist} {}", plain(&album));
        let mut candidates = deezer_search(&client, &query).await?;
        candidates.retain(|c| same(&c.title, &album) && similarity(&c.artist, &artist) >= 0.6);
        // Stable: among equal fits Deezer's own order, the best-known release first, is kept.
        candidates.sort_by(|a, b| {
            let fit = |c| candidate_fit(c, &album, &artist, locals.len());
            fit(b).total_cmp(&fit(a))
        });
        for c in candidates.iter().take(2) {
            let Some(id) = c.id.strip_prefix("deezer:") else {
                continue;
            };
            if let Some(s) = scores(&locals, &deezer_tracks(&client, id, &artist).await?) {
                found = s;
                break;
            }
        }
    }
    let key = key.to_owned();
    blocking(move || {
        crate::sqlite::retry_busy(|| store(&lib, &key, &review, &found))?;
        saved(&lib, &key)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(scores: &[u32]) -> Vec<(i64, usize)> {
        let rows: Vec<(i64, u32)> = scores
            .iter()
            .enumerate()
            .map(|(i, s)| (i as i64 + 1, *s))
            .collect();
        marks(&rows).iter().map(|m| (m.id, m.place)).collect()
    }

    #[test]
    fn marks_only_clear_standouts() {
        // Real shapes: several hits, two hits, one hit on a short record.
        assert_eq!(
            places(&[934, 765, 758, 810, 628, 602, 624, 642, 817, 732, 917, 560, 677, 608]),
            vec![(1, 1), (11, 2), (9, 3)]
        );
        assert_eq!(
            places(&[874, 786, 543, 543, 525, 507, 500, 480, 450, 430, 420, 405]),
            vec![(1, 1), (2, 2)]
        );
        assert_eq!(places(&[98, 207, 137, 102, 156]), vec![(2, 1)]);
        // All about the same, too few tracks, or too few with a score.
        assert!(places(&[500, 510, 505, 498, 502, 507]).is_empty());
        assert!(places(&[900, 100, 100, 100]).is_empty());
        assert!(places(&[900, 100, 100, 100, 0, 0]).is_empty());
    }

    #[test]
    fn catalog_notes_do_not_hide_a_title() {
        assert_eq!(plain("Album (Deluxe Edition) [2011 Remaster]"), "Album");
        assert_eq!(plain("Song - Remastered 2009"), "Song");
        assert_eq!(plain("One - Two"), "One - Two");
        assert_eq!(plain("(untitled)"), "(untitled)");
        assert!(same("Come Together", "Come Together (Remastered 2009)"));
        assert!(!same(
            "Pulp Fiction",
            "Music from My Best Friend's Birthday"
        ));
    }

    fn remote(track: u32, title: &str, popularity: u32) -> RemoteTrack {
        RemoteTrack {
            disc: 1,
            track,
            title: title.into(),
            artist: "Artist".into(),
            seconds: Some(1.0),
            popularity: Some(popularity),
        }
    }

    #[test]
    fn saves_scores_until_the_album_changes_or_the_setting_is_off() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("popular-{}-{}", std::process::id(), now()));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        let titles = ["Opening", "Daylight", "Harbour", "Lanterns", "Closing"];
        for (i, title) in titles.iter().enumerate() {
            let path = music.join("Artist - Album").join(format!("{i}.wav"));
            fixtures::create_wav(&path, 1.0).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title,
                    artist: "Artist",
                    album: "Album",
                    genre: "Generated",
                    year: 2022,
                    track: i as u32 + 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        }
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        let db = lib.connect().unwrap();
        let key: String = db
            .query_row("SELECT album_key FROM library_tracks LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        // Off by default: nothing to show and nothing to ask.
        assert_eq!(saved(&lib, &key).unwrap(), Popularity::default());
        collection::popular_tracks(&lib, true).unwrap();
        assert!(saved(&lib, &key).unwrap().ask);

        let locals = locals(&db, &key).unwrap();
        let release: Vec<RemoteTrack> = titles
            .iter()
            .zip([100, 110, 300, 120, 90])
            .enumerate()
            .map(|(i, (t, p))| remote(i as u32 + 1, t, p))
            .collect();
        // Same places and lengths under other titles is another album.
        let other: Vec<RemoteTrack> = ["Xylem", "Quartz", "Vivid", "Plum", "Jazz"]
            .iter()
            .enumerate()
            .map(|(i, t)| remote(i as u32 + 1, t, 100))
            .collect();
        assert!(scores(&locals, &other).is_none());
        let found = scores(&locals, &release).unwrap();
        store(&lib, &key, &track_review(&db, &key).unwrap(), &found).unwrap();
        let answer = saved(&lib, &key).unwrap();
        assert!(!answer.ask);
        assert_eq!(
            answer.marks,
            vec![Mark {
                id: locals[2].id,
                place: 1,
                of: 5
            }]
        );

        // A month later the old marks stay up while Deezer is asked again.
        db.execute(
            "UPDATE album_popularity SET fetched=fetched-?",
            [FRESH_SECS + 1],
        )
        .unwrap();
        let old = saved(&lib, &key).unwrap();
        assert!(old.ask && old.marks.len() == 1);
        // A retitled track needs a new match.
        db.execute(
            "UPDATE library_tracks SET title='Renamed' WHERE id=?",
            [locals[2].id],
        )
        .unwrap();
        let edited = saved(&lib, &key).unwrap();
        assert!(edited.ask && edited.marks.is_empty());
        collection::popular_tracks(&lib, false).unwrap();
        assert_eq!(saved(&lib, &key).unwrap(), Popularity::default());
        drop(db);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&music);
    }
}
