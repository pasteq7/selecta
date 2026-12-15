//! Explicit online album matching. A MusicBrainz or Deezer release is fetched from fixed
//! endpoints, paired with the album's tracks and returned as a reviewable difference; the
//! user's chosen fields become ordinary virtual edits. Nothing here opens a music file
//! (`tagwrite` does that afterwards when the user's setting allows).
use super::*;
use artwork_search::{bounded, checked_url, client, get_json, is_mbid};
use serde_json::{json, Value};
use std::time::Instant;

pub(super) const MAX_TRACKS: usize = 400;
const CANDIDATES: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Release {
    pub album: String,
    pub album_artist: String,
    /// Original year when the source knows it (MusicBrainz release group), else the release year.
    pub year: Option<u32>,
    pub release_year: Option<u32>,
    pub genre: Option<String>,
    pub tracks: Vec<RemoteTrack>,
}
#[derive(Debug, Clone, PartialEq)]
pub(super) struct RemoteTrack {
    pub disc: u32,
    pub track: u32,
    pub title: String,
    pub artist: String,
    pub seconds: Option<f64>,
    /// Deezer's own score, 0 to about a million; only `popularity` reads it.
    pub popularity: Option<u32>,
}
pub(super) struct Local {
    pub id: i64,
    pub disc: u32,
    pub track: u32,
    pub title: String,
    pub artist: String,
    pub seconds: f64,
}

#[cfg(test)]
impl Local {
    pub fn test(id: i64, disc: u32, track: u32, title: &str, seconds: f64) -> Self {
        Self {
            id,
            disc,
            track,
            title: title.into(),
            artist: "Artist".into(),
            seconds,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Candidate {
    pub id: String,
    source: &'static str,
    pub title: String,
    pub artist: String,
    year: Option<u32>,
    pub tracks: Option<u32>,
    /// Format, country or type, so editions can be told apart.
    detail: String,
    fit: f64,
    art_key: Option<String>,
    #[serde(skip)]
    thumb: Option<String>,
}

#[cfg(test)]
impl Candidate {
    pub fn test(id: &str, title: &str, artist: &str, tracks: u32) -> Self {
        Self {
            id: id.into(),
            source: "Deezer",
            title: title.into(),
            artist: artist.into(),
            year: None,
            tracks: Some(tracks),
            detail: String::new(),
            fit: 0.0,
            art_key: None,
            thumb: None,
        }
    }
}

fn year_of(date: &str) -> Option<u32> {
    date.get(..4)?
        .parse()
        .ok()
        .filter(|y| (1000..=9999).contains(y))
}
fn credit(value: &Value) -> String {
    value
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .map(|c| {
                    format!(
                        "{}{}",
                        c["name"].as_str().unwrap_or_default(),
                        c["joinphrase"].as_str().unwrap_or_default()
                    )
                })
                .collect::<String>()
        })
        .map(|s| text(&s))
        .unwrap_or_default()
}
fn number(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=9999).contains(n))
}

/// Character-bigram Dice similarity of folded, alphanumeric-only text (0..1).
pub(super) fn similarity(a: &str, b: &str) -> f64 {
    let norm = |s: &str| -> Vec<char> { fold(s).chars().filter(|c| c.is_alphanumeric()).collect() };
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return 0.0;
    }
    let grams = |v: &[char]| v.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>();
    let left = grams(&a);
    let mut right = grams(&b);
    let total = left.len() + right.len();
    let mut hits = 0;
    for gram in left {
        if let Some(i) = right.iter().position(|g| *g == gram) {
            right.swap_remove(i);
            hits += 1;
        }
    }
    2.0 * hits as f64 / total as f64
}

// MusicBrainz asks clients to stay under one request per second.
static MUSICBRAINZ_LAST: Mutex<Option<Instant>> = Mutex::new(None);
async fn musicbrainz_json(client: &reqwest::Client, url: reqwest::Url) -> Result<Value> {
    let wait = {
        let mut last = MUSICBRAINZ_LAST
            .lock()
            .map_err(|_| "MusicBrainz pacing unavailable")?;
        let now = Instant::now();
        let next = last
            .map(|t| t + Duration::from_millis(1100))
            .filter(|t| *t > now)
            .unwrap_or(now);
        *last = Some(next);
        next - now
    };
    tokio::time::sleep(wait).await;
    get_json(client, url).await
}

async fn musicbrainz_search(client: &reqwest::Client, query: &str) -> Result<Vec<Candidate>> {
    // Lucene syntax characters would make the query fail; search plain words.
    let plain: String = query
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut url = reqwest::Url::parse("https://musicbrainz.org/ws/2/release/").map_err(err)?;
    url.query_pairs_mut().extend_pairs([
        ("query", plain.as_str()),
        ("fmt", "json"),
        ("limit", "8"),
    ]);
    let json = musicbrainz_json(client, url).await?;
    let mut out = vec![];
    for row in json["releases"]
        .as_array()
        .ok_or("Invalid data")?
        .iter()
        .take(CANDIDATES)
    {
        let Some(id) = row["id"].as_str().filter(|i| is_mbid(i)) else {
            continue;
        };
        let formats: Vec<&str> = row["media"]
            .as_array()
            .map(|m| m.iter().filter_map(|m| m["format"].as_str()).collect())
            .unwrap_or_default();
        let mut detail = vec![];
        if let Some(first) = formats.first() {
            detail.push(if formats.len() > 1 {
                format!("{}×{first}", formats.len())
            } else {
                (*first).to_owned()
            });
        }
        if let Some(country) = row["country"].as_str() {
            detail.push(country.to_owned());
        }
        out.push(Candidate {
            id: format!("mb:{id}"),
            source: "MusicBrainz",
            title: text(row["title"].as_str().unwrap_or("Unknown album")),
            artist: Some(credit(&row["artist-credit"]))
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| "Unknown artist".into()),
            year: row["date"].as_str().and_then(year_of),
            tracks: number(&row["track-count"]),
            detail: text(&detail.join(" · ")),
            fit: 0.0,
            art_key: None,
            thumb: Some(format!(
                "https://coverartarchive.org/release/{id}/front-250"
            )),
        });
    }
    Ok(out)
}

pub(super) async fn deezer_search(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<Candidate>> {
    let mut url = reqwest::Url::parse("https://api.deezer.com/search/album").map_err(err)?;
    url.query_pairs_mut()
        .extend_pairs([("q", query), ("limit", &limit.to_string())]);
    let json = get_json(client, url).await?;
    let mut out = vec![];
    for row in json["data"]
        .as_array()
        .ok_or("Invalid data")?
        .iter()
        .take(limit)
    {
        let Some(id) = row["id"].as_u64().filter(|i| *i > 0) else {
            continue;
        };
        out.push(Candidate {
            id: format!("deezer:{id}"),
            source: "Deezer",
            title: text(row["title"].as_str().unwrap_or("Unknown album")),
            artist: text(row["artist"]["name"].as_str().unwrap_or("Unknown artist")),
            year: None,
            tracks: number(&row["nb_tracks"]),
            detail: text(row["record_type"].as_str().unwrap_or_default()),
            fit: 0.0,
            art_key: None,
            thumb: row["cover_medium"]
                .as_str()
                .filter(|u| checked_url(u).is_ok())
                .map(str::to_owned),
        });
    }
    Ok(out)
}

/// How well a search result fits the album before its tracklist is fetched (0..1).
fn candidate_fit(c: &Candidate, album: &str, artist: &str, count: usize) -> f64 {
    let tracks = match c.tracks {
        Some(n) if n as usize == count => 1.0,
        Some(n) if (n as usize).abs_diff(count) <= 2 => 0.5,
        Some(_) => 0.0,
        None => 0.5,
    };
    0.5 * similarity(&c.title, album) + 0.3 * similarity(&c.artist, artist) + 0.2 * tracks
}

pub(super) fn album_summary(db: &Connection, key: &str) -> Result<(String, String, usize)> {
    if key.len() > 8192 {
        return Err("Invalid album identifier".into());
    }
    db.query_row(
        "SELECT min(album_artist),min(album),count(*) FROM library_tracks WHERE removed=0 AND album_key=? HAVING count(*)>0",
        [key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as usize)),
    )
    .map_err(|_| "Album is no longer indexed. Reopen it from the library.".into())
}

pub async fn search(lib: &Library, key: &str, query: &str) -> Result<Value> {
    let (artist, album, count) = album_summary(&*lib.connect()?, key)?;
    if query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err("Search must contain at most 256 plain characters".into());
    }
    let query = if query.trim().is_empty() {
        format!("{artist} {album}")
    } else {
        query.trim().to_owned()
    };
    let client = client()?;
    let (musicbrainz, deezer) = tokio::join!(
        musicbrainz_search(&client, &query),
        deezer_search(&client, &query, CANDIDATES)
    );
    let mut candidates = vec![];
    let mut failed = vec![];
    for (source, result) in [("MusicBrainz", musicbrainz), ("Deezer", deezer)] {
        match result {
            Ok(rows) => candidates.extend(rows),
            Err(e) => failed.push(format!("{source}: {e}")),
        }
    }
    if candidates.is_empty() && failed.len() == 2 {
        return Err(format!("Metadata sources are unreachable ({})", failed.join("; ")).into());
    }
    for c in &mut candidates {
        c.fit = candidate_fit(c, &album, &artist, count);
    }
    candidates.sort_by(|a, b| b.fit.total_cmp(&a.fit));
    candidates.truncate(10);
    // Covers are fetched together; a missing cover only leaves the thumbnail blank.
    let mut jobs = tokio::task::JoinSet::new();
    for (i, c) in candidates.iter().enumerate() {
        if let Some(url) = c.thumb.clone() {
            let client = client.clone();
            let dir = lib.art_dir.clone();
            jobs.spawn(async move {
                let response = client.get(&url).send().await.ok()?;
                let bytes = bounded(response, 2 * 1024 * 1024).await.ok()?;
                let art = super::blocking(move || artwork::cache(&dir, &bytes)).await;
                Some((i, art.ok().flatten()?))
            });
        }
    }
    while let Some(done) = jobs.join_next().await {
        if let Ok(Some((i, art))) = done {
            candidates[i].art_key = Some(art);
        }
    }
    Ok(json!({"query":query,"candidates":candidates,"failed":failed}))
}

pub(super) fn parse_musicbrainz(v: &Value) -> Result<Release> {
    let album = text(v["title"].as_str().unwrap_or_default());
    if album.is_empty() {
        return Err("MusicBrainz returned a release without a title".into());
    }
    let album_artist = credit(&v["artist-credit"]);
    let release_year = v["date"].as_str().and_then(year_of);
    let year = v["release-group"]["first-release-date"]
        .as_str()
        .and_then(year_of)
        .or(release_year);
    let mut tracks = vec![];
    for (index, medium) in v["media"].as_array().into_iter().flatten().enumerate() {
        let disc = number(&medium["position"]).unwrap_or(index as u32 + 1);
        for (n, t) in medium["tracks"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let title = text(
                t["title"]
                    .as_str()
                    .or_else(|| t["recording"]["title"].as_str())
                    .unwrap_or_default(),
            );
            if title.is_empty() {
                continue;
            }
            let artist = Some(credit(&t["artist-credit"]))
                .filter(|a| !a.is_empty())
                .or_else(|| {
                    Some(credit(&t["recording"]["artist-credit"])).filter(|a| !a.is_empty())
                })
                .unwrap_or_else(|| album_artist.clone());
            let ms = t["length"]
                .as_f64()
                .or_else(|| t["recording"]["length"].as_f64());
            tracks.push(RemoteTrack {
                disc,
                track: number(&t["position"]).unwrap_or(n as u32 + 1),
                title,
                artist,
                seconds: ms.map(|ms| ms / 1000.0),
                popularity: None,
            });
            if tracks.len() > MAX_TRACKS {
                return Err("This release has too many tracks to match".into());
            }
        }
    }
    Ok(Release {
        album,
        album_artist,
        year,
        release_year,
        genre: None,
        tracks,
    })
}

pub(super) fn parse_deezer(album: &Value, list: &Value) -> Result<Release> {
    if album.get("error").is_some() || list.get("error").is_some() {
        return Err("Deezer could not find this album".into());
    }
    let title = text(album["title"].as_str().unwrap_or_default());
    if title.is_empty() {
        return Err("Deezer returned an album without a title".into());
    }
    let album_artist = text(album["artist"]["name"].as_str().unwrap_or_default());
    let release_year = album["release_date"].as_str().and_then(year_of);
    let genre = album["genres"]["data"][0]["name"]
        .as_str()
        .map(text)
        .filter(|g| !g.is_empty());
    Ok(Release {
        album: title,
        year: release_year,
        release_year,
        genre,
        tracks: parse_deezer_tracks(list, &album_artist)?,
        album_artist,
    })
}

fn parse_deezer_tracks(list: &Value, album_artist: &str) -> Result<Vec<RemoteTrack>> {
    let mut tracks = vec![];
    for (n, t) in list["data"].as_array().into_iter().flatten().enumerate() {
        let title = text(t["title"].as_str().unwrap_or_default());
        if title.is_empty() {
            continue;
        }
        tracks.push(RemoteTrack {
            disc: number(&t["disk_number"]).unwrap_or(1),
            track: number(&t["track_position"]).unwrap_or(n as u32 + 1),
            title,
            artist: Some(text(t["artist"]["name"].as_str().unwrap_or_default()))
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| album_artist.to_owned()),
            seconds: t["duration"].as_f64(),
            popularity: t["rank"].as_u64().and_then(|n| u32::try_from(n).ok()),
        });
        if tracks.len() > MAX_TRACKS {
            return Err("This release has too many tracks to match".into());
        }
    }
    Ok(tracks)
}

fn deezer_tracks_url(id: u64) -> Result<reqwest::Url> {
    let mut url =
        reqwest::Url::parse(&format!("https://api.deezer.com/album/{id}/tracks")).map_err(err)?;
    url.query_pairs_mut().append_pair("limit", "500");
    Ok(url)
}
/// One Deezer album's tracks with their scores.
pub(super) async fn deezer_tracks(
    client: &reqwest::Client,
    id: &str,
    album_artist: &str,
) -> Result<Vec<RemoteTrack>> {
    let id = id.parse().map_err(|_| "Unknown release")?;
    let list = get_json(client, deezer_tracks_url(id)?).await?;
    if list.get("error").is_some() {
        return Err("Deezer could not list this album".into());
    }
    parse_deezer_tracks(&list, album_artist)
}

async fn fetch(id: &str) -> Result<Release> {
    let client = client()?;
    if let Some(mbid) = id.strip_prefix("mb:").filter(|i| is_mbid(i)) {
        let mut url = reqwest::Url::parse(&format!("https://musicbrainz.org/ws/2/release/{mbid}"))
            .map_err(err)?;
        url.query_pairs_mut().extend_pairs([
            ("inc", "recordings+artist-credits+release-groups"),
            ("fmt", "json"),
        ]);
        return parse_musicbrainz(&musicbrainz_json(&client, url).await?);
    }
    if let Some(n) = id
        .strip_prefix("deezer:")
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|n| *n > 0)
    {
        let album =
            reqwest::Url::parse(&format!("https://api.deezer.com/album/{n}")).map_err(err)?;
        let (album, list) = tokio::join!(
            get_json(&client, album),
            get_json(&client, deezer_tracks_url(n)?)
        );
        return parse_deezer(&album?, &list?);
    }
    Err("Unknown release".into())
}

pub(super) fn locals(db: &Connection, key: &str) -> Result<Vec<Local>> {
    let mut stmt = db
        .prepare("SELECT id,disc,track,title,artist,duration FROM library_tracks WHERE removed=0 AND album_key=? ORDER BY disc,track,id")
        .map_err(err)?;
    let rows = stmt
        .query_map([key], |r| {
            Ok(Local {
                id: r.get(0)?,
                disc: r.get::<_, Option<u32>>(1)?.unwrap_or(0),
                track: r.get::<_, Option<u32>>(2)?.unwrap_or(0),
                title: r.get(3)?,
                artist: r.get(4)?,
                seconds: r.get(5)?,
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    if rows.is_empty() {
        return Err("Album is no longer indexed. Reopen it from the library.".into());
    }
    if rows.len() > MAX_TRACKS {
        return Err("This album has too many tracks to match".into());
    }
    Ok(rows)
}

/// A digest of the track-level fields a match may change, so a stale review is refused.
pub(super) fn track_review(db: &Connection, key: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut stmt = db
        .prepare("SELECT id,title,artist,track,disc FROM library_tracks WHERE removed=0 AND album_key=? ORDER BY id")
        .map_err(err)?;
    let mut rows = stmt.query([key]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let value = json!([
            row.get::<_, i64>(0).map_err(err)?,
            row.get::<_, String>(1).map_err(err)?,
            row.get::<_, String>(2).map_err(err)?,
            row.get::<_, Option<u32>>(3).map_err(err)?,
            row.get::<_, Option<u32>>(4).map_err(err)?
        ])
        .to_string();
        hash.update((value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Evidence that a local track and a release track are the same: numbers, place in the
/// running order, length (full within 1 s, none beyond 6 s) and title.
fn track_fit(l: &Local, r: &RemoteTrack, same_place: bool) -> f64 {
    let numbers = if l.track > 0 && l.disc.max(1) == r.disc.max(1) && l.track == r.track {
        1.0
    } else {
        0.0
    };
    let place = if same_place { 1.0 } else { 0.0 };
    let length = r.seconds.map_or(0.5, |s| {
        ((6.0 - (l.seconds - s).abs()) / 5.0).clamp(0.0, 1.0)
    });
    0.3 * numbers + 0.15 * place + 0.3 * length + 0.25 * similarity(&l.title, &r.title)
}

/// Pairs each local track with at most one release track, best fits first.
fn pair(locals: &[Local], remote: &[RemoteTrack]) -> Vec<Option<usize>> {
    pair_where(locals, remote, |_, _| true)
}
/// [`pair`], among the pairs `allowed` accepts.
pub(super) fn pair_where(
    locals: &[Local],
    remote: &[RemoteTrack],
    allowed: impl Fn(&Local, &RemoteTrack) -> bool,
) -> Vec<Option<usize>> {
    let mut scored = vec![];
    for (i, l) in locals.iter().enumerate() {
        for (j, r) in remote.iter().enumerate() {
            let fit = track_fit(l, r, i == j);
            // Place in the running order plus a close length is just enough on its own.
            if fit >= 0.44 && allowed(l, r) {
                scored.push((fit, i, j));
            }
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = vec![None; locals.len()];
    let mut used = vec![false; remote.len()];
    for (_, i, j) in scored {
        if out[i].is_none() && !used[j] {
            out[i] = Some(j);
            used[j] = true;
        }
    }
    out
}

pub(super) fn difference(lib: &Library, key: &str, release: &Release) -> Result<Value> {
    let details = personal::album_details(lib, key)?;
    let db = lib.connect()?;
    let locals = locals(&db, key)?;
    let pairs = pair(&locals, &release.tracks);
    let matched = pairs.iter().flatten().count();
    let close = locals.iter().zip(&pairs).all(|(l, p)| {
        p.is_none_or(|j| {
            release.tracks[j]
                .seconds
                .is_none_or(|s| (l.seconds - s).abs() <= 3.0)
        })
    });
    let confidence = if matched == locals.len() && matched == release.tracks.len() && close {
        "exact"
    } else if matched * 5 >= locals.len() * 4 {
        "good"
    } else {
        "weak"
    };
    let mut album = json!({});
    for (field, to) in [
        ("album", json!(release.album)),
        (
            "albumArtist",
            json!(Some(&release.album_artist).filter(|a| !a.is_empty())),
        ),
        ("year", json!(release.year)),
        ("genre", json!(release.genre)),
    ] {
        let current = &details["fields"][field];
        album[field] = json!({"from":current["value"],"mixed":current["mixed"],"to":to});
    }
    let tracks: Vec<Value> = locals
        .iter()
        .zip(&pairs)
        .map(|(l, p)| {
            json!({
                "id": l.id,
                "disc": l.disc,
                "track": l.track,
                "title": l.title,
                "artist": l.artist,
                "seconds": l.seconds,
                "match": p.map(|j| {
                    let r = &release.tracks[j];
                    json!({"disc":r.disc,"track":r.track,"title":r.title,"artist":r.artist,"seconds":r.seconds})
                }),
            })
        })
        .collect();
    Ok(json!({
        "review": details["review"],
        "trackReview": track_review(&db, key)?,
        "confidence": confidence,
        "matched": matched,
        "remote": release.tracks.len(),
        "releaseYear": release.release_year,
        "album": album,
        "tracks": tracks,
    }))
}

pub async fn release(lib: &Library, key: &str, id: &str) -> Result<Value> {
    album_summary(&*lib.connect()?, key)?;
    let release = fetch(id).await?;
    difference(lib, key, &release)
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackPatch {
    pub id: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
}

/// Applies the reviewed album and track fields as virtual edits in one transaction.
pub fn apply(
    lib: &Library,
    key: &str,
    review: personal::AlbumReview,
    reviewed_tracks: String,
    patch: personal::AlbumPatch,
    tracks: Vec<TrackPatch>,
) -> Result<Value> {
    let album_change = patch.album.is_some()
        || patch.album_artist.is_some()
        || patch.genre.is_some()
        || patch.year.is_some();
    if album_change {
        personal::check_patch(&patch)?;
    }
    if !album_change && tracks.is_empty() {
        return Err("Choose at least one change".into());
    }
    let bad_text = |s: &Option<String>| {
        s.as_ref().is_some_and(|s| {
            s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control)
        })
    };
    let bad_number = |n: Option<u32>| n.is_some_and(|n| !(1..=9999).contains(&n));
    let mut seen = std::collections::HashSet::new();
    if tracks.len() > MAX_TRACKS
        || tracks.iter().any(|t| {
            !seen.insert(t.id)
                || (t.title.is_none()
                    && t.artist.is_none()
                    && t.track.is_none()
                    && t.disc.is_none())
                || bad_text(&t.title)
                || bad_text(&t.artist)
                || bad_number(t.track)
                || bad_number(t.disc)
        })
    {
        return Err("Track fields exceed their limits".into());
    }
    let mut db = lib.connect()?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if !personal::review_matches(&tx, key, &review, &patch)?
        || !tracks.is_empty() && track_review(&tx, key)? != reviewed_tracks
    {
        return Err(
            "This album changed since it was matched. Match it again to review the changes.".into(),
        );
    }
    let ids: Vec<i64> = locals(&tx, key)?.iter().map(|l| l.id).collect();
    if tracks.iter().any(|t| !ids.contains(&t.id)) {
        return Err("A track is no longer part of this album. Match it again.".into());
    }
    if album_change {
        personal::apply_patch(&tx, &ids, &patch)?;
    }
    for t in &tracks {
        let mut e = personal::edits(&tx, t.id)?;
        if let Some(v) = &t.title {
            e.title = Some(v.trim().to_owned());
        }
        if let Some(v) = &t.artist {
            e.artist = Some(v.trim().to_owned());
        }
        if t.track.is_some() {
            e.track = t.track;
        }
        if t.disc.is_some() {
            e.disc = t.disc;
        }
        personal::write_edits(&tx, t.id, &e)?;
    }
    tx.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&tx)?;
    tx.commit().map_err(err)?;
    let touched: Vec<i64> = if album_change {
        ids
    } else {
        tracks.iter().map(|t| t.id).collect()
    };
    Ok(json!({"count":touched.len(),"ids":touched}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_musicbrainz_and_deezer_releases() {
        let mb = json!({
            "title": "Album",
            "date": "2016-03-01",
            "artist-credit": [{"name": "A", "joinphrase": " & "}, {"name": "B"}],
            "release-group": {"first-release-date": "1973-05-01"},
            "media": [{"position": 2, "tracks": [
                {"position": 1, "title": "Song", "length": 61000, "artist-credit": [{"name": "C"}]},
                {"position": 2, "title": "", "length": 1000}
            ]}]
        });
        let r = parse_musicbrainz(&mb).unwrap();
        assert_eq!(
            (r.album.as_str(), r.album_artist.as_str()),
            ("Album", "A & B")
        );
        assert_eq!((r.year, r.release_year), (Some(1973), Some(2016)));
        assert_eq!(
            r.tracks,
            vec![RemoteTrack {
                disc: 2,
                track: 1,
                title: "Song".into(),
                artist: "C".into(),
                seconds: Some(61.0),
                popularity: None,
            }]
        );
        let album = json!({"title": "Album", "release_date": "2001-01-01", "artist": {"name": "A"}, "genres": {"data": [{"name": "Rock"}]}});
        let list = json!({"data": [{"title": "One", "duration": 200, "disk_number": 1, "track_position": 3, "rank": 934309, "artist": {"name": "A"}}]});
        let r = parse_deezer(&album, &list).unwrap();
        assert_eq!((r.year, r.genre.as_deref()), (Some(2001), Some("Rock")));
        assert_eq!((r.tracks[0].track, r.tracks[0].seconds), (3, Some(200.0)));
        assert_eq!(r.tracks[0].popularity, Some(934309));
        assert!(parse_deezer(&json!({"error": {}}), &list).is_err());
    }

    #[test]
    fn pairs_by_numbers_length_and_title() {
        let local = |id, track, title: &str, seconds| Local {
            id,
            disc: 1,
            track,
            title: title.into(),
            artist: "x".into(),
            seconds,
        };
        let remote = |track, title: &str, seconds| RemoteTrack {
            disc: 1,
            track,
            title: title.into(),
            artist: "x".into(),
            seconds: Some(seconds),
            popularity: None,
        };
        // Numbers are wrong on disk, but titles and lengths still find the right partners;
        // a track with nothing in common stays unmatched.
        let locals = [
            local(1, 1, "Track 01", 100.0),
            local(2, 1, "Second Song", 240.0),
            local(3, 1, "Interlude", 30.0),
        ];
        let release = [
            remote(1, "First Song", 101.0),
            remote(2, "Second song", 239.0),
        ];
        assert_eq!(pair(&locals, &release), vec![Some(0), Some(1), None]);
        assert!(similarity("Don’t Stop", "Don't stop") > 0.9);
    }

    #[test]
    fn difference_and_apply_write_reviewed_virtual_edits() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "match-{}-{}",
                std::process::id(),
                crate::library::now()
            ));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        for (name, title, seconds) in [("1.wav", "Track 1", 1.0), ("2.wav", "Track 2", 3.0)] {
            let path = music.join("Artist - Albm").join(name);
            fixtures::create_wav(&path, seconds).unwrap();
            fixtures::tag(
                &path,
                fixtures::Tags {
                    title,
                    artist: "Artist",
                    album: "Albm",
                    genre: "Generated",
                    year: 2022,
                    track: 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        }
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();
        let key: String = lib
            .connect()
            .unwrap()
            .query_row("SELECT album_key FROM library_tracks LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let track = |n, title: &str, seconds| RemoteTrack {
            disc: 1,
            track: n,
            title: title.into(),
            artist: "Artist".into(),
            seconds: Some(seconds),
            popularity: None,
        };
        let release = Release {
            album: "Album".into(),
            album_artist: "Artist".into(),
            year: Some(1999),
            release_year: Some(2016),
            genre: None,
            tracks: vec![track(1, "Opening", 1.0), track(2, "Closing", 3.0)],
        };
        let diff = difference(&lib, &key, &release).unwrap();
        assert_eq!(diff["confidence"], "exact", "{diff}");
        assert_eq!(diff["album"]["album"]["from"], "Albm");
        assert_eq!(diff["album"]["year"]["to"], 1999);
        let rows = diff["tracks"].as_array().unwrap();
        let mut patches = vec![];
        for row in rows {
            let m = &row["match"];
            patches.push(TrackPatch {
                id: row["id"].as_i64().unwrap(),
                title: m["title"].as_str().map(str::to_owned),
                artist: None,
                track: m["track"].as_u64().map(|n| n as u32),
                disc: None,
            });
        }
        let review: personal::AlbumReview = serde_json::from_value(diff["review"].clone()).unwrap();
        let patch = personal::AlbumPatch {
            album: Some(personal::AlbumField {
                value: Some("Album".into()),
            }),
            year: Some(personal::AlbumField { value: Some(1999) }),
            ..Default::default()
        };
        let reviewed = diff["trackReview"].as_str().unwrap().to_owned();
        let stale = apply(
            &lib,
            &key,
            review.clone(),
            "stale".into(),
            personal::AlbumPatch::default(),
            vec![TrackPatch {
                id: patches[0].id,
                title: Some("X".into()),
                artist: None,
                track: None,
                disc: None,
            }],
        );
        assert!(stale.is_err());
        let done = apply(&lib, &key, review, reviewed, patch, patches).unwrap();
        assert_eq!(done["count"], 2);
        let db = lib.connect().unwrap();
        let rows: Vec<(String, String, u32, u32)> = db
            .prepare("SELECT title,album,year,track FROM library_tracks WHERE removed=0 ORDER BY duration")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![
                ("Opening".into(), "Album".into(), 1999, 1),
                ("Closing".into(), "Album".into(), 1999, 2)
            ]
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&music);
    }
}
