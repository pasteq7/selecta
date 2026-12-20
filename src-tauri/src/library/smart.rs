//! Smart playlists: a playlist that remembers rules and fills itself from the library.
//! The matching tracks are written into `playlist_tracks`, so playing, shuffling, the queue
//! and M3U8 export work as for any playlist. They are refilled when opened, and when the
//! playlist list is read after the library changed or 5 minutes passed (play counts and
//! "last N days" rules move without a library change). Manual edits are refused; music files
//! are never touched.
use super::{query::Filter, *};
use rusqlite::{params_from_iter, types::Value as Sql, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

const MAX_DAYS: u32 = 36_500;
/// Most tracks in one smart playlist, also when no limit is set.
pub const MAX_LIMIT: u32 = 10_000;
const MAX_MINUTES: u32 = 10_000;
/// Tracks the editor lists under the live count.
const PREVIEW_TRACKS: usize = 50;
/// Without a library change, refill at most this often when the list is read.
const STALE_SECONDS: i64 = 300;

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    #[default]
    Album,
    Artist,
    Title,
    /// Newest year first.
    Year,
    /// Newest additions first.
    Added,
    /// Most played first.
    Plays,
    /// Most recently played first.
    LastPlayed,
    /// Longest unplayed first (never played leads).
    LeastRecent,
    /// Highest saved Deezer score first, across the whole library; tracks without one come last.
    Popular,
    /// Shuffled once per refill seed; "Refresh now" picks a new seed.
    Random,
}

/// Every set condition must hold. Zero / None means "any".
#[derive(Deserialize, Serialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
    /// The ordinary Library filter (search, genre, artist, years, liked, rating, quality,
    /// folder root, source playlist). Album/artist/folder groups are not allowed.
    #[serde(default)]
    pub filter: Filter,
    #[serde(default)]
    pub min_plays: u32,
    pub max_plays: Option<u32>,
    /// Played within the last N days.
    #[serde(default)]
    pub played_days: u32,
    /// Not played within the last N days (never played counts).
    #[serde(default)]
    pub unplayed_days: u32,
    /// Added to the library within the last N days.
    #[serde(default)]
    pub added_days: u32,
    /// Where the track stands on its own album, by the saved Deezer scores. Tracks without a
    /// score never match.
    #[serde(default)]
    pub popularity: Option<popularity::Standing>,
    #[serde(default)]
    pub order: Order,
    /// At most this many tracks (after ordering).
    pub limit: Option<u32>,
    /// Stops at the track that reaches this length (after ordering).
    pub minutes: Option<u32>,
}

fn check(r: &Rules) -> Result<()> {
    if r.filter.group.is_some() {
        return Err("Smart playlist rules cannot point at an album or folder".into());
    }
    if r.minutes.is_some_and(|m| m == 0 || m > MAX_MINUTES) {
        return Err("Choose a length between 1 and 10,000 minutes".into());
    }
    if [r.played_days, r.unplayed_days, r.added_days]
        .iter()
        .any(|d| *d > MAX_DAYS)
    {
        return Err("Use at most 36,500 days".into());
    }
    if r.max_plays.is_some_and(|m| m < r.min_plays) {
        return Err("The most plays must not be below the fewest plays".into());
    }
    if r.limit.is_some_and(|l| l == 0 || l > MAX_LIMIT) {
        return Err("Limit a smart playlist to 1–10,000 tracks".into());
    }
    if r.played_days > 0 && r.unplayed_days > 0 && r.unplayed_days >= r.played_days {
        return Err("“Played in the last” must be longer than “not played in the last”".into());
    }
    Ok(())
}

/// The playlists a filter draws from.
fn sources(f: &Filter) -> Vec<i64> {
    f.playlist_id
        .iter()
        .chain(&f.playlist_ids)
        .copied()
        .collect()
}

/// Every playlist a filter depends on: those it draws from and those it leaves out.
fn linked(f: &Filter) -> Vec<i64> {
    let mut ids = sources(f);
    ids.extend(&f.without_playlist_ids);
    ids
}

/// What a playlist's own filter depends on, or None when it is gone.
fn links_of(db: &Connection, id: i64) -> Result<Option<Vec<i64>>> {
    let filter: Option<Option<String>> = db
        .query_row(
            "SELECT (SELECT json_extract(json,'$.filter') FROM (SELECT json FROM smart_playlists WHERE playlist_id=p.id UNION ALL SELECT json FROM mix_playlists WHERE playlist_id=p.id)) FROM playlists p WHERE p.id=?",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    Ok(filter.map(|f| {
        f.and_then(|f| serde_json::from_str(&f).ok())
            .map(|f| linked(&f))
            .unwrap_or_default()
    }))
}

/// Refuses source playlists that are all gone, or a filter that leads back to `playlist`: two living
/// playlists feeding each other would only ever lose tracks, and two leaving each other out would
/// swap them at every refill. A playlist to leave out that is gone leaves nothing out.
pub(super) fn check_source(db: &Connection, playlist: Option<i64>, r: &Filter) -> Result<()> {
    let from = sources(r);
    let mut next = linked(r);
    let mut seen = std::collections::HashSet::new();
    let mut found = from.is_empty();
    while let Some(id) = next.pop() {
        if Some(id) == playlist {
            return Err("A playlist cannot pick or leave out tracks by what is in itself".into());
        }
        if seen.insert(id) {
            if let Some(more) = links_of(db, id)? {
                found |= from.contains(&id);
                next.extend(more);
            }
        }
    }
    if found {
        Ok(())
    } else {
        Err("The playlist these tracks come from no longer exists".into())
    }
}

fn order_sql(order: Order) -> &'static str {
    match order {
        Order::Album => "t.album_sort,t.album_key,t.disc,t.track,t.title_sort,t.id",
        Order::Artist => "t.artist_sort,t.album_sort,t.album_key,t.disc,t.track,t.title_sort,t.id",
        Order::Title => "t.title_sort,t.artist_sort,t.id",
        Order::Year => "t.year DESC,t.album_sort,t.album_key,t.disc,t.track,t.id",
        Order::Added => "t.added_at DESC,t.album_key,t.disc,t.track,t.id",
        Order::Plays => "coalesce(s.plays,0) DESC,coalesce(s.last_played,0) DESC,t.id",
        Order::LastPlayed => "coalesce(s.last_played,0) DESC,t.id",
        Order::LeastRecent => "coalesce(s.last_played,0),t.album_key,t.disc,t.track,t.id",
        // Sorted by score in `rows`: joined in SQL, 20,000 scores can take SQLite many seconds.
        Order::Popular => "t.id",
        Order::Random => "(t.id*2654435761+?)%4294967291,t.id",
    }
}

/// Matching track ids in playlist order.
fn select(db: &Connection, r: &Rules, seed: i64) -> Result<Vec<i64>> {
    Ok(rows(db, r, seed, MAX_LIMIT)?
        .into_iter()
        .map(|(id, _)| id)
        .collect())
}
/// Every matching track id in playlist order, however many: what a mood mix may choose from.
pub(super) fn matching(db: &Connection, r: &Rules, seed: i64) -> Result<Vec<i64>> {
    Ok(rows(db, r, seed, u32::MAX)?
        .into_iter()
        .map(|(id, _)| id)
        .collect())
}
/// Matching (track id, seconds) in playlist order, at most `most` without a limit of their own.
fn rows(db: &Connection, r: &Rules, seed: i64, most: u32) -> Result<Vec<(i64, f64)>> {
    check(r)?;
    check_source(db, None, &r.filter)?;
    let p = query::predicate(db, &r.filter)?;
    let mut sql = format!(
        "SELECT t.id,t.duration FROM library_tracks t LEFT JOIN track_stats s ON s.track_id=t.id WHERE {}",
        p.sql
    );
    let mut values = p.values;
    let by_score = r.order == Order::Popular;
    let scores = if by_score || r.popularity.is_some() {
        popularity::library_scores(db, r.popularity)?
    } else {
        vec![]
    };
    if r.popularity.is_some() {
        let ids: Vec<i64> = scores.iter().map(|s| s.0).collect();
        sql.push_str(" AND t.id IN(SELECT value FROM json_each(?))");
        values.push(Sql::Text(serde_json::to_string(&ids).map_err(err)?));
    }
    let now: i64 = now().parse().unwrap_or(0);
    let mut add = |clause: &str, v: i64| {
        sql.push_str(" AND ");
        sql.push_str(clause);
        values.push(Sql::Integer(v));
    };
    if r.min_plays > 0 {
        add("coalesce(s.plays,0)>=?", r.min_plays.into());
    }
    if let Some(max) = r.max_plays {
        add("coalesce(s.plays,0)<=?", max.into());
    }
    if r.played_days > 0 {
        add("s.last_played>=?", now - i64::from(r.played_days) * 86400);
    }
    if r.unplayed_days > 0 {
        add(
            "coalesce(s.last_played,0)<?",
            now - i64::from(r.unplayed_days) * 86400,
        );
    }
    if r.added_days > 0 {
        add("t.added_at>=?", now - i64::from(r.added_days) * 86400);
    }
    sql.push_str(" ORDER BY ");
    sql.push_str(order_sql(r.order));
    if r.order == Order::Random {
        values.push(Sql::Integer(seed));
    }
    let limit = r.limit.unwrap_or(most);
    if !by_score {
        sql.push_str(" LIMIT ?");
        values.push(Sql::Integer(limit.into()));
    }
    let mut rows: Vec<(i64, f64)> = db
        .prepare(&sql)
        .map_err(err)?
        .query_map(params_from_iter(&values), |row| {
            Ok((row.get(0)?, row.get::<_, Option<f64>>(1)?.unwrap_or(0.)))
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    if by_score {
        let scores: HashMap<i64, u32> = scores.into_iter().collect();
        rows.sort_by_key(|(id, _)| std::cmp::Reverse(scores.get(id).copied().unwrap_or(0)));
        rows.truncate(limit as usize);
    }
    if let Some(minutes) = r.minutes {
        let goal = f64::from(minutes) * 60.;
        let mut seconds = 0.;
        let keep = rows.iter().take_while(|(_, d)| {
            let more = seconds < goal;
            seconds += d.max(0.);
            more
        });
        let keep = keep.count();
        rows.truncate(keep);
    }
    Ok(rows)
}

pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS smart_playlists(playlist_id INTEGER PRIMARY KEY,json TEXT NOT NULL,built INTEGER NOT NULL,revision INTEGER NOT NULL,seed INTEGER NOT NULL);")
        .map_err(err)
}

pub(super) fn is_smart(db: &Connection, playlist: i64) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM smart_playlists WHERE playlist_id=?)",
        [playlist],
        |r| r.get(0),
    )
    .map_err(err)
}
/// Refuses manual edits to a smart playlist's tracks.
pub(super) fn guard(db: &Connection, playlist: i64) -> Result<()> {
    if is_smart(db, playlist)? {
        Err("A smart playlist fills itself. Edit its rules instead.".into())
    } else {
        Ok(())
    }
}

fn new_seed(playlist: i64) -> i64 {
    (now().parse::<i64>().unwrap_or(0) ^ playlist.wrapping_mul(0x9E37_79B9)) & 0x7FFF_FFFF
}

/// Rewrites one smart playlist's tracks inside `tx`. True when its tracks changed. The
/// caller bumps the revision once and then calls `stamp`.
fn fill(tx: &Connection, playlist: i64, reseed: bool) -> Result<bool> {
    let (rules, mut seed): (String, i64) = tx
        .query_row(
            "SELECT json,seed FROM smart_playlists WHERE playlist_id=?",
            [playlist],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?
        .ok_or("This playlist is not a smart playlist")?;
    let rules: Rules = serde_json::from_str(&rules).map_err(err)?;
    if reseed {
        seed = new_seed(playlist);
        tx.execute(
            "UPDATE smart_playlists SET seed=?2 WHERE playlist_id=?1",
            params![playlist, seed],
        )
        .map_err(err)?;
    }
    let tracks = select(tx, &rules, seed)?;
    let current: Vec<i64> = tx
        .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
        .map_err(err)?
        .query_map([playlist], |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    if current == tracks {
        return Ok(false);
    }
    tx.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id=?",
        [playlist],
    )
    .map_err(err)?;
    let mut insert = tx
        .prepare("INSERT INTO playlist_tracks(playlist_id,track_id,position) VALUES(?1,?2,?3)")
        .map_err(err)?;
    for (i, id) in tracks.iter().enumerate() {
        insert
            .execute(params![playlist, id, i as i64 + 1])
            .map_err(err)?;
    }
    Ok(true)
}
/// Bumps the revision when anything changed, then marks `ids` as built at it.
fn finish(tx: &Connection, ids: &[i64], changed: bool) -> Result<()> {
    if changed {
        playlists::bump(tx)?;
    }
    let mut stamp = tx
        .prepare("UPDATE smart_playlists SET built=?2,revision=(SELECT value FROM library_meta WHERE key='revision') WHERE playlist_id=?1")
        .map_err(err)?;
    let now: i64 = now().parse().unwrap_or(0);
    for id in ids {
        stamp.execute(params![id, now]).map_err(err)?;
    }
    Ok(())
}

fn immediate(db: &mut Connection) -> Result<rusqlite::Transaction<'_>> {
    db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)
}

/// Matching tracks for unsaved rules: the editor's live count and list, and what it plays.
/// `seed` is the shuffle of a Random order.
pub fn preview(lib: &Library, rules: &Rules, seed: i64) -> Result<Value> {
    let db = lib.connect()?;
    let rows = rows(&db, rules, seed, MAX_LIMIT)?;
    let seconds: f64 = rows.iter().map(|(_, d)| d.max(0.)).sum();
    let ids: Vec<i64> = rows.iter().map(|(id, _)| *id).collect();
    let first = serde_json::to_string(&ids[..ids.len().min(PREVIEW_TRACKS)]).map_err(err)?;
    let tracks: Vec<Value> = db
        .prepare("SELECT t.id,t.title,t.artist,t.art_key,t.duration FROM json_each(?) j JOIN library_tracks t ON t.id=j.value ORDER BY j.key")
        .map_err(err)?
        .query_map([first], |r| {
            Ok(json!({"id":r.get::<_,i64>(0)?,"title":r.get::<_,String>(1)?,"artist":r.get::<_,String>(2)?,"artKey":r.get::<_,Option<String>>(3)?,"duration":r.get::<_,Option<f64>>(4)?}))
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    Ok(json!({
        "count": ids.len(),
        "seconds": seconds.round(),
        "capped": rules.limit.is_none() && rules.minutes.is_none() && ids.len() as u32 >= MAX_LIMIT,
        "ids": ids,
        "tracks": tracks,
    }))
}

pub fn rules(lib: &Library, playlist: i64) -> Result<Value> {
    let rules: String = lib
        .connect()?
        .query_row(
            "SELECT json FROM smart_playlists WHERE playlist_id=?",
            [playlist],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .ok_or("This playlist is not a smart playlist")?;
    serde_json::from_str(&rules).map_err(err)
}

/// Creates a smart playlist and fills it.
pub fn save(lib: &Library, name: &str, rules: &Rules) -> Result<Value> {
    select(&*lib.connect()?, rules, 0)?;
    let json_rules = serde_json::to_string(rules).map_err(err)?;
    let id = crate::sqlite::retry_busy(|| playlists::create(lib, name))?;
    let filled = crate::sqlite::retry_busy(|| {
        let mut db = lib.connect()?;
        let tx = immediate(&mut db)?;
        tx.execute(
            "INSERT INTO smart_playlists VALUES(?1,?2,0,0,?3)",
            params![id, json_rules, new_seed(id)],
        )
        .map_err(err)?;
        fill(&tx, id, false)?;
        finish(&tx, &[id], true)?;
        tx.commit().map_err(err)
    });
    if let Err(e) = filled {
        let _ = crate::sqlite::retry_busy(|| playlists::delete(lib, id));
        return Err(e);
    }
    Ok(json!({"playlist": id}))
}

/// Replaces a smart playlist's rules and refills it. A mood mix whose mood was taken out becomes
/// a smart playlist.
pub fn update(lib: &Library, playlist: i64, rules: &Rules) -> Result<()> {
    {
        let db = lib.connect()?;
        check_source(&db, Some(playlist), &rules.filter)?;
        select(&db, rules, 0)?;
    }
    let json_rules = serde_json::to_string(rules).map_err(err)?;
    let mut db = lib.connect()?;
    let tx = immediate(&mut db)?;
    if tx
        .execute(
            "UPDATE smart_playlists SET json=?2 WHERE playlist_id=?1",
            params![playlist, json_rules],
        )
        .map_err(err)?
        == 0
    {
        let mix = tx
            .execute("DELETE FROM mix_playlists WHERE playlist_id=?1", [playlist])
            .map_err(err)?;
        if mix == 0 {
            return Err("This playlist is not a smart playlist".into());
        }
        tx.execute(
            "INSERT INTO smart_playlists VALUES(?1,?2,0,0,?3)",
            params![playlist, json_rules, new_seed(playlist)],
        )
        .map_err(err)?;
    }
    fill(&tx, playlist, false)?;
    finish(&tx, &[playlist], true)?;
    tx.commit().map_err(err)
}

/// Refills one smart playlist now; `reseed` also reshuffles a Random order.
pub fn refresh(lib: &Library, playlist: i64, reseed: bool) -> Result<Value> {
    let mut db = lib.connect()?;
    let tx = immediate(&mut db)?;
    let changed = fill(&tx, playlist, reseed)?;
    finish(&tx, &[playlist], changed)?;
    tx.commit().map_err(err)?;
    Ok(json!({"changed": changed}))
}

/// Refills smart playlists built before the last library change or over 5 minutes ago, those
/// that depend on another playlist last.
pub fn refresh_stale(lib: &Library) -> Result<()> {
    let mut db = lib.connect()?;
    let now: i64 = now().parse().unwrap_or(0);
    let stale: Vec<i64> = db
        .prepare("SELECT playlist_id FROM smart_playlists WHERE revision<>(SELECT value FROM library_meta WHERE key='revision') OR built<? ORDER BY coalesce(json_extract(json,'$.filter.playlistId'),json_extract(json,'$.filter.playlistIds'),json_extract(json,'$.filter.withoutPlaylistIds')) IS NOT NULL")
        .map_err(err)?
        .query_map([now - STALE_SECONDS], |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    if stale.is_empty() {
        return Ok(());
    }
    let tx = immediate(&mut db)?;
    let mut changed = false;
    for id in &stale {
        // A playlist whose rules no longer apply keeps its last tracks.
        changed |= fill(&tx, *id, false).unwrap_or(false);
    }
    finish(&tx, &stale, changed)?;
    tx.commit().map_err(err)
}

/// Keeps the current tracks; the playlist becomes an ordinary one. Returns the seed of its
/// Random order, for `thaw`.
pub fn freeze(lib: &Library, playlist: i64) -> Result<Option<i64>> {
    lib.connect()?
        .query_row(
            "DELETE FROM smart_playlists WHERE playlist_id=?1 RETURNING seed",
            [playlist],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)
}

/// Undoes `freeze`: the playlist fills itself from `rules` again.
pub fn thaw(lib: &Library, playlist: i64, rules: &Rules, seed: i64) -> Result<()> {
    let mut db = lib.connect()?;
    let tx = immediate(&mut db)?;
    playlists::plain(&tx, playlist)?;
    check_source(&tx, Some(playlist), &rules.filter)?;
    let json_rules = serde_json::to_string(rules).map_err(err)?;
    tx.execute(
        "INSERT INTO smart_playlists VALUES(?1,?2,0,0,?3)",
        params![playlist, json_rules, seed],
    )
    .map_err(err)?;
    fill(&tx, playlist, false)?;
    finish(&tx, &[playlist], true)?;
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str) -> (Arc<Library>, PathBuf) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/smart-{name}-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&dir).unwrap();
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f')",
            [],
        )
        .unwrap();
        let day = 86400;
        let now: i64 = now().parse().unwrap();
        // (id, genre, liked, added days ago)
        for (id, genre, liked, added) in [
            (1, "Jazz", 1, 1),
            (2, "Jazz", 0, 40),
            (3, "Rock", 1, 2),
            (4, "Jazz", 1, 400),
        ] {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,favorite,added_at) VALUES(?1,1,1,?2,?2,'',0,'','',?2,'a','b','a',?3,'wav','ok',?2,'',?2,'a',?2,?4,?2,1,0,?5,?6)", params![id, format!("t{id}"), genre, genre.to_lowercase(), liked, now - added * day]).unwrap();
        }
        // Track 1 played 5 times yesterday, track 4 once 100 days ago.
        db.execute_batch(&format!(
            "INSERT INTO track_stats(track_id,plays,last_played) VALUES(1,5,{}),(4,1,{});",
            now - day,
            now - 100 * day
        ))
        .unwrap();
        (lib, dir)
    }
    fn tracks(lib: &Library, id: i64) -> Vec<i64> {
        lib.connect()
            .unwrap()
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY position")
            .unwrap()
            .query_map([id], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn popularity_rules_use_the_saved_scores() {
        let (lib, dir) = library("popularity");
        let db = lib.connect().unwrap();
        // On one album 3 stands out and 4 is a deep cut; its scores for 1 (now on another album)
        // and 99 (gone) must not count. 2 is alone on its album, so it is neither.
        db.execute_batch(
            "INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,removed,favorite,added_at) SELECT id+10,1,1,'x'||id,'x'||id,'',0,'','','x','a','b','a','Rock','wav','ok','big','','x','a','x','rock','x',1,0,0,0 FROM library_tracks WHERE id<4;
            UPDATE library_tracks SET album_key='big' WHERE id IN(3,4);
            INSERT INTO album_popularity VALUES('big','',0,'[[3,900],[4,100],[11,400],[12,410],[13,390],[1,800],[99,50]]'),('t2','',0,'[[2,950]]'),('t1','',0,'[]');",
        )
        .unwrap();
        let pick = |rules: Rules| select(&db, &rules, 0).unwrap();
        let rule = |standing, order| Rules {
            popularity: Some(standing),
            order,
            ..Default::default()
        };
        use popularity::Standing::{Deep, Top};
        assert_eq!(pick(rule(Top, Order::Popular)), vec![3]);
        assert_eq!(pick(rule(Deep, Order::Popular)), vec![4]);
        // Combined with other rules.
        let liked = |standing| Rules {
            filter: Filter {
                genre: Some("Jazz".into()),
                favorites_only: true,
                ..Default::default()
            },
            min_plays: 1,
            ..rule(standing, Order::Random)
        };
        assert_eq!(pick(liked(Deep)), vec![4]);
        assert!(pick(liked(Top)).is_empty());
        // The order alone keeps every track, the unscored ones last.
        assert_eq!(
            pick(Rules {
                order: Order::Popular,
                ..Default::default()
            }),
            vec![2, 3, 12, 11, 13, 4, 1]
        );
        assert_eq!(
            pick(Rules {
                order: Order::Popular,
                limit: Some(2),
                ..Default::default()
            }),
            vec![2, 3],
            "the limit keeps the most popular"
        );
        // Rules saved before popularity existed still read.
        let old: Rules = serde_json::from_str("{\"minPlays\":1,\"order\":\"plays\"}").unwrap();
        assert_eq!(old.popularity, None);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn smart_rules_fill_refill_and_refuse_edits() {
        let (lib, dir) = library("rules");
        let liked_jazz = Rules {
            filter: Filter {
                genre: Some("Jazz".into()),
                favorites_only: true,
                ..Default::default()
            },
            order: Order::Plays,
            ..Default::default()
        };
        let id = save(&lib, "Liked jazz", &liked_jazz).unwrap()["playlist"]
            .as_i64()
            .unwrap();
        assert_eq!(tracks(&lib, id), vec![1, 4]);
        assert_eq!(playlists::list(&lib).unwrap()[0]["smart"], true);
        assert!(playlists::add(&lib, id, &[2]).is_err());
        assert!(playlists::remove(&lib, id, 1).is_err());
        assert!(playlists::move_track(&lib, id, 1, None).is_err());

        // A like elsewhere bumps the revision; reading the list refills.
        let db = lib.connect().unwrap();
        db.execute("UPDATE library_tracks SET favorite=1 WHERE id=2", [])
            .unwrap();
        playlists::bump(&db).unwrap();
        playlists::list(&lib).unwrap();
        assert_eq!(tracks(&lib, id), vec![1, 4, 2]);
        let revision = lib.revision().unwrap();
        playlists::list(&lib).unwrap();
        assert_eq!(lib.revision().unwrap(), revision, "no refill loop");

        let forgotten = Rules {
            unplayed_days: 30,
            added_days: 365,
            order: Order::Added,
            ..Default::default()
        };
        update(&lib, id, &forgotten).unwrap();
        assert_eq!(tracks(&lib, id), vec![3, 2]);
        assert_eq!(
            preview(
                &lib,
                &Rules {
                    played_days: 7,
                    ..Default::default()
                },
                0
            )
            .unwrap()["count"],
            1
        );
        let bad = Rules {
            limit: Some(0),
            ..Default::default()
        };
        assert!(update(&lib, id, &bad).is_err());
        assert_eq!(tracks(&lib, id), vec![3, 2], "bad rules keep the tracks");

        // A length stops at the track that reaches it, and the preview lists what it counts.
        db.execute("UPDATE library_tracks SET duration=200", [])
            .unwrap();
        let short = Rules {
            minutes: Some(5),
            order: Order::Title,
            ..Default::default()
        };
        let shown = preview(&lib, &short, 0).unwrap();
        assert_eq!(shown["ids"], json!([1, 2]));
        assert_eq!(shown["tracks"][1]["title"], "t2");

        // Another playlist can be the source, but never one that draws from this playlist.
        let from = |source| Rules {
            filter: Filter {
                playlist_id: Some(source),
                ..Default::default()
            },
            order: Order::Title,
            ..Default::default()
        };
        let inner = save(&lib, "Inner", &from(id)).unwrap()["playlist"]
            .as_i64()
            .unwrap();
        assert_eq!(tracks(&lib, inner), vec![2, 3]);
        assert!(update(&lib, id, &from(inner)).is_err());
        assert!(update(&lib, id, &from(id)).is_err());
        assert!(save(&lib, "Gone", &from(999)).is_err());

        // Several choices in one filter: any of them.
        let any = |filter| {
            let shown = preview(
                &lib,
                &Rules {
                    filter,
                    order: Order::Title,
                    ..Default::default()
                },
                0,
            );
            shown.map(|v| v["ids"].clone())
        };
        db.execute_batch("UPDATE library_tracks SET artist_sort='a'||id,genre_sort='g'||id,year=1970+10*id WHERE id<4;")
            .unwrap();
        let two = |f: fn(&mut Filter)| {
            let mut filter = Filter::default();
            f(&mut filter);
            any(filter).unwrap()
        };
        let first_third = json!([1, 3]);
        assert_eq!(
            two(|f| f.artists = vec!["A1".into(), "a3".into()]),
            first_third
        );
        assert_eq!(
            two(|f| f.genres = vec!["g1".into(), "G3".into()]),
            first_third
        );
        assert_eq!(
            two(|f| f.years = vec![(None, Some(1980)), (Some(2000), Some(2009))]),
            first_third
        );
        assert_eq!(
            two(|f| {
                f.artists = vec!["a1".into(), "a3".into()];
                f.years = vec![(Some(1990), None)];
            }),
            json!([3]),
            "every filter still has to match"
        );
        // What is left out: none of them, also beside choices to match.
        assert_eq!(
            two(|f| f.without_genres = vec!["G1".into(), "g3".into()]),
            json!([2, 4])
        );
        assert_eq!(
            two(|f| f.without_artists = vec!["a2".into()]),
            json!([1, 3, 4])
        );
        assert_eq!(
            two(|f| {
                f.genres = vec!["g1".into(), "g2".into()];
                f.without_artists = vec!["A2".into()];
            }),
            json!([1])
        );
        assert_eq!(
            two(|f| f.without_words = vec!["T1".into(), "t3".into(), "t".into()]),
            json!([2, 4])
        );
        db.execute("UPDATE library_tracks SET genre_sort='' WHERE id=4", [])
            .unwrap();
        assert_eq!(
            two(|f| f.without_genres = vec!["g1".into()]),
            json!([2, 3, 4]),
            "a track without a genre stays"
        );
        for years in [vec![(None, None)], vec![(Some(2000), Some(1990))]] {
            assert!(any(Filter {
                years,
                ..Default::default()
            })
            .is_err());
        }
        // Likes and stars: not liked, and exact numbers of stars with 0 for unrated.
        db.execute_batch(
            "UPDATE library_tracks SET favorite=(id=1),rating=CASE id WHEN 1 THEN 5 WHEN 2 THEN 2 ELSE 0 END;",
        )
        .unwrap();
        let unliked = two(|f| f.unliked_only = true);
        assert!(!unliked.as_array().unwrap().is_empty());
        assert!(!unliked.as_array().unwrap().contains(&json!(1)));
        assert_eq!(two(|f| f.ratings = vec![2, 5]), json!([1, 2]));
        let unrated = two(|f| f.ratings = vec![0]);
        assert!(unrated.as_array().unwrap().contains(&json!(3)));
        assert!(!unrated.as_array().unwrap().contains(&json!(2)));
        assert!(any(Filter {
            ratings: vec![6],
            ..Default::default()
        })
        .is_err());
        // Several source playlists: one that is gone adds nothing, a loop is refused through any.
        let sources = |ids: Vec<i64>| Rules {
            filter: Filter {
                playlist_ids: ids,
                ..Default::default()
            },
            order: Order::Title,
            ..Default::default()
        };
        assert_eq!(select(&db, &sources(vec![999, inner]), 0).unwrap(), [2, 3]);
        assert!(select(&db, &sources(vec![998, 999]), 0).is_err());
        assert!(update(&lib, id, &sources(vec![999, inner])).is_err());
        update(&lib, inner, &sources(vec![999, id])).unwrap();
        assert!(update(&lib, id, &from(inner)).is_err());
        // Leaving a playlist out: a loop is refused as well, one that is gone leaves nothing out.
        let without = |ids: Vec<i64>| Rules {
            filter: Filter {
                without_playlist_ids: ids,
                ..Default::default()
            },
            order: Order::Title,
            ..Default::default()
        };
        assert_eq!(select(&db, &without(vec![999, id]), 0).unwrap(), [1, 4]);
        assert_eq!(select(&db, &without(vec![999]), 0).unwrap(), [1, 2, 3, 4]);
        assert!(update(&lib, id, &without(vec![id])).is_err());
        assert!(update(&lib, id, &without(vec![inner])).is_err());
        update(&lib, inner, &without(vec![id])).unwrap();
        assert_eq!(tracks(&lib, inner), vec![1, 4]);
        assert!(update(&lib, id, &without(vec![inner])).is_err());
        playlists::delete(&lib, inner).unwrap();

        // Turned into an ordinary playlist it can be edited; undone, its filters fill it again.
        let filled = tracks(&lib, id);
        let before = rules(&lib, id).unwrap();
        let seed = freeze(&lib, id).unwrap().unwrap();
        assert_eq!(tracks(&lib, id), filled);
        playlists::add(&lib, id, &[2]).unwrap();
        assert_eq!(playlists::list(&lib).unwrap()[0]["smart"], false);
        let saved: Rules = serde_json::from_value(before.clone()).unwrap();
        thaw(&lib, id, &saved, seed).unwrap();
        assert_eq!(rules(&lib, id).unwrap(), before);
        assert_eq!(tracks(&lib, id), filled);
        assert!(thaw(&lib, id, &saved, seed).is_err());
        assert!(thaw(&lib, 999, &saved, seed).is_err());
        playlists::delete(&lib, id).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
