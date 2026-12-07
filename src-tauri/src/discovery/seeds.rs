//! Playlist track seeds and the distance and result-kind rules for taste discovery.
use super::*;
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedTrack {
    /// Local track id, for the review table only; never sent to a provider.
    pub key: i64,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub year: Option<u32>,
    pub genre: String,
    pub liked: bool,
    /// The track's library album key; local only.
    #[serde(skip)]
    pub album_key: String,
    /// The context album this track is on, what a connection to it points at; local only.
    #[serde(skip)]
    pub album_ref: String,
}
/// Above this many playlist tracks, an even spread in playlist order is sent.
const SEED_TRACKS: usize = 300;
/// Where seed tracks came from, for the fixed rule that explains them.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    None,
    Playlist,
    Liked,
}
pub(super) const WANTS: [&str; 3] = ["", "albums", "tracks"];
/// The playlist's name and its tracks in playlist order, plus how many were left out.
pub(super) fn playlist(
    db: &rusqlite::Connection,
    id: i64,
) -> Result<(String, Vec<SeedTrack>, usize)> {
    let name: String = db
        .query_row("SELECT name FROM playlists WHERE id=?", [id], |r| r.get(0))
        .optional()
        .map_err(err)?
        .ok_or("That playlist no longer exists")?;
    let tracks = db
        .prepare("SELECT t.id,t.artist,t.title,t.album,t.year,t.genre,t.favorite,t.album_key FROM playlist_tracks pt JOIN library_tracks t ON t.id=pt.track_id WHERE pt.playlist_id=? AND t.removed=0 ORDER BY pt.position,t.id")
        .map_err(err)?
        .query_map([id], |r| {
            Ok(SeedTrack {
                key: r.get(0)?,
                artist: r.get(1)?,
                title: r.get(2)?,
                album: r.get(3)?,
                year: r.get(4)?,
                genre: r.get(5)?,
                liked: r.get::<_, i64>(6)? != 0,
                album_key: r.get(7)?,
                album_ref: String::new(),
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let (tracks, trimmed) = spread(tracks);
    Ok((name, tracks, trimmed))
}
/// Liked tracks in the scope (genre, folder or playlist), grouped by artist then album.
pub(super) fn liked(
    db: &rusqlite::Connection,
    filter: &library::query::Filter,
) -> Result<(Vec<SeedTrack>, usize)> {
    let mut filter = filter.clone();
    filter.favorites_only = true;
    let predicate = library::query::predicate(db, &filter)?;
    let sql = format!("SELECT t.id,t.artist,t.title,t.album,t.year,t.genre,t.favorite,t.album_key FROM library_tracks t WHERE {} ORDER BY t.artist_sort,t.album_sort,t.disc,t.track,t.id", predicate.sql);
    let tracks = db
        .prepare(&sql)
        .map_err(err)?
        .query_map(rusqlite::params_from_iter(&predicate.values), |r| {
            Ok(SeedTrack {
                key: r.get(0)?,
                artist: r.get(1)?,
                title: r.get(2)?,
                album: r.get(3)?,
                year: r.get(4)?,
                genre: r.get(5)?,
                liked: r.get::<_, i64>(6)? != 0,
                album_key: r.get(7)?,
                album_ref: String::new(),
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(spread(tracks))
}
/// At most SEED_TRACKS, as an even spread that keeps the order; returns how many were left out.
fn spread(tracks: Vec<SeedTrack>) -> (Vec<SeedTrack>, usize) {
    let total = tracks.len();
    if total <= SEED_TRACKS {
        return (tracks, 0);
    }
    let kept = tracks
        .into_iter()
        .enumerate()
        .filter(|(i, _)| (i * SEED_TRACKS) % total < SEED_TRACKS)
        .map(|(_, t)| t)
        .take(SEED_TRACKS)
        .collect::<Vec<_>>();
    let trimmed = total - kept.len();
    (kept, trimmed)
}
/// The seed tracks as sent, in playlist order: a short id, artist, title and album name, no
/// paths. `liked` marks favourites only in a playlist, where not every track is one.
pub(super) fn payload(tracks: &[SeedTrack], mark_liked: bool) -> Value {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut v =
                json!({"id":format!("t{}",i+1),"artist":t.artist,"title":t.title,"album":t.album});
            if mark_liked && t.liked {
                v["liked"] = json!(true);
            }
            v
        })
        .collect()
}
/// Fixed rules added after the (possibly customized) instructions, outside the data block.
pub(super) fn rules(distance: &str, want: &str, tracks: Source) -> String {
    let mut out = String::from(distance_rule(distance));
    match tracks {
        Source::Playlist => out.push_str(" seedTracks are the exact tracks of the listener's playlist, in order: for this request they are the strongest signal, so match their sound, mood and flow."),
        Source::Liked => out.push_str(" seedTracks are only the tracks the listener liked in this scope: base every recommendation on them."),
        Source::None => (),
    }
    match want {
        "tracks" => out.push_str(" Return only individual tracks: every record has kind track, title is the song, and album is the original release it appears on (not a compilation)."),
        "albums" => out.push_str(" Return only albums and EPs: no individual tracks."),
        _ => (),
    }
    out
}
/// How far from the library to reach. Fixed, so a custom prompt cannot blur Familiar, Further and Wild
/// back into the same closest-fit picks.
fn distance_rule(distance: &str) -> &'static str {
    match distance {
        "safe" => " distance is safe: stay close to what they love, in the same genres, scenes and eras as the seeds. Releases they do not own yet by artists they own, and by those artists' closest peers, are welcome.",
        "wildcard" => " distance is wildcard: they want to be surprised, so do not fall back to close matches. Every pick is by an artist they do not own, and most come from genres, eras or regions the seeds do not cover. Keep each leap defensible: its connection names the specific quality (sound, mood, rhythm, production or lineage) that links it to a seed.",
        _ => " distance is adjacent: take one step out from their library. Each pick sits in a style, scene, era or region next to a seed rather than the same one, and at most a quarter are by artists they own.",
    }
}
/// Whether a candidate's kind is one the request asked for.
pub(super) fn wanted(want: &str, kind: &str) -> bool {
    match want {
        "tracks" => kind == "track",
        "albums" => kind != "track",
        _ => true,
    }
}
