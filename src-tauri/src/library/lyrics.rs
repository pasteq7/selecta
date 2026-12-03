//! Lyrics, read-only: a `.lrc` file beside the track, then the track's own lyrics tags (ID3v2
//! synchronized lyrics, SYLT, before plain ones), then
//! (only when Library > Lyrics online is on) LRCLIB, cached in the profile. Music files are
//! never written. Synced (timed) lyrics win over plain text.
use super::{err, safe_fs, Library, Result};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::{io::Read, path::Path};

const MAX_BYTES: u64 = 512 * 1024;
const MAX_LINES: usize = 3000;
const MAX_LINE: usize = 500;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub ms: u32,
    pub text: String,
}
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub track_id: i64,
    /// "file" (a `.lrc` beside the track), "tag" (inside the audio file), "online" (LRCLIB) or "none".
    pub source: &'static str,
    pub synced: bool,
    /// Timed lines when synced; otherwise one entry per text line with `ms` 0.
    pub lines: Vec<Line>,
    /// Whether LRCLIB could be asked about this track (artist and title known). Lets the UI offer
    /// online lookup only where it can help.
    pub searchable: bool,
}

fn clip(s: &str) -> String {
    s.trim().chars().take(MAX_LINE).collect()
}

/// Parses LRC text. Returns timed lines (sorted, `[offset:]` applied) when any line carries a
/// timestamp; otherwise None so the text is shown as plain lyrics.
pub fn parse_lrc(text: &str) -> Option<Vec<Line>> {
    let mut offset: i64 = 0;
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(tail) = rest.strip_prefix('[') {
            let Some(end) = tail.find(']') else { break };
            let tag = &tail[..end];
            rest = tail[end + 1..].trim_start();
            if let Some(ms) = stamp(tag) {
                stamps.push(ms);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                offset = v.trim().parse().unwrap_or(0);
            }
        }
        // Enhanced LRC word timings (<mm:ss.xx>) are dropped; the line keeps its own time.
        let mut words = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '<' {
                let inner: String = chars.clone().take_while(|&c| c != '>').collect();
                if stamp(&inner).is_some() {
                    chars.nth(inner.chars().count());
                    continue;
                }
            }
            words.push(c);
        }
        for ms in stamps {
            lines.push((ms, clip(&words)));
            if lines.len() >= MAX_LINES {
                break;
            }
        }
    }
    if lines.is_empty() {
        return None;
    }
    lines.sort_by_key(|(ms, _)| *ms);
    Some(
        lines
            .into_iter()
            .map(|(ms, text)| Line {
                // A positive offset shows lyrics earlier.
                ms: (ms - offset).clamp(0, u32::MAX as i64) as u32,
                text,
            })
            .collect(),
    )
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss:xx` → milliseconds.
fn stamp(tag: &str) -> Option<i64> {
    let (m, s) = tag.split_once(':')?;
    let m: i64 = m.trim().parse().ok()?;
    let s = s.trim();
    let (sec, frac) = match s.find(['.', ':']) {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, ""),
    };
    let sec: i64 = sec.parse().ok()?;
    if !(0..60).contains(&sec) || m < 0 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let frac = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse::<i64>().ok()?,
    };
    Some((m * 60 + sec) * 1000 + frac)
}

fn plain(text: &str) -> Vec<Line> {
    text.lines()
        .take(MAX_LINES)
        .map(|l| Line {
            ms: 0,
            text: clip(l),
        })
        .collect::<Vec<_>>()
}

/// UTF-8 (with or without BOM), UTF-16 with BOM, else Windows-1252-ish Latin-1.
fn decode(bytes: &[u8]) -> String {
    if let Some(b) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(b).into_owned();
    }
    let utf16 = |b: &[u8], le: bool| {
        let units: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| {
                if le {
                    u16::from_le_bytes(c)
                } else {
                    u16::from_be_bytes(c)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(b) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(b, true);
    }
    if let Some(b) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(b, false);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn sidecar(root: &Path, track: &Path) -> Option<String> {
    let path = track.with_extension("lrc");
    let file = safe_fs::open(root, &path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    Some(decode(&bytes))
}

fn tagged(file: &std::fs::File) -> Option<String> {
    use lofty::{config::ParseOptions, file::TaggedFileExt, tag::ItemKey};
    use std::io::{Seek, SeekFrom};
    let mut f = file.try_clone().ok()?;
    f.seek(SeekFrom::Start(0)).ok()?;
    let tagged = lofty::probe::Probe::new(&mut f)
        .options(
            ParseOptions::new()
                .read_properties(false)
                .read_cover_art(false),
        )
        .guess_file_type()
        .ok()?
        .read()
        .ok()?;
    tagged.tags().iter().find_map(|t| {
        [ItemKey::Lyrics, ItemKey::UnsyncLyrics]
            .into_iter()
            .find_map(|k| t.get_string(k).filter(|s| !s.trim().is_empty()))
            .map(|s| s.chars().take(MAX_BYTES as usize).collect())
    })
}

/// ID3v2 synchronized lyrics (SYLT, millisecond timestamps) in MP3, WAV and AIFF files, as LRC
/// text so they take the same path as a `.lrc` file. Frames counted in MPEG frames are skipped.
fn synced_tag(file: &std::fs::File) -> Option<String> {
    use lofty::{
        config::ParseOptions,
        file::{AudioFile, FileType},
        id3::v2::{Frame, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame, TimestampFormat},
    };
    use std::io::{BufReader, Seek, SeekFrom};
    let mut f = BufReader::new(file.try_clone().ok()?);
    f.seek(SeekFrom::Start(0)).ok()?;
    let kind = lofty::probe::Probe::new(&mut f)
        .guess_file_type()
        .ok()?
        .file_type()?;
    f.seek(SeekFrom::Start(0)).ok()?;
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tag: Id3v2Tag = match kind {
        FileType::Mpeg => lofty::mpeg::MpegFile::read_from(&mut f, options)
            .ok()?
            .id3v2()?
            .clone(),
        FileType::Wav => lofty::iff::wav::WavFile::read_from(&mut f, options)
            .ok()?
            .id3v2()?
            .clone(),
        FileType::Aiff => lofty::iff::aiff::AiffFile::read_from(&mut f, options)
            .ok()?
            .id3v2()?
            .clone(),
        _ => return None,
    };
    let frames: Vec<SynchronizedTextFrame<'_>> = tag
        .into_iter()
        .filter_map(|frame| match &frame {
            Frame::Binary(b) if frame.id_str() == "SYLT" => {
                SynchronizedTextFrame::parse(&b.data, frame.flags()).ok()
            }
            _ => None,
        })
        .filter(|f| f.timestamp_format == TimestampFormat::MS && !f.content.is_empty())
        .collect();
    let pick = frames
        .iter()
        .find(|f| f.content_type == SyncTextContentType::Lyrics)
        .or_else(|| {
            frames
                .iter()
                .find(|f| f.content_type == SyncTextContentType::TextTranscription)
        })?;
    Some(sylt_to_lrc(&pick.content))
}

/// SYLT entries as LRC. Entries are usually whole lines; when some start with a line break the
/// frame holds words or syllables, which are joined into lines timed by their first word.
fn sylt_to_lrc(content: &[(u32, String)]) -> String {
    let words = content
        .iter()
        .skip(1)
        .any(|(_, t)| t.starts_with(['\n', '\r']));
    let mut lines: Vec<(u32, String)> = Vec::new();
    for (ms, text) in content.iter().take(MAX_LINES * 20) {
        let starts_line = !words || lines.is_empty() || text.starts_with(['\n', '\r']);
        let text = text
            .trim_start_matches(['\n', '\r'])
            .replace(['\n', '\r'], " ");
        match lines.last_mut() {
            Some(last) if !starts_line => last.1.push_str(&text),
            _ => lines.push((*ms, text)),
        }
    }
    lines
        .into_iter()
        .take(MAX_LINES)
        .map(|(ms, text)| {
            format!(
                "[{:02}:{:02}.{:03}]{}\n",
                ms / 60_000,
                ms / 1000 % 60,
                ms % 1000,
                text.trim()
            )
        })
        .collect()
}

/// Letters and digits only, lower case: file names drop or replace characters titles may hold.
fn name_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A CUE track's own `.lrc` in the image's folder, named after the track the usual ways:
/// "Title", "Artist - Title", "03 - Title", "3. Title", "03 - Artist - Title".
fn cue_sidecar(
    root: &Path,
    image: &Path,
    number: i64,
    artist: &str,
    title: &str,
) -> Option<String> {
    if name_key(title).is_empty() {
        return None;
    }
    let mut wanted = vec![name_key(title), name_key(&format!("{artist}{title}"))];
    if number > 0 {
        for n in [format!("{number}"), format!("{number:02}")] {
            wanted.push(name_key(&format!("{n}{title}")));
            wanted.push(name_key(&format!("{n}{artist}{title}")));
        }
    }
    let folder = image.parent()?;
    let found = std::fs::read_dir(folder)
        .ok()?
        .take(5000)
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| {
            p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lrc"))
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| wanted.contains(&name_key(s)))
        })?;
    let file = safe_fs::open(root, &found).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    Some(decode(&bytes))
}

/// Picks the best of the sidecar and tag texts: synced first, then the sidecar, then the tag.
fn choose(track_id: i64, file: Option<String>, tag: Option<String>) -> Lyrics {
    let found = [("file", file), ("tag", tag)]
        .into_iter()
        .filter_map(|(source, text)| text.filter(|t| !t.trim().is_empty()).map(|t| (source, t)))
        .collect::<Vec<_>>();
    if let Some((source, lines)) = found
        .iter()
        .find_map(|(source, text)| parse_lrc(text).map(|l| (*source, l)))
    {
        return Lyrics {
            track_id,
            source,
            synced: true,
            lines,
            searchable: false,
        };
    }
    match found.into_iter().next() {
        Some((source, text)) => Lyrics {
            track_id,
            source,
            synced: false,
            lines: plain(&text),
            searchable: false,
        },
        None => Lyrics {
            track_id,
            source: "none",
            synced: false,
            lines: vec![],
            searchable: false,
        },
    }
}

/// Lyrics found on disk for one library track, plus the online query to run when there are none
/// and online lookup is on. A cached online answer is returned directly (no query).
pub fn local(lib: &Library, id: i64) -> Result<(Lyrics, Option<Query>)> {
    let db = lib.connect()?;
    let (root, relative, cue, number, query): (String, String, i64, i64, Query) = db
        .query_row(
            "SELECT r.path,t.relative,t.cue_index,t.track,t.artist,t.title,t.album,t.duration FROM library_tracks t JOIN roots r ON r.id=t.root_id WHERE t.id=?1 AND t.removed=0",
            [id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    Query {
                        artist: r.get(4)?,
                        title: r.get(5)?,
                        album: r.get(6)?,
                        duration: r.get(7)?,
                    },
                ))
            },
        )
        .optional()
        .map_err(err)?
        .ok_or("Track was removed from the library")?;
    let root = Path::new(&root);
    let file = safe_fs::for_playback(root, &relative);
    // CUE-sheet tracks share one image file, so its tags and same-named `.lrc` belong to the
    // whole disc; only a `.lrc` named after the track itself (or online lyrics) fits one.
    let mut found = if cue > 0 {
        let own = file
            .ok()
            .and_then(|f| cue_sidecar(root, &f.path, number, &query.artist, &query.title));
        choose(id, own, None)
    } else {
        let file = file.map_err(|_| "Music file is offline or missing".to_string())?;
        let tag = synced_tag(&file._file).or_else(|| tagged(&file._file));
        choose(id, sidecar(root, &file.path), tag)
    };
    // Timed lyrics on disk are final. Untimed or missing ones may get a timed version from LRCLIB.
    found.searchable = query.usable();
    if found.synced || !online_enabled(&db)? || !found.searchable {
        return Ok((found, None));
    }
    let cached: Option<Cached> = db
        .query_row(
            "SELECT query,fetched,synced,body FROM online_lyrics WHERE track_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(err)?;
    let (shown, ask) = plan(id, found, cached, &query.key(), unix());
    Ok((shown, ask.then_some(query)))
}

/// A cached LRCLIB answer: query key, when it was asked, timed, text (None = not found).
type Cached = (String, i64, bool, Option<String>);
/// What to show now and whether to ask LRCLIB. A cached timed answer wins over untimed lyrics on
/// disk. Untimed or missing answers are asked again once older than `RETRY_SECS`, or when the
/// title/artist/album/length changed; until then the best untimed text is shown.
fn plan(id: i64, found: Lyrics, cached: Option<Cached>, key: &str, now: i64) -> (Lyrics, bool) {
    let Some((_, fetched, synced, body)) = cached.filter(|c| c.0 == key) else {
        return (found, true);
    };
    if synced && body.is_some() {
        return (from_found(id, body.map(|b| (true, b))), false);
    }
    let shown = if found.source != "none" {
        found
    } else {
        from_found(id, body.map(|b| (false, b)))
    };
    (shown, now - fetched >= RETRY_SECS)
}
/// After asking LRCLIB: its timed answer wins; otherwise the track's own untimed lyrics, then
/// LRCLIB's untimed text.
pub fn prefer(id: i64, shown: Lyrics, answer: Option<(bool, String)>) -> Lyrics {
    if answer.as_ref().is_some_and(|a| a.0) || shown.source == "none" {
        from_found(id, answer)
    } else {
        shown
    }
}

// Online lookup (LRCLIB), opt-in. Sends only artist, title, album and length to lrclib.net;
// no account, key or identifier.

pub const LRCLIB: &str = "https://lrclib.net";
const RETRY_SECS: i64 = 14 * 24 * 3600;

pub fn online_enabled(db: &rusqlite::Connection) -> Result<bool> {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='online_lyrics'",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
    .map(|v| v.unwrap_or(false))
}
fn unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
#[derive(Clone, Debug)]
pub struct Query {
    artist: String,
    title: String,
    album: String,
    duration: f64,
}
impl Query {
    fn usable(&self) -> bool {
        let known = |s: &str| {
            let s = s.trim();
            !s.is_empty() && !s.eq_ignore_ascii_case("unknown") && !s.starts_with("Unknown ")
        };
        known(&self.artist)
            && known(&self.title)
            && self.title.len() <= 512
            && self.artist.len() <= 512
    }
    fn key(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.artist.trim(),
            self.title.trim(),
            self.album.trim(),
            self.duration.round() as i64
        )
    }
}
pub fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Selecta/0.0 lyrics (local music player)")
        .build()
        .map_err(err)
}
/// Synced text first, then plain; instrumentals and empty answers count as not found.
fn pick(v: &serde_json::Value) -> Option<(bool, String)> {
    let text = |k: &str| {
        v.get(k)
            .and_then(|s| s.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.chars().take(MAX_BYTES as usize).collect::<String>())
    };
    text("syncedLyrics")
        .filter(|s| parse_lrc(s).is_some())
        .map(|s| (true, s))
        .or_else(|| text("plainLyrics").map(|s| (false, s)))
}
async fn get_json(
    client: &reqwest::Client,
    url: reqwest::Url,
) -> Result<Option<serde_json::Value>> {
    let response = client.get(url).send().await.map_err(err)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let bytes = super::artwork_search::bounded(response, MAX_BYTES as usize).await?;
    serde_json::from_slice(&bytes).map(Some).map_err(err)
}
/// Exact match by artist, title, album and length; unless that is timed, also a search by artist
/// and title for hits within 3 s of the length, preferring timed lyrics. Ok(None) means LRCLIB has
/// nothing; Err means it could not be asked.
pub async fn fetch(
    client: &reqwest::Client,
    base: &str,
    q: &Query,
) -> Result<Option<(bool, String)>> {
    let mut get = reqwest::Url::parse(&format!("{base}/api/get")).map_err(err)?;
    get.query_pairs_mut()
        .append_pair("artist_name", q.artist.trim())
        .append_pair("track_name", q.title.trim())
        .append_pair("album_name", q.album.trim())
        .append_pair("duration", &(q.duration.round() as i64).to_string());
    let exact = get_json(client, get).await?.as_ref().and_then(pick);
    if exact.as_ref().is_some_and(|f| f.0) {
        return Ok(exact);
    }
    let mut search = reqwest::Url::parse(&format!("{base}/api/search")).map_err(err)?;
    search
        .query_pairs_mut()
        .append_pair("artist_name", q.artist.trim())
        .append_pair("track_name", q.title.trim());
    let results = get_json(client, search).await?;
    let matches: Vec<(bool, String)> = results
        .as_ref()
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .take(20)
        .filter(|r| {
            q.duration <= 0.
                || r.get("duration")
                    .and_then(|d| d.as_f64())
                    .is_some_and(|d| (d - q.duration).abs() <= 3.)
        })
        .filter_map(pick)
        .collect();
    // Timed beats untimed: a timed search hit, else the exact match's text, else any search hit.
    let timed = matches.iter().position(|m| m.0);
    Ok(match timed {
        Some(i) => matches.into_iter().nth(i),
        None => exact.or_else(|| matches.into_iter().next()),
    })
}
/// Remembers an answer (or "not found") for the track under its current query.
pub fn store(lib: &Library, id: i64, q: &Query, found: &Option<(bool, String)>) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT OR REPLACE INTO online_lyrics VALUES(?1,?2,?3,?4,?5)",
            rusqlite::params![
                id,
                q.key(),
                unix(),
                found.as_ref().is_some_and(|f| f.0),
                found.as_ref().map(|f| &f.1)
            ],
        )
        .map_err(err)?;
    Ok(())
}
pub fn from_found(track_id: i64, found: Option<(bool, String)>) -> Lyrics {
    let synced = found.as_ref().filter(|f| f.0).and_then(|f| parse_lrc(&f.1));
    match (synced, found) {
        (Some(lines), _) => Lyrics {
            track_id,
            source: "online",
            synced: true,
            lines,
            searchable: false,
        },
        (None, Some((_, text))) => Lyrics {
            track_id,
            source: "online",
            synced: false,
            lines: plain(&text),
            searchable: false,
        },
        (None, None) => choose(track_id, None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sylt_lines_and_words_become_lrc() {
        let lines = vec![(1_500, "First line".to_string()), (62_345, "Second".into())];
        assert_eq!(
            sylt_to_lrc(&lines),
            "[00:01.500]First line
[01:02.345]Second
"
        );
        let words = vec![
            (1_000, "Hel".to_string()),
            (1_200, "lo ".into()),
            (1_400, "there".into()),
            (
                3_000,
                "
Next"
                    .into(),
            ),
            (3_500, " line".into()),
        ];
        let lrc = sylt_to_lrc(&words);
        assert_eq!(
            lrc,
            "[00:01.000]Hello there
[00:03.000]Next line
"
        );
        let parsed = parse_lrc(&lrc).unwrap();
        assert_eq!(parsed[1].ms, 3_000);
    }

    #[test]
    fn sylt_frames_are_read_from_generated_files() {
        use lofty::{
            config::WriteOptions,
            id3::v2::{
                BinaryFrame, Frame, FrameId, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame,
                TimestampFormat,
            },
            tag::TagExt,
            TextEncoding,
        };
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/sylt-{}-{}",
            std::process::id(),
            super::super::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let track = dir.join("song.wav");
        super::super::fixtures::create_wav(&track, 0.2).unwrap();
        let sylt = SynchronizedTextFrame::new(
            TextEncoding::UTF8,
            *b"eng",
            TimestampFormat::MS,
            SyncTextContentType::Lyrics,
            None,
            vec![(1_500, "Timed one".into()), (4_000, "Timed two".into())],
        );
        let mut tag = Id3v2Tag::new();
        tag.insert(Frame::Binary(BinaryFrame::new(
            FrameId::Valid("SYLT".into()),
            sylt.as_bytes(WriteOptions::default()).unwrap(),
        )));
        tag.save_to_path(&track, WriteOptions::default()).unwrap();
        let file = safe_fs::open(&dir, &track).unwrap();
        let got = choose(1, None, synced_tag(&file));
        assert_eq!((got.source, got.synced, got.lines.len()), ("tag", true, 2));
        assert_eq!(got.lines[0].ms, 1_500);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cue_tracks_find_their_own_lrc() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/cue-lyrics-{}-{}",
            std::process::id(),
            super::super::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let image = dir.join("Generated Album.flac");
        std::fs::write(&image, b"").unwrap();
        // The image's own .lrc belongs to the whole disc and is never a track's lyrics.
        std::fs::write(dir.join("Generated Album.lrc"), "[00:01.00]disc").unwrap();
        std::fs::write(dir.join("03 - Song_ Part 2.lrc"), "[00:01.00]three").unwrap();
        std::fs::write(dir.join("Someone - Other Song.lrc"), "[00:02.00]four").unwrap();
        let find = |n: i64, artist: &str, title: &str| cue_sidecar(&dir, &image, n, artist, title);
        assert_eq!(
            find(3, "Someone", "Song: Part 2").as_deref(),
            Some("[00:01.00]three")
        );
        assert_eq!(
            find(4, "Someone", "Other Song").as_deref(),
            Some("[00:02.00]four")
        );
        assert_eq!(find(5, "Someone", "Missing"), None);
        assert_eq!(
            find(1, "Someone", "Song: Part 2"),
            None,
            "number must match"
        );
        assert_eq!(
            find(1, "Someone", "???"),
            None,
            "an empty key matches nothing"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn lyrics_parse_lrc_stamps_offset_and_words() {
        let lines = parse_lrc(
            "[ar:Someone]\n[offset:+500]\n[00:12.30][01:02.5]Hello <00:12.80>there\n[00:05.123] First\nno stamp\n[bad]x",
        )
        .unwrap();
        assert_eq!(
            lines,
            vec![
                Line {
                    ms: 4623,
                    text: "First".into()
                },
                Line {
                    ms: 11800,
                    text: "Hello there".into()
                },
                Line {
                    ms: 62000,
                    text: "Hello there".into()
                },
            ]
        );
        assert!(parse_lrc("Just words\n[ti:Title]").is_none());
        assert_eq!(stamp("02:03"), Some(123_000));
        assert_eq!(stamp("00:61.00"), None);
    }
    #[test]
    fn lyrics_prefer_synced_then_sidecar_then_tag() {
        let synced_tag = choose(1, Some("plain file".into()), Some("[00:01.00]timed".into()));
        assert_eq!((synced_tag.source, synced_tag.synced), ("tag", true));
        let both_plain = choose(1, Some("from file".into()), Some("from tag".into()));
        assert_eq!(
            (both_plain.source, both_plain.lines[0].text.as_str()),
            ("file", "from file")
        );
        assert_eq!(choose(1, Some("  ".into()), None).source, "none");
    }
    /// Stub LRCLIB on localhost: answers `/api/get` with `get` and `/api/search` with `search`,
    /// for `requests` requests; returns the base URL and the request paths.
    fn stub(
        get: (&'static str, &'static str),
        search: &'static str,
        requests: usize,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut paths = vec![];
            for _ in 0..requests {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let path = first.split(' ').nth(1).unwrap().to_owned();
                let (status, body) = if path.starts_with("/api/get") {
                    get
                } else {
                    ("200 OK", search)
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                paths.push(path);
            }
            paths
        });
        (base, server)
    }
    fn generated_query() -> Query {
        Query {
            artist: "Generated Artist".into(),
            title: "Song & Co".into(),
            album: "Album".into(),
            duration: 180.4,
        }
    }
    fn ask(base: &str) -> Option<(bool, String)> {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(fetch(&client().unwrap(), base, &generated_query()))
            .unwrap()
    }
    #[test]
    fn lyrics_online_falls_back_to_search_within_three_seconds() {
        let (base, server) = stub(
            ("404 Not Found", r#"{"code":404}"#),
            r#"[{"duration":300,"syncedLyrics":"[00:01.00]Wrong"},{"duration":181,"syncedLyrics":"[00:02.00]Right","plainLyrics":"Right"}]"#,
            2,
        );
        let found = ask(&base);
        assert_eq!(found, Some((true, "[00:02.00]Right".into())));
        let paths = server.join().unwrap();
        assert!(paths[0].contains("track_name=Song+%26+Co") && paths[0].contains("duration=180"));
        assert!(paths[1].starts_with("/api/search"));
        let shown = from_found(1, found);
        assert_eq!(
            (shown.source, shown.synced, shown.lines[0].ms),
            ("online", true, 2000)
        );
        assert!(!Query {
            artist: "Unknown Artist".into(),
            ..generated_query()
        }
        .usable());
    }
    #[test]
    fn lyrics_online_prefers_timed_over_untimed() {
        // The exact match is untimed and so is the first search hit; a later hit is timed.
        let (base, server) = stub(
            ("200 OK", r#"{"duration":180,"plainLyrics":"Exact plain"}"#),
            r#"[{"duration":180,"plainLyrics":"Search plain"},{"duration":179,"syncedLyrics":"[00:03.00]Timed"}]"#,
            2,
        );
        assert_eq!(ask(&base), Some((true, "[00:03.00]Timed".into())));
        server.join().unwrap();
        // No timed hit anywhere: the exact match's text beats a search hit.
        let (base, server) = stub(
            ("200 OK", r#"{"duration":180,"plainLyrics":"Exact plain"}"#),
            r#"[{"duration":180,"plainLyrics":"Search plain"}]"#,
            2,
        );
        assert_eq!(ask(&base), Some((false, "Exact plain".into())));
        server.join().unwrap();
    }
    #[test]
    fn lyrics_timed_online_beats_untimed_tags_and_untimed_is_retried() {
        let key = generated_query().key();
        let tag = choose(1, None, Some("From the tag".into()));
        // Nothing cached: show the tag now and ask LRCLIB.
        let (shown, asked) = plan(
            1,
            choose(1, None, Some("From the tag".into())),
            None,
            &key,
            0,
        );
        assert_eq!((shown.source, asked), ("tag", true));
        // A cached timed answer replaces the untimed tag without asking again.
        let timed = Some((key.clone(), 0, true, Some("[00:01.00]Timed".into())));
        let (shown, asked) = plan(1, tag, timed, &key, 10);
        assert_eq!((shown.source, shown.synced, asked), ("online", true, false));
        // Cached untimed text: the tag stays, asked again only after the retry delay.
        let untimed = Some((key.clone(), 0, false, Some("Online plain".into())));
        let tag = || choose(1, None, Some("From the tag".into()));
        assert!(!plan(1, tag(), untimed.clone(), &key, 10).1);
        assert!(plan(1, tag(), untimed.clone(), &key, RETRY_SECS).1);
        // No local lyrics: the cached untimed text is shown.
        let none = choose(1, None, None);
        assert_eq!(plan(1, none, untimed, &key, 10).0.source, "online");
        // A changed title asks again.
        let stale = Some(("old".into(), 0, true, Some("[00:01.00]Old".into())));
        assert!(plan(1, tag(), stale, &key, 10).1);
        // After asking: timed online wins, untimed online loses to the tag.
        assert!(prefer(1, tag(), Some((true, "[00:01.00]T".into()))).synced);
        assert_eq!(
            prefer(1, tag(), Some((false, "Plain".into()))).source,
            "tag"
        );
        assert_eq!(
            prefer(1, choose(1, None, None), Some((false, "Plain".into()))).source,
            "online"
        );
    }
    #[test]
    fn lyrics_decode_bom_utf16_and_latin1() {
        assert_eq!(decode(b"\xef\xbb\xbfcaf\xc3\xa9"), "café");
        assert_eq!(decode(&[0xff, 0xfe, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode(b"caf\xe9"), "café");
    }
    #[test]
    fn lyrics_read_sidecar_and_tags_from_generated_files() {
        use lofty::{
            config::WriteOptions,
            tag::{ItemKey, Tag, TagExt, TagType},
        };
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/lyrics-{}-{}",
            std::process::id(),
            super::super::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let track = dir.join("song.wav");
        super::super::fixtures::create_wav(&track, 0.2).unwrap();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::UnsyncLyrics, "Line one\nLine two".into());
        tag.save_to_path(&track, WriteOptions::default()).unwrap();
        let file = safe_fs::open(&dir, &track).unwrap();
        assert_eq!(
            choose(1, sidecar(&dir, &track), tagged(&file)).lines.len(),
            2
        );
        std::fs::write(dir.join("song.lrc"), "[00:01.00]Timed").unwrap();
        let got = choose(1, sidecar(&dir, &track), tagged(&file));
        assert_eq!(
            (got.source, got.synced, got.lines[0].ms),
            ("file", true, 1000)
        );
    }
}
