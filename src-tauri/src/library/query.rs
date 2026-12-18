use super::*;
use rusqlite::{params_from_iter, types::Value, OptionalExtension};

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Filter {
    #[serde(default)]
    pub search: String,
    pub root_id: Option<i64>,
    pub genre: Option<String>,
    pub artist: Option<String>,
    /// Exact composer (folded), from the Composers sidebar list.
    pub composer: Option<String>,
    /// Exact conductor (folded), from the Conductors sidebar list.
    pub conductor: Option<String>,
    pub year_from: Option<u32>,
    pub year_to: Option<u32>,
    #[serde(default)]
    pub favorites_only: bool,
    /// The tracks without a like. Only smart playlists ask for them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unliked_only: bool,
    #[serde(default)]
    pub min_rating: u8,
    pub group: Option<GroupFilter>,
    #[serde(default)]
    pub missing_artwork: bool,
    pub playlist_id: Option<i64>,
    /// `lossless`, `lossy`, `hires` (lossless above 16-bit or 48 kHz), `accurate` / `ripissues`
    /// (folder rip log verdicts), or one file extension.
    pub quality: Option<String>,
    /// Any of these, beside the single choices above. Only smart playlists pick several.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    /// Ranges of years, open at an end that is null.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub years: Vec<(Option<u32>, Option<u32>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playlist_ids: Vec<i64>,
    /// Exact numbers of stars; 0 is unrated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ratings: Vec<u8>,
    /// None of these: what a smart playlist leaves out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_genres: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_artists: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_playlist_ids: Vec<i64>,
    /// Whole words or phrases in the title, artist or album.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_words: Vec<String>,
}
/// Most choices in one of the lists of a filter.
const MAX_CHOICES: usize = 200;
/// Lossless containers by extension; M4A/MP4 count only when the header reports a bit depth (ALAC).
pub(crate) const LOSSLESS_SQL: &str = "(t.format IN('flac','wav','ape','aif','aiff','wv','dsf','dff') OR (t.format IN('m4a','mp4') AND t.bit_depth>0))";
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum GroupFilter {
    Album { key: String },
    Artist { key: String },
    Folder { id: i64, recursive: bool },
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum View {
    #[default]
    Tracks,
    Albums,
    Artists,
    Folders,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    Title,
    Artist,
    #[default]
    Album,
    Year,
    Path,
    Added,
    Playlist,
    Plays,
    LastPlayed,
    /// Tracks only: bit depth, then sample rate, then bitrate.
    Quality,
    /// Tracks only: kbps from the file header.
    Bitrate,
    /// Tracks only: file extension.
    Format,
    /// Tracks only: measured DR score (unmeasured last when descending).
    Dr,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub request_id: u64,
    #[serde(default)]
    pub filter: Filter,
    #[serde(default)]
    pub view: View,
    #[serde(default)]
    pub sort: Sort,
    #[serde(default)]
    pub descending: bool,
    #[serde(default)]
    pub offset: u32,
    pub limit: u32,
    pub revision: Option<i64>,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            request_id: 0,
            filter: Filter::default(),
            view: View::Tracks,
            sort: Sort::Album,
            descending: false,
            offset: 0,
            limit: 50,
            revision: None,
        }
    }
}
#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub root_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track: u32,
    pub disc: u32,
    pub duration: f64,
    pub format: String,
    pub metadata_status: String,
    pub art_key: Option<String>,
    pub relative: String,
    pub root_label: String,
    pub root_status: String,
    pub favorite: bool,
    pub rating: u8,
    pub album_key: String,
    pub plays: i64,
    pub skips: i64,
    /// Unix seconds of the last counted play.
    pub last_played: Option<i64>,
    /// File-header audio properties; 0 when unknown.
    pub sample_rate: u32,
    pub bit_depth: u32,
    /// kbps.
    pub bitrate: u32,
    pub channels: u32,
    /// Classical tags from the file; '' / 0 when absent.
    pub composer: String,
    pub conductor: String,
    /// Every performer value, joined with "; ".
    pub performer: String,
    /// Worst rip-log verdict of the track's folder (`riplog::NONE`..`PROBLEM`).
    pub rip: u8,
    /// Measured DR score and spectrum cutoff (Hz); None until analysed or when undecodable.
    pub dr: Option<f64>,
    pub cutoff: Option<f64>,
    /// `quality` flag bits: lossy source, upsampled, padded bit depth.
    pub suspect: u8,
    pub work: String,
    pub movement: String,
    pub movement_number: u32,
    pub movement_total: u32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub artist: Option<String>,
    pub count: i64,
    pub year: Option<u32>,
    pub art_key: Option<String>,
    /// Newest `added_at` (Unix seconds) in the group, when the query computed it.
    pub added_at: Option<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscBoundary {
    pub disc: u32,
    pub offset: i64,
    pub count: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub request_id: u64,
    pub revision: i64,
    pub tracks: Vec<Track>,
    pub groups: Vec<Group>,
    pub total: i64,
    pub matching_tracks: i64,
    pub elapsed_ms: f64,
    pub plan: Vec<String>,
    pub disc_layout: Vec<DiscBoundary>,
}
pub struct Predicate {
    pub sql: String,
    pub values: Vec<Value>,
}
fn plain(f: &Filter) -> bool {
    f.search.trim().is_empty()
        && f.genre.is_none()
        && f.composer.is_none()
        && f.conductor.is_none()
        && f.genres.is_empty()
        && f.artists.is_empty()
        && f.years.is_empty()
        && f.playlist_ids.is_empty()
        && f.without_genres.is_empty()
        && f.without_artists.is_empty()
        && f.without_playlist_ids.is_empty()
        && f.without_words.is_empty()
        && f.artist.is_none()
        && f.year_from.is_none()
        && f.year_to.is_none()
        && !f.favorites_only
        && !f.unliked_only
        && f.ratings.is_empty()
        && f.min_rating == 0
        && f.group.is_none()
        && !f.missing_artwork
        && f.playlist_id.is_none()
        && f.quality.is_none()
}
fn read_group(r: &rusqlite::Row<'_>) -> rusqlite::Result<Group> {
    Ok(Group {
        key: r.get(0)?,
        label: r.get(1)?,
        detail: r
            .get::<_, String>(2)?
            .replace("\\\\?\\UNC\\", "\\\\")
            .replace("\\\\?\\", ""),
        artist: None,
        count: r.get(3)?,
        year: r.get(4)?,
        art_key: r.get(5)?,
        added_at: r.get("added_at").ok().flatten(),
    })
}
const COLUMNS:&str="t.id,t.root_id,t.title,t.artist,t.album,t.album_artist,t.genre,t.year,t.track,t.disc,t.duration,t.format,t.metadata_status,t.art_key,t.relative,r.label,r.status,t.favorite,t.rating,t.album_key,coalesce(s.plays,0),coalesce(s.skips,0),s.last_played,t.sample_rate,t.bit_depth,t.bitrate,t.channels,t.composer,t.work,t.movement,t.movement_number,t.movement_total,t.conductor,t.performer,coalesce((SELECT f.rip_status FROM folders f WHERE f.id=t.folder_id),0),q.dr,q.cutoff,coalesce(q.suspect,0)";
fn read_track(r: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        root_id: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album: r.get(4)?,
        album_artist: r.get(5)?,
        genre: r.get(6)?,
        year: r.get(7)?,
        track: r.get(8)?,
        disc: r.get(9)?,
        duration: r.get(10)?,
        format: r.get(11)?,
        metadata_status: r.get(12)?,
        art_key: r.get(13)?,
        relative: r.get(14)?,
        root_label: r.get(15)?,
        root_status: r.get(16)?,
        favorite: r.get(17)?,
        rating: r.get(18)?,
        album_key: r.get(19)?,
        plays: r.get(20)?,
        skips: r.get(21)?,
        last_played: r.get(22)?,
        sample_rate: r.get(23)?,
        bit_depth: r.get(24)?,
        bitrate: r.get(25)?,
        channels: r.get(26)?,
        composer: r.get(27)?,
        work: r.get(28)?,
        movement: r.get(29)?,
        movement_number: r.get(30)?,
        movement_total: r.get(31)?,
        conductor: r.get(32)?,
        performer: r.get(33)?,
        rip: r.get(34)?,
        dr: r.get(35)?,
        cutoff: r.get(36)?,
        suspect: r.get(37)?,
    })
}

fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

pub fn predicate(db: &Connection, f: &Filter) -> Result<Predicate> {
    if f.search.chars().count() > 256
        || f.search.chars().any(char::is_control)
        || f.min_rating > 5
        || f.ratings.len() > 6
        || f.ratings.iter().any(|stars| *stars > 5)
        || f.year_from.is_some_and(|y| y > 9999)
        || f.year_to.is_some_and(|y| y > 9999)
        || f.year_from.zip(f.year_to).is_some_and(|(a, b)| a > b)
        || f.years.iter().any(|(from, to)| {
            from.or(*to).is_none()
                || [from, to].into_iter().flatten().any(|y| *y > 9999)
                || from.zip(*to).is_some_and(|(a, b)| a > b)
        })
    {
        return Err("Invalid library filter".into());
    }
    let mut clauses = vec!["t.removed=0".to_owned()];
    if f.missing_artwork {
        clauses.push("NOT EXISTS(SELECT 1 FROM library_tracks a WHERE a.album_key=t.album_key AND a.removed=0 AND a.art_key IS NOT NULL)".into());
    }
    match f.quality.as_deref() {
        None => {}
        Some("lossless") => clauses.push(LOSSLESS_SQL.into()),
        Some("lossy") => clauses.push(format!("NOT {LOSSLESS_SQL}")),
        Some("accurate") => clauses.push(format!(
            "EXISTS(SELECT 1 FROM folders f WHERE f.id=t.folder_id AND f.rip_status={})",
            riplog::ACCURATE
        )),
        Some("ripissues") => clauses.push(format!(
            "EXISTS(SELECT 1 FROM folders f WHERE f.id=t.folder_id AND f.rip_status={})",
            riplog::PROBLEM
        )),
        Some("suspect") => clauses.push(
            "EXISTS(SELECT 1 FROM track_loudness l WHERE l.track_id=t.id AND l.suspect>0)".into(),
        ),
        Some("hires") => clauses.push(format!(
            "{LOSSLESS_SQL} AND (t.bit_depth>16 OR t.sample_rate>48000)"
        )),
        Some(ext)
            if (1..=5).contains(&ext.len())
                && ext
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) =>
        {
            clauses.push(format!("t.format='{ext}'"));
        }
        Some(_) => return Err("Invalid library filter".into()),
    }
    let mut values = Vec::new();
    let mut add = |sql: &str, v: Value| {
        clauses.push(sql.to_owned());
        values.push(v);
    };
    if let Some(root) = f.root_id {
        add("t.root_id=?", root.into());
    }
    if let Some(playlist) = f.playlist_id {
        add(
            "t.id IN(SELECT track_id FROM playlist_tracks WHERE playlist_id=?)",
            playlist.into(),
        );
    }
    for (sql, value) in [
        ("t.genre_sort=?", &f.genre),
        ("t.artist_sort=?", &f.artist),
        ("t.composer_sort=?", &f.composer),
        ("t.conductor_sort=?", &f.conductor),
    ] {
        if let Some(value) = value {
            if value.chars().count() > 512 {
                return Err("Filter text is too long".into());
            }
            add(sql, fold(value).into());
        }
    }
    if [
        f.genres.len(),
        f.artists.len(),
        f.years.len(),
        f.playlist_ids.len(),
        f.without_genres.len(),
        f.without_artists.len(),
        f.without_playlist_ids.len(),
        f.without_words.len(),
    ]
    .iter()
    .any(|n| *n > MAX_CHOICES)
    {
        return Err("Too many choices in one filter".into());
    }
    for (test, choices) in [
        ("t.genre_sort IN", &f.genres),
        ("t.artist_sort IN", &f.artists),
        ("t.genre_sort NOT IN", &f.without_genres),
        ("t.artist_sort NOT IN", &f.without_artists),
    ] {
        if choices.is_empty() {
            continue;
        }
        if choices.iter().any(|c| c.chars().count() > 512) {
            return Err("Filter text is too long".into());
        }
        clauses.push(format!("{test}({})", marks(choices.len())));
        values.extend(choices.iter().map(|c| Value::from(fold(c))));
    }
    for (test, ids) in [
        ("t.id IN", &f.playlist_ids),
        ("t.id NOT IN", &f.without_playlist_ids),
    ] {
        if ids.is_empty() {
            continue;
        }
        clauses.push(format!(
            "{test}(SELECT track_id FROM playlist_tracks WHERE playlist_id IN({}))",
            marks(ids.len())
        ));
        values.extend(ids.iter().map(|id| Value::from(*id)));
    }
    if !f.without_words.is_empty() {
        if f.without_words.iter().any(|w| w.chars().count() > 256) {
            return Err("Filter text is too long".into());
        }
        let ids = search::mentioning(db, &f.without_words)?;
        clauses.push("t.id NOT IN(SELECT value FROM json_each(?))".into());
        values.push(serde_json::to_string(&ids).map_err(err)?.into());
    }
    if !f.ratings.is_empty() {
        clauses.push(format!("t.rating IN({})", marks(f.ratings.len())));
        values.extend(f.ratings.iter().map(|stars| Value::from(i64::from(*stars))));
    }
    if !f.years.is_empty() {
        let spans = vec!["t.year BETWEEN ? AND ?"; f.years.len()];
        clauses.push(format!("({})", spans.join(" OR ")));
        for (from, to) in &f.years {
            values.push(i64::from(from.unwrap_or(0)).into());
            values.push(i64::from(to.unwrap_or(9999)).into());
        }
    }
    let mut add = |sql: &str, v: Value| {
        clauses.push(sql.to_owned());
        values.push(v);
    };
    if let Some(y) = f.year_from {
        add("t.year>=?", i64::from(y).into());
    }
    if let Some(y) = f.year_to {
        add("t.year<=?", i64::from(y).into());
    }
    if f.favorites_only {
        add("t.favorite=?", 1.into());
    }
    if f.unliked_only {
        add("t.favorite=?", 0.into());
    }
    if f.min_rating > 0 {
        add("t.rating>=?", i64::from(f.min_rating).into());
    }
    if let Some(group) = &f.group {
        match group {
            GroupFilter::Album { key } => {
                if key.len() > 8192 {
                    return Err("Invalid album identifier".into());
                }
                add("t.album_key=?", key.clone().into());
            }
            GroupFilter::Artist { key } => {
                if key.chars().count() > 512 {
                    return Err("Invalid artist identifier".into());
                }
                add("t.artist_sort=?", key.clone().into());
            }
            GroupFilter::Folder { id, recursive } => {
                let (root, path): (i64, String) = db
                    .query_row(
                        "SELECT root_id,path_key FROM folders WHERE id=?1 AND removed=0",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(err)?
                    .ok_or("Folder no longer exists; refresh the library")?;
                add("t.root_id=?", root.into());
                if *recursive {
                    if !path.is_empty() {
                        let prefix = path + "/";
                        clauses
                            .push("(t.folder_id=? OR (t.folder_key>=? AND t.folder_key<?))".into());
                        values.extend([
                            (*id).into(),
                            prefix.clone().into(),
                            (prefix + "\u{10ffff}").into(),
                        ]);
                    }
                } else {
                    add("t.folder_id=?", (*id).into());
                }
            }
        }
    }
    search::narrow(&f.search, &mut clauses, &mut values);
    Ok(Predicate {
        sql: clauses.join(" AND "),
        values,
    })
}
fn order(r: &Request) -> String {
    let direction = if r.descending { "DESC" } else { "ASC" };
    if let (Some(playlist), Sort::Playlist) = (r.filter.playlist_id, r.sort) {
        return format!("(SELECT position FROM playlist_tracks WHERE playlist_id={playlist} AND track_id=t.id) {direction},t.id");
    }
    if matches!(r.filter.group, Some(GroupFilter::Album { .. })) {
        return "t.disc,t.track,t.title_sort,t.id".into();
    }
    if matches!(r.sort, Sort::Added) && r.filter.group.is_none() {
        return format!("t.added_at {direction},t.id {direction}");
    }
    if matches!(r.sort, Sort::Plays | Sort::LastPlayed) && r.filter.group.is_none() {
        let column = if matches!(r.sort, Sort::Plays) {
            "plays"
        } else {
            "last_played"
        };
        return format!("coalesce((SELECT {column} FROM track_stats WHERE track_id=t.id),0) {direction},t.album_sort,t.album_key,t.disc,t.track,t.title_sort,t.id");
    }
    if r.filter.group.is_none() {
        let technical = match r.sort {
            Sort::Quality => Some(format!(
                "t.bit_depth {direction},t.sample_rate {direction},t.bitrate {direction}"
            )),
            Sort::Bitrate => Some(format!("t.bitrate {direction}")),
            Sort::Format => Some(format!("t.format {direction}")),
            Sort::Dr => Some(format!(
                "coalesce((SELECT dr FROM track_loudness WHERE track_id=t.id),-1) {direction}"
            )),
            _ => None,
        };
        if let Some(technical) = technical {
            return format!(
                "{technical},t.album_sort,t.album_key,t.disc,t.track,t.title_sort,t.id"
            );
        }
    }
    if matches!(r.sort, Sort::Path)
        && !matches!(
            r.filter.group,
            Some(GroupFilter::Album { .. }) | Some(GroupFilter::Artist { .. })
        )
    {
        return format!("t.root_id {direction},t.path_key {direction},t.id");
    }
    let primary = if matches!(
        r.filter.group,
        Some(GroupFilter::Album { .. }) | Some(GroupFilter::Artist { .. })
    ) {
        "t.album_sort"
    } else {
        match r.sort {
            Sort::Title => "t.title_sort",
            Sort::Artist => "t.artist_sort",
            Sort::Album => "t.album_sort",
            Sort::Year => "t.year",
            Sort::Added => "t.added_at",
            Sort::Playlist
            | Sort::Plays
            | Sort::LastPlayed
            | Sort::Quality
            | Sort::Bitrate
            | Sort::Format
            | Sort::Dr => "t.album_sort",
            Sort::Path => "t.root_id,t.path_key",
        }
    };
    format!("{primary} {direction},t.album_key,t.disc,t.track,t.title_sort,t.id")
}
fn plan(db: &Connection, sql: &str, values: &[Value]) -> Result<Vec<String>> {
    let mut stmt = db
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .map_err(err)?;
    let rows = stmt
        .query_map(params_from_iter(values), |r| r.get(3))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}
pub fn browse(lib: &Library, r: Request) -> Result<Page> {
    if !(1..=200).contains(&r.limit) || r.offset > 1_000_000 {
        return Err("Library pages must contain 1–200 rows".into());
    }
    let start = std::time::Instant::now();
    let db = lib.connect()?;
    db.execute_batch("BEGIN").map_err(err)?;
    let revision: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if r.revision.is_some_and(|expected| expected != revision) {
        return Err(Error::stale("Library changed; refresh this view"));
    }
    let p = predicate(&db, &r.filter)?;
    // Numeric decoration metadata remains bounded independently of the 50-track
    // result page. Pathological >256-disc tags retain plain continuous rows.
    let mut disc_layout = Vec::new();
    if r.view == View::Tracks && matches!(r.filter.group, Some(GroupFilter::Album { .. })) {
        let sql = format!("SELECT t.disc,count(*) FROM library_tracks t WHERE {} GROUP BY t.disc ORDER BY t.disc LIMIT 257", p.sql);
        let counts = db
            .prepare(&sql)
            .map_err(err)?
            .query_map(params_from_iter(&p.values), |row| {
                Ok((row.get::<_, u32>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        if counts.len() > 1 && counts.len() <= 256 {
            let mut offset = 0;
            for (disc, count) in counts {
                disc_layout.push(DiscBoundary {
                    disc,
                    offset,
                    count,
                });
                offset += count;
            }
        }
    }
    let matching_tracks = db
        .query_row(
            &format!("SELECT count(*) FROM library_tracks t WHERE {}", p.sql),
            params_from_iter(&p.values),
            |r| r.get(0),
        )
        .map_err(err)?;
    let (mut tracks, mut groups) = (Vec::new(), Vec::new());
    let total: i64;
    let query_plan: Vec<String>;
    if r.view == View::Tracks {
        total = matching_tracks;
        let sql=format!("SELECT {COLUMNS} FROM library_tracks t JOIN roots r ON r.id=t.root_id LEFT JOIN track_stats s ON s.track_id=t.id LEFT JOIN track_loudness q ON q.track_id=t.id WHERE {} ORDER BY {} LIMIT ? OFFSET ?",p.sql,order(&r));
        let mut values = p.values;
        values.extend([r.limit.into(), r.offset.into()]);
        tracks = db
            .prepare(&sql)
            .map_err(err)?
            .query_map(params_from_iter(&values), read_track)
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        query_plan = plan(&db, &sql, &values)?;
    } else if plain(&r.filter) && !matches!(r.sort, Sort::Added) {
        let view = match r.view {
            View::Albums => "albums",
            View::Artists => "artists",
            View::Folders => "folders",
            View::Tracks => unreachable!(),
        };
        let scope = r.filter.root_id.unwrap_or(0);
        total = db
            .query_row(
                "SELECT count(*) FROM library_groups WHERE view=?1 AND root_scope=?2",
                params![view, scope],
                |r| r.get(0),
            )
            .map_err(err)?;
        let direction = if r.descending { "DESC" } else { "ASC" };
        let primary = match r.sort {
            Sort::Year if r.view == View::Albums => "year",
            Sort::Artist if r.view == View::Albums => "artist_sort",
            Sort::Path => "path_sort",
            _ => "sort_key",
        };
        let ordering = if primary == "sort_key" {
            format!("sort_key {direction},group_key {direction}")
        } else {
            format!("{primary} {direction},sort_key {direction},group_key {direction}")
        };
        let sql=format!("SELECT group_key,label,detail,amount,year,art_key FROM library_groups WHERE view=? AND root_scope=? ORDER BY {ordering} LIMIT ? OFFSET ?");
        let values: Vec<Value> = vec![
            view.to_owned().into(),
            scope.into(),
            r.limit.into(),
            r.offset.into(),
        ];
        groups = db
            .prepare(&sql)
            .map_err(err)?
            .query_map(params_from_iter(&values), read_group)
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        query_plan = plan(&db, &sql, &values)?;
    } else {
        // Every index leads with `removed`, and its stats claim `removed=0` keeps a tenth of the
        // rows when it keeps all of them. So under a genre filter SQLite groups by walking the
        // album (or artist) index over the whole library, reading every track to keep a few:
        // ~30 ms warm at 20k tracks, and on a cold disk a hitch on the first genre click. A
        // unary `+` stops the GROUP BY column from steering the plan to that index.
        let group_by = if r.filter.genre.is_some() { "+" } else { "" };
        let (base, mut values) = if r.view == View::Folders {
            (format!("SELECT CAST(f.id AS TEXT) AS group_key,f.name AS label,r.label||' · '||r.path||CASE WHEN f.relative='' THEN '' ELSE ' / '||f.relative END AS detail,count(t.id) AS amount,NULL AS year,coalesce(f.art_key,min(t.art_key)) AS art_key,f.path_key AS sort_key FROM library_tracks t JOIN folders f ON f.id=t.folder_id JOIN roots r ON r.id=f.root_id WHERE {} AND f.removed=0 GROUP BY f.id",p.sql),p.values.clone())
        } else if r.view == View::Artists {
            (format!("SELECT t.artist_sort AS group_key,min(t.artist) AS label,count(DISTINCT t.album_key)||' albums · '||count(DISTINCT t.root_id)||' roots' AS detail,count(*) AS amount,NULL AS year,min(t.art_key) AS art_key,max(t.added_at) AS added_at,max(t.id) AS newest_id,t.artist_sort AS sort_key FROM library_tracks t WHERE {} GROUP BY {group_by}t.artist_sort",p.sql),p.values)
        } else {
            (format!("SELECT t.album_key AS group_key,min(t.album) AS label,min(t.album_artist)||CASE WHEN min(t.edition)='' THEN '' ELSE ' · '||min(t.edition) END||' · '||min(r.label)||' / '||min(t.folder_key) AS detail,count(*) AS amount,min(t.year) AS year,min(t.art_key) AS art_key,max(t.added_at) AS added_at,max(t.id) AS newest_id,min(t.album_sort) AS sort_key,min(t.artist_sort) AS artist_sort,min(r.path)||'/'||min(t.folder_key) AS path_sort FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE {} GROUP BY {group_by}t.album_key",p.sql),p.values)
        };
        let group_column = match r.view {
            View::Albums => "t.album_key",
            View::Artists => "t.artist_sort",
            View::Folders => "t.folder_id",
            View::Tracks => unreachable!(),
        };
        total = db
            .query_row(
                &format!(
                    "SELECT count(DISTINCT {group_column}) FROM library_tracks t WHERE {}",
                    p.sql
                ),
                params_from_iter(&values),
                |r| r.get(0),
            )
            .map_err(err)?;
        let direction = if r.descending { "DESC" } else { "ASC" };
        let primary = if r.view == View::Albums {
            match r.sort {
                Sort::Year => "year",
                Sort::Added => "added_at",
                Sort::Artist => "artist_sort",
                Sort::Path => "path_sort",
                _ => "sort_key",
            }
        } else {
            "sort_key"
        };
        let recent_tie = if matches!(r.sort, Sort::Added) {
            format!("newest_id {direction},")
        } else {
            String::new()
        };
        let sql=format!("SELECT * FROM ({base}) ORDER BY {primary} {direction},{recent_tie}sort_key {direction},group_key LIMIT ? OFFSET ?");
        values.extend([r.limit.into(), r.offset.into()]);
        groups = db
            .prepare(&sql)
            .map_err(err)?
            .query_map(params_from_iter(&values), read_group)
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        query_plan = plan(&db, &sql, &values)?;
    }
    // Bounded, indexed metadata lookup keeps captions independent of the human-readable
    // edition/root description (artist names and paths may themselves contain separators).
    if r.view == View::Albums && !groups.is_empty() {
        let placeholders = vec!["?"; groups.len()].join(",");
        let sql = format!("SELECT album_key,CASE WHEN json_extract(album_key,'$[2]')='various artists' THEN 'Various artists' ELSE min(album_artist) END FROM library_tracks WHERE removed=0 AND album_key IN ({placeholders}) GROUP BY album_key");
        let mut statement = db.prepare(&sql).map_err(err)?;
        let artists = statement
            .query_map(
                params_from_iter(groups.iter().map(|group| &group.key)),
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(err)?
            .collect::<std::result::Result<std::collections::HashMap<_, _>, _>>()
            .map_err(err)?;
        for group in &mut groups {
            group.label = scan::album_title(&group.label).to_owned();
            group.artist = artists.get(&group.key).cloned();
        }
    }
    db.execute_batch("COMMIT").map_err(err)?;
    Ok(Page {
        request_id: r.request_id,
        revision,
        tracks,
        groups,
        total,
        matching_tracks,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        plan: query_plan,
        disc_layout,
    })
}
pub fn resolve(lib: &Library, r: &Request) -> Result<Vec<i64>> {
    let db = lib.connect()?;
    db.execute_batch("BEGIN").map_err(err)?;
    let revision: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if r.revision.is_some_and(|expected| expected != revision) {
        return Err(Error::stale(
            "Library changed; refresh before playing this selection",
        ));
    }
    let p = predicate(&db, &r.filter)?;
    let sql = format!(
        "SELECT t.id FROM library_tracks t WHERE {} ORDER BY {}",
        p.sql,
        order(r)
    );
    let ids = db
        .prepare(&sql)
        .map_err(err)?
        .query_map(params_from_iter(&p.values), |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    db.execute_batch("COMMIT").map_err(err)?;
    Ok(ids)
}
/// Tracks by ID in the given order; removed or unknown IDs are skipped.
pub(crate) fn tracks_by_ids(db: &Connection, ids: &[i64]) -> Result<Vec<Track>> {
    let list = serde_json::to_string(ids).map_err(err)?;
    let mut found: std::collections::HashMap<i64, Track> = db
        .prepare(&format!("SELECT {COLUMNS} FROM library_tracks t JOIN roots r ON r.id=t.root_id LEFT JOIN track_stats s ON s.track_id=t.id LEFT JOIN track_loudness q ON q.track_id=t.id WHERE t.id IN(SELECT value FROM json_each(?1)) AND t.removed=0"))
        .map_err(err)?
        .query_map([list], read_track)
        .map_err(err)?
        .map(|t| t.map(|t| (t.id, t)))
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}
pub fn track(lib: &Library, id: i64) -> Result<Track> {
    lib.connect()?.query_row(&format!("SELECT {COLUMNS} FROM library_tracks t JOIN roots r ON r.id=t.root_id LEFT JOIN track_stats s ON s.track_id=t.id LEFT JOIN track_loudness q ON q.track_id=t.id WHERE t.id=?1 AND t.removed=0"),[id],read_track).optional().map_err(err)?.ok_or("Track is no longer in the library".into())
}
fn path_audit_due() -> bool {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.lock() else {
        return true;
    };
    let now = std::time::Instant::now();
    if last.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_secs(5)) {
        return false;
    }
    *last = Some(now);
    true
}
pub fn playback_file(lib: &Library, id: i64) -> Result<safe_fs::PlaybackFile> {
    for attempt in 0..2 {
        let (root,relative,expected,cue):(String,String,String,Option<(f64,f64)>)=lib.connect()?.query_row("SELECT r.path,t.relative,t.file_identity,t.cue_index,t.cue_start,t.cue_end FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.id=?1 AND t.removed=0",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,(r.get::<_,i64>(3)? > 0).then_some((r.get::<_,f64>(4)?,r.get::<_,f64>(5)? - r.get::<_,f64>(4)?))))).optional().map_err(err)?.ok_or("Track was removed from the library")?;
        if let Ok(mut file) = safe_fs::for_playback(Path::new(&root), &relative) {
            if expected.is_empty() || reliability::identity(&file._file)? == expected {
                file.cue = cue;
                file.gains = super::loudness::gains(&*lib.connect()?, id).unwrap_or(None);
                return Ok(file);
            }
        }
        // The path audit opens every tracked folder, so run it at most once per few
        // seconds: skipping a run of missing tracks must not repeat it per track.
        if attempt == 0 && !lib.busy.load(Ordering::Relaxed) && path_audit_due() {
            let _ = lib.sync_paths();
        } else {
            break;
        }
    }
    // Gone from disk (not just offline): drop it from the collection so the view updates.
    let _ = lib.mark_missing(id);
    Err("Music file is missing or has been replaced. If it moved to another drive, reconnect its music folder and rescan.".into())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// The exact row of the track or its group: loaded windows may start and end at any row.
    pub offset: u32,
    pub group_key: Option<String>,
    /// Start of the 50-track page holding the track inside its group.
    pub inline_offset: u32,
}
pub fn locate(lib: &Library, mut r: Request, id: i64) -> Result<Option<Location>> {
    r.revision = None;
    let db = lib.connect()?;
    let target_predicate = predicate(&db, &r.filter)?;
    let mut values = target_predicate.values.clone();
    values.push(id.into());
    let matches: bool = db
        .query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM library_tracks t WHERE {} AND t.id=?)",
                target_predicate.sql
            ),
            params_from_iter(&values),
            |row| row.get(0),
        )
        .map_err(err)?;
    if !matches {
        return Ok(None);
    }
    if r.view == View::Tracks {
        let position:i64=db.query_row(&format!("SELECT position FROM (SELECT t.id,row_number() OVER(ORDER BY {})-1 AS position FROM library_tracks t WHERE {}) WHERE id=?",order(&r),target_predicate.sql),params_from_iter(&values),|row|row.get(0)).map_err(err)?;
        return Ok(Some(Location {
            offset: position as u32,
            group_key: None,
            inline_offset: 0,
        }));
    }
    let track = track(lib, id)?;
    let (key, group) = match r.view {
        View::Albums => (
            track.album_key.clone(),
            GroupFilter::Album {
                key: track.album_key,
            },
        ),
        View::Artists => {
            let key = fold(&track.artist);
            (key.clone(), GroupFilter::Artist { key })
        }
        View::Folders => {
            let folder: i64 = db
                .query_row(
                    "SELECT folder_id FROM library_tracks WHERE id=?",
                    [id],
                    |r| r.get(0),
                )
                .map_err(err)?;
            (
                folder.to_string(),
                GroupFilter::Folder {
                    id: folder,
                    recursive: false,
                },
            )
        }
        View::Tracks => unreachable!(),
    };
    let direction = if r.descending { "DESC" } else { "ASC" };
    let (base, values, ordering) = if plain(&r.filter) && !matches!(r.sort, Sort::Added) {
        let view = match r.view {
            View::Albums => "albums",
            View::Artists => "artists",
            _ => "folders",
        };
        let primary = match r.sort {
            Sort::Year if r.view == View::Albums => "year",
            Sort::Artist if r.view == View::Albums => "artist_sort",
            Sort::Path => "path_sort",
            _ => "sort_key",
        };
        let ordering = if primary == "sort_key" {
            format!("sort_key {direction},group_key {direction}")
        } else {
            format!("{primary} {direction},sort_key {direction},group_key {direction}")
        };
        (
            "SELECT * FROM library_groups WHERE view=? AND root_scope=?".to_owned(),
            vec![
                Value::Text(view.into()),
                r.filter.root_id.unwrap_or(0).into(),
            ],
            ordering,
        )
    } else {
        let p = predicate(&db, &r.filter)?;
        let base=match r.view{
            View::Albums=>format!("SELECT t.album_key AS group_key,min(t.album_sort) AS sort_key,min(t.artist_sort) AS artist_sort,max(t.added_at) AS added_at,max(t.id) AS newest_id,min(t.year) AS year,min(r.path)||'/'||min(t.folder_key) AS path_sort FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE {} GROUP BY t.album_key",p.sql),
            View::Artists=>format!("SELECT t.artist_sort AS group_key,t.artist_sort AS sort_key FROM library_tracks t WHERE {} GROUP BY t.artist_sort",p.sql),
            _=>format!("SELECT CAST(f.id AS TEXT) AS group_key,f.path_key AS sort_key FROM library_tracks t JOIN folders f ON f.id=t.folder_id WHERE {} AND f.removed=0 GROUP BY f.id",p.sql)
        };
        let primary = if r.view == View::Albums {
            match r.sort {
                Sort::Year => "year",
                Sort::Added => "added_at",
                Sort::Artist => "artist_sort",
                Sort::Path => "path_sort",
                _ => "sort_key",
            }
        } else {
            "sort_key"
        };
        (
            base,
            p.values,
            if matches!(r.sort, Sort::Added) {
                format!(
                    "{primary} {direction},newest_id {direction},sort_key {direction},group_key"
                )
            } else {
                format!("{primary} {direction},sort_key {direction},group_key")
            },
        )
    };
    let mut values = values;
    values.push(Value::Text(key.clone()));
    let rank:Option<i64>=db.query_row(&format!("SELECT position FROM (SELECT group_key,row_number() OVER(ORDER BY {ordering})-1 AS position FROM ({base})) WHERE group_key=?"),params_from_iter(&values),|r|r.get(0)).optional().map_err(err)?;
    let Some(rank) = rank else { return Ok(None) };
    r.filter.group = Some(group);
    r.view = View::Tracks;
    r.sort = Sort::Album;
    let group_ids = resolve(lib, &r)?;
    let Some(inline) = group_ids.iter().position(|n| *n == id) else {
        return Ok(None);
    };
    Ok(Some(Location {
        offset: rank as u32,
        group_key: Some(key),
        inline_offset: (inline / 50 * 50) as u32,
    }))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FacetRequest {
    pub kind: String,
    /// Typed text, matched like a library search. Names that start with it come first.
    pub prefix: String,
    pub offset: u32,
}
pub fn facets(lib: &Library, r: FacetRequest) -> Result<Vec<String>> {
    if r.prefix.chars().count() > 128 || r.offset > 100000 {
        return Err("Invalid facet request".into());
    }
    let (field, sort) = match r.kind.as_str() {
        "genre" => ("genre", "genre_sort"),
        "artist" => ("artist", "artist_sort"),
        "composer" => ("composer", "composer_sort"),
        "conductor" => ("conductor", "conductor_sort"),
        _ => return Err("Unknown facet".into()),
    };
    let db = lib.connect()?;
    let tagged = if matches!(field, "genre" | "artist") {
        String::new()
    } else {
        format!(" AND {sort}<>''")
    };
    let words = search::words(&r.prefix);
    if words.is_empty() {
        let mut stmt = db
            .prepare(&format!("SELECT min({field}) FROM library_tracks WHERE removed=0{tagged} GROUP BY {sort} ORDER BY {sort} LIMIT 50 OFFSET ?1"))
            .map_err(err)?;
        let names = stmt
            .query_map([r.offset], |r| r.get(0))
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        return Ok(names);
    }
    // Typed text is compared here, with the few thousand sort keys an index holds; only the
    // names on the page are read from the tracks.
    let start = search::normalize(r.prefix.trim());
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    // One snapshot for both reads, so a scan cannot take a name away in between.
    let db = db.unchecked_transaction().map_err(err)?;
    let mut keys = db
        .prepare(&format!(
            "SELECT DISTINCT {sort} FROM library_tracks WHERE removed=0{tagged} ORDER BY {sort}"
        ))
        .map_err(err)?;
    for key in keys.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        let key = key.map_err(err)?;
        let text = search::normalize(&key);
        if text.starts_with(&start) {
            first.push(key);
        } else if words.iter().all(|w| text.contains(w)) {
            rest.push(key);
        }
    }
    first.append(&mut rest);
    let mut name = db
        .prepare(&format!(
            "SELECT min({field}) FROM library_tracks WHERE removed=0 AND {sort}=?1"
        ))
        .map_err(err)?;
    first
        .iter()
        .skip(r.offset as usize)
        .take(50)
        .map(|key| name.query_row([key], |r| r.get(0)).map_err(err))
        .collect()
}

#[cfg(test)]
mod quality_tests {
    use super::*;

    fn matching(db: &Connection, quality: &str) -> Vec<i64> {
        let p = predicate(
            db,
            &Filter {
                quality: Some(quality.into()),
                ..Default::default()
            },
        )
        .unwrap();
        let sql = format!(
            "SELECT t.id FROM library_tracks t WHERE {} ORDER BY t.id",
            p.sql
        );
        db.prepare(&sql)
            .unwrap()
            .query_map(params_from_iter(&p.values), |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn quality_filter_splits_lossless_hires_lossy_and_extension() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE library_tracks(id INTEGER, removed INTEGER, format TEXT, bit_depth INTEGER, sample_rate INTEGER);
             INSERT INTO library_tracks VALUES
              (1,0,'flac',16,44100),(2,0,'flac',24,96000),(3,0,'mp3',0,44100),
              (4,0,'m4a',0,44100),(5,0,'m4a',24,48000),(6,0,'wav',24,48000);",
        )
        .unwrap();
        assert_eq!(matching(&db, "lossless"), [1, 2, 5, 6]);
        assert_eq!(matching(&db, "lossy"), [3, 4]);
        assert_eq!(matching(&db, "hires"), [2, 5, 6]);
        assert_eq!(matching(&db, "mp3"), [3]);
        for bad in ["flac'; --", "FLAC", "", "toolong"] {
            let f = Filter {
                quality: Some(bad.into()),
                ..Default::default()
            };
            assert!(predicate(&db, &f).is_err(), "{bad:?} must be rejected");
        }
    }
    #[test]
    fn technical_sorts_order_tracks_by_header_properties() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE library_tracks(id INTEGER, format TEXT, bit_depth INTEGER, sample_rate INTEGER, bitrate INTEGER, album_sort TEXT, album_key TEXT, disc INTEGER, track INTEGER, title_sort TEXT);
             INSERT INTO library_tracks VALUES
              (1,'mp3',0,44100,320,'a','a',1,1,'a'),(2,'flac',24,96000,2800,'a','a',1,2,'b'),
              (3,'flac',16,44100,900,'a','a',1,3,'c'),(4,'flac',24,192000,4600,'a','a',1,4,'d');",
        )
        .unwrap();
        let ids = |sort: Sort, descending: bool| -> Vec<i64> {
            let r = Request {
                view: View::Tracks,
                sort,
                descending,
                ..Default::default()
            };
            db.prepare(&format!(
                "SELECT t.id FROM library_tracks t ORDER BY {}",
                order(&r)
            ))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
        };
        assert_eq!(ids(Sort::Quality, true), [4, 2, 3, 1]);
        assert_eq!(ids(Sort::Bitrate, true), [4, 2, 3, 1]);
        assert_eq!(ids(Sort::Bitrate, false), [1, 3, 2, 4]);
        assert_eq!(ids(Sort::Format, false), [2, 3, 4, 1]);
    }
}
