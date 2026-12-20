//! Makes the file a device gets: a copy or a conversion by the bundled mpv, in a staging folder.
use super::{select::Encoding, select::Wanted, *};
use crate::library::{artwork, query, tagwrite, Library};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, ItemKey, Tag, TagExt},
};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// Edge of the covers put in files: sharp on a phone, at about 100 KB.
const COVER: u32 = 768;
/// Far more than any track needs; a stuck mpv must not hold up the sync for good.
const TIMEOUT: Duration = Duration::from_secs(30 * 60);
const VOLUME: [ItemKey; 4] = [
    ItemKey::ReplayGainTrackGain,
    ItemKey::ReplayGainTrackPeak,
    ItemKey::ReplayGainAlbumGain,
    ItemKey::ReplayGainAlbumPeak,
];

/// Makes one track's file in `folder`. Once `halted` says so, a conversion ends early with an error.
pub fn make(
    lib: &Library,
    mpv: &Path,
    w: &Wanted,
    folder: &Path,
    halted: &dyn Fn() -> bool,
) -> Result<PathBuf> {
    let source = query::playback_file(lib, w.id)?;
    let out = folder.join(format!("{}.{}", w.id, w.extension));
    let cover = match &w.art {
        Some(key) => artwork::variant(&lib.art_dir, key, COVER).unwrap_or(None),
        None => None,
    };
    let Some(encoding) = w.encoding else {
        std::fs::copy(&source.path, &out).map_err(err)?;
        // A read-only original must not make its copy impossible to tag or clean up.
        let mut access = std::fs::metadata(&out).map_err(err)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // Windows only: no world-writable mode.
        access.set_readonly(false);
        std::fs::set_permissions(&out, access).map_err(err)?;
        // Not every format can hold them; the music matters more than its labels.
        let _ = tagwrite::edit_copy(&*lib.connect()?, w.id, &out);
        let _ = cover.map(|bytes| add_cover(&out, bytes));
        return Ok(out);
    };
    encode(mpv, &source.path, source.cue, encoding, &out, halted)?;
    if w.lossless {
        let expected = source.cue.map_or(w.duration, |(_, length)| length);
        let made = lofty::read_from_path(&out)
            .map_err(err)?
            .properties()
            .duration();
        if made.as_secs_f64() + 2. < expected * 0.98 {
            return Err("Only part of the track could be converted".into());
        }
    }
    let volume = if w.cue {
        Vec::new() // The image's values are not this track's.
    } else {
        volume(&source.path)
    };
    tag(&out, w, volume, cover)?;
    Ok(out)
}

fn encode(
    mpv: &Path,
    input: &Path,
    cue: Option<(f64, f64)>,
    e: Encoding,
    out: &Path,
    halted: &dyn Fn() -> bool,
) -> Result<()> {
    let (container, codec) = match e.format {
        Format::Opus => ("opus", "libopus"),
        Format::Vorbis => ("ogg", "libvorbis"),
        Format::Mp3 => ("mp3", "libmp3lame"),
        Format::Aac => ("ipod", "aac"),
        Format::Original => ("flac", "flac"),
    };
    let mut command = Command::new(mpv);
    command.args([
        "--no-config",
        "--load-scripts=no",
        "--media-controls=no",
        "--no-terminal",
        "--input-terminal=no",
        "--video=no",
        "--ytdl=no",
        "--access-references=no",
        "--demuxer-lavf-o=protocol_whitelist=file",
        "--replaygain=no",
        // Tags come from the library afterwards.
        "--ocopy-metadata=no",
        &format!("--audio-samplerate={}", e.rate),
        &format!(
            "--audio-channels={}",
            if e.mono { "mono" } else { "stereo" }
        ),
        &format!("--of={container}"),
        &format!("--oac={codec}"),
    ]);
    if e.format != Format::Original {
        command.arg(format!("--oacopts=b={}k", e.kbps));
    }
    if let Some((start, length)) = cue {
        command.args([
            format!("--start={start:.3}"),
            format!("--length={length:.3}"),
        ]);
    }
    let mut output = std::ffi::OsString::from("--o=");
    output.push(out);
    let mut child = command
        .arg(output)
        .arg("--")
        .arg(input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS
        .creation_flags(0x08000000 | 0x40)
        .spawn()
        .map_err(err)?;
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Err(e) => break Err(err(e)),
            Ok(None) if halted() => break Err("Stopped".into()),
            Ok(None) if began.elapsed() > TIMEOUT => break Err("Converting took too long".into()),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if !status?.success() || !std::fs::metadata(out).is_ok_and(|m| m.len() > 0) {
        return Err("The track could not be converted".into());
    }
    Ok(())
}

/// The volume levels in the original's tags, for players that even them out.
fn volume(path: &Path) -> Vec<(ItemKey, String)> {
    let Ok(file) = lofty::read_from_path(path) else {
        return Vec::new();
    };
    VOLUME
        .into_iter()
        .filter_map(|key| {
            let value = file.tags().iter().find_map(|t| t.get_string(key))?;
            Some((key, value.to_owned()))
        })
        .collect()
}

fn picture(bytes: Vec<u8>) -> Picture {
    Picture::unchecked(bytes)
        .pic_type(PictureType::CoverFront)
        .mime_type(MimeType::Jpeg)
        .build()
}

fn tag(
    path: &Path,
    w: &Wanted,
    volume: Vec<(ItemKey, String)>,
    cover: Option<Vec<u8>>,
) -> Result<()> {
    let t = &w.tags;
    let mut tag = Tag::new(lofty::read_from_path(path).map_err(err)?.primary_tag_type());
    tag.set_title(t.title.clone());
    tag.set_artist(t.artist.clone());
    tag.set_album(t.album.clone());
    for (key, value) in [
        (ItemKey::AlbumArtist, &t.album_artist),
        (ItemKey::Genre, &t.genre),
    ] {
        if !value.is_empty() {
            tag.insert_text(key, value.clone());
        }
    }
    if let Some(year) = t.year.filter(|y| *y > 0) {
        tag.insert_text(ItemKey::RecordingDate, format!("{year:04}"));
    }
    if t.track > 0 {
        tag.set_track(t.track);
    }
    if t.disc > 0 {
        tag.set_disk(t.disc);
    }
    for (key, value) in volume {
        tag.insert_text(key, value);
    }
    if let Some(bytes) = cover {
        tag.push_picture(picture(bytes));
    }
    tag.save_to_path(path, WriteOptions::default()).map_err(err)
}

/// Gives a copied file the library's cover when it has none of its own.
fn add_cover(path: &Path, bytes: Vec<u8>) -> Result<()> {
    let mut file = lofty::read_from_path(path).map_err(err)?;
    if file.tags().iter().any(|t| t.picture_count() > 0) {
        return Ok(());
    }
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(file.primary_tag_type()));
    }
    let tag = file.primary_tag_mut().ok_or("This format has no tags")?;
    tag.push_picture(picture(bytes));
    tag.save_to_path(path, WriteOptions::default()).map_err(err)
}
