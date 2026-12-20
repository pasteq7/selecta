//! The tracks a device should hold, with the name and content each file should have.
use super::*;
use crate::library::{choices, mixes, query, smart, Library};
use rusqlite::{params_from_iter, Connection};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Part of every stamp: raise it when files made the old way should be made again.
const VERSION: u32 = 1;
/// A mood mix picks new tracks at most once a day, as when it is opened.
const MIX_AGE: i64 = 24 * 3600;
/// What a cover and tags add to a converted file, for size estimates.
const EXTRAS: u64 = 150_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encoding {
    pub format: Format,
    pub kbps: u32,
    pub rate: u32,
    pub mono: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track: u32,
    pub disc: u32,
}

#[derive(Clone, Debug)]
pub struct Wanted {
    pub id: i64,
    /// False while the track's music folder is unavailable: it cannot be copied now.
    pub online: bool,
    /// None copies the file as it is.
    pub encoding: Option<Encoding>,
    pub lossless: bool,
    pub cue: bool,
    /// Path on the storage without extension, before a number is added to tell two apart.
    pub base: String,
    pub extension: String,
    /// Changes when the file on the device should be replaced.
    pub stamp: String,
    /// Bytes the file will need on the device, roughly.
    pub estimate: u64,
    pub duration: f64,
    pub tags: Tags,
    pub art: Option<String>,
}

/// Lets the chosen smart playlists and mood mixes pick up what changed in the library. When one
/// cannot be refreshed, its last tracks are used.
pub fn refresh(lib: &Library, settings: &Settings) -> Result<()> {
    let _ = crate::sqlite::retry_busy(|| smart::refresh_stale(lib));
    let mixes: Vec<i64> = lib
        .connect()?
        .prepare("SELECT playlist_id FROM mix_playlists")
        .map_err(err)?
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;
    for source in &settings.sources {
        if let Source::Playlist { id } = source {
            if mixes.contains(id) {
                let _ = mixes::refresh(lib, *id, Some(MIX_AGE));
            }
        }
    }
    Ok(())
}

/// What a source stands for in the library now. Only a deleted album is nothing at all.
fn filters(db: &Connection, source: &Source) -> Result<Vec<query::Filter>> {
    let mut filter = query::Filter::default();
    match source {
        Source::Library => {}
        Source::Liked => filter.favorites_only = true,
        Source::Playlist { id } => filter.playlist_id = Some(*id),
        Source::Genre { name } => filter.genres = vec![name.clone()],
        Source::Artist { name } => filter.artists = vec![name.clone()],
        Source::Album { key, .. } => {
            let album = |key| query::Filter {
                group: Some(query::GroupFilter::Album { key }),
                ..query::Filter::default()
            };
            return Ok(choices::album_keys(db, key)?
                .into_iter()
                .map(album)
                .collect());
        }
    }
    Ok(vec![filter])
}

/// How many tracks each of the sources has.
pub fn count(db: &Connection, sources: &[Source]) -> Result<Vec<i64>> {
    let count = |source: &Source| {
        filters(db, source)?.iter().try_fold(0, |sum, filter| {
            let predicate = query::predicate(db, filter)?;
            let sql = format!(
                "SELECT count(*) FROM library_tracks t WHERE {}",
                predicate.sql
            );
            let tracks: i64 = db
                .query_row(&sql, params_from_iter(&predicate.values), |r| r.get(0))
                .map_err(err)?;
            Ok(sum + tracks)
        })
    };
    sources.iter().map(count).collect()
}

/// Every track the sources contain, once, by id.
pub fn wanted(db: &Connection, settings: &Settings) -> Result<Vec<Wanted>> {
    settings.check()?;
    let (mut clauses, mut values) = (Vec::new(), Vec::new());
    for source in &settings.sources {
        for filter in filters(db, source)? {
            let predicate = query::predicate(db, &filter)?;
            clauses.push(format!("({})", predicate.sql));
            values.extend(predicate.values);
        }
    }
    if clauses.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT t.id,r.path,t.format,{},t.cue_index,t.cue_start,t.cue_end,t.size,t.mtime,t.duration,t.sample_rate,t.channels,t.art_key,
         t.title,t.artist,t.album,t.album_artist,t.genre,t.year,t.track,t.disc,
         coalesce((SELECT max(d.disc) FROM library_tracks d WHERE d.removed=0 AND d.album_key=t.album_key),0)>1
         FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE {} ORDER BY t.id",
        query::LOSSLESS_SQL,
        clauses.join(" OR ")
    );
    let mut online: HashMap<String, bool> = HashMap::new();
    let mut statement = db.prepare(&sql).map_err(err)?;
    let mut rows = statement.query(params_from_iter(&values)).map_err(err)?;
    let mut tracks = Vec::new();
    while let Some(row) = rows.next().map_err(err)? {
        let root: String = row.get(1).map_err(err)?;
        let online = *online
            .entry(root)
            .or_insert_with_key(|root| Path::new(root).is_dir());
        tracks.push(read(row, settings, online).map_err(err)?);
    }
    Ok(tracks)
}

fn read(r: &rusqlite::Row<'_>, settings: &Settings, online: bool) -> rusqlite::Result<Wanted> {
    let format: String = r.get(2)?;
    let lossless: bool = r.get(3)?;
    let cue = r.get::<_, i64>(4)? > 0;
    let (start, end): (f64, f64) = (r.get(5)?, r.get(6)?);
    let (size, mtime): (i64, String) = (r.get(7)?, r.get(8)?);
    let duration: f64 = r.get(9)?;
    let (rate, channels): (u32, u32) = (r.get(10)?, r.get(11)?);
    let tags = Tags {
        title: r.get(13)?,
        artist: r.get(14)?,
        album: r.get(15)?,
        album_artist: r.get(16)?,
        genre: r.get(17)?,
        year: r.get(18)?,
        track: r.get(19)?,
        disc: r.get(20)?,
    };
    let encoding = encoding(settings, lossless, cue, rate, channels);
    let extension = match encoding.map(|e| e.format) {
        None => format,
        Some(Format::Opus) => "opus".into(),
        Some(Format::Vorbis) => "ogg".into(),
        Some(Format::Mp3) => "mp3".into(),
        Some(Format::Aac) => "m4a".into(),
        Some(Format::Original) => "flac".into(),
    };
    let estimate = match encoding {
        None => size.max(0) as u64,
        // FLAC, about two thirds of CD audio.
        Some(e) if e.format == Format::Original => (duration * 120_000.) as u64 + EXTRAS,
        // Variable bitrates can end up above their target.
        Some(e) => (duration * f64::from(e.kbps) * 125. * 1.1) as u64 + EXTRAS,
    };
    let base = base(&tags, r.get(21)?);
    let art: Option<String> = r.get(12)?;
    let stamp = stamp(&serde_json::json!([
        VERSION,
        size,
        mtime,
        cue.then_some((start, end)),
        encoding.map(|e| (e.format, e.kbps, e.rate, e.mono)),
        art,
        base,
        tags.title,
        tags.artist,
        tags.album,
        tags.album_artist,
        tags.genre,
        tags.year,
        tags.track,
        tags.disc,
    ]));
    // After the stamp: another folder makes it a move, not another file.
    let base = format!("{}/{base}", settings.folder);
    Ok(Wanted {
        id: r.get(0)?,
        online,
        encoding,
        lossless,
        cue,
        base,
        extension,
        stamp,
        estimate,
        duration,
        tags,
        art,
    })
}

/// How to convert a track, or None to copy its file. A CUE sheet's tracks share one file, so
/// they are always cut out of it; without a format to convert to, as FLAC.
fn encoding(s: &Settings, lossless: bool, cue: bool, rate: u32, channels: u32) -> Option<Encoding> {
    let convert = s.format != Format::Original && (lossless || s.convert_lossy);
    if !convert && !cue {
        return None;
    }
    let mono = channels == 1;
    Some(Encoding {
        format: s.format,
        kbps: if mono { s.kbps / 2 } else { s.kbps },
        // Rates every encoder here accepts at these bitrates. Opus only has 48 kHz.
        rate: match s.format {
            Format::Opus => 48_000,
            Format::Original if rate > 0 => rate,
            _ if rate.is_multiple_of(11_025) => 44_100,
            _ => 48_000,
        },
        mono,
    })
}

pub fn stamp(parts: &serde_json::Value) -> String {
    Sha256::digest(parts.to_string())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `Artist/Album/01 - Title`, or `2-01 - Title` on albums of several discs.
fn base(t: &Tags, discs: bool) -> String {
    let artist = if t.album_artist.trim().is_empty() {
        &t.artist
    } else {
        &t.album_artist
    };
    let number = match (t.track, t.disc) {
        (0, _) => String::new(),
        (track, disc) if discs && disc > 0 => format!("{disc}-{track:02} - "),
        (track, _) => format!("{track:02} - "),
    };
    format!(
        "{}/{}/{}",
        component(artist, "Unknown artist"),
        component(&t.album, "Unknown album"),
        component(&format!("{number}{}", t.title), "Unknown title")
    )
}

/// Whether a folder may have this name, as it is.
pub fn allowed(name: &str) -> bool {
    let name: String = name.nfc().collect();
    component(&name, "") == name
}

/// One folder or file name that SD cards (FAT), Android and Windows all accept.
pub fn component(raw: &str, fallback: &str) -> String {
    const MAX: usize = 120;
    let mut name: String = raw
        .nfc()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    // Phones limit names in bytes, and room is needed for a number and the extension.
    while name.len() > MAX {
        name.pop();
    }
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return fallback.into();
    }
    let stem = name.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit());
    // Android hides names that start with a dot.
    if device || name.starts_with('.') {
        return format!("_{name}");
    }
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_safe_on_every_file_system() {
        for (raw, safe) in [
            ("AC/DC", "AC_DC"),
            ("Who? What: \"This\"", "Who_ What_ _This_"),
            ("Wait...", "Wait"),
            (".hack", "_.hack"),
            ("con", "_con"),
            ("Convoy", "Convoy"),
            ("  ", "Unknown"),
            ("...", "Unknown"),
            ("Été", "Été"),
            ("E\u{301}te\u{301}", "Été"),
        ] {
            assert_eq!(component(raw, "Unknown"), safe);
        }
        let long = component(&"é".repeat(300), "Unknown");
        assert!(long.len() <= 120 && long.chars().all(|c| c == 'é'));
    }
    #[test]
    fn paths_number_tracks_and_discs() {
        let mut t = Tags {
            title: "Song".into(),
            artist: "Guest".into(),
            album: "Album".into(),
            album_artist: "Band".into(),
            track: 3,
            disc: 2,
            ..Tags::default()
        };
        assert_eq!(base(&t, true), "Band/Album/2-03 - Song");
        assert_eq!(base(&t, false), "Band/Album/03 - Song");
        t.track = 0;
        t.album_artist = String::new();
        assert_eq!(base(&t, true), "Guest/Album/Song");
    }
}
