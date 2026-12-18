//! Local listening history: one row per counted play or skip, plus per-track totals.
//! Rows copy the track's names so history survives rescans, moves and removals.
use super::*;

/// Heard time that makes a play: 30 s, or half of a shorter track.
pub fn counts(heard: f64, duration: f64) -> bool {
    heard >= 30. || (duration > 0. && heard >= duration / 2.)
}

/// The track being listened to right now; heard time only grows while it actually plays.
#[derive(Clone, Debug)]
pub struct Active {
    pub track_id: i64,
    pub started_at: i64,
    pub heard: f64,
    pub duration: f64,
    last_position: Option<f64>,
    names: [String; 4],
}
impl Active {
    pub fn start(track: &query::Track) -> Self {
        Self {
            track_id: track.id,
            started_at: unix_now(),
            heard: 0.,
            duration: track.duration,
            last_position: None,
            names: [
                track.title.clone(),
                track.artist.clone(),
                track.album.clone(),
                track.genre.clone(),
            ],
        }
    }
    /// Adds the time since the last observation when playing forward normally and `audible`
    /// (not muted, volume above 0); seeks, pauses and muted time add nothing.
    pub fn observe(&mut self, position: f64, playing: bool, audible: bool) {
        if let Some(last) = self.last_position {
            let step = position - last;
            if playing && audible && step > 0. && step < 1.5 {
                self.heard += step;
            }
        }
        self.last_position = position.is_finite().then_some(position);
    }
    /// The row to keep, if any: counted plays, and skips of tracks that were heard but not counted.
    pub fn finish(self, skipped: bool) -> Option<Listen> {
        let counted = counts(self.heard, self.duration);
        if !counted && !(skipped && self.heard >= 1.) {
            return None;
        }
        let [title, artist, album, genre] = self.names;
        Some(Listen {
            track_id: self.track_id,
            started_at: self.started_at,
            heard_ms: (self.heard * 1000.).round() as i64,
            duration_ms: (self.duration * 1000.).round() as i64,
            counted,
            skipped: skipped && !counted,
            title,
            artist,
            album,
            genre,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Listen {
    pub track_id: i64,
    pub started_at: i64,
    pub heard_ms: i64,
    pub duration_ms: i64,
    pub counted: bool,
    pub skipped: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Writes listens and their per-track totals in one transaction.
pub fn record(db: &mut Connection, listens: &[Listen]) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    for l in listens {
        tx.execute(
            "INSERT INTO listens(track_id,started_at,heard_ms,duration_ms,counted,skipped,title,artist,album,genre) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![l.track_id, l.started_at, l.heard_ms, l.duration_ms, l.counted, l.skipped, l.title, l.artist, l.album, l.genre],
        )?;
        let (plays, skips) = (l.counted as i64, l.skipped as i64);
        let played = l.counted.then_some(l.started_at);
        tx.execute(
            "INSERT INTO track_stats(track_id,plays,skips,heard_ms,first_played,last_played) VALUES(?1,?2,?3,?4,?5,?5)
             ON CONFLICT(track_id) DO UPDATE SET plays=plays+excluded.plays,skips=skips+excluded.skips,heard_ms=heard_ms+excluded.heard_ms,
             first_played=coalesce(first_played,excluded.first_played),last_played=coalesce(excluded.last_played,last_played)",
            params![l.track_id, plays, skips, l.heard_ms, played],
        )?;
    }
    scrobble::enqueue(&tx, listens)?;
    tx.commit()
}

/// Whether the user paused listening history; paused listens are dropped, not queued.
pub fn paused(db: &Connection) -> bool {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='history_paused'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|v| v != 0)
}
pub fn set_paused(lib: &Library, paused: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT INTO library_meta VALUES('history_paused',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [paused as i64],
        )
        .map(|_| ())
        .map_err(err)
}
/// Deletes all listening history and play counts.
pub fn clear(lib: &Library) -> Result<()> {
    lib.connect()?
        .execute_batch("BEGIN IMMEDIATE;DELETE FROM listens;DELETE FROM track_stats;COMMIT;")
        .map_err(err)
}

/// Counted plays newest first, one page at a time. `before` is the last row of the previous page
/// as (started_at, id), so pages stay stable while new plays arrive.
pub fn recent(lib: &Library, before: Option<(i64, i64)>, limit: i64) -> Result<serde_json::Value> {
    let limit = limit.clamp(1, 200);
    let db = lib.connect()?;
    let (at, id) = before.unwrap_or((i64::MAX, i64::MAX));
    let rows = db
        .prepare(
            "SELECT l.id,l.track_id,l.started_at,l.title,l.artist,l.album,t.art_key,CASE WHEN t.removed=0 THEN t.album_key END,
             coalesce(t.album_artist,'')
             FROM listens l LEFT JOIN library_tracks t ON t.id=l.track_id
             WHERE l.counted=1 AND (l.started_at<?1 OR (l.started_at=?1 AND l.id<?2))
             ORDER BY l.started_at DESC,l.id DESC LIMIT ?3",
        )
        .map_err(err)?
        .query_map(params![at, id, limit + 1], |r| {
            Ok(serde_json::json!({"id":r.get::<_,i64>(0)?,"trackId":r.get::<_,i64>(1)?,"at":r.get::<_,i64>(2)?,
                "title":r.get::<_,String>(3)?,"artist":r.get::<_,String>(4)?,"album":r.get::<_,String>(5)?,
                "artKey":r.get::<_,Option<String>>(6)?,"albumKey":r.get::<_,Option<String>>(7)?,"albumArtist":r.get::<_,String>(8)?}))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let more = rows.len() as i64 > limit;
    let rows: Vec<_> = rows.into_iter().take(limit as usize).collect();
    Ok(serde_json::json!({"listens": rows, "more": more, "paused": paused(&db)}))
}

/// A list on the Recent screen that plays as a queue.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecentList {
    Played,
    Liked,
}
/// The tracks of a Recent list, newest first and still in the library: each played track once,
/// by its latest counted play, or the liked tracks by when they were liked (as the screen shows).
pub fn recent_ids(lib: &Library, list: RecentList) -> Result<Vec<i64>> {
    let sql = match list {
        RecentList::Played => {
            "SELECT l.track_id FROM listens l JOIN library_tracks t ON t.id=l.track_id
             WHERE l.counted=1 AND t.removed=0
             GROUP BY l.track_id ORDER BY max(l.started_at) DESC,max(l.id) DESC LIMIT 100000"
        }
        RecentList::Liked => {
            "SELECT id FROM library_tracks WHERE removed=0 AND favorite=1
             ORDER BY liked_at DESC,id DESC LIMIT 100000"
        }
    };
    let db = lib.connect()?;
    let ids = db
        .prepare(sql)
        .map_err(err)?
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<Vec<i64>, _>>()
        .map_err(err)?;
    Ok(ids)
}

const DAY: i64 = 86_400;
/// Days away that make a track "back again" or "gone quiet" in Stats.
const QUIET_DAYS: i64 = 90;
/// Consecutive days with a counted play ending today (or yesterday), and the longest run.
fn streaks(mut days: Vec<i64>, today: i64) -> (i64, i64) {
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    let (mut current, mut best, mut run) = (0, 0, 0);
    let mut previous: Option<i64> = None;
    for (i, day) in days.iter().enumerate() {
        run = if previous == Some(day + 1) {
            run + 1
        } else {
            1
        };
        best = best.max(run);
        if i as i64 + 1 == run && days[0] >= today - 1 {
            current = run;
        }
        previous = Some(*day);
    }
    (current, best)
}

/// Tracks, albums, bytes and seconds Selecta added per local day (`?1` = UTC offset), from
/// `added_at`: when Selecta first indexed the file, not the file's own dates. `day` is the
/// local midnight in Unix seconds, NULL for tracks indexed before added times were kept. An
/// album is added with its first track (undated if any track is); only tracks still in the
/// library count.
// A CUE sheet's tracks share one audio image, whose size is counted once, with its first track.
const GROWTH_SQL: &str = "WITH t AS (SELECT album_key,CASE WHEN cue_index<=1 THEN size ELSE 0 END AS size,duration,CASE WHEN added_at>0 THEN added_at END AS a
    FROM library_tracks WHERE removed=0),
  joined AS (SELECT a,1 AS tracks,0 AS albums,size AS bytes,duration AS seconds FROM t
    UNION ALL SELECT CASE WHEN count(a)=count(*) THEN min(a) END,0,1,0,0 FROM t GROUP BY album_key)
  SELECT (a+?1)/86400*86400 AS d,sum(tracks),sum(albums),sum(bytes),sum(seconds) FROM joined GROUP BY d ORDER BY d";

/// Liked tracks per local day (`?1` = UTC offset) by when they were last liked; `day` is NULL
/// for tracks liked before like times were kept. Only likes that still stand on tracks still
/// in the library count: unliking clears the time, so this can only grow.
const LIKES_SQL: &str =
    "SELECT CASE WHEN liked_at>0 THEN (liked_at+?1)/86400*86400 END AS d,count(*)
    FROM library_tracks WHERE removed=0 AND favorite=1 GROUP BY d ORDER BY d";

/// Plays that make a track you haven't liked worth suggesting in Stats.
const OFTEN_PLAYS: i64 = 5;

/// Bounded listening summary since `from` (Unix seconds, 0 = all time); `offset` is the
/// viewer's UTC offset in seconds so days and hours are local.
pub fn stats(lib: &Library, from: i64, to: Option<i64>, offset: i64) -> Result<serde_json::Value> {
    let to = to.unwrap_or(i64::MAX);
    if from < 0 || to <= from || offset.abs() > 14 * 3600 {
        return Err("Invalid stats range".into());
    }
    let db = lib.connect()?;
    db.execute_batch("BEGIN").map_err(err)?;
    let (heard, plays, skips, tracks, artists, albums): (i64, i64, i64, i64, i64, i64) = db
        .query_row(
            "SELECT coalesce(sum(heard_ms),0),coalesce(sum(counted),0),coalesce(sum(skipped),0),
             count(DISTINCT CASE WHEN counted=1 THEN track_id END),count(DISTINCT CASE WHEN counted=1 THEN artist END),
             count(DISTINCT CASE WHEN counted=1 THEN artist||char(31)||album END) FROM listens WHERE started_at>=?1 AND started_at<?3",
            [from, offset, to],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(err)?;
    let rows = |sql: &str,
                values: &[&dyn rusqlite::ToSql],
                read: &dyn Fn(&rusqlite::Row<'_>) -> rusqlite::Result<serde_json::Value>|
     -> Result<Vec<serde_json::Value>> {
        db.prepare(sql)
            .map_err(err)?
            .query_map(values, |r| read(r))
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)
    };
    let top_tracks = rows(
        "SELECT l.track_id,min(l.title),min(l.artist),min(l.album),count(*) AS n,sum(l.heard_ms),t.art_key,
         CASE WHEN t.removed=0 THEN t.album_key END,coalesce(t.album_artist,'') FROM listens l LEFT JOIN library_tracks t ON t.id=l.track_id
         WHERE l.started_at>=?1 AND started_at<?3 AND l.counted=1 GROUP BY l.track_id ORDER BY n DESC,sum(l.heard_ms) DESC,l.track_id LIMIT 50",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"id":r.get::<_,i64>(0)?,"title":r.get::<_,String>(1)?,"artist":r.get::<_,String>(2)?,
                "album":r.get::<_,String>(3)?,"plays":r.get::<_,i64>(4)?,"heardMs":r.get::<_,i64>(5)?,
                "artKey":r.get::<_,Option<String>>(6)?,"albumKey":r.get::<_,Option<String>>(7)?,"albumArtist":r.get::<_,String>(8)?}))
        },
    )?;
    let top_artists = rows(
        "SELECT l.artist,count(*) AS n,sum(l.heard_ms),min(t.art_key),count(DISTINCT l.track_id) FROM listens l
         LEFT JOIN library_tracks t ON t.id=l.track_id WHERE l.started_at>=?1 AND started_at<?3 AND l.counted=1
         AND lower(trim(l.artist)) NOT IN ('','unknown','unknown artist') GROUP BY l.artist ORDER BY n DESC,sum(l.heard_ms) DESC,l.artist LIMIT 10",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"name":r.get::<_,String>(0)?,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?,
                "artKey":r.get::<_,Option<String>>(3)?,"tracks":r.get::<_,i64>(4)?}))
        },
    )?;
    // Credited like the Albums view; the plays' own artists only stand in for albums the library never indexed.
    let top_albums = rows(
        "SELECT min(l.album),coalesce(CASE WHEN json_valid(t.album_key) THEN CASE WHEN json_extract(t.album_key,'$[2]')='various artists' THEN 'Various artists' END END,
         min(t.album_artist),CASE WHEN count(DISTINCT l.artist)>1 THEN 'Various artists' ELSE min(l.artist) END),count(*) AS n,
         sum(l.heard_ms),min(t.art_key),min(CASE WHEN t.removed=0 THEN t.album_key END) FROM listens l
         LEFT JOIN library_tracks t ON t.id=l.track_id WHERE l.started_at>=?1 AND started_at<?3 AND l.counted=1 AND l.album!=''
         GROUP BY coalesce(t.album_key,l.album) ORDER BY n DESC,sum(l.heard_ms) DESC,min(l.album) LIMIT 10",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"label":r.get::<_,String>(0)?,"artist":r.get::<_,String>(1)?,"plays":r.get::<_,i64>(2)?,
                "heardMs":r.get::<_,i64>(3)?,"artKey":r.get::<_,Option<String>>(4)?,"albumKey":r.get::<_,Option<String>>(5)?}))
        },
    )?;
    let top_genres = rows(
        "SELECT genre,count(*) AS n,sum(heard_ms) FROM listens WHERE started_at>=?1 AND started_at<?3 AND counted=1 AND genre!=''
         GROUP BY genre ORDER BY n DESC,genre LIMIT 8",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"name":r.get::<_,String>(0)?,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?}))
        },
    )?;
    let hours = rows(
        "SELECT CAST(strftime('%w',started_at+?2,'unixepoch') AS INTEGER),CAST(strftime('%H',started_at+?2,'unixepoch') AS INTEGER),count(*)
         FROM listens WHERE started_at>=?1 AND started_at<?3 AND counted=1 GROUP BY 1,2",
        &[&from, &offset, &to],
        &|r| Ok(serde_json::json!([r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?])),
    )?;
    let mut daily = rows(
        "SELECT (started_at+?2)/86400 AS d,count(*),sum(heard_ms) FROM listens WHERE started_at>=?1 AND started_at<?3 AND counted=1
         GROUP BY d ORDER BY d DESC LIMIT 366",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"day":r.get::<_,i64>(0)?*DAY,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?}))
        },
    )?;
    daily.reverse();
    let mut monthly = rows(
        "SELECT strftime('%Y-%m',started_at+?2,'unixepoch') AS m,count(*),sum(heard_ms) FROM listens WHERE started_at>=?1 AND started_at<?3 AND counted=1
         GROUP BY m ORDER BY m DESC LIMIT 120",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"month":r.get::<_,String>(0)?,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?}))
        },
    )?;
    monthly.reverse();
    let days = db
        .prepare("SELECT DISTINCT (started_at+?1)/86400 FROM listens WHERE counted=1 ORDER BY 1 DESC LIMIT 4000")
        .map_err(err)?
        .query_map([offset], |r| r.get::<_, i64>(0))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let (streak, best_streak) = streaks(days, (unix_now() + offset) / DAY);
    let new_artists: i64 = db
        .query_row(
            "SELECT count(*) FROM (SELECT min(started_at) AS f FROM listens WHERE counted=1 AND artist!='' GROUP BY artist) WHERE f>=?1 AND f<?2",
            [from, to],
            |r| r.get(0),
        )
        .map_err(err)?;
    let discovery = rows(
        "SELECT l.artist,count(*) AS n,sum(l.heard_ms),min(t.art_key) FROM listens l LEFT JOIN library_tracks t ON t.id=l.track_id
         WHERE l.started_at>=?1 AND l.started_at<?3 AND l.counted=1 AND lower(trim(l.artist)) NOT IN ('','unknown','unknown artist')
         AND l.artist NOT IN (SELECT artist FROM listens WHERE counted=1 AND started_at<?1)
         GROUP BY l.artist ORDER BY n DESC,l.artist LIMIT 1",
        &[&from, &offset, &to],
        &|r| {
            Ok(serde_json::json!({"name":r.get::<_,String>(0)?,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?,"artKey":r.get::<_,Option<String>>(3)?}))
        },
    )?;
    let (library_tracks, played_tracks): (i64, i64) = db
        .query_row(
            "SELECT count(*),count(s.track_id) FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id AND s.plays>0 WHERE t.removed=0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let formats = rows(
        "SELECT lower(format),count(*),coalesce(sum(CASE WHEN cue_index<=1 THEN size END),0),coalesce(sum(duration),0) FROM library_tracks WHERE removed=0
         GROUP BY lower(format) ORDER BY 2 DESC,1",
        &[],
        &|r| {
            Ok(serde_json::json!({"format":r.get::<_,String>(0)?,"tracks":r.get::<_,i64>(1)?,
                "bytes":r.get::<_,i64>(2)?,"seconds":r.get::<_,f64>(3)?}))
        },
    )?;
    let growth = rows(GROWTH_SQL, &[&offset], &|r| {
        Ok(
            serde_json::json!({"day":r.get::<_,Option<i64>>(0)?,"tracks":r.get::<_,i64>(1)?,"albums":r.get::<_,i64>(2)?,
            "bytes":r.get::<_,i64>(3)?,"seconds":r.get::<_,f64>(4)?}),
        )
    })?;
    let rediscovered = |r: &rusqlite::Row<'_>| {
        Ok(
            serde_json::json!({"id":r.get::<_,i64>(0)?,"title":r.get::<_,String>(1)?,"artist":r.get::<_,String>(2)?,
            "album":r.get::<_,String>(3)?,"artKey":r.get::<_,Option<String>>(4)?,"albumKey":r.get::<_,String>(5)?,
            "plays":r.get::<_,i64>(6)?,"lastPlayed":r.get::<_,i64>(7)?,"awayDays":r.get::<_,i64>(8)?,"albumArtist":r.get::<_,String>(9)?}),
        )
    };
    // Played in the range after QUIET_DAYS or more without a counted play; the longest absence leads.
    let back_again = rows(
        "WITH l AS (SELECT track_id,started_at,started_at-lag(started_at) OVER (PARTITION BY track_id ORDER BY started_at) AS away
           FROM listens WHERE counted=1 AND started_at<?3)
         SELECT t.id,t.title,t.artist,t.album,t.art_key,t.album_key,coalesce(s.plays,0),max(l.started_at),max(l.away)/86400,t.album_artist
         FROM l JOIN library_tracks t ON t.id=l.track_id AND t.removed=0 LEFT JOIN track_stats s ON s.track_id=t.id
         WHERE l.started_at>=?1 AND l.away>=?2*86400 GROUP BY t.id ORDER BY max(l.away) DESC,t.id LIMIT 50",
        &[&from, &QUIET_DAYS, &to],
        &rediscovered,
    )?;
    // Played often (or liked and played) and not since QUIET_DAYS ago, whatever the range.
    let now = unix_now();
    let gone_quiet = rows(
        "SELECT t.id,t.title,t.artist,t.album,t.art_key,t.album_key,s.plays,s.last_played,(?1-s.last_played)/86400,t.album_artist
         FROM track_stats s JOIN library_tracks t ON t.id=s.track_id AND t.removed=0
         WHERE s.last_played<?1-?2*86400 AND (s.plays>=3 OR (t.favorite=1 AND s.plays>=1))
         ORDER BY s.plays+5*t.favorite DESC,s.last_played,t.id LIMIT 50",
        &[&now, &QUIET_DAYS],
        &rediscovered,
    )?;
    // Played often and never liked: the likes you haven't given yet, most played first.
    let not_liked = rows(
        "SELECT t.id,t.title,t.artist,t.album,t.art_key,t.album_key,s.plays,coalesce(s.last_played,0),
         (?1-coalesce(s.last_played,?1))/86400,t.album_artist
         FROM track_stats s JOIN library_tracks t ON t.id=s.track_id AND t.removed=0 AND t.favorite=0
         WHERE s.plays>=?2 ORDER BY s.plays DESC,s.last_played DESC,t.id LIMIT 50",
        &[&now, &OFTEN_PLAYS],
        &rediscovered,
    )?;
    let likes = rows(LIKES_SQL, &[&offset], &|r| {
        Ok(serde_json::json!({"day":r.get::<_,Option<i64>>(0)?,"tracks":r.get::<_,i64>(1)?}))
    })?;
    let (liked_tracks, liked_in_range): (i64, i64) = db
        .query_row(
            "SELECT count(*),count(CASE WHEN liked_at>=?1 AND liked_at<?2 AND liked_at>0 THEN 1 END)
             FROM library_tracks WHERE removed=0 AND favorite=1",
            [from, to],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let since: Option<i64> = db
        .query_row("SELECT min(started_at) FROM listens", [], |r| r.get(0))
        .map_err(err)?;
    let paused = paused(&db);
    db.execute_batch("COMMIT").map_err(err)?;
    Ok(serde_json::json!({
        "heardMs": heard, "plays": plays, "skips": skips, "tracks": tracks, "artists": artists, "albums": albums,
        "newArtists": new_artists, "discovery": discovery.into_iter().next(), "streak": streak, "bestStreak": best_streak,
        "libraryTracks": library_tracks, "playedTracks": played_tracks, "since": since, "paused": paused,
        "topTracks": top_tracks, "topArtists": top_artists, "topAlbums": top_albums, "topGenres": top_genres,
        "hours": hours, "daily": daily, "monthly": monthly, "formats": formats, "growth": growth,
        "backAgain": back_again, "goneQuiet": gone_quiet, "quietDays": QUIET_DAYS,
        "likedTracks": liked_tracks, "likedInRange": liked_in_range, "likes": likes,
        "notLiked": not_liked, "oftenPlays": OFTEN_PLAYS,
    }))
}

/// Months (YYYY-MM, newest first, up to 36) and years with at least `minimum` counted plays, in local time.
pub fn recaps(lib: &Library, offset: i64, minimum: i64) -> Result<serde_json::Value> {
    if offset.abs() > 14 * 3600 {
        return Err("Invalid time zone offset".into());
    }
    let db = lib.connect()?;
    let list = |format: &str, limit: i64| -> Result<Vec<serde_json::Value>> {
        db.prepare(&format!("SELECT strftime('{format}',started_at+?1,'unixepoch') AS p,count(*),sum(heard_ms) FROM listens WHERE counted=1 GROUP BY p HAVING count(*)>=?2 ORDER BY p DESC LIMIT ?3"))
            .map_err(err)?
            .query_map(params![offset, minimum, limit], |r| {
                Ok(serde_json::json!({"period":r.get::<_,String>(0)?,"plays":r.get::<_,i64>(1)?,"heardMs":r.get::<_,i64>(2)?}))
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)
    };
    Ok(serde_json::json!({"months": list("%Y-%m", 36)?, "years": list("%Y", 20)?}))
}

/// Writes a recap image the page rendered; only PNG data up to 12 MB is accepted.
pub fn write_png(path: &Path, data: &str) -> Result<()> {
    use base64::Engine;
    if data.len() > 16 * 1024 * 1024 {
        return Err("Recap image is too large".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "Recap image data is invalid")?;
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Err("Recap image must be a PNG".into());
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err("Save the recap as a .png file".into());
    }
    std::fs::write(path, bytes).map_err(|e| format!("Could not save the recap image: {e}").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(id: i64, duration: f64) -> query::Track {
        query::Track {
            id,
            root_id: 1,
            title: format!("Generated {id}"),
            artist: "Generated Artist".into(),
            album: "Generated Album".into(),
            album_artist: "Generated Artist".into(),
            genre: "Test".into(),
            year: None,
            track: 1,
            disc: 1,
            duration,
            format: "flac".into(),
            metadata_status: "ok".into(),
            art_key: None,
            relative: "a.flac".into(),
            root_label: "Generated".into(),
            root_status: "online".into(),
            favorite: false,
            rating: 0,
            album_key: "k".into(),
            plays: 0,
            skips: 0,
            last_played: None,
            sample_rate: 0,
            bit_depth: 0,
            bitrate: 0,
            channels: 0,
            composer: String::new(),
            conductor: String::new(),
            performer: String::new(),
            rip: 0,
            dr: None,
            cutoff: None,
            suspect: 0,
            work: String::new(),
            movement: String::new(),
            movement_number: 0,
            movement_total: 0,
        }
    }
    fn play(a: &mut Active, from: f64, to: f64, playing: bool) {
        let mut p = from;
        while p <= to {
            a.observe(p, playing, true);
            p += 0.2;
        }
    }
    #[test]
    fn heard_time_ignores_seeks_and_pauses_and_thresholds_apply() {
        let mut a = Active::start(&track(1, 240.));
        play(&mut a, 0., 20., true);
        play(&mut a, 20., 60., false); // paused: position frozen in reality, but nothing counts
        a.observe(200., true, true); // seek forward
        play(&mut a, 200., 205., true);
        assert!((a.heard - 25.).abs() < 0.5, "heard {}", a.heard);
        let skip = a.clone().finish(true).unwrap();
        assert!(skip.skipped && !skip.counted);
        assert!(a.clone().finish(false).is_none());
        play(&mut a, 205., 212., true);
        let counted = a.finish(true).unwrap();
        assert!(counted.counted && !counted.skipped);
        // Short tracks count at half their length; a one-second-or-less skip is ignored.
        let mut short = Active::start(&track(2, 20.));
        play(&mut short, 0., 10.4, true);
        assert!(short.finish(false).unwrap().counted);
        let mut blip = Active::start(&track(3, 200.));
        play(&mut blip, 0., 0.6, true);
        assert!(blip.finish(true).is_none());
    }
    #[test]
    fn muted_time_is_not_heard() {
        let silent = |a: &mut Active, from: f64, to: f64| {
            let mut p = from;
            while p <= to {
                a.observe(p, true, false);
                p += 0.2;
            }
        };
        // A short mute inside a play leaves it counted, with only the audible time heard.
        let mut call = Active::start(&track(1, 240.));
        play(&mut call, 0., 40., true);
        silent(&mut call, 40., 60.);
        play(&mut call, 60., 100., true);
        assert!((call.heard - 80.).abs() < 0.5, "heard {}", call.heard);
        assert!(call.finish(false).unwrap().counted);
        // A track that plays through muted is not a listen at all.
        let mut forgotten = Active::start(&track(2, 240.));
        silent(&mut forgotten, 0., 240.);
        assert_eq!(forgotten.heard, 0.);
        assert!(forgotten.finish(false).is_none());
    }
    #[test]
    fn streaks_count_runs_ending_today_or_yesterday() {
        assert_eq!(streaks(vec![], 100), (0, 0));
        assert_eq!(streaks(vec![100, 99, 98, 90, 89, 88, 87], 100), (3, 4));
        assert_eq!(streaks(vec![99, 98], 100), (2, 2));
        assert_eq!(streaks(vec![97, 96], 100), (0, 2));
    }
    #[test]
    fn growth_counts_what_selecta_added_per_local_day() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/growth-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        let old = (1_000_000_000_000_000_000_i64).to_string(); // file dates are ignored
        let day = 1_704_067_200; // 2024-01-01 00:00 UTC
                                 // (id, album, added_at, removed)
        for (id, album, added, removed) in [
            (1, "a", 0, 0),               // indexed before added times were kept
            (2, "a", day + 23 * 3600, 0), // 23:00 UTC is the next day at UTC+2; album a joined earlier
            (3, "b", day + 10 * 3600, 0),
            (4, "b", day + 11 * 3600, 0),
            (5, "c", day + 12 * 3600, 1), // removed tracks don't count
        ] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,added_at,duration) VALUES(?1,1,1,?1,?1,'',1000,?4,?4,'t','x',?2,'x','','flac','ok',?2,'','t','x',?2,'','t',1,?5,?3,60)",
                rusqlite::params![id, album, added, old, removed]).unwrap();
        }
        drop(db);
        let growth = stats(&lib, 0, None, 2 * 3600).unwrap()["growth"].clone();
        let row = |i: usize| {
            let g = &growth[i];
            (
                g["day"].as_i64(),
                g["tracks"].as_i64().unwrap(),
                g["albums"].as_i64().unwrap(),
            )
        };
        assert_eq!(row(0), (None, 1, 1));
        assert_eq!(row(1), (Some(day), 2, 1));
        assert_eq!(row(2), (Some(day + 86_400), 1, 0));
        assert_eq!(growth[1]["bytes"], 2000);
        assert_eq!(growth.as_array().unwrap().len(), 3);
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn sizes_count_a_cue_image_once() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/cue-size-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        // A 1000-byte file and the three tracks of one 5000-byte CUE image.
        for (id, key, size, cue) in [
            (1, "a.flac", 1000, 0),
            (2, "image.flac#1", 5000, 1),
            (3, "image.flac#2", 5000, 2),
            (4, "image.flac#3", 5000, 3),
        ] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,cue_index,added_at) VALUES(?1,1,1,?2,?2,'',?3,'','','t','x','b','x','','flac','ok','k','','t','x','b','','t',1,?4,1704067200)",
                rusqlite::params![id, key, size, cue]).unwrap();
        }
        drop(db);
        let stats = stats(&lib, 0, None, 0).unwrap();
        assert_eq!(stats["formats"][0]["tracks"], 4);
        assert_eq!(stats["formats"][0]["bytes"], 6000);
        assert_eq!(stats["growth"][0]["bytes"], 6000);
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn likes_count_standing_likes_by_local_day_and_suggest_unliked_favourites() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/likes-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        let day = 1_704_067_200; // 2024-01-01 00:00 UTC
                                 // (id, liked, liked_at, removed)
        for (id, liked, at, removed) in [
            (1, 1, 0, 0),               // liked before like times were kept
            (2, 1, day + 23 * 3600, 0), // the next day at UTC+2
            (3, 1, day + 10 * 3600, 0),
            (4, 1, day + 11 * 3600, 1), // removed tracks don't count
            (5, 0, 0, 0),
            (6, 0, 0, 0),
            (7, 1, day + 12 * 3600, 0),
        ] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,favorite,liked_at,added_at) VALUES(?1,1,1,?1,?1,'',0,'','',?1,'x','b','x','','flac','ok','k','','t','x','b','','t',1,?4,?2,?3,1)",
                rusqlite::params![id, liked, at, removed]).unwrap();
        }
        // Played often: 5 (not liked, 6 plays), 7 (liked, 9 plays). Track 6 has too few plays.
        let last = unix_now() - 3 * DAY;
        db.execute_batch(&format!(
            "INSERT INTO track_stats(track_id,plays,last_played) VALUES(5,6,{last}),(6,{},{last}),(7,9,{last});",
            OFTEN_PLAYS - 1
        ))
        .unwrap();
        drop(db);
        let summary = stats(&lib, day + 11 * 3600, None, 2 * 3600).unwrap();
        assert_eq!(summary["likedTracks"], 4);
        // Liked in the range: 2 and 7; 3 was liked before it, 1 has no time, 4 is gone.
        assert_eq!(summary["likedInRange"], 2);
        let likes = summary["likes"].as_array().unwrap();
        let row = |i: usize| {
            (
                likes[i]["day"].as_i64(),
                likes[i]["tracks"].as_i64().unwrap(),
            )
        };
        assert_eq!(likes.len(), 3);
        assert_eq!(row(0), (None, 1));
        assert_eq!(row(1), (Some(day), 2));
        assert_eq!(row(2), (Some(day + 86_400), 1));
        let not_liked = summary["notLiked"].as_array().unwrap();
        assert_eq!(not_liked.len(), 1);
        assert_eq!(not_liked[0]["id"], 5);
        assert_eq!(not_liked[0]["plays"], 6);
        assert_eq!(not_liked[0]["awayDays"], 3);
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn rediscovery_finds_returns_and_quiet_favourites() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/rediscover-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        for (id, liked, removed) in [(1, 0, 0), (2, 0, 0), (3, 1, 0), (4, 0, 0), (5, 0, 1)] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,favorite,added_at) VALUES(?1,1,1,?1,?1,'',0,'','',?1,'x','b','x','','flac','ok','k','','t','x','b','','t',1,?3,?2,1)",
                rusqlite::params![id, liked, removed]).unwrap();
        }
        let now = unix_now();
        let ago = |days: i64| now - days * DAY;
        // Track 1: back after 200 days, yesterday. Track 2: played 30 days apart (not away long enough).
        // Track 5: back after 200 days but removed from the library.
        for (track, at, counted) in [
            (1, ago(201), 1),
            (1, ago(1), 1),
            (2, ago(31), 1),
            (2, ago(1), 1),
            (5, ago(201), 1),
            (5, ago(1), 1),
            (1, ago(100), 0),
        ] {
            db.execute("INSERT INTO listens(track_id,started_at,heard_ms,duration_ms,counted,skipped,title,artist,album,genre) VALUES(?1,?2,1,1,?3,0,'t','x','b','')",
                rusqlite::params![track, at, counted]).unwrap();
        }
        // Quiet: track 3 liked with one play 120 days ago; track 4 with 5 plays 100 days ago;
        // track 2 with 5 plays but played yesterday; track 1 with 2 plays and not liked.
        db.execute_batch(&format!("INSERT INTO track_stats(track_id,plays,last_played) VALUES(3,1,{}),(4,5,{}),(2,5,{}),(1,2,{});",
            ago(120), ago(100), ago(1), ago(200))).unwrap();
        drop(db);
        let summary = stats(&lib, ago(7), None, 0).unwrap();
        let ids = |key: &str| {
            summary[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["id"].as_i64().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("backAgain"), vec![1]);
        assert_eq!(summary["backAgain"][0]["awayDays"], 200);
        // Liked counts as five plays: track 3 (1 + 5) leads track 4 (5).
        assert_eq!(ids("goneQuiet"), vec![3, 4]);
        assert_eq!(summary["goneQuiet"][1]["awayDays"], 100);
        // A range that ends before the return shows nothing back again.
        assert!(
            stats(&lib, ago(300), Some(ago(150)), 0).unwrap()["backAgain"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn plays_carry_the_album_artist_for_display() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/credits-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        let own = r#"[1,"","lead","own",null,""]"#;
        let mix = r#"[1,"","various artists","mix",null,""]"#;
        let at = unix_now() - DAY;
        // Own album: two tracks with different guests. Mix: a compilation. Track 9 was never in the library.
        for (id, artist, album, lead, key) in [
            (1, "Lead; Guest", "own", "Lead", own),
            (2, "Lead; Other", "own", "Lead", own),
            (3, "Solo", "mix", "Solo", mix),
            (9, "Unknown artist", "gone", "", ""),
        ] {
            if !key.is_empty() {
                db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,favorite,added_at) VALUES(?1,1,1,?1,?1,'',0,'','','t',?2,?3,?4,'','flac','ok',?5,'','t','x','b','','t',1,1,1)",
                    rusqlite::params![id, artist, album, lead, key]).unwrap();
            }
            db.execute("INSERT INTO listens(track_id,started_at,heard_ms,duration_ms,counted,skipped,title,artist,album,genre) VALUES(?1,?2,1,1,1,0,'t',?3,?4,'')",
                rusqlite::params![id, at + id, artist, album]).unwrap();
        }
        drop(db);
        let field = |rows: &serde_json::Value, key: &str, value: &str, want: &str| {
            let rows = rows.as_array().unwrap();
            let row = rows.iter().find(|r| r[key] == value).unwrap();
            row[want].as_str().unwrap().to_owned()
        };
        let summary = stats(&lib, 0, None, 0).unwrap();
        assert_eq!(
            field(
                &summary["topTracks"],
                "artist",
                "Lead; Guest",
                "albumArtist"
            ),
            "Lead"
        );
        assert_eq!(
            field(
                &summary["topTracks"],
                "artist",
                "Unknown artist",
                "albumArtist"
            ),
            ""
        );
        assert_eq!(
            field(&summary["topAlbums"], "label", "own", "artist"),
            "Lead"
        );
        assert_eq!(
            field(&summary["topAlbums"], "label", "mix", "artist"),
            "Various artists"
        );
        assert_eq!(
            field(&summary["topAlbums"], "label", "gone", "artist"),
            "Unknown artist"
        );
        let top = summary["topArtists"].as_array().unwrap();
        assert_eq!(top.len(), 3);
        assert!(top.iter().all(|a| a["name"] != "Unknown artist"));
        let page = recent(&lib, None, 10).unwrap();
        assert_eq!(
            field(&page["listens"], "artist", "Lead; Other", "albumArtist"),
            "Lead"
        );
        assert_eq!(
            field(&page["listens"], "artist", "Unknown artist", "albumArtist"),
            ""
        );
        let likes = collection::recent_likes(&lib, None, 10).unwrap();
        assert_eq!(
            field(&likes["tracks"], "artist", "Lead; Guest", "albumArtist"),
            "Lead"
        );
        // The Recent lists as queues: each played track once by its latest counted play, and
        // only tracks still in the library (9 never was); a skip does not count.
        let db = lib.connect().unwrap();
        for (id, later, counted) in [(1, 10, 1), (2, 20, 0)] {
            db.execute("INSERT INTO listens(track_id,started_at,heard_ms,duration_ms,counted,skipped,title,artist,album,genre) VALUES(?1,?2,1,1,?3,0,'t','a','b','')",
                rusqlite::params![id, at + later, counted]).unwrap();
        }
        db.execute("UPDATE library_tracks SET liked_at=5 WHERE id=2", [])
            .unwrap();
        drop(db);
        assert_eq!(recent_ids(&lib, RecentList::Played).unwrap(), [1, 3, 2]);
        assert_eq!(recent_ids(&lib, RecentList::Liked).unwrap(), [2, 3, 1]);
        let _ = std::fs::remove_dir_all(profile);
    }
    #[test]
    fn record_keeps_history_and_totals() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/listens-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let mut db = lib.connect().unwrap();
        let mut a = Active::start(&track(7, 100.));
        play(&mut a, 0., 60., true);
        let first = a.finish(false).unwrap();
        let mut b = Active::start(&track(7, 100.));
        play(&mut b, 0., 5., true);
        let skip = b.finish(true).unwrap();
        record(&mut db, &[first.clone(), skip, first]).unwrap();
        let (plays, skips, heard, last): (i64, i64, i64, Option<i64>) = db
            .query_row(
                "SELECT plays,skips,heard_ms,last_played FROM track_stats WHERE track_id=7",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!((plays, skips), (2, 1));
        assert!(heard > 120_000);
        assert!(last.is_some());
        let rows: i64 = db
            .query_row(
                "SELECT count(*) FROM listens WHERE title='Generated 7'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 3);
        drop(db);
        let summary = stats(&lib, 0, None, 3600).unwrap();
        assert_eq!(summary["plays"], 2);
        assert_eq!(summary["skips"], 1);
        assert_eq!(summary["topTracks"][0]["plays"], 2);
        assert_eq!(summary["topArtists"][0]["name"], "Generated Artist");
        assert_eq!(summary["streak"], 1);
        assert!(stats(&lib, 0, None, 20 * 3600).is_err());
        assert!(stats(&lib, 10, Some(10), 0).is_err());
        assert_eq!(summary["discovery"]["name"], "Generated Artist");
        let past = stats(&lib, 0, Some(1000), 0).unwrap();
        assert_eq!(past["plays"], 0);
        // Recent: counted plays only, newest first, paged by (started_at, id); removed tracks keep names but no album key.
        let page = recent(&lib, None, 1).unwrap();
        assert_eq!(page["listens"].as_array().unwrap().len(), 1);
        assert_eq!(page["more"], true);
        assert_eq!(page["listens"][0]["title"], "Generated 7");
        assert!(page["listens"][0]["albumKey"].is_null());
        let last = &page["listens"][0];
        let next = recent(
            &lib,
            Some((last["at"].as_i64().unwrap(), last["id"].as_i64().unwrap())),
            10,
        )
        .unwrap();
        assert_eq!(next["listens"].as_array().unwrap().len(), 1);
        assert_eq!(next["more"], false);
        assert!(next["listens"][0]["id"].as_i64() < last["id"].as_i64());
        let recaps = recaps(&lib, 0, 1).unwrap();
        assert_eq!(recaps["months"][0]["plays"], 2);
        assert_eq!(recaps["years"].as_array().unwrap().len(), 1);
        let png = profile.join("recap.png");
        assert!(write_png(&png, "aGVsbG8=").is_err());
        write_png(&png, "iVBORw0KGgo=").unwrap();
        assert!(write_png(&profile.join("recap.txt"), "iVBORw0KGgo=").is_err());
        set_paused(&lib, true).unwrap();
        assert!(paused(&lib.connect().unwrap()));
        clear(&lib).unwrap();
        assert_eq!(stats(&lib, 0, None, 0).unwrap()["plays"], 0);
        for sort in [query::Sort::Plays, query::Sort::LastPlayed] {
            let request = query::Request {
                sort,
                descending: true,
                ..Default::default()
            };
            assert!(query::resolve(&lib, &request).unwrap().is_empty());
        }
        let _ = std::fs::remove_dir_all(profile);
    }
}
