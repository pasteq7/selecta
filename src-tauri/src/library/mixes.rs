//! Mood mixes (smart mixes phase 2). Raw features from `features` become two scores relative
//! to the whole analysed library — energy (calm 0 … intense 1) and tone (dark 0 … bright 1) —
//! so "calm" means calm for this library. A mix draws from any Library filter (genre, artist,
//! liked, playlist, album), follows an energy shape over its length, keeps tempo changes
//! smooth and spaces artists out. The other smart playlist rules can narrow it further. Nothing
//! is stored: the result is a track list the UI plays or saves as a playlist.
use super::{features::VERSION, query::Filter, *};
use rusqlite::{params_from_iter, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Mixes need this many analysed tracks for the scores to mean anything.
const MIN_ANALYSED: usize = 20;
/// Furthest a chosen track's energy/tone may sit from the target.
const MAX_FIT: f32 = 0.3;
/// Most tracks a mix of a chosen number of tracks may have.
const MAX_TRACKS: u32 = 1000;

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    Steady,
    Rise,
    Fall,
}

#[derive(Deserialize, Serialize, Default, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    #[serde(default)]
    pub filter: Filter,
    /// 0 calm … 1 intense.
    pub energy: f32,
    /// 0 dark … 1 bright; None ignores tone.
    pub tone: Option<f32>,
    pub minutes: u32,
    /// This many tracks instead of `minutes`.
    #[serde(default)]
    pub tracks: Option<u32>,
    /// Only tracks that also match these smart playlist rules (plays, dates, popularity).
    #[serde(default)]
    pub rules: Option<smart::Rules>,
    /// Sorts the chosen tracks by the order in `rules` instead of letting them flow.
    #[serde(default)]
    pub ordered: bool,
    #[serde(default)]
    pub shape: Shape,
    /// Leave out tracks played in the last N days (0 = off).
    #[serde(default)]
    pub avoid_days: u32,
    /// Leave out tracks skipped more often than played.
    #[serde(default)]
    pub skip_skipped: bool,
    #[serde(default)]
    pub favor_liked: bool,
    /// Different seeds give different mixes for the same settings.
    #[serde(default)]
    pub seed: u64,
    /// "Like this track": its energy, tone and tempo become the target and it leads the mix.
    #[serde(default)]
    pub seed_track: Option<i64>,
}

struct Candidate {
    id: i64,
    title: String,
    artist: String,
    album: String,
    album_key: String,
    art: Option<String>,
    duration: f64,
    favorite: bool,
    tempo: Option<f32>,
    energy: f32,
    tone: f32,
}

/// Rank of `v` within `sorted` as 0..=1 (ties share the middle rank).
fn rank(sorted: &[f32], v: f32) -> f32 {
    if sorted.len() < 2 {
        return 0.5;
    }
    let lo = sorted.partition_point(|x| *x < v);
    let hi = sorted.partition_point(|x| *x <= v);
    ((lo + hi) as f32 / 2.) / (sorted.len() - 1) as f32
}
fn sorted(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = values.collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v
}

/// Energy, tone and confident tempo of one analysed track.
type Score = (f32, f32, Option<f32>);

/// Energy and tone for every analysed library track, plus each track's confident tempo.
fn scores(db: &Connection) -> Result<HashMap<i64, Score>> {
    type Row = (i64, f32, f32, f32, f32, f32, f32, f32);
    let rows: Vec<Row> = db
        .prepare(&format!("SELECT t.id,f.loudness,f.flux,f.density,f.tempo,f.tempo_confidence,f.brightness,f.bass FROM library_tracks t JOIN track_features f ON f.track_id=t.id WHERE t.removed=0 AND f.error IS NULL AND f.version={VERSION} AND f.file_key=t.size||':'||t.mtime"))
        .map_err(err)?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    if rows.len() < MIN_ANALYSED {
        return Ok(HashMap::new());
    }
    let confident = |r: &Row| (r.5 >= 0.15).then_some(r.4);
    let tempos = sorted(rows.iter().filter_map(confident));
    let middle = tempos.get(tempos.len() / 2).copied().unwrap_or(110.);
    let loud = sorted(rows.iter().map(|r| r.1));
    let flux = sorted(rows.iter().map(|r| r.2));
    let density = sorted(rows.iter().map(|r| r.3));
    let tempo = sorted(rows.iter().map(|r| confident(r).unwrap_or(middle)));
    let bright = sorted(rows.iter().map(|r| r.6));
    let bass = sorted(rows.iter().map(|r| r.7));
    let raw: Vec<(f32, f32)> = rows
        .iter()
        .map(|r| {
            (
                0.35 * rank(&loud, r.1)
                    + 0.25 * rank(&flux, r.2)
                    + 0.2 * rank(&density, r.3)
                    + 0.2 * rank(&tempo, confident(r).unwrap_or(middle)),
                0.7 * rank(&bright, r.6) + 0.3 * (1. - rank(&bass, r.7)),
            )
        })
        .collect();
    // Rank once more so both scores spread evenly over 0..1 for this library.
    let energy = sorted(raw.iter().map(|r| r.0));
    let tone = sorted(raw.iter().map(|r| r.1));
    Ok(rows
        .iter()
        .zip(&raw)
        .map(|(r, (e, t))| (r.0, (rank(&energy, *e), rank(&tone, *t), confident(r))))
        .collect())
}

fn jitter(seed: u64, id: i64) -> f32 {
    let mut z = seed ^ (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Cost of going from one tempo to the next; half/double time counts as nearly smooth.
fn tempo_step(a: Option<f32>, b: Option<f32>) -> f32 {
    match (a, b) {
        (Some(a), Some(b)) if a > 0. && b > 0. => {
            let r = (a.max(b) / a.min(b)).ln();
            r.min((r - 2f32.ln()).abs() + 0.05) * 0.6
        }
        _ => 0.03,
    }
}

pub fn build(lib: &Library, r: &Request) -> Result<Value> {
    if !(5..=600).contains(&r.minutes) {
        return Err("Choose a mix length between 5 minutes and 10 hours".into());
    }
    if r.tracks.is_some_and(|n| n == 0 || n > MAX_TRACKS) {
        return Err("A mix with a mood can have 1–1,000 tracks".into());
    }
    let db = lib.connect()?;
    let scores = scores(&db)?;
    if scores.is_empty() {
        return Err(format!("Moods need at least {MIN_ANALYSED} analysed tracks. Mood analysis is still running in the background (Settings > Library).").into());
    }
    let lead = match r.seed_track {
        Some(id) => Some(*scores.get(&id).ok_or(
            "This track has not been analysed yet. Mood analysis is still running in the background.",
        )?),
        None => None,
    };
    let energy = lead.map_or(r.energy, |l| l.0).clamp(0., 1.);
    let tone = lead
        .map(|l| Some(l.1))
        .unwrap_or(r.tone)
        .map(|t| t.clamp(0., 1.));
    smart::check_source(&db, None, &r.filter)?;
    let p = query::predicate(&db, &r.filter)?;
    // Each track the rules allow, with its place in their order.
    let allowed: Option<HashMap<i64, usize>> = match &r.rules {
        Some(rules) => Some(
            smart::matching(&db, rules, (r.seed & 0x7FFF_FFFF) as i64)?
                .into_iter()
                .enumerate()
                .map(|(place, id)| (id, place))
                .collect(),
        ),
        None => None,
    };
    let now: i64 = now().parse().unwrap_or(0);
    let since = now - r.avoid_days as i64 * 86400;
    let mut total = 0usize;
    let (mut excluded, mut pool) = (0usize, Vec::new());
    {
        let mut s = db
            .prepare(&format!("SELECT t.id,t.title,t.artist,t.album,t.album_key,t.duration,t.favorite,coalesce(s.plays,0),coalesce(s.skips,0),s.last_played,t.art_key FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id WHERE t.removed=0 AND {}", p.sql))
            .map_err(err)?;
        let mut rows = s.query(params_from_iter(&p.values)).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let id: i64 = row.get(0).map_err(err)?;
            if allowed.as_ref().is_some_and(|a| !a.contains_key(&id)) {
                continue;
            }
            total += 1;
            let Some(&(e, t, tempo)) = scores.get(&id) else {
                continue;
            };
            let (plays, skips, last): (i64, i64, Option<i64>) = (
                row.get(7).map_err(err)?,
                row.get(8).map_err(err)?,
                row.get(9).map_err(err)?,
            );
            if (r.avoid_days > 0 && last.is_some_and(|l| l >= since))
                || (r.skip_skipped && skips >= 2 && skips > plays)
            {
                excluded += 1;
                continue;
            }
            let duration: f64 = row.get(5).map_err(err)?;
            pool.push(Candidate {
                id,
                title: row.get(1).map_err(err)?,
                artist: row.get(2).map_err(err)?,
                album: row.get(3).map_err(err)?,
                album_key: row.get(4).map_err(err)?,
                art: row.get(10).map_err(err)?,
                duration: if duration > 0. { duration } else { 240. },
                favorite: row.get(6).map_err(err)?,
                tempo,
                energy: e,
                tone: t,
            });
        }
    }
    let analysed = pool.len() + excluded;
    let slope = match r.shape {
        Shape::Steady => 0.,
        Shape::Rise => 0.4,
        Shape::Fall => -0.4,
    };
    let target = |p: f64| (energy + slope * (p as f32 - 0.5)).clamp(0., 1.);
    let fit = |c: &Candidate, e: f32| {
        (c.energy - e).abs() + tone.map_or(0., |t| 0.6 * (c.tone - t).abs())
    };
    // Only tracks that fit somewhere along the shape are worth considering.
    let (lo, hi) = (target(0.).min(target(1.)), target(0.).max(target(1.)));
    pool.retain(|c| fit(c, c.energy.clamp(lo, hi)) <= MAX_FIT);
    let goal = r.minutes as f64 * 60.;
    let slots = match r.tracks {
        Some(n) => n as usize,
        None => (goal / 240.).ceil().max(1.) as usize,
    };
    let per_artist = (slots / 6).max(2);
    let mut used = vec![false; pool.len()];
    let mut artists: HashMap<String, usize> = HashMap::new();
    let mut picked: Vec<usize> = Vec::new();
    let mut seconds = 0.;
    if let Some(i) = r
        .seed_track
        .and_then(|id| pool.iter().position(|c| c.id == id))
    {
        used[i] = true;
        *artists.entry(pool[i].artist.clone()).or_default() += 1;
        seconds += pool[i].duration;
        picked.push(i);
    }
    // How much of the mix is filled, by tracks or by time.
    let filled = |tracks: usize, seconds: f64| match r.tracks {
        Some(n) => tracks as f64 / f64::from(n),
        None => seconds / goal,
    };
    while filled(picked.len(), seconds) < 1. {
        let e = target(filled(picked.len(), seconds));
        let last = picked.last().map(|i| &pool[*i]);
        let recent: Vec<&str> = picked
            .iter()
            .rev()
            .take(4)
            .map(|i| pool[*i].artist.as_str())
            .collect();
        let mut best: Option<(usize, f32)> = None;
        for (i, c) in pool.iter().enumerate() {
            let f = fit(c, e);
            if used[i]
                || f > MAX_FIT
                || artists.get(&c.artist).is_some_and(|n| *n >= per_artist)
                || last.is_some_and(|l| l.album_key == c.album_key)
            {
                continue;
            }
            let mut cost = f + 0.08 * jitter(r.seed, c.id);
            if let Some(l) = last {
                cost += tempo_step(l.tempo, c.tempo);
            }
            if let Some(l) = lead {
                cost += 0.3 * tempo_step(l.2, c.tempo);
            }
            if recent.contains(&c.artist.as_str()) {
                cost += 0.5;
            }
            if r.favor_liked && c.favorite {
                cost -= 0.05;
            }
            if best.is_none_or(|(_, b)| cost < b) {
                best = Some((i, cost));
            }
        }
        let Some((i, _)) = best else { break };
        used[i] = true;
        *artists.entry(pool[i].artist.clone()).or_default() += 1;
        seconds += pool[i].duration;
        picked.push(i);
    }
    if let (true, Some(places)) = (r.ordered, &allowed) {
        picked.sort_by_key(|i| places.get(&pool[*i].id));
    }
    let tracks: Vec<Value> = picked
        .iter()
        .map(|i| {
            let c = &pool[*i];
            json!({"id":c.id,"title":c.title,"artist":c.artist,"album":c.album,"artKey":c.art,"duration":c.duration,"energy":c.energy,"tone":c.tone,"tempo":c.tempo.map(|t| t.round())})
        })
        .collect();
    Ok(json!({
        "ids": picked.iter().map(|i| pool[*i].id).collect::<Vec<_>>(),
        "tracks": tracks,
        "seconds": seconds.round(),
        "total": total,
        "analysed": analysed,
        "excluded": excluded,
        "short": filled(picked.len(), seconds) < 1.,
    }))
}

pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS mix_playlists(playlist_id INTEGER PRIMARY KEY,json TEXT NOT NULL,built INTEGER NOT NULL);")
        .map_err(err)
}

fn ids(mix: &Value) -> Vec<i64> {
    mix["ids"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

/// Saves a living mix: a playlist that remembers its mood and gets fresh tracks on refresh.
pub fn save(lib: &Library, name: &str, r: &Request) -> Result<Value> {
    let mix = build(lib, r)?;
    let tracks = ids(&mix);
    if tracks.is_empty() {
        return Err("Nothing fits this mood yet".into());
    }
    let id = crate::sqlite::retry_busy(|| playlists::create(lib, name))?;
    crate::sqlite::retry_busy(|| playlists::add(lib, id, &tracks))?;
    let rules = serde_json::to_string(r).map_err(err)?;
    crate::sqlite::retry_busy(|| {
        lib.connect()?
            .execute(
                "INSERT OR REPLACE INTO mix_playlists VALUES(?1,?2,?3)",
                params![id, rules, now().parse::<i64>().unwrap_or(0)],
            )
            .map_err(err)
    })?;
    Ok(json!({"playlist": id, "added": tracks.len()}))
}

/// What a living mix is built from.
pub fn request(lib: &Library, playlist: i64) -> Result<Value> {
    let rules: String = lib
        .connect()?
        .query_row(
            "SELECT json FROM mix_playlists WHERE playlist_id=?1",
            [playlist],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .ok_or("This playlist is not a mood mix")?;
    serde_json::from_str(&rules).map_err(err)
}

/// Puts `tracks` in a playlist instead of the ones it has.
fn replace(db: &Connection, playlist: i64, tracks: &[i64]) -> Result<()> {
    db.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id=?1",
        [playlist],
    )
    .map_err(err)?;
    let mut insert = db
        .prepare(
            "INSERT OR IGNORE INTO playlist_tracks(playlist_id,track_id,position) VALUES(?1,?2,?3)",
        )
        .map_err(err)?;
    for (i, id) in tracks.iter().enumerate() {
        insert
            .execute(params![playlist, id, i as i64 + 1])
            .map_err(err)?;
    }
    playlists::bump(db)
}

/// Changes what a living mix is built from and rebuilds it. A smart playlist that was given a mood
/// becomes a mix.
pub fn update(lib: &Library, playlist: i64, r: &Request) -> Result<()> {
    smart::check_source(&*lib.connect()?, Some(playlist), &r.filter)?;
    let tracks = ids(&build(lib, r)?);
    if tracks.is_empty() {
        return Err("Nothing fits this mood yet".into());
    }
    let rules = serde_json::to_string(r).map_err(err)?;
    crate::sqlite::retry_busy(|| {
        let mut db = lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let mut living = 0;
        for table in ["mix_playlists", "smart_playlists"] {
            living += tx
                .execute(
                    &format!("DELETE FROM {table} WHERE playlist_id=?1"),
                    [playlist],
                )
                .map_err(err)?;
        }
        if living == 0 {
            return Err("This playlist no longer fills itself".into());
        }
        tx.execute(
            "INSERT INTO mix_playlists VALUES(?1,?2,?3)",
            params![playlist, rules, now().parse::<i64>().unwrap_or(0)],
        )
        .map_err(err)?;
        replace(&tx, playlist, &tracks)?;
        tx.commit().map_err(err)
    })
}

/// Rebuilds a living mix with a new seed, replacing its tracks. With `max_age`, only when it
/// was last built longer ago than that (seconds). An empty result keeps the old tracks.
pub fn refresh(lib: &Library, playlist: i64, max_age: Option<i64>) -> Result<Value> {
    let row: Option<(String, i64)> = lib
        .connect()?
        .query_row(
            "SELECT json,built FROM mix_playlists WHERE playlist_id=?1",
            [playlist],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    let Some((rules, built)) = row else {
        return Err("This playlist is not a mood mix".into());
    };
    let now: i64 = now().parse().unwrap_or(0);
    if max_age.is_some_and(|age| now - built < age) {
        return Ok(json!({"refreshed": false}));
    }
    let mut r: Request = serde_json::from_str(&rules).map_err(err)?;
    r.seed = now as u64 ^ playlist as u64;
    let tracks = ids(&build(lib, &r)?);
    crate::sqlite::retry_busy(|| {
        let mut db = lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        if !tracks.is_empty() {
            replace(&tx, playlist, &tracks)?;
        }
        tx.execute(
            "UPDATE mix_playlists SET built=?2 WHERE playlist_id=?1",
            params![playlist, now],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    })?;
    Ok(json!({"refreshed": !tracks.is_empty(), "count": tracks.len()}))
}

/// Keeps the current tracks and stops refreshing: the mix becomes a normal playlist.
pub fn freeze(lib: &Library, playlist: i64) -> Result<()> {
    lib.connect()?
        .execute("DELETE FROM mix_playlists WHERE playlist_id=?1", [playlist])
        .map(|_| ())
        .map_err(err)
}

/// Undoes `freeze`: the playlist is a mix again. Its tracks stay until the next day's pick.
pub fn thaw(lib: &Library, playlist: i64, r: &Request) -> Result<()> {
    let rules = serde_json::to_string(r).map_err(err)?;
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    playlists::plain(&tx, playlist)?;
    smart::check_source(&tx, Some(playlist), &r.filter)?;
    tx.execute(
        "INSERT INTO mix_playlists VALUES(?1,?2,?3)",
        params![playlist, rules, now().parse::<i64>().unwrap_or(0)],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn library(tag: &str, tracks: &[(i64, &str, f32, f32, f32)]) -> (Arc<Library>, PathBuf) {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/mixes-{tag}-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'x','x','x','ready')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','x')",
            [],
        )
        .unwrap();
        // (id, artist, loudness dB, brightness Hz, tempo)
        for (id, artist, loud, bright, tempo) in tracks {
            db.execute(
                "INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,duration) VALUES(?1,1,1,?1,?1,'',1,'1','1',?1,?2,?1,?2,'Rock','flac','ok',?1,'','','','','','',1,200)",
                params![id, artist],
            )
            .unwrap();
            let level = (loud + 40.) / 40.;
            db.execute(
                "INSERT INTO track_features VALUES(?1,'1:1',?2,0,NULL,?3,0.6,?4,?5,?6,0.1,?7,0.2,0.3)",
                params![id, VERSION, tempo, loud, level, level * 4., bright],
            )
            .unwrap();
        }
        (lib, profile)
    }
    fn generated() -> Vec<(i64, String, f32, f32, f32)> {
        (1..=60)
            .map(|i| {
                let x = i as f32 / 60.;
                (
                    i,
                    format!("Artist {}", i % 12),
                    -40. + 35. * x,
                    500. + 4000. * x,
                    80. + 80. * x,
                )
            })
            .collect()
    }
    fn mix(lib: &Library, energy: f32, shape: Shape, minutes: u32) -> Value {
        build(
            lib,
            &Request {
                energy,
                minutes,
                shape,
                ..Default::default()
            },
        )
        .unwrap()
    }
    fn energies(v: &Value) -> Vec<f64> {
        v["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["energy"].as_f64().unwrap())
            .collect()
    }
    #[test]
    fn mixes_follow_energy_shape_and_space_artists() {
        let rows = generated();
        let refs: Vec<(i64, &str, f32, f32, f32)> = rows
            .iter()
            .map(|(a, b, c, d, e)| (*a, b.as_str(), *c, *d, *e))
            .collect();
        let (lib, profile) = library("a", &refs);
        let calm = mix(&lib, 0.1, Shape::Steady, 30);
        let intense = mix(&lib, 0.9, Shape::Steady, 30);
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        assert!(avg(&energies(&calm)) < 0.25 && avg(&energies(&intense)) > 0.75);
        assert!(calm["seconds"].as_f64().unwrap() >= 1800.);
        assert_eq!(calm["analysed"], 60);
        let rise = energies(&mix(&lib, 0.5, Shape::Rise, 40));
        let half = rise.len() / 2;
        assert!(avg(&rise[..half]) + 0.15 < avg(&rise[half..]), "{rise:?}");
        let tracks = intense["tracks"].as_array().unwrap();
        for pair in tracks.windows(2) {
            assert_ne!(pair[0]["artist"], pair[1]["artist"]);
        }
        // Too long for what fits: the mix stops short instead of drifting off-mood.
        assert_eq!(mix(&lib, 0.1, Shape::Steady, 600)["short"], true);
        // Different seeds vary the mix.
        let other = build(
            &lib,
            &Request {
                energy: 0.5,
                minutes: 30,
                seed: 7,
                ..Default::default()
            },
        )
        .unwrap();
        assert_ne!(other["ids"], mix(&lib, 0.5, Shape::Steady, 30)["ids"]);
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn sources_and_history_narrow_the_pool() {
        let rows = generated();
        let refs: Vec<(i64, &str, f32, f32, f32)> = rows
            .iter()
            .map(|(a, b, c, d, e)| (*a, b.as_str(), *c, *d, *e))
            .collect();
        let (lib, profile) = library("b", &refs);
        let db = lib.connect().unwrap();
        db.execute("UPDATE library_tracks SET favorite=1 WHERE id<=10", [])
            .unwrap();
        db.execute(
            "INSERT INTO track_stats(track_id,plays,skips,last_played) VALUES(1,1,0,?1),(2,0,5,NULL)",
            [now().parse::<i64>().unwrap()],
        )
        .unwrap();
        let liked = build(
            &lib,
            &Request {
                filter: Filter {
                    favorites_only: true,
                    ..Default::default()
                },
                energy: 0.1,
                minutes: 10,
                avoid_days: 7,
                skip_skipped: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(liked["total"], 10);
        assert_eq!(liked["excluded"], 2);
        let ids = liked["ids"].as_array().unwrap();
        assert!(
            !ids.is_empty()
                && ids
                    .iter()
                    .all(|id| (3..=10).contains(&id.as_i64().unwrap()))
        );
        // The listening rules narrow a mood too, and can set the order.
        let never = build(
            &lib,
            &Request {
                energy: 0.1,
                minutes: 30,
                tracks: Some(5),
                rules: Some(smart::Rules {
                    max_plays: Some(0),
                    order: smart::Order::Title,
                    ..Default::default()
                }),
                ordered: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(never["total"], 59, "all but the played track");
        let ids: Vec<i64> = never["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_i64().unwrap())
            .collect();
        assert_eq!(ids.len(), 5);
        assert!(!ids.contains(&1) && ids.is_sorted());
        assert!(build(
            &lib,
            &Request {
                energy: 0.5,
                minutes: 2,
                ..Default::default()
            }
        )
        .is_err());
        drop(db);
        let _ = std::fs::remove_dir_all(profile);
        let (few, profile) = library("c", &refs[..5]);
        assert!(build(
            &few,
            &Request {
                energy: 0.5,
                minutes: 30,
                ..Default::default()
            }
        )
        .unwrap_err()
        .message()
        .contains("analysed"));
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn seed_tracks_lead_and_living_mixes_refresh() {
        let rows = generated();
        let refs: Vec<(i64, &str, f32, f32, f32)> = rows
            .iter()
            .map(|(a, b, c, d, e)| (*a, b.as_str(), *c, *d, *e))
            .collect();
        let (lib, profile) = library("d", &refs);
        let like = build(
            &lib,
            &Request {
                minutes: 30,
                seed_track: Some(45),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(like["ids"][0], 45);
        let e = like["tracks"][0]["energy"].as_f64().unwrap();
        assert!(energies(&like).iter().all(|x| (x - e).abs() <= 0.31));
        let rules = Request {
            energy: 0.2,
            minutes: 20,
            ..Default::default()
        };
        let saved = save(&lib, "Calm mix", &rules).unwrap();
        let id = saved["playlist"].as_i64().unwrap();
        let listed = playlists::list(&lib).unwrap();
        assert_eq!(listed[0]["mix"], true);
        assert_eq!(listed[0]["count"], saved["added"]);
        // Fresh mixes are left alone; an explicit refresh rebuilds with a new seed.
        assert_eq!(refresh(&lib, id, Some(86400)).unwrap()["refreshed"], false);
        assert_eq!(refresh(&lib, id, None).unwrap()["refreshed"], true);
        // Taking the mood out makes it a smart playlist, putting one back a mix again.
        assert!(update(&lib, 999, &rules).is_err());
        let plain = smart::Rules {
            limit: Some(3),
            ..Default::default()
        };
        smart::update(&lib, id, &plain).unwrap();
        let kind = |lib: &Library| {
            let listed = playlists::list(lib).unwrap();
            (
                listed[0]["mix"] == true,
                listed[0]["smart"] == true,
                listed[0]["count"].as_i64().unwrap(),
            )
        };
        assert_eq!(kind(&lib), (false, true, 3));
        assert!(request(&lib, id).is_err());
        update(
            &lib,
            id,
            &Request {
                tracks: Some(4),
                ..rules.clone()
            },
        )
        .unwrap();
        assert_eq!(kind(&lib), (true, false, 4));
        assert_eq!(request(&lib, id).unwrap()["tracks"], 4);
        freeze(&lib, id).unwrap();
        assert!(refresh(&lib, id, None).is_err());
        assert_eq!(playlists::list(&lib).unwrap()[0]["mix"], false);
        thaw(&lib, id, &rules).unwrap();
        assert_eq!(kind(&lib), (true, false, 4));
        assert!(thaw(&lib, id, &rules).is_err());
        playlists::delete(&lib, id).unwrap();
        assert!(build(
            &lib,
            &Request {
                minutes: 30,
                seed_track: Some(999),
                ..Default::default()
            }
        )
        .is_err());
        let _ = std::fs::remove_dir_all(profile);
    }
}
