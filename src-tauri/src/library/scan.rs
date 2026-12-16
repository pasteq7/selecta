use super::*;
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey},
};
use rusqlite::OptionalExtension;
use std::{fs, os::windows::fs::MetadataExt, time::SystemTime};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub const FORMATS: &[&str] = &[
    "mp3", "flac", "m4a", "mp4", "aac", "ogg", "oga", "opus", "wav", "ape", "aif", "aiff", "wv",
    "mpc", "spx", "dsf", "dff",
];
fn stamp(time: std::io::Result<SystemTime>) -> String {
    time.ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().to_string())
        .unwrap_or_default()
}
fn relative(root: &Path, path: &Path) -> Result<String> {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .map_err(err)
}
pub(super) use super::naming::{album_title, edition_folder, folder_disc_number, numbered_name};
use super::naming::{disc_number, vinyl_name};
/// Bump when metadata parsing changes so already-indexed files are re-read once.
const PARSE_VERSION: i64 = 7;
/// id, size, mtime, created, art_key, file_identity, parse_version, cue_stamp of an indexed file.
type KnownTrack = (
    i64,
    i64,
    String,
    String,
    Option<String>,
    String,
    i64,
    String,
);
#[derive(Clone)]
struct Metadata {
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    genre: String,
    year: Option<u32>,
    track: u32,
    disc: u32,
    duration: f64,
    status: String,
    art_key: Option<String>,
    art_origin: &'static str,
    edition: String,
    sample_rate: u32,
    bit_depth: u32,
    bitrate: u32,
    channels: u32,
    composer: String,
    conductor: String,
    performer: String,
    work: String,
    movement: String,
    movement_number: u32,
    movement_total: u32,
    /// A CUE sheet embedded in the tags (FLAC, APE, WavPack `CUESHEET`); taken out before the
    /// metadata is copied per track.
    cuesheet: Option<String>,
}
/// CUE sheets of one folder, keyed by the lower-cased file name of the audio image each splits.
struct CueFile {
    sheet: cue::Sheet,
    /// Size and time of the sheet itself, so editing it re-splits the image.
    stamp: String,
}
fn name_key(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
fn ext_key(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
/// Rip logs of one folder: a stamp of their names, sizes and times, and their summaries.
/// The stamp is '' when there are none, so unchanged folders are not re-read.
fn folder_rip_logs(
    root: &Path,
    entries: &[std::io::Result<fs::DirEntry>],
    known: &str,
) -> Option<(String, Vec<riplog::RipLog>)> {
    let mut logs: Vec<(PathBuf, fs::Metadata)> = entries
        .iter()
        .flatten()
        .map(|e| e.path())
        .filter(|p| ext_key(p) == "log")
        .filter_map(|p| fs::symlink_metadata(&p).ok().map(|m| (p, m)))
        .filter(|(_, m)| {
            m.is_file()
                && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && m.len() <= riplog::MAX_BYTES
        })
        .collect();
    logs.sort_by(|a, b| a.0.cmp(&b.0));
    logs.truncate(16);
    // The parser version leads the stamp so a parser change re-reads unchanged logs; a folder
    // without logs keeps the empty stamp.
    let stamp = logs
        .iter()
        .map(|(p, m)| format!("{}:{}:{}", name_key(p), m.len(), stamp(m.modified())))
        .fold(String::new(), |acc, s| {
            if acc.is_empty() {
                format!("v{}|{s}", riplog::PARSER_VERSION)
            } else {
                format!("{acc}|{s}")
            }
        });
    if stamp == known {
        return None;
    }
    let mut out = Vec::new();
    for (path, _) in logs {
        let Ok(file) = safe_fs::open(root, &path) else {
            continue;
        };
        let mut bytes = Vec::new();
        if std::io::Read::read_to_end(
            &mut std::io::Read::take(file, riplog::MAX_BYTES + 1),
            &mut bytes,
        )
        .is_err()
        {
            continue;
        }
        let name = text(&path.file_name().unwrap_or_default().to_string_lossy());
        out.extend(riplog::parse(&name, &bytes));
    }
    Some((stamp, out))
}
fn folder_cues(
    root: &Path,
    entries: &[std::io::Result<fs::DirEntry>],
) -> std::collections::HashMap<String, CueFile> {
    let mut audio = std::collections::BTreeSet::new();
    let mut sheets = Vec::new();
    for path in entries.iter().flatten().map(|e| e.path()) {
        let ext = ext_key(&path);
        if FORMATS.contains(&ext.as_str()) {
            audio.insert(name_key(&path));
        } else if ext == "cue" {
            sheets.push(path);
        }
    }
    sheets.sort();
    let mut out = std::collections::HashMap::new();
    for path in sheets {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || meta.len() > cue::MAX_BYTES
        {
            continue;
        }
        let Ok(file) = safe_fs::open(root, &path) else {
            continue;
        };
        let mut bytes = Vec::new();
        if std::io::Read::read_to_end(
            &mut std::io::Read::take(file, cue::MAX_BYTES + 1),
            &mut bytes,
        )
        .is_err()
        {
            continue;
        }
        let Ok(sheets) = cue::parse(&bytes) else {
            continue;
        };
        let alone = sheets.len() == 1;
        // The version prefix re-splits every image when the splitting rules change.
        let stamp = format!("{CUE_RULES}:{}:{}", meta.len(), stamp(meta.modified()));
        for sheet in sheets {
            // The name inside the sheet is often stale (a .wav that became .flac): try the
            // same name with another extension, then (for a one-file sheet) the audio file
            // that shares the sheet's own name.
            let named = name_key(Path::new(&sheet.file));
            let stem_of = |p: &str| {
                Path::new(p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
            };
            let same_stem = |stem: Option<String>| {
                audio
                    .iter()
                    .find(|a| stem.is_some() && stem_of(a) == stem)
                    .cloned()
            };
            let target = if audio.contains(&named) {
                Some(named.clone())
            } else {
                same_stem(stem_of(&named)).or_else(|| {
                    alone
                        .then(|| same_stem(stem_of(&name_key(&path))))
                        .flatten()
                })
            };
            if let Some(target) = target {
                out.entry(target).or_insert(CueFile {
                    sheet,
                    stamp: stamp.clone(),
                });
            }
        }
    }
    out
}
/// Identity and modified time of a folder in the walk, read through one short-lived handle
/// opened as `reliability` opens folders (the link itself, never its target). The walk has
/// just checked the whole path for junctions with `reject_reparse`.
fn open_folder(path: &Path) -> Result<(String, SystemTime)> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("Not a plain folder".into());
    }
    Ok((reliability::identity(&file)?, meta.modified().map_err(err)?))
}
/// Version of the CUE splitting rules, stored in each split row's `cue_stamp`.
const CUE_RULES: &str = "c2";
/// The `cue_stamp` of a file split by its own embedded sheet: it changes with the file.
fn embedded_stamp(size: i64, mtime: &str) -> String {
    format!("e2:{size}:{mtime}")
}
/// The sheet embedded in an audio file's tags, when it splits that one file.
fn embedded_sheet(text: &str) -> Option<cue::Sheet> {
    let mut sheets = cue::parse(text.as_bytes()).ok()?;
    (sheets.len() == 1).then(|| sheets.remove(0))
}
/// Row key of the n-th track of a CUE image: the file's key plus a separator and the number.
fn cue_key(file_key: &str, n: usize) -> String {
    format!("{file_key}\u{1f}{n}")
}
struct Variant {
    key: String,
    index: i64,
    start: f64,
    end: f64,
    meta: Metadata,
}
/// One row per CUE track, filled from the sheet and falling back to the image's own tags.
fn cue_variants(sheet: &cue::Sheet, file_key: &str, m: &Metadata) -> Vec<Variant> {
    let pick = |a: &str, b: &str| {
        if a.is_empty() {
            b.to_owned()
        } else {
            a.to_owned()
        }
    };
    let mut variants: Vec<Variant> = sheet
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let end = sheet
                .tracks
                .get(i + 1)
                .map_or(m.duration, |next| next.start);
            let mut v = m.clone();
            v.title = if t.title.is_empty() {
                format!("Track {:02}", t.number)
            } else {
                t.title.clone()
            };
            v.artist = pick(&t.performer, &pick(&sheet.performer, &m.artist));
            v.album = pick(&sheet.title, &m.album);
            v.album_artist = pick(&sheet.performer, &m.album_artist);
            // The file's own genre tag wins (tag edits write to the file, not the sheet).
            v.genre = if m.genre == "Unknown genre" {
                pick(&sheet.genre, &m.genre)
            } else {
                m.genre.clone()
            };
            v.year = sheet.year.or(m.year);
            v.track = t.number;
            v.duration = end - t.start;
            v.status = if !sheet.title.is_empty() && v.artist != "Unknown artist" {
                "tagged"
            } else {
                "partial"
            }
            .into();
            Variant {
                key: cue_key(file_key, i + 1),
                index: i as i64 + 1,
                start: t.start,
                end,
                meta: v,
            }
        })
        .collect();
    // The hidden track comes last in the index so adding one never renumbers the others;
    // track number 0 sorts it first.
    if let (Some(length), Some(first)) = (sheet.hidden, variants.first()) {
        let mut v = first.meta.clone();
        v.title = "Hidden track".into();
        v.artist = pick(&sheet.performer, &m.artist);
        v.track = 0;
        v.duration = length;
        let index = sheet.tracks.len() + 1;
        variants.push(Variant {
            key: cue_key(file_key, index),
            index: index as i64,
            start: 0.,
            end: length,
            meta: v,
        });
    }
    variants
}
/// Copies tag fields and the best embedded cover from `tagged` into `m`; true when the title
/// came from the tag.
fn apply_tags(lib: &Library, tagged: &lofty::file::TaggedFile, m: &mut Metadata) -> bool {
    let mut title_tagged = false;
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        let value =
            |s: Option<std::borrow::Cow<'_, str>>| s.map(|s| text(&s)).filter(|s| !s.is_empty());
        let title = value(tag.title());
        let artist = value(tag.artist());
        let album = value(tag.album());
        let genre = value(tag.genre());
        let complete = title.is_some() && artist.is_some() && album.is_some();
        if let Some(v) = title {
            m.title = v;
            title_tagged = true;
        }
        if let Some(v) = artist {
            m.artist = v;
        }
        if let Some(v) = album {
            m.album = v;
        }
        if let Some(v) = genre {
            m.genre = v;
        }
        m.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .map(text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m.artist.clone());
        m.year = tag.date().map(|d| u32::from(d.year)).filter(|y| *y <= 9999);
        m.track = tag.track().unwrap_or(0);
        m.disc = tag.disk().filter(|n| *n > 0).unwrap_or(m.disc);
        m.edition = tag
            .get_string(ItemKey::CatalogNumber)
            .map(text)
            .unwrap_or_default();
        let item = |key: ItemKey| tag.get_string(key).map(text).unwrap_or_default();
        m.composer = item(ItemKey::Composer);
        m.conductor = item(ItemKey::Conductor);
        m.performer = performers(tag);
        m.work = item(ItemKey::Work);
        m.movement = item(ItemKey::Movement);
        m.movement_number = movement_part(tag, ItemKey::MovementNumber, 0).unwrap_or(0);
        // ID3 MVIN carries "number/total" under both keys; Vorbis and MP4 keep the total apart.
        m.movement_total = movement_part(tag, ItemKey::MovementTotal, 1)
            .or_else(|| movement_part(tag, ItemKey::MovementNumber, 1))
            .or_else(|| {
                (tag.get_string(ItemKey::MovementTotal) != tag.get_string(ItemKey::MovementNumber))
                    .then(|| movement_part(tag, ItemKey::MovementTotal, 0))
                    .flatten()
            })
            .unwrap_or(0);
        m.status = if complete { "tagged" } else { "partial" }.into();
        let fronts = tagged.tags().iter().any(|tag| {
            tag.pictures()
                .iter()
                .any(|p| p.pic_type() == lofty::picture::PictureType::CoverFront)
        });
        let mut pictures = tagged
            .tags()
            .iter()
            .flat_map(|tag| tag.pictures())
            .filter(|p| !fronts || p.pic_type() == lofty::picture::PictureType::CoverFront)
            .take(32)
            .filter_map(|p| artwork::source_quality(p.data()).map(|q| (q, p)))
            .collect::<Vec<_>>();
        pictures.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, picture) in pictures {
            if let Ok(Some(key)) = artwork::cache(&lib.art_dir, picture.data()) {
                if artwork::prefer_embedded(&lib.art_dir, &key, m.art_key.as_deref()) {
                    m.art_key = Some(key);
                    m.art_origin = "embedded";
                }
                break;
            }
        }
    }
    title_tagged
}
/// Distinct performer values joined with "; ". Generic tags carry them for Vorbis comments and
/// APE only; ID3 musician credits (TMCL) and MP4 have no generic performer key.
pub(super) fn performers(tag: &lofty::tag::Tag) -> String {
    let mut all: Vec<String> = Vec::new();
    for value in tag.get_strings(ItemKey::Performer).take(32).map(text) {
        if !value.is_empty() && !all.contains(&value) {
            all.push(value);
        }
    }
    all.join("; ")
}
/// Part `index` of a "number/total" movement tag, when it is 1..=999.
fn movement_part(tag: &lofty::tag::Tag, key: ItemKey, index: usize) -> Option<u32> {
    tag.get_string(key)?
        .split('/')
        .nth(index)?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=999).contains(n))
}
fn metadata(
    lib: &Library,
    root: &Path,
    path: &Path,
    folder_art: Option<String>,
) -> Result<Metadata> {
    let mut file = safe_fs::open(root, path)?;
    let fallback_title = text(&path.file_stem().unwrap_or_default().to_string_lossy());
    let album_dir = path.parent().unwrap_or(root);
    let album_folder = edition_folder(&relative(root, album_dir)?);
    let fallback_album = Path::new(&album_folder)
        .file_name()
        .map(|p| text(&p.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| text(&root.file_name().unwrap_or_default().to_string_lossy()));
    let mut m = Metadata {
        title: fallback_title,
        artist: "Unknown artist".into(),
        album: fallback_album,
        album_artist: "Unknown artist".into(),
        genre: "Unknown genre".into(),
        year: None,
        track: 0,
        disc: album_dir
            .file_name()
            .and_then(|n| disc_number(&n.to_string_lossy()))
            .unwrap_or(0),
        duration: 0.,
        status: "fallback".into(),
        art_key: folder_art,
        art_origin: "folder",
        edition: String::new(),
        sample_rate: 0,
        bit_depth: 0,
        bitrate: 0,
        channels: 0,
        composer: String::new(),
        conductor: String::new(),
        performer: String::new(),
        work: String::new(),
        movement: String::new(),
        movement_number: 0,
        movement_total: 0,
        cuesheet: None,
    };
    let mut title_tagged = false;
    if dsd::is_dsd(&ext_key(path)) {
        match dsd::probe(&mut file) {
            Ok(info) => {
                m.duration = info.duration;
                m.sample_rate = info.rate;
                m.bit_depth = 1;
                m.bitrate = info.bitrate();
                m.channels = u32::from(info.channels);
                if let Some(tagged) = info.tag.as_deref().and_then(dsd::read_tag) {
                    title_tagged = apply_tags(lib, &tagged, &mut m);
                }
            }
            Err(_) => m.status = "unreadable metadata".into(),
        }
        return Ok(finish_metadata(path, m, title_tagged));
    }
    let strict_read = lofty::probe::Probe::new(&mut file)
        .guess_file_type()
        .map_err(err)
        .and_then(|p| p.read().map_err(err));
    // Some taggers write malformed frames (e.g. a TYER holding "2014\02014"); retry
    // leniently so one bad frame doesn't drop the whole file to filename fallbacks.
    let read = match strict_read {
        Ok(tagged) => Ok(tagged),
        Err(first) => std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0))
            .map_err(err)
            .and_then(|_| {
                lofty::probe::Probe::new(&mut file)
                    .options(
                        lofty::config::ParseOptions::new()
                            .parsing_mode(lofty::config::ParsingMode::Relaxed),
                    )
                    .guess_file_type()
                    .map_err(err)
                    .and_then(|p| p.read().map_err(err))
            })
            .map_err(|_| first),
    };
    // The content sniff can be fooled: stray bytes between an MP3's ID3 tag and its first
    // frame may look like an AAC (ADTS) header. Read as the extension's type before giving up.
    let read = match (
        read,
        lofty::file::FileType::from_ext(path.extension().unwrap_or_default()),
    ) {
        (Err(first), Some(kind)) => std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0))
            .map_err(err)
            .and_then(|_| {
                lofty::probe::Probe::new(&mut file)
                    .options(
                        lofty::config::ParseOptions::new()
                            .parsing_mode(lofty::config::ParsingMode::Relaxed),
                    )
                    .set_file_type(kind)
                    .read()
                    .map_err(err)
            })
            .map_err(|_| first),
        (read, _) => read,
    };
    match read {
        Ok(tagged) => {
            let props = tagged.properties();
            m.duration = props.duration().as_secs_f64();
            m.sample_rate = props.sample_rate().unwrap_or(0);
            m.bit_depth = u32::from(props.bit_depth().unwrap_or(0));
            m.bitrate = props.audio_bitrate().unwrap_or(0);
            m.channels = u32::from(props.channels().unwrap_or(0));
            title_tagged = apply_tags(lib, &tagged, &mut m);
            m.cuesheet = embedded_cuesheet(&mut file, tagged.file_type());
        }
        Err(_) => m.status = "unreadable metadata".into(),
    }
    Ok(finish_metadata(path, m, title_tagged))
}
/// The `CUESHEET` text of a FLAC (Vorbis comment), APE or WavPack (APE tag) file. The generic
/// tag view drops keys it has no name for, so the format's own tag is read again (tags only).
fn embedded_cuesheet(file: &mut fs::File, kind: lofty::file::FileType) -> Option<String> {
    use lofty::{config::ParseOptions, file::AudioFile, file::FileType};
    use std::io::{Seek, SeekFrom};
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    file.seek(SeekFrom::Start(0)).ok()?;
    let from_ape = |tag: Option<&lofty::ape::ApeTag>| {
        tag?.get("CUESHEET")
            .and_then(|i| i.value().text())
            .map(str::to_owned)
    };
    let text = match kind {
        FileType::Flac => lofty::flac::FlacFile::read_from(file, options)
            .ok()?
            .vorbis_comments()?
            .get("CUESHEET")
            .map(str::to_owned),
        FileType::Ape => from_ape(lofty::ape::ApeFile::read_from(file, options).ok()?.ape()),
        FileType::WavPack => from_ape(
            lofty::wavpack::WavPackFile::read_from(file, options)
                .ok()?
                .ape(),
        ),
        _ => None,
    }?;
    (!text.trim().is_empty() && text.len() as u64 <= cue::MAX_BYTES).then_some(text)
}
/// File-name track numbers and titles where the tags had none.
fn finish_metadata(path: &Path, mut m: Metadata, title_tagged: bool) -> Metadata {
    if m.track == 0 || !title_tagged {
        let stem = text(&path.file_stem().unwrap_or_default().to_string_lossy());
        let named = numbered_name(&stem)
            .map(|(d, t, title)| (d.unwrap_or(0), t, title))
            .or_else(|| vinyl_name(&stem));
        if let Some((disc, track, title)) = named {
            if m.track == 0 {
                m.track = track;
                if m.disc == 0 {
                    m.disc = disc;
                }
            }
            if !title_tagged {
                m.title = title.to_string();
            }
        }
    }
    if m.art_key.is_none() {
        m.art_origin = "none";
    }
    m
}

/// A scan walks and parses for a long time, so it commits in short batches instead of
/// holding SQLite's single writer for the whole walk. Rows carry the scan generation and
/// nothing is pruned until the final transaction, so committed batches are always safe
/// to keep. When another connection waited during the batch, the scan pauses for longer
/// than SQLite's longest busy-retry sleep (100 ms) so that settings/likes write gets the
/// lock before the scan re-acquires it; uncontended batches continue without pausing.
///
/// While the scan runs, newly indexed tracks are also published to the collection: the
/// revision is bumped and the album/artist/folder groups rebuilt so the open view fills in
/// progressively. The rebuild is whole-table, so it is throttled to at most ~10% of scan time.
struct Writer {
    locked_since: std::time::Instant,
    published: std::time::Instant,
    publish_cost: std::time::Duration,
    rows: u64,
    waits: u64,
}
impl Writer {
    fn new() -> Self {
        Self {
            locked_since: std::time::Instant::now(),
            published: std::time::Instant::now(),
            publish_cost: std::time::Duration::ZERO,
            rows: 0,
            waits: crate::sqlite::waits(),
        }
    }
}
/// Longer than SQLite's longest busy-retry sleep, so a waiting writer gets the lock.
const YIELD: std::time::Duration = std::time::Duration::from_millis(120);
fn release_writer(db: &Connection, w: &mut Writer) -> Result<()> {
    const BATCH: std::time::Duration = std::time::Duration::from_millis(500);
    const PUBLISH: std::time::Duration = std::time::Duration::from_secs(3);
    if w.locked_since.elapsed() < BATCH {
        return Ok(());
    }
    // The rebuild holds the single writer throughout, and other writes (starting playback,
    // likes) give up after 3 s. Once a rebuild is slow, stop publishing mid-scan so the
    // lock is never held anywhere near that; the final rebuild still publishes everything.
    const MAX_COST: std::time::Duration = std::time::Duration::from_millis(600);
    if w.rows > 0
        && w.publish_cost <= MAX_COST
        && w.published.elapsed() > PUBLISH.max(w.publish_cost * 9)
    {
        let started = std::time::Instant::now();
        db.execute(
            "UPDATE library_meta SET value=value+1 WHERE key='revision'",
            [],
        )
        .map_err(err)?;
        groups::rebuild(db)?;
        w.publish_cost = started.elapsed();
        w.published = std::time::Instant::now();
        w.rows = 0;
    }
    db.execute_batch("COMMIT").map_err(err)?;
    let waits = crate::sqlite::waits();
    if waits != w.waits {
        std::thread::sleep(YIELD);
    }
    db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
    // Count from after re-acquiring, so the scan's own wait (if any) is not mistaken for others'.
    w.waits = crate::sqlite::waits();
    w.locked_since = std::time::Instant::now();
    Ok(())
}

/// The outcome of one root's walk.
struct Walked {
    generation: String,
    complete: bool,
    /// Whether the walk wrote anything the collection shows: a parsed or moved track, a row
    /// restored or given another cover, a folder added, restored, renamed or re-covered, or
    /// changed rip logs. Rows only marked seen do not count.
    changed: bool,
}

struct ScanGuard<'a>(&'a std::sync::atomic::AtomicU64);
impl<'a> ScanGuard<'a> {
    fn new(counter: &'a std::sync::atomic::AtomicU64) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}
impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Library {
    pub fn scan(&self, only_root: Option<i64>) -> Result<()> {
        let _scanning = ScanGuard::new(&self.scanning);
        self.sync_paths()?;
        let roots = self.roots()?;
        if let Some(id) = only_root {
            if !roots.iter().any(|r| r.id == id) {
                return Err("Unknown library root".into());
            }
        }
        for root in roots
            .into_iter()
            .filter(|r| only_root.is_none_or(|id| r.id == id))
        {
            self.cancelled()?;
            self.update(|j| j.phase = format!("Scanning {}", root.label));
            self.scan_root(root.id, None, None)?;
        }
        Ok(())
    }
    /// Published imports are additions. Index only their paths and ancestors;
    /// a full-root prune would incorrectly remove unvisited existing albums.
    pub fn refresh_import(
        &self,
        root_id: i64,
        published: &[PathBuf],
        cancel: &AtomicBool,
    ) -> Result<()> {
        if published.is_empty() {
            return Err("No published import paths to refresh".into());
        }
        let _scanning = ScanGuard::new(&self.scanning);
        self.scan_root(root_id, Some(published), Some(cancel))
    }
    fn scan_root(
        &self,
        root_id: i64,
        published: Option<&[PathBuf]>,
        cancel: Option<&AtomicBool>,
    ) -> Result<()> {
        let db = self.connect()?;
        let path: PathBuf = db
            .query_row("SELECT path FROM roots WHERE id=?1", [root_id], |r| {
                r.get::<_, String>(0)
            })
            .map(PathBuf::from)
            .map_err(err)?;
        let root = match safe_fs::validate_root(&path, &self.profile) {
            Ok(p) => p,
            Err(e) => {
                db.execute(
                    "UPDATE roots SET status='offline',error=?1 WHERE id=?2",
                    params![e.message(), root_id],
                )
                .map_err(err)?;
                self.update(|j| {
                    if j.errors.len() < 25 {
                        j.errors.push(format!(
                            "{}: unavailable; existing entries retained",
                            display_path(&path)
                        ));
                    }
                });
                return Ok(());
            }
        };
        let identity = self.remember_directory(root_id, 0, &root)?;
        if let Some(paths) = published {
            for path in paths {
                crate::profile::reject_reparse(path)?;
                if !path.starts_with(&root) || path == &root || !path.exists() {
                    return Err("Published import path is unavailable or outside its root".into());
                }
            }
        }
        db.execute(
            "UPDATE roots SET file_identity=? WHERE id=?",
            params![identity, root_id],
        )
        .map_err(err)?;
        // Only a root whose last scan finished can skip rebuilding the collection summaries:
        // after a crash, cancel or partial walk, rows committed in batches may not be in them.
        let finished: bool = db
            .query_row(
                "SELECT status='online' FROM roots WHERE id=?1",
                [root_id],
                |r| r.get(0),
            )
            .map_err(err)?;
        db.execute(
            "UPDATE roots SET status='scanning',error=NULL WHERE id=?1",
            [root_id],
        )
        .map_err(err)?;
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        let result = self.walk(&db, root_id, &root, published, cancel);
        match result {
            Ok(Walked {
                generation,
                complete,
                changed,
            }) => {
                if self.cancel.load(Ordering::Relaxed)
                    || cancel.is_some_and(|c| c.load(Ordering::Relaxed))
                {
                    db.execute_batch("ROLLBACK").map_err(err)?;
                    db.execute("UPDATE roots SET status='cancelled',error='Cancelled; existing entries retained' WHERE id=?1",[root_id]).map_err(err)?;
                    return Err("Cancelled; existing entries retained".into());
                }
                let mut changed = changed || !finished;
                if complete && published.is_none() {
                    let removed=db.execute("UPDATE library_tracks SET removed=1 WHERE root_id=?1 AND seen<>?2 AND removed=0",params![root_id,generation]).map_err(err)?;
                    let folders = db
                        .execute(
                            "UPDATE folders SET removed=1 WHERE root_id=?1 AND seen<>?2 AND removed=0",
                            params![root_id, generation],
                        )
                        .map_err(err)?;
                    changed |= removed > 0 || folders > 0;
                    self.update(|j| j.removed += removed as u64);
                }
                db.execute(
                    "UPDATE roots SET status=?1,error=?2,last_scan=?3 WHERE id=?4",
                    params![
                        if complete { "online" } else { "partial" },
                        if complete {
                            None
                        } else {
                            Some("Incomplete walk; unseen entries retained")
                        },
                        now(),
                        root_id
                    ],
                )
                .map_err(err)?;
                // A rescan that changed nothing leaves the collection, its summaries and the
                // planner statistics as they were, unless the summaries were already behind.
                let current: bool = db
                    .query_row(
                        "SELECT (SELECT value FROM library_meta WHERE key='summary_revision')=(SELECT value FROM library_meta WHERE key='revision')",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                if changed || !current {
                    db.execute(
                        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
                        [],
                    )
                    .map_err(err)?;
                    groups::rebuild(&db)?;
                }
                db.execute_batch("COMMIT").map_err(err)?;
                if changed {
                    db.execute_batch("ANALYZE library_tracks; ANALYZE folders;")
                        .map_err(err)?;
                }
                Ok(())
            }
            Err(e) => {
                let _ = db.execute_batch("ROLLBACK");
                let _ = db.execute(
                    "UPDATE roots SET status=?1,error=?2 WHERE id=?3",
                    params![
                        if self.cancel.load(Ordering::Relaxed) {
                            "cancelled"
                        } else {
                            "partial"
                        },
                        e,
                        root_id
                    ],
                );
                Err(e)
            }
        }
    }
    fn walk(
        &self,
        db: &Connection,
        root_id: i64,
        root: &Path,
        published: Option<&[PathBuf]>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Walked> {
        let generation = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_string();
        let mut stack = vec![root.to_owned()];
        let mut complete = true;
        // Whether this walk wrote anything the collection shows (see `Walked::changed`).
        let mut changed = false;
        let start = std::time::Instant::now();
        let mut writer = Writer::new();
        // Cached covers known to carry the quality marker, and cached covers' sizes: an
        // unchanged track's cover is checked against these instead of the disk each time.
        let mut marked: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut qualities: std::collections::HashMap<String, (u32, u64)> =
            std::collections::HashMap::new();
        while let Some(dir) = stack.pop() {
            self.cancelled()?;
            release_writer(db, &mut writer)?;
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err("Import refresh cancelled; published files retained".into());
            }
            if crate::profile::reject_reparse(&dir).is_err() {
                self.update(|j| j.skipped += 1);
                continue;
            }
            // Read before the listing, so a change made while the folder is indexed still
            // shows as a changed time to the folder polling.
            let (directory_identity, directory_stamp) = match open_folder(&dir) {
                Ok(found) => found,
                Err(e) => {
                    complete = false;
                    self.update(|j| {
                        if j.errors.len() < 25 {
                            j.errors
                                .push(format!("Cannot read folder {}: {e}", display_path(&dir)));
                        }
                    });
                    continue;
                }
            };
            let rel = relative(root, &dir)?;
            if rel.split('/').count() > 64 {
                complete = false;
                self.update(|j| {
                    j.skipped += 1;
                    if j.errors.len() < 25 {
                        j.errors.push(
                            "Directory nesting exceeds 64 levels; unseen entries retained".into(),
                        );
                    }
                });
                continue;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) => {
                    complete = false;
                    self.update(|j| {
                        if j.errors.len() < 25 {
                            j.errors
                                .push(format!("Cannot read folder {}: {e}", display_path(&dir)));
                        }
                    });
                    continue;
                }
            };
            // One listing serves the cover lookup, CUE sheets, rip logs and the files below.
            let entries: Vec<_> = entries.collect();
            let listing = artwork::Listing::new(&entries);
            let key = path_key(&rel);
            let old: Option<(Option<String>, Option<String>, String, bool)> = db
                .query_row(
                    "SELECT art_key,art_stamp,relative,removed FROM folders WHERE root_id=?1 AND path_key=?2",
                    params![root_id, key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(err)?;
            // What the folders view shows of this folder: whether it is listed, its path and
            // its cover. A new, restored, renamed or re-covered folder changes the collection.
            let shown = old
                .as_ref()
                .map(|(key, _, relative, removed)| (key.clone(), relative.clone(), *removed));
            let (old_key, old_stamp) = old.map(|(k, s, _, _)| (k, s)).unwrap_or_default();
            let (art, art_stamp) = artwork::folder_listed(
                root,
                &dir,
                &self.art_dir,
                old_key,
                old_stamp,
                Some(&listing),
            )
            .unwrap_or((None, "unavailable".into()));
            let (folder_id, known_rip):(i64,String)=db.query_row("INSERT INTO folders(root_id,relative,path_key,name,art_key,art_stamp,seen,file_identity) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(root_id,path_key) DO UPDATE SET relative=excluded.relative,art_key=excluded.art_key,art_stamp=excluded.art_stamp,seen=excluded.seen,removed=0,file_identity=excluded.file_identity RETURNING id,rip_stamp",params![root_id,rel,key,text(&dir.file_name().unwrap_or_default().to_string_lossy()),art,art_stamp,generation,directory_identity],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
            self.directory_stamps
                .lock()
                .map_err(|_| "Folder tracking unavailable")?
                .insert((root_id, folder_id), directory_stamp);
            changed |= shown != Some((art.clone(), rel.clone(), false));
            let edition_parent = edition_folder(&rel);
            let art = if edition_parent != rel {
                let parent=db.query_row("SELECT art_key FROM folders WHERE root_id=?1 AND path_key=?2 AND seen=?3 AND removed=0",params![root_id,path_key(&edition_parent),generation],|r|r.get::<_,Option<String>>(0)).optional().map_err(err)?.flatten();
                if art.as_ref().is_some_and(|key| {
                    artwork::prefer_embedded(&self.art_dir, key, parent.as_deref())
                }) {
                    art
                } else {
                    parent.or(art)
                }
            } else {
                art
            };
            // Tag parsing and artwork decoding dominate a scan and need no database, so new
            // or changed files in this folder are parsed on a few threads up front. The loop
            // below stays sequential for all database writes and falls back to parsing inline
            // for anything not prepared here (or changed since).
            let cues = folder_cues(root, &entries);
            if let Some((rip_stamp, logs)) = folder_rip_logs(root, &entries, &known_rip) {
                let status = logs.iter().map(|l| l.status).max().unwrap_or(riplog::NONE);
                let json = if logs.is_empty() {
                    String::new()
                } else {
                    serde_json::to_string(&logs).map_err(err)?
                };
                db.execute(
                    "UPDATE folders SET rip_stamp=?1,rip_status=?2,rip_json=?3 WHERE id=?4",
                    params![rip_stamp, status, json, folder_id],
                )
                .map_err(err)?;
                changed = true;
            }
            let mut parsed: std::collections::HashMap<PathBuf, (u64, String, Result<Metadata>)> =
                std::collections::HashMap::new();
            // In a folder with nothing to parse, each music file is stat'ed once: the pass below
            // keeps what it read for the loop after it, moments later.
            let mut stats: std::collections::HashMap<PathBuf, fs::Metadata> =
                std::collections::HashMap::new();
            {
                let mut todo: Vec<(PathBuf, u64, String)> = Vec::new();
                for entry in entries.iter().flatten() {
                    let path = entry.path();
                    if published.is_some_and(|paths| {
                        !paths
                            .iter()
                            .any(|p| path.starts_with(p) || p.starts_with(&path))
                    }) {
                        continue;
                    }
                    let ext = path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    if !FORMATS.contains(&ext.as_str()) {
                        continue;
                    }
                    let Ok(meta) = fs::symlink_metadata(&path) else {
                        continue;
                    };
                    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !meta.is_file()
                    {
                        continue;
                    }
                    let Ok(file_relative) = relative(root, &path) else {
                        continue;
                    };
                    let (size, mtime, created) = (
                        i64::try_from(meta.len()).unwrap_or(-1),
                        stamp(meta.modified()),
                        stamp(meta.created()),
                    );
                    let cue_here = cues.get(&name_key(&path));
                    let probe = match cue_here {
                        Some(_) => cue_key(&path_key(&file_relative), 1),
                        None => path_key(&file_relative),
                    };
                    let probe_stamp = cue_here.map_or(String::new(), |c| c.stamp.clone());
                    let check = |probe: &str, probe_stamp: &str| -> Result<Option<bool>> {
                        db
                        .prepare_cached("SELECT size,mtime,created FROM library_tracks WHERE root_id=?1 AND path_key=?2 AND cue_stamp=?3")
                        .map_err(err)?
                        .query_row(params![root_id, probe, probe_stamp], |r| {
                            Ok(r.get::<_, i64>(0)? == size
                                && r.get::<_, String>(1)? == mtime
                                && r.get::<_, String>(2)? == created)
                        })
                        .optional()
                        .map_err(err)
                    };
                    let mut found = check(&probe, &probe_stamp)?;
                    // A file split by its own embedded sheet keeps its rows under CUE keys.
                    if found.is_none() && cue_here.is_none() {
                        found = check(&cue_key(&probe, 1), &embedded_stamp(size, &mtime))?;
                    }
                    let unchanged = found.unwrap_or(false);
                    if !unchanged {
                        todo.push((path.clone(), meta.len(), mtime));
                    }
                    stats.insert(path, meta);
                }
                // Parsing can take a while, and a file may change meanwhile: where anything
                // is parsed, the loop below reads every file again, as close to its write as
                // before.
                if !todo.is_empty() {
                    stats.clear();
                }
                if todo.len() > 1 {
                    // Parsing touches no database, so let other writers (metadata edits,
                    // likes) in while it runs instead of holding the lock through it.
                    db.execute_batch("COMMIT").map_err(err)?;
                    let unlocked = std::time::Instant::now();
                    let workers = std::thread::available_parallelism()
                        .map_or(2, |n| n.get())
                        .clamp(2, 8)
                        .min(todo.len());
                    let next = std::sync::atomic::AtomicUsize::new(0);
                    let out = std::sync::Mutex::new(Vec::new());
                    std::thread::scope(|s| {
                        for _ in 0..workers {
                            s.spawn(|| loop {
                                let i = next.fetch_add(1, Ordering::Relaxed);
                                let Some((path, len, mtime)) = todo.get(i) else {
                                    break;
                                };
                                let result = metadata(self, root, path, art.clone());
                                if let Ok(mut out) = out.lock() {
                                    out.push((path.clone(), (*len, mtime.clone(), result)));
                                }
                            });
                        }
                    });
                    parsed.extend(out.into_inner().unwrap_or_default());
                    // A short parse can end inside a waiting writer's retry sleep; give it the
                    // same yield as a batch commit before taking the lock back.
                    if crate::sqlite::waits() != writer.waits {
                        std::thread::sleep(YIELD.saturating_sub(unlocked.elapsed()));
                    }
                    db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
                    writer.waits = crate::sqlite::waits();
                    writer.locked_since = std::time::Instant::now();
                }
            }
            for entry in entries {
                self.cancelled()?;
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err("Import refresh cancelled; published files retained".into());
                }
                release_writer(db, &mut writer)?;
                let entry = match entry {
                    Ok(e) => e,
                    Err(_) => {
                        complete = false;
                        continue;
                    }
                };
                let path = entry.path();
                if published.is_some_and(|paths| {
                    !paths
                        .iter()
                        .any(|p| path.starts_with(p) || p.starts_with(&path))
                }) {
                    continue;
                }
                let audio = FORMATS.contains(&ext_key(&path).as_str());
                let meta = match stats.remove(&path) {
                    Some(m) => Ok(m),
                    // Anything else is only told apart (folder, link, other file): the listing's
                    // own record says that without a stat, and the walk checks each folder
                    // again when it gets there.
                    None if !audio => entry.metadata(),
                    None => fs::symlink_metadata(&path),
                };
                let meta = match meta {
                    Ok(m) => m,
                    Err(_) => {
                        complete = false;
                        continue;
                    }
                };
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    self.update(|j| j.skipped += 1);
                    continue;
                }
                if meta.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !meta.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if !FORMATS.contains(&ext.as_str()) {
                    continue;
                }
                self.update(|j| {
                    j.visited += 1;
                    j.elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
                });
                let relative = relative(root, &path)?;
                let file_key = path_key(&relative);
                let mtime = stamp(meta.modified());
                let created = stamp(meta.created());
                let file_size = i64::try_from(meta.len()).map_err(err)?;
                // Fast path for unchanged files: one lookup, one update, and no file open
                // (the stored identity is reused, so rescans are mostly directory listing).
                let cue_here = cues.get(&name_key(&path));
                let mut cue_stamp = cue_here.map_or(String::new(), |c| c.stamp.clone());
                let probe = match cue_here {
                    Some(_) => cue_key(&file_key, 1),
                    None => file_key.clone(),
                };
                let lookup = |probe: &str| -> Result<Option<KnownTrack>> {
                    db
                    .prepare_cached("SELECT id,size,mtime,created,art_key,file_identity,parse_version,cue_stamp FROM library_tracks WHERE root_id=?1 AND path_key=?2")
                    .map_err(err)?
                    .query_row(params![root_id, probe], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get::<_, Option<String>>(5)?.unwrap_or_default(), r.get(6)?, r.get(7)?))
                    })
                    .optional()
                    .map_err(err)
                };
                let mut known: Option<KnownTrack> = lookup(&probe)?;
                // A file split by its own embedded sheet: its rows sit under CUE keys and carry
                // a stamp of the file itself, so an unchanged file keeps its split.
                let mut embedded = false;
                if known.is_none() && cue_here.is_none() {
                    let expected = embedded_stamp(file_size, &mtime);
                    if let Some(k) = lookup(&cue_key(&file_key, 1))?.filter(|k| k.7 == expected) {
                        known = Some(k);
                        cue_stamp = expected;
                        embedded = true;
                    }
                }
                // Every track of a CUE image must still be indexed for the fast path.
                let cue_rows: Vec<i64> = match cue_here.is_some() || embedded {
                    true => db
                        .prepare_cached("SELECT id FROM library_tracks WHERE root_id=?1 AND relative=?2 AND cue_index>0 AND cue_stamp=?3")
                        .map_err(err)?
                        .query_map(params![root_id, relative, cue_stamp], |r| r.get(0))
                        .map_err(err)?
                        .collect::<std::result::Result<Vec<_>, _>>()
                        .map_err(err)?,
                    false => Vec::new(),
                };
                let cue_complete = match cue_here {
                    Some(c) => cue_rows.len() == c.sheet.rows(),
                    None => !embedded || !cue_rows.is_empty(),
                };
                if let Some((
                    id,
                    size,
                    old_mtime,
                    old_created,
                    previous,
                    stored_identity,
                    parsed,
                    old_cue,
                )) = &known
                {
                    if *size == file_size
                        && cue_complete
                        && *old_cue == cue_stamp
                        && *parsed == PARSE_VERSION
                        && *old_mtime == mtime
                        && *old_created == created
                        && !stored_identity.is_empty()
                        && previous.as_ref().is_none_or(|k| {
                            // Every track of an album shares its cover: check each once.
                            marked.contains(k) || {
                                let found = self.art_dir.join(format!("{k}.hq")).is_file();
                                if found {
                                    marked.insert(k.clone());
                                }
                                found
                            }
                        })
                    {
                        // `artwork::prefer_embedded`, reading each cached cover's size once, and
                        // not at all when the answer needs no sizes: with no folder cover, or the
                        // folder cover being the stored one, the stored cover always stays.
                        let keep_embedded = previous.as_ref().is_some_and(|key| {
                            if art.as_deref().is_none_or(|folder| folder == key) {
                                return true;
                            }
                            // A cover not cached yet may be cached later in this scan, so only
                            // sizes that were read are kept.
                            let mut quality = |key: &str| {
                                if let Some(q) = qualities.get(key) {
                                    return *q;
                                }
                                let q = artwork::master_quality(&self.art_dir, key);
                                if q != (0, 0) {
                                    qualities.insert(key.to_owned(), q);
                                }
                                q
                            };
                            quality(key) >= art.as_deref().map_or((0, 0), quality)
                        });
                        let row_ids = if cue_here.is_some() || embedded {
                            cue_rows.clone()
                        } else {
                            vec![*id]
                        };
                        for row in row_ids {
                            db.prepare_cached("UPDATE library_tracks SET seen=?1 WHERE id=?2")
                                .map_err(err)?
                                .execute(params![generation, row])
                                .map_err(err)?;
                            // SQLite rewrites a column's index entries whenever an UPDATE sets
                            // it, even to the same value, and `removed` and `art_key` lead many
                            // indexes: set them only on the rows where they change.
                            changed |= db.prepare_cached("UPDATE library_tracks SET seen=?1,removed=0,
                                art_key=coalesce((SELECT art_key FROM selected_artwork WHERE track_id=?3), CASE WHEN art_origin='embedded' AND ?4 THEN art_key ELSE ?2 END),
                                art_origin=CASE WHEN EXISTS(SELECT 1 FROM selected_artwork WHERE track_id=?3) THEN 'selected' WHEN art_origin='embedded' AND ?4 THEN art_origin WHEN ?2 IS NULL THEN 'none' ELSE 'folder' END
                                WHERE id=?3 AND (removed<>0
                                    OR art_key IS NOT coalesce((SELECT art_key FROM selected_artwork WHERE track_id=?3), CASE WHEN art_origin='embedded' AND ?4 THEN art_key ELSE ?2 END)
                                    OR art_origin IS NOT CASE WHEN EXISTS(SELECT 1 FROM selected_artwork WHERE track_id=?3) THEN 'selected' WHEN art_origin='embedded' AND ?4 THEN art_origin WHEN ?2 IS NULL THEN 'none' ELSE 'folder' END)")
                                .map_err(err)?
                                .execute(params![generation, art, row, keep_embedded])
                                .map_err(err)?
                                > 0;
                        }
                        self.update(|j| j.unchanged += 1);
                        continue;
                    }
                }
                let identity = reliability::identity(&safe_fs::open(root, &path)?)?;
                let prior: Option<(i64,String)> = db.query_row("SELECT id,relative FROM library_tracks WHERE root_id=?1 AND file_identity=?2 AND file_identity<>'' AND cue_index=0 AND path_key<>?3 LIMIT 1",params![root_id,identity,file_key],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
                if let Some((id, old_relative)) = prior.filter(|_| cue_here.is_none()) {
                    // Hardlinks are separate indexed paths, not moves.
                    if !root.join(&old_relative).exists() {
                        reliability::relocate_track(db, id, &relative, &rel)?;
                        changed = true;
                        db.execute(
                            "UPDATE library_tracks SET folder_id=?1 WHERE id=?2",
                            params![folder_id, id],
                        )
                        .map_err(err)?;
                    }
                }
                let prepared = parsed
                    .remove(&path)
                    .filter(|(len, time, _)| *len == meta.len() && *time == mtime)
                    .map(|(_, _, r)| r);
                let m = match prepared.unwrap_or_else(|| metadata(self, root, &path, art.clone())) {
                    Ok(m) => m,
                    Err(e) => {
                        complete = false;
                        self.update(|j| {
                            if j.errors.len() < 25 {
                                j.errors.push(format!("{}: {e}", text(&relative)));
                            }
                        });
                        continue;
                    }
                };
                let after = fs::symlink_metadata(&path).map_err(err)?;
                if after.len() != meta.len() || stamp(after.modified()) != mtime {
                    complete = false;
                    continue;
                }
                // A sheet in the file's own tags splits it when no .cue beside it does.
                let mut m = m;
                let own = m
                    .cuesheet
                    .take()
                    .filter(|_| cue_here.is_none())
                    .and_then(|t| embedded_sheet(&t));
                if own.is_some() {
                    cue_stamp = embedded_stamp(file_size, &mtime);
                }
                let sheet = cue_here.map(|c| &c.sheet).or(own.as_ref()).filter(|sheet| {
                    m.duration > 0. && sheet.tracks.last().is_some_and(|t| t.start < m.duration)
                });
                let variants = match sheet {
                    Some(sheet) => cue_variants(sheet, &file_key, &m),
                    None => vec![Variant {
                        key: file_key.clone(),
                        index: 0,
                        start: 0.,
                        end: 0.,
                        meta: m,
                    }],
                };
                for v in variants {
                    let m = &v.meta;
                    let file_key = v.key.clone();
                    let is_new: bool = !db
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM library_tracks WHERE root_id=?1 AND path_key=?2)",
                        params![root_id, file_key],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                    let album_key = serde_json::to_string(&(
                        root_id,
                        path_key(&edition_folder(&rel)),
                        fold(&m.album_artist),
                        fold(&m.album),
                        m.year,
                        fold(&m.edition),
                    ))
                    .map_err(err)?;
                    let search = search::normalize(&format!(
                        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
                        m.title,
                        m.artist,
                        m.album,
                        m.album_artist,
                        m.genre,
                        relative,
                        m.edition,
                        m.composer,
                        m.work,
                        m.movement,
                        m.conductor,
                        m.performer
                    ));
                    db.execute("INSERT INTO library_tracks(root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,year,track,disc,duration,format,metadata_status,art_key,art_origin,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen)
                VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29)
                ON CONFLICT(root_id,path_key) DO UPDATE SET folder_id=excluded.folder_id,relative=excluded.relative,folder_key=excluded.folder_key,size=excluded.size,mtime=excluded.mtime,created=excluded.created,title=excluded.title,artist=excluded.artist,album=excluded.album,album_artist=excluded.album_artist,genre=excluded.genre,year=excluded.year,track=excluded.track,disc=excluded.disc,duration=excluded.duration,format=excluded.format,metadata_status=excluded.metadata_status,art_key=excluded.art_key,art_origin=excluded.art_origin,album_key=excluded.album_key,edition=excluded.edition,title_sort=excluded.title_sort,artist_sort=excluded.artist_sort,album_sort=excluded.album_sort,genre_sort=excluded.genre_sort,search_text=excluded.search_text,seen=excluded.seen,removed=0",
                params![root_id,folder_id,relative,file_key,key,file_size,mtime,created,m.title,m.artist,m.album,m.album_artist,m.genre,m.year,m.track,m.disc,m.duration,ext,m.status,m.art_key,m.art_origin,album_key,m.edition,fold(&m.title),fold(&m.artist),fold(&m.album),fold(&m.genre),search,generation]).map_err(err)?;
                    let id: i64 = db
                        .query_row(
                            "SELECT id FROM library_tracks WHERE root_id=?1 AND path_key=?2",
                            params![root_id, file_key],
                            |r| r.get(0),
                        )
                        .map_err(err)?;
                    db.execute("UPDATE library_tracks SET file_identity=?1,parse_version=?4,sample_rate=?5,bit_depth=?6,bitrate=?7,channels=?8,cue_index=?9,cue_start=?10,cue_end=?11,cue_stamp=?12,composer=?13,composer_sort=?14,work=?15,movement=?16,movement_number=?17,movement_total=?18,conductor=?19,conductor_sort=?20,performer=?21,added_at=CASE WHEN ?3 THEN CAST(strftime('%s','now') AS INTEGER) ELSE added_at END WHERE id=?2",params![identity,id,is_new,PARSE_VERSION,m.sample_rate,m.bit_depth,m.bitrate,m.channels,v.index,v.start,v.end,if v.index>0 {cue_stamp.clone()} else {String::new()},m.composer,fold(&m.composer),m.work,m.movement,m.movement_number,m.movement_total,m.conductor,fold(&m.conductor),m.performer]).map_err(err)?;
                    if let Some(key) = db
                        .query_row(
                            "SELECT art_key FROM selected_artwork WHERE track_id=?",
                            [id],
                            |r| r.get::<_, String>(0),
                        )
                        .optional()
                        .map_err(err)?
                    {
                        db.execute(
                        "UPDATE library_tracks SET art_key=?1,art_origin='selected' WHERE id=?2",
                        params![key, id],
                    )
                    .map_err(err)?;
                    }
                    personal::capture(db, id)?;
                    if db
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM annotations WHERE track_id=?)",
                            [id],
                            |r| r.get::<_, bool>(0),
                        )
                        .map_err(err)?
                    {
                        personal::apply(db, id)?;
                    }
                    writer.rows += 1;
                    changed = true;
                    self.update(|j| j.parsed += 1);
                }
            }
        }
        Ok(Walked {
            generation,
            complete,
            changed,
        })
    }
}

pub(super) fn upgrade_artwork(lib: &Library, key: &str) -> Result<Option<String>> {
    let db = lib.connect()?;
    let mut after_folder = 0i64;
    let mut repaired = None;
    let mut unavailable = None;
    loop {
        // The same tiny embedded bytes can occur in unrelated albums. Resolve
        // each source folder separately, with one bounded row held at a time.
        let row: Option<(i64, String, String, String)> = db.query_row(
            "SELECT t.folder_id,r.path,t.relative,f.relative FROM library_tracks t JOIN roots r ON r.id=t.root_id JOIN folders f ON f.id=t.folder_id WHERE t.art_key=?1 AND t.removed=0 AND t.art_origin<>'selected' AND t.folder_id>?2 ORDER BY t.folder_id,t.id LIMIT 1",
            params![key, after_folder], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
        ).optional().map_err(err)?;
        let Some((folder_id, root, relative, folder)) = row else {
            break;
        };
        after_folder = folder_id;
        let root = Path::new(&root);
        let (folder_art, stamp) =
            artwork::folder(root, &root.join(&folder), &lib.art_dir, None, None)?;
        let mut source_folders = vec![(folder.clone(), folder_art.clone(), stamp)];
        let parent = edition_folder(&folder);
        let folder_art = if parent != folder {
            let (parent_art, stamp) =
                artwork::folder(root, &root.join(&parent), &lib.art_dir, None, None)?;
            source_folders.push((parent, parent_art.clone(), stamp));
            if folder_art.as_ref().is_some_and(|key| {
                artwork::prefer_embedded(&lib.art_dir, key, parent_art.as_deref())
            }) {
                folder_art
            } else {
                parent_art.or(folder_art)
            }
        } else {
            folder_art
        };
        let meta = match metadata(lib, root, &root.join(relative), folder_art) {
            Ok(meta) => meta,
            Err(error) => {
                unavailable = Some(error);
                continue;
            }
        };
        let Some(next) = meta.art_key else {
            continue;
        };
        // Only a strictly better source is an upgrade. An equal one (e.g. a folder cover
        // edited since the scan) would otherwise overwrite every track in the folder,
        // including ones whose own embedded cover the scan deliberately kept.
        if next == key || artwork::prefer_embedded(&lib.art_dir, key, Some(&next)) {
            continue;
        }
        // Never replace other albums merely because their cached bytes match.
        db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        db.execute("UPDATE library_tracks SET art_key=?1,art_origin=?3 WHERE art_key=?2 AND art_origin<>'selected' AND folder_id=?4", params![next,key,meta.art_origin,folder_id]).map_err(err)?;
        // Folder cache pointers describe that folder's own sidecars, not an
        // embedded or inherited winner. Keep the parent stamp/pointer current
        // too, so an unchanged rescan cannot restore its stale preview.
        for (relative, art, stamp) in source_folders {
            db.execute("UPDATE folders SET art_key=?1,art_stamp=?2 WHERE root_id=(SELECT root_id FROM folders WHERE id=?3) AND path_key=?4", params![art,stamp,folder_id,path_key(&relative)]).map_err(err)?;
            db.execute("UPDATE library_groups SET art_key=(SELECT coalesce(f.art_key,(SELECT min(t.art_key) FROM library_tracks t WHERE t.folder_id=f.id AND t.removed=0)) FROM folders f WHERE CAST(f.id AS TEXT)=library_groups.group_key) WHERE view='folders' AND group_key IN (SELECT CAST(id AS TEXT) FROM folders WHERE root_id=(SELECT root_id FROM folders WHERE id=?1) AND path_key=?2)", params![folder_id,path_key(&relative)]).map_err(err)?;
        }
        db.execute("UPDATE library_groups SET art_key=(SELECT min(t.art_key) FROM library_tracks t WHERE t.removed=0 AND t.album_key=library_groups.group_key) WHERE view='albums' AND group_key IN (SELECT album_key FROM library_tracks WHERE folder_id=?1)", [folder_id]).map_err(err)?;
        db.execute("UPDATE library_groups SET art_key=(SELECT min(t.art_key) FROM library_tracks t WHERE t.removed=0 AND t.artist_sort=library_groups.group_key AND (library_groups.root_scope=0 OR t.root_id=library_groups.root_scope)) WHERE view='artists' AND group_key IN (SELECT artist_sort FROM library_tracks WHERE folder_id=?1)", [folder_id]).map_err(err)?;
        db.execute("UPDATE library_groups SET art_key=(SELECT coalesce(f.art_key,(SELECT min(t.art_key) FROM library_tracks t WHERE t.folder_id=f.id AND t.removed=0)) FROM folders f WHERE f.id=?1) WHERE view='folders' AND group_key=CAST(?1 AS TEXT)", [folder_id]).map_err(err)?;
        db.execute(
            "UPDATE library_meta SET value=value+1 WHERE key='revision'",
            [],
        )
        .map_err(err)?;
        db.execute("UPDATE library_meta SET value=(SELECT value FROM library_meta WHERE key='revision') WHERE key='summary_revision' AND value=(SELECT value-1 FROM library_meta WHERE key='revision')", []).map_err(err)?;
        db.execute_batch("COMMIT").map_err(err)?;
        repaired = Some(next);
    }
    if let Some(error) = unavailable {
        Err(error)
    } else {
        Ok(repaired)
    }
}
