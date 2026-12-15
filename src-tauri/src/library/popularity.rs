//! How popular an album's tracks are, from Deezer's track scores. Opt-in (`popular_tracks`): the
//! artist and album name go to the fixed Deezer endpoints when an album opens, and the scores are
//! kept per album. A second switch (`popular_library`) lets a background pass ask about every
//! album. An open album compares its own tracks; smart playlists also rank the whole library by the
//! saved scores (`library_scores`). Nothing here changes the library.
use super::*;
use metadata_match::{
    album_summary, candidate_fit, deezer_search, deezer_tracks, locals, pair, similarity,
    track_review, Local, RemoteTrack, MAX_TRACKS,
};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Scores drift slowly, and an album Deezer lacks may appear later: ask again after a month.
const FRESH_SECS: i64 = 30 * 24 * 3600;
/// With fewer scored tracks than this, "the popular ones" says little.
const MIN_TRACKS: usize = 5;
const MAX_MARKS: usize = 3;
/// Between two albums of the background pass: two or three requests each, far under Deezer's limit.
const PACE_SECS: u64 = 2;
/// First wait after a failed request (offline, over the limit); doubles up to `MAX_BACKOFF_SECS`.
const BACKOFF_SECS: u64 = 10;
const MAX_BACKOFF_SECS: u64 = 15 * 60;
/// A finished pass looks again this soon after the library changed, and this late otherwise.
const RECHECK_SECS: u64 = 60;
const IDLE_SECS: u64 = 30 * 60;

static ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Score {
    pub id: i64,
    pub place: usize,
    pub of: usize,
    /// Length of the track's bar, above 0 and up to 1 for the album's most popular track.
    pub level: f64,
    /// One of the album's standout tracks.
    pub top: bool,
}
impl Score {
    /// Among the least popular third of an album with enough scored tracks to tell.
    fn deep(&self) -> bool {
        self.of >= MIN_TRACKS && self.place > self.of - self.of / 3
    }
}
/// Where a track stands on its own album (a smart playlist rule).
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    /// One of the standout tracks, as marked in an open album.
    Top,
    /// Among the least popular third.
    Deep,
}
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Popularity {
    /// The setting: an open album keeps room for the scores before they arrive.
    pub on: bool,
    /// Most popular first; tracks without a score are left out.
    pub tracks: Vec<Score>,
    /// Nothing saved, or it is out of date: worth asking Deezer.
    pub ask: bool,
}

pub fn enabled(db: &Connection) -> Result<bool> {
    switch(db, "popular_tracks")
}
/// Whether the background pass may ask about the whole library; only counts while `enabled`.
fn library_wide(db: &Connection) -> Result<bool> {
    switch(db, "popular_library")
}
fn switch(db: &Connection, key: &str) -> Result<bool> {
    db.query_row("SELECT value FROM library_meta WHERE key=?", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(err)
    .map(|v| v.unwrap_or(false))
}
fn unix() -> i64 {
    now().parse().unwrap_or(0)
}

/// Every scored track in order. Up to three clearly above the album's middle score stand out, and
/// never more than a third of them. Bars start well below the weakest track unless it really is far
/// behind, so an album whose tracks are all about as popular does not look uneven.
fn ranked(scores: &[(i64, u32)]) -> Vec<Score> {
    let mut sorted: Vec<(i64, f64)> = scores
        .iter()
        .filter(|s| s.1 > 0)
        .map(|s| (s.0, f64::from(s.1)))
        .collect();
    let of = sorted.len();
    if of < 2 {
        return vec![];
    }
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (top, last) = (sorted[0].1, sorted[of - 1].1);
    let middle = (sorted[of / 2].1 + sorted[(of - 1) / 2].1) / 2.0;
    let least = (middle * 1.1).max(middle + (top - middle) / 3.0);
    let marks = if of < MIN_TRACKS {
        0
    } else {
        MAX_MARKS.min(of / 3)
    };
    let base = last.min(top * 0.6);
    sorted
        .iter()
        .enumerate()
        .map(|(i, s)| Score {
            id: s.0,
            place: i + 1,
            of,
            level: 0.08 + 0.92 * (s.1 - base) / (top - base),
            top: i < marks && s.1 >= least,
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
/// since, or when it is a month old (the old scores still show meanwhile).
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
            on: true,
            tracks: vec![],
            ask: true,
        });
    };
    if review != track_review(&db, key)? {
        return Ok(Popularity {
            on: true,
            tracks: vec![],
            ask: true,
        });
    }
    let scores: Vec<(i64, u32)> = serde_json::from_str(&body).unwrap_or_default();
    Ok(Popularity {
        on: true,
        tracks: ranked(&scores),
        ask: unix() - fetched > FRESH_SECS,
    })
}

/// Saved (track id, Deezer score) pairs of the whole library, only those with `standing` when it is
/// given. Deezer is never asked here, and the scores count whether or not albums show them, so
/// switching that off does not empty a playlist. Scores saved under an album a track has since left
/// are skipped.
pub(super) fn library_scores(
    db: &Connection,
    standing: Option<Standing>,
) -> Result<Vec<(i64, u32)>> {
    let mut query = db
        .prepare("SELECT p.scores,(SELECT json_group_array(t.id) FROM library_tracks t WHERE t.album_key=p.album_key AND t.removed=0) FROM album_popularity p WHERE p.scores<>'[]'")
        .map_err(err)?;
    let rows = query
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?;
    let mut out = vec![];
    for row in rows {
        let (scores, here) = row.map_err(err)?;
        let scores: Vec<(i64, u32)> = serde_json::from_str(&scores).unwrap_or_default();
        let here: HashSet<i64> = serde_json::from_str(&here).unwrap_or_default();
        let wanted: Option<HashSet<i64>> = standing.map(|standing| {
            ranked(&scores)
                .iter()
                .filter(|s| match standing {
                    Standing::Top => s.top,
                    Standing::Deep => s.deep(),
                })
                .map(|s| s.id)
                .collect()
        });
        out.extend(scores.into_iter().filter(|(id, score)| {
            *score > 0 && here.contains(id) && wanted.as_ref().is_none_or(|w| w.contains(id))
        }));
    }
    Ok(out)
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
        let (artist, album, count) = album_summary(&db, key)?;
        // Nothing to look for, or too long to pair: saved as "no scores" without asking.
        let locals = if count > MAX_TRACKS || fold(&artist) == "unknown artist" {
            vec![]
        } else {
            locals(&db, key)?
        };
        (artist, album, track_review(&db, key)?, locals)
    };
    let mut found = vec![];
    if !locals.is_empty() {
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

pub fn set_library_wide(lib: &Library, on: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "UPDATE library_meta SET value=? WHERE key='popular_library'",
            [on],
        )
        .map(|_| ())
        .map_err(err)
}

/// Albums done and left, for Settings. An edited album counts as done until the pass finds it.
pub fn status(db: &Connection) -> Result<Value> {
    let (total, pending, missing): (i64, i64, i64) = db
        .query_row(
            "SELECT count(*),coalesce(sum(p.fetched IS NULL OR p.fetched<?1),0),coalesce(sum(p.fetched>=?1 AND p.scores='[]'),0) FROM (SELECT DISTINCT album_key FROM library_tracks WHERE removed=0) a LEFT JOIN album_popularity p ON p.album_key=a.album_key",
            [unix() - FRESH_SECS],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    Ok(json!({
        "enabled": enabled(db)?,
        "total": total,
        "pending": pending,
        "missing": missing,
        "paused": !library_wide(db)?,
        "active": ACTIVE.load(Ordering::Relaxed),
    }))
}

/// Albums without an answer, with one over a month old, or edited since.
fn due(db: &Connection) -> Result<Vec<String>> {
    let rows: Vec<(String, Option<String>, Option<i64>)> = db
        .prepare("SELECT a.album_key,p.review,p.fetched FROM (SELECT DISTINCT album_key FROM library_tracks WHERE removed=0) a LEFT JOIN album_popularity p ON p.album_key=a.album_key ORDER BY a.album_key")
        .map_err(err)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    let oldest = unix() - FRESH_SECS;
    let mut out = vec![];
    for (key, review, fetched) in rows {
        if fetched.is_none_or(|at| at < oldest) || review != Some(track_review(db, &key)?) {
            out.push(key);
        }
    }
    Ok(out)
}

/// Background pass over the whole library, one album at a time. It does nothing until both
/// switches are on, waits out scans and library jobs, and backs off while Deezer can't be reached;
/// an album that failed is asked again in the next pass.
pub fn start(lib: &Arc<Library>, stop: Arc<AtomicBool>) {
    let weak = Arc::downgrade(lib);
    std::thread::spawn(move || {
        let wait = |secs: u64| {
            for _ in 0..secs * 4 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        };
        // Let startup settle first.
        wait(20);
        let mut left: Vec<String> = vec![];
        let mut backoff = BACKOFF_SECS;
        // When the last pass was listed, and the library revision it saw.
        let mut listed: Option<(std::time::Instant, i64)> = None;
        while !stop.load(Ordering::Relaxed) {
            let Some(lib) = weak.upgrade() else { break };
            let on = lib
                .connect()
                .and_then(|db| Ok(enabled(&db)? && library_wide(&db)?))
                .unwrap_or(false);
            if !on {
                // Switched on again, it starts with a fresh list.
                (left, listed, backoff) = (vec![], None, BACKOFF_SECS);
            }
            if !on || lib.busy.load(Ordering::Relaxed) || lib.scanning.load(Ordering::SeqCst) > 0 {
                ACTIVE.store(false, Ordering::Relaxed);
                drop(lib);
                wait(3);
                continue;
            }
            if let Some(key) = left.pop() {
                ACTIVE.store(true, Ordering::Relaxed);
                // Opened by the user, or gone, since the list was made.
                let needed = saved(&lib, &key).is_ok_and(|p| p.ask);
                let pause = if !needed {
                    0
                } else if tauri::async_runtime::block_on(fetch(lib, &key)).is_ok() {
                    backoff = BACKOFF_SECS;
                    PACE_SECS
                } else {
                    ACTIVE.store(false, Ordering::Relaxed);
                    let pause = backoff;
                    backoff = (backoff * 2).min(MAX_BACKOFF_SECS);
                    pause
                };
                wait(pause);
                continue;
            }
            ACTIVE.store(false, Ordering::Relaxed);
            let revision = lib.revision().unwrap_or(0);
            let look = listed.is_none_or(|(at, seen)| {
                let secs = at.elapsed().as_secs();
                secs >= IDLE_SECS || (seen != revision && secs >= RECHECK_SECS)
            });
            if look {
                if let Ok(mut keys) = lib.connect().and_then(|db| due(&db)) {
                    keys.reverse();
                    left = keys;
                }
                listed = Some((std::time::Instant::now(), revision));
            }
            drop(lib);
            if left.is_empty() {
                wait(3);
            }
        }
        ACTIVE.store(false, Ordering::Relaxed);
    });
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
        ranked(&rows)
            .iter()
            .filter(|m| m.top)
            .map(|m| (m.id, m.place))
            .collect()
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
    fn bars_show_real_differences_only() {
        let levels = |scores: &[(i64, u32)]| {
            ranked(scores)
                .iter()
                .map(|s| (s.id, (s.level * 100.0).round() as i64))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            levels(&[(1, 500), (2, 1000), (3, 750)]),
            vec![(2, 100), (3, 54), (1, 8)]
        );
        // About as popular as each other: every bar is nearly full.
        assert!(levels(&[(1, 500), (2, 510), (3, 498)])
            .iter()
            .all(|l| l.1 > 90));
        // A lone score has nothing to be compared with, and an unscored track has no bar.
        assert!(levels(&[(1, 500), (2, 0)]).is_empty());
        assert_eq!(levels(&[(1, 500), (2, 0), (3, 500)]).len(), 2);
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
        // The library pass has its own switch, off until asked for.
        let progress = status(&db).unwrap();
        assert_eq!(
            (&progress["paused"], &progress["pending"]),
            (&json!(true), &json!(1))
        );
        set_library_wide(&lib, true).unwrap();
        assert_eq!(status(&db).unwrap()["paused"], false);
        assert_eq!(due(&db).unwrap(), vec![key.clone()]);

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
        let tops: Vec<i64> = answer
            .tracks
            .iter()
            .filter(|t| t.top)
            .map(|t| t.id)
            .collect();
        assert_eq!(tops, vec![locals[2].id]);
        assert_eq!((answer.tracks[0].place, answer.tracks.len()), (1, 5));
        assert!(due(&db).unwrap().is_empty());
        assert_eq!(status(&db).unwrap()["pending"], 0);

        // A month later the old scores stay up while Deezer is asked again.
        db.execute(
            "UPDATE album_popularity SET fetched=fetched-?",
            [FRESH_SECS + 1],
        )
        .unwrap();
        let old = saved(&lib, &key).unwrap();
        assert!(old.ask && old.tracks.len() == 5);
        assert_eq!(due(&db).unwrap().len(), 1);
        db.execute("UPDATE album_popularity SET fetched=?", [unix()])
            .unwrap();
        assert!(due(&db).unwrap().is_empty());
        // A retitled track needs a new match.
        db.execute(
            "UPDATE library_tracks SET title='Renamed' WHERE id=?",
            [locals[2].id],
        )
        .unwrap();
        let edited = saved(&lib, &key).unwrap();
        assert!(edited.ask && edited.tracks.is_empty());
        assert_eq!(due(&db).unwrap().len(), 1);
        collection::popular_tracks(&lib, false).unwrap();
        assert_eq!(saved(&lib, &key).unwrap(), Popularity::default());
        drop(db);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&music);
    }
}
