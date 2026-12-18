//! How popular an album's tracks are, from Deezer's track scores. Opt-in (`popular_tracks`): the
//! artist and album name go to the fixed Deezer endpoints when an album opens, and the scores are
//! kept per album. A second switch (`popular_library`) lets a background pass ask about every
//! album. An open album compares its own tracks; smart playlists also rank the whole library by the
//! saved scores (`library_scores`). Nothing here changes the library.
use super::*;
use metadata_match::{
    album_summary, deezer_search, deezer_tracks, locals, pair_where, similarity, track_review,
    Candidate, Local, RemoteTrack, MAX_TRACKS,
};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Scores drift slowly, and an album Deezer lacks may appear later: ask again after a month.
const FRESH_SECS: i64 = 30 * 24 * 3600;
/// With fewer scored tracks than this, "the popular ones" says little.
const MIN_TRACKS: usize = 5;
const MAX_MARKS: usize = 3;
/// Releases asked of one search, and how many of them are then listed.
const FOUND: usize = 25;
const LISTED: usize = 3;
/// Between two albums of the background pass: two or three requests each (eight at most), far under Deezer's limit.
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
pub(crate) fn ranked(scores: &[(i64, u32)]) -> Vec<Score> {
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

/// A title without bracketed notes or a "- Remastered" or ": Deluxe Edition" tail, which catalogs
/// add and drop freely.
fn plain(title: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' | '（' | '［' => depth += 1,
            ')' | ']' | '）' | '］' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    for mark in [" - ", ": "] {
        if let Some((head, tail)) = out.rsplit_once(mark) {
            let note = fold(tail)
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w.starts_with("remaster") || w == "edition" || w == "deluxe");
            if note && !head.trim().is_empty() {
                out = head.to_owned();
            }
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
/// An album title without its edition and without "Original Soundtrack" and the like.
fn name(album: &str) -> String {
    let title = plain(album);
    let mut words: Vec<&str> = title.split_whitespace().collect();
    let is = |word: Option<&&str>, any: &[&str]| {
        word.is_some_and(|w| any.contains(&fold(w).trim_matches(|c: char| !c.is_alphanumeric())))
    };
    if is(words.last(), &["soundtrack", "soundtracks", "ost"]) {
        words.pop();
    } else if is(words.last(), &["track"]) && is(words.iter().rev().nth(1), &["sound"]) {
        words.truncate(words.len() - 2);
    } else {
        return title;
    }
    let kinds = ["original", "official", "game", "video", "motion", "picture"];
    while is(words.last(), &kinds) {
        words.pop();
    }
    let out = words.join(" ");
    let out = out.trim_end_matches(|c: char| c.is_whitespace() || "-–:,".contains(c));
    if out.is_empty() {
        title
    } else {
        out.to_owned()
    }
}
/// A name that says nothing about who made the album.
fn nobody(artist: &str) -> bool {
    matches!(
        fold(artist).trim(),
        "" | "unknown" | "unknown artist" | "various" | "various artists" | "va"
    )
}
fn same_artist(a: &str, b: &str) -> bool {
    !nobody(a) && !nobody(b) && similarity(a, b) >= 0.6
}

/// At least 80 %.
fn most(part: usize, of: usize) -> bool {
    part > 0 && part * 5 >= of * 4
}
fn half(part: usize, of: usize) -> bool {
    part * 2 >= of
}

/// Adds the tracks whose titles differ (another translation, say) but which sit at the same point of
/// the running order with the same length, to within two seconds. It is the longest common run, so
/// tracks missing on either side do not shift the rest.
fn fill(locals: &[Local], remote: &[RemoteTrack], pairs: &mut [Option<usize>]) {
    let mut used = vec![false; remote.len()];
    pairs.iter().flatten().for_each(|j| used[*j] = true);
    let weight = |i: usize, j: usize| -> u32 {
        if pairs[i].is_some() || used[j] {
            return if pairs[i] == Some(j) { 1000 } else { 0 };
        }
        // Deezer drops the fraction of a second.
        let off = remote[j]
            .seconds
            .map_or(f64::MAX, |s| (locals[i].seconds - s - 0.5).abs());
        if off <= 2.0 {
            110 - (off * 5.0) as u32
        } else {
            0
        }
    };
    let wide = remote.len() + 1;
    let mut best = vec![0u32; (locals.len() + 1) * wide];
    for i in 0..locals.len() {
        for j in 0..remote.len() {
            let w = weight(i, j);
            let both = if w > 0 { best[i * wide + j] + w } else { 0 };
            best[(i + 1) * wide + j + 1] = both
                .max(best[i * wide + j + 1])
                .max(best[(i + 1) * wide + j]);
        }
    }
    let (mut i, mut j) = (locals.len(), remote.len());
    while i > 0 && j > 0 {
        let here = best[i * wide + j];
        if here == best[(i - 1) * wide + j] {
            i -= 1;
        } else if here == best[i * wide + j - 1] {
            j -= 1;
        } else {
            (i, j) = (i - 1, j - 1);
            pairs[i] = Some(j);
        }
    }
}

/// Each local track's score, or None when the release is not clearly this album. Nobody reviews this
/// match, so most tracks have to agree, a third of those by title and the rest at least by their place
/// and length. Artist names are often no help (a soundtrack is under its composer here and its
/// publisher there): unless the release's artist is `known` to be the album's, the tracks' artists or
/// lengths have to agree, which tells covers apart. Deezer often has only the main disc of a set, so
/// whole discs that agree count when the album as a whole does not; a disc of a few tracks is too
/// little to tell by. Failing that, it may be another edition ([`edition`]).
fn scores(locals: &[Local], remote: &[RemoteTrack], known: bool) -> Option<Vec<(i64, u32)>> {
    let titled = pair_where(locals, remote, |l, r| same(&l.title, &r.title));
    let mut pairs = titled.clone();
    fill(locals, remote, &mut pairs);
    let agree = |disc: Option<u32>| {
        let (mut of, mut hits, mut titles, mut artists, mut lengths) = (0, 0, 0, 0, 0);
        for (i, l) in locals.iter().enumerate() {
            if disc.is_some_and(|d| d != l.disc.max(1)) {
                continue;
            }
            of += 1;
            let Some(r) = pairs[i].map(|j| &remote[j]) else {
                continue;
            };
            hits += 1;
            titles += usize::from(titled[i].is_some());
            artists += usize::from(same_artist(&l.artist, &r.artist));
            lengths += usize::from(r.seconds.is_some_and(|s| (l.seconds - s).abs() <= 3.0));
        }
        most(hits, of)
            && titles * 3 >= hits
            && (known || artists * 2 >= hits || (of >= MIN_TRACKS && most(lengths, hits)))
            && (disc.is_none() || of >= MIN_TRACKS)
    };
    let whole = agree(None);
    let discs: HashSet<u32> = locals
        .iter()
        .map(|l| l.disc.max(1))
        .filter(|d| whole || agree(Some(*d)))
        .collect();
    let out: Vec<(i64, u32)> = locals
        .iter()
        .zip(&pairs)
        .filter(|(l, _)| discs.contains(&l.disc.max(1)))
        .filter_map(|(l, p)| Some((l.id, remote[(*p)?].popularity.unwrap_or(0))))
        .collect();
    if out.is_empty() && known {
        return edition(locals, remote, &titled);
    }
    (!out.is_empty()).then_some(out)
}

/// The tracks that another edition by the same artist shares with the album: a few songs swapped
/// for a country, or a deluxe album where Deezer has the standard one. Only titles pair here, and the
/// same title is enough wherever it sits, as the order often differs too. They have to cover half the
/// album, and two thirds of them have the same length, which a live or re-recorded album does not.
fn edition(
    locals: &[Local],
    remote: &[RemoteTrack],
    titled: &[Option<usize>],
) -> Option<Vec<(i64, u32)>> {
    let mut used = vec![false; remote.len()];
    titled.iter().flatten().for_each(|j| used[*j] = true);
    let mut shared: Vec<(&Local, &RemoteTrack)> = vec![];
    for (l, p) in locals.iter().zip(titled) {
        let title = fold(&plain(&l.title));
        let twin = |j: &usize| !used[*j] && fold(&plain(&remote[*j].title)) == title;
        if let Some(j) = p.or_else(|| (0..remote.len()).find(twin)) {
            used[j] = true;
            shared.push((l, &remote[j]));
        }
    }
    let lengths = shared
        .iter()
        .filter(|(l, r)| r.seconds.is_some_and(|s| (l.seconds - s).abs() <= 3.0))
        .count();
    (shared.len() >= MIN_TRACKS
        && half(shared.len(), locals.len())
        && lengths * 3 >= shared.len() * 2)
        .then(|| {
            shared
                .iter()
                .map(|(l, r)| (l.id, r.popularity.unwrap_or(0)))
                .collect()
        })
}

/// The releases worth listing, best first: those long enough to hold the album come before shorter
/// ones, which can only answer for some discs of a set or as a smaller edition.
fn shortlist(
    mut candidates: Vec<Candidate>,
    album: &str,
    artist: &str,
    locals: &[Local],
) -> Vec<Candidate> {
    let album = name(album);
    let several = locals
        .iter()
        .any(|l| l.disc.max(1) != locals[0].disc.max(1));
    let holds = |c: &Candidate| c.tracks.is_none_or(|n| most(n as usize, locals.len()));
    let part = |c: &Candidate| {
        c.tracks.is_some_and(|n| {
            n as usize >= MIN_TRACKS && (several || half(n as usize, locals.len()))
        })
    };
    // Loose on purpose: the tracks decide.
    let alike = |c: &Candidate| similarity(&name(&c.title), &album);
    candidates.retain(|c| alike(c) >= 0.5 && (holds(c) || part(c)));
    let rank = |c: &Candidate| {
        let off = c.tracks.map_or(5, |n| (n as usize).abs_diff(locals.len()));
        2.0 * f64::from(u8::from(holds(c)))
            + 0.5 * alike(c)
            + 0.3 * similarity(&c.artist, artist)
            + 0.2 * (1.0 - off.min(10) as f64 / 10.0)
    };
    // Stable: among equal fits Deezer's own order, the best-known release first, is kept.
    candidates.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
    candidates.truncate(LISTED);
    candidates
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
        // Too long to pair: saved as "no scores" without asking.
        let locals = if count > MAX_TRACKS {
            vec![]
        } else {
            locals(&db, key)?
        };
        (artist, album, track_review(&db, key)?, locals)
    };
    let mut found = vec![];
    if !locals.is_empty() {
        let client = artwork_search::client()?;
        // Some releases are under another artist there, so the title alone is the second try.
        let mut queries = vec![format!("{artist} {}", plain(&album)), name(&album)];
        if fold(&artist) == "unknown artist" {
            queries.remove(0);
        }
        let mut seen = HashSet::new();
        'search: for query in queries {
            let mut candidates = deezer_search(&client, &query, FOUND).await?;
            candidates.retain(|c| !seen.contains(&c.id));
            for c in shortlist(candidates, &album, &artist, &locals) {
                let Some(id) = c.id.strip_prefix("deezer:") else {
                    continue;
                };
                let tracks = deezer_tracks(&client, id, &c.artist).await?;
                let known = same_artist(&c.artist, &artist);
                let answer = scores(&locals, &tracks, known).unwrap_or_default();
                if answer.len() > found.len() {
                    found = answer;
                }
                if most(found.len(), locals.len()) {
                    break 'search;
                }
                seen.insert(c.id);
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
        assert_eq!(plain("Album: Deluxe Edition"), "Album");
        assert_eq!(
            plain("Film: The Score - The Ultimate Edition"),
            "Film: The Score"
        );
        assert_eq!(plain("Suites（Disc 1）"), "Suites");
        assert_eq!(plain("One - Two"), "One - Two");
        assert_eq!(plain("One: Two"), "One: Two");
        assert_eq!(plain("(untitled)"), "(untitled)");
        assert!(same("Come Together", "Come Together (Remastered 2009)"));
        assert!(!same(
            "Pulp Fiction",
            "Music from My Best Friend's Birthday"
        ));
    }

    #[test]
    fn soundtrack_notes_do_not_hide_an_album() {
        assert_eq!(
            name("FINAL FANTASY IX Original Soundtrack"),
            "FINAL FANTASY IX"
        );
        assert_eq!(name("ELDEN RING ORIGINAL SOUND TRACK"), "ELDEN RING");
        assert_eq!(name("Hades: Original Soundtrack"), "Hades");
        assert_eq!(name("Halo 3 (Original Soundtrack)"), "Halo 3");
        assert_eq!(name("Original Soundtrack"), "Original Soundtrack");
        assert_eq!(name("The Video Game"), "The Video Game");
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

    /// A set of discs with that many tracks each, no two of the same length.
    fn set(sizes: &[u32]) -> Vec<Local> {
        let words = [
            "Amber", "Breeze", "Copper", "Drizzle", "Ember", "Fjord", "Glacier",
        ];
        let mut out = vec![];
        for (d, n) in sizes.iter().enumerate() {
            for t in 0..*n as usize {
                let title = format!("{} {}", words[t], words[6 - d]);
                let seconds = (100 + t * 11 + d * 40) as f64;
                let id = out.len() as i64 + 1;
                out.push(Local::test(id, d as u32 + 1, t as u32 + 1, &title, seconds));
            }
        }
        out
    }
    fn on_deezer(tracks: &[Local]) -> Vec<RemoteTrack> {
        tracks
            .iter()
            .map(|l| RemoteTrack {
                disc: l.disc,
                seconds: Some(l.seconds),
                ..remote(l.track, &l.title, 100)
            })
            .collect()
    }
    fn found(locals: &[Local], release: &[RemoteTrack], known: bool) -> Option<Vec<i64>> {
        scores(locals, release, known).map(|s| s.iter().map(|s| s.0).collect())
    }

    #[test]
    fn a_set_scores_the_discs_deezer_has() {
        let (album, even) = (set(&[7, 4]), set(&[6, 6]));
        let all = on_deezer(&album);
        assert_eq!(found(&album, &all, true), Some((1..=11).collect()));
        // Only the main disc, or only the second one, which the release calls its first.
        assert_eq!(found(&album, &all[..7], true), Some((1..=7).collect()));
        let mut second = on_deezer(&even[6..]);
        second.iter_mut().for_each(|t| t.disc = 1);
        assert_eq!(found(&even, &second, true), Some((7..=12).collect()));
        // A stray title of the other disc does not come along.
        assert_eq!(found(&album, &all[..8], true), Some((1..=7).collect()));
        // Half a disc, or a disc of a few tracks, is not enough to tell.
        assert_eq!(found(&album, &all[..4], true), None);
        assert_eq!(found(&album, &all[7..], true), None);
    }

    #[test]
    fn another_edition_scores_the_tracks_it_shares() {
        // Nine of twelve songs, as on a foreign edition, with three others in their place.
        let album = set(&[7, 5]);
        let mut release = on_deezer(&album);
        release.drain(9..);
        for (i, title) in ["Quartz", "Vivid", "Plum"].iter().enumerate() {
            release.push(RemoteTrack {
                seconds: Some(500.0 + i as f64),
                ..remote(i as u32 + 10, title, 100)
            });
        }
        let mut album = album;
        for (i, l) in album.iter_mut().enumerate() {
            (l.disc, l.track) = (1, i as u32 + 1);
        }
        assert_eq!(found(&album, &release, true), Some((1..=9).collect()));
        // In another order, and two of them cut a little differently.
        let mut moved = release.clone();
        moved.reverse();
        for (i, t) in moved.iter_mut().enumerate() {
            t.track = i as u32 + 1;
        }
        for t in &mut moved[3..5] {
            t.seconds = t.seconds.map(|s| s - 6.5);
        }
        assert_eq!(found(&album, &moved, true), Some((1..=9).collect()));
        // A longer album here than on Deezer, down to half of it.
        assert_eq!(found(&album, &release[..6], true), Some((1..=6).collect()));
        assert_eq!(found(&album, &release[..5], true), None);
        // Not by another artist, nor when the recordings differ.
        assert_eq!(found(&album, &release, false), None);
        release
            .iter_mut()
            .for_each(|t| t.seconds = t.seconds.map(|s| s + 20.0));
        assert_eq!(found(&album, &release, true), None);
    }

    #[test]
    fn other_titles_match_by_place_and_length() {
        let album = set(&[7, 7]);
        // One disc on Deezer, another translation of every second title, and a track left out.
        let mut release = on_deezer(&album);
        for (i, t) in release.iter_mut().enumerate() {
            (t.disc, t.track) = (1, i as u32 + 1);
            if i % 2 == 0 {
                t.title = format!("Xyz {i}");
            }
        }
        release.remove(4);
        let want: Vec<i64> = (1..=14).filter(|id| *id != 5).collect();
        assert_eq!(found(&album, &release, false), Some(want));
        // Titles that all differ are another album, whatever the lengths.
        release.iter_mut().for_each(|t| t.title = "Xyz".into());
        assert_eq!(found(&album, &release, true), None);
    }

    #[test]
    fn another_artist_needs_the_same_recordings() {
        let album = set(&[7, 7]);
        let mut cover = on_deezer(&album);
        for t in &mut cover {
            t.artist = "Pianist".into();
            t.seconds = t.seconds.map(|s| s + 30.0);
        }
        assert_eq!(found(&album, &cover, false), None);
        // The same lengths, or the same artist on the tracks, will do.
        let mut label = on_deezer(&album);
        label.iter_mut().for_each(|t| t.artist = "Publisher".into());
        assert_eq!(found(&album, &label, false).map(|f| f.len()), Some(14));
        cover.iter_mut().for_each(|t| t.artist = "Artist".into());
        assert_eq!(found(&album, &cover, false).map(|f| f.len()), Some(14));
        assert!(!same_artist("Various Artists", "Various Artists"));
    }

    #[test]
    fn releases_that_hold_the_whole_set_come_first() {
        let rows = set(&[7, 7]);
        let release = |id: &str, title: &str, tracks| Candidate::test(id, title, "Label", tracks);
        let listed = |locals: &[Local]| {
            let found = vec![
                release("single", "Album", 1),
                release("standard", "Album", 7),
                release("other", "Elsewhere", 14),
                release("deluxe", "Album (Deluxe Edition)", 20),
            ];
            shortlist(found, "Album", "Artist", locals)
                .into_iter()
                .map(|c| c.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(listed(&rows), ["deluxe", "standard"]);
        assert_eq!(listed(&rows[..7]), ["standard", "deluxe"]);
        // A standard edition can answer for a longer album, but not for one twice its length.
        let long = set(&[7, 7]).into_iter().map(|l| Local { disc: 1, ..l });
        let mut long: Vec<Local> = long.collect();
        assert_eq!(listed(&long), ["deluxe", "standard"]);
        long.push(Local::test(15, 1, 15, "Coda", 90.0));
        assert_eq!(listed(&long), ["deluxe"]);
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
        assert!(scores(&locals, &other, true).is_none());
        let found = scores(&locals, &release, true).unwrap();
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
