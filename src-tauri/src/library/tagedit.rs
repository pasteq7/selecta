//! Edits to the tag a file already has, leaving everything else in it alone.
//!
//! lofty's generic `Tag` only holds the fields it has a name for: saving one drops custom
//! comments, APE covers and more. So each format's own tag is edited here instead: FLAC comments
//! and ID3v2 frames as the raw entries they are, the others through lofty's type for them.
use super::*;
use lofty::{
    aac::AacFile,
    ape::{ApeFile, ApeItem, ApeTag},
    config::{ParseOptions, WriteOptions},
    file::{AudioFile, FileType, TaggedFileExt},
    id3::v2::{Frame, FrameId, Id3v2Tag, TextInformationFrame},
    iff::{aiff::AiffFile, wav::WavFile},
    mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File},
    mpeg::MpegFile,
    musepack::MpcFile,
    ogg::{tag::VorbisComments, OpusFile, SpeexFile, VorbisFile},
    probe::Probe,
    tag::{items::Timestamp, Accessor, ItemValue, Tag, TagExt, TagType},
    wavpack::WavPackFile,
    TextEncoding,
};
use personal::Edits;
use std::{fs::File, io::BufReader};

/// The body of a FLAC comment block: `KEY=value` entries, kept as bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Comments {
    pub vendor: Vec<u8>,
    pub entries: Vec<Vec<u8>>,
}
impl Comments {
    pub fn parse(mut body: &[u8]) -> Option<Self> {
        fn take<'a>(body: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
            let (head, rest) = body.split_at_checked(len)?;
            *body = rest;
            Some(head)
        }
        fn number(body: &mut &[u8]) -> Option<usize> {
            let bytes = take(body, 4)?.try_into().ok()?;
            usize::try_from(u32::from_le_bytes(bytes)).ok()
        }
        let len = number(&mut body)?;
        let vendor = take(&mut body, len)?.to_vec();
        let mut entries = Vec::new();
        for _ in 0..number(&mut body)? {
            let len = number(&mut body)?;
            entries.push(take(&mut body, len)?.to_vec());
        }
        Some(Self { vendor, entries })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut put = |bytes: &[u8]| {
            out.extend((bytes.len() as u32).to_le_bytes());
            out.extend(bytes);
        };
        put(&self.vendor);
        let vendor = 4 + self.vendor.len();
        self.entries.iter().for_each(|entry| put(entry));
        out.splice(vendor..vendor, (self.entries.len() as u32).to_le_bytes());
        out
    }
}

/// The frames of an ID3v2.3 or 2.4 tag, each kept as its bytes with their header. lofty turns
/// 2.3 into 2.4 when saving, and damages some link frames and double dates on the way.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Frames {
    version: u8,
    frames: Vec<Vec<u8>>,
}
impl Frames {
    /// None for anything unusual (2.2, unsynchronised, extended header, footer, bad sizes).
    pub fn parse(tag: &[u8]) -> Option<Self> {
        let (header, mut body) = tag.split_at_checked(10)?;
        let version = header[3];
        if !header.starts_with(b"ID3") || !(3..=4).contains(&version) || header[5] != 0 {
            return None;
        }
        let mut frames = Vec::new();
        while body.first().is_some_and(|b| *b != 0) {
            let header = body.get(..10)?;
            let name = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit();
            let sizes: [u8; 4] = header[4..8].try_into().ok()?;
            if !header[..4].iter().all(name) || version == 4 && sizes.iter().any(|b| *b > 0x7F) {
                return None;
            }
            let bits = if version == 4 { 7 } else { 8 };
            let size = sizes.iter().fold(0, |n, b| n << bits | usize::from(*b));
            let (frame, rest) = body.split_at_checked(10 + size)?;
            frames.push(frame.to_vec());
            body = rest;
        }
        // Only padding may follow: anything else means a size was misread.
        body.iter()
            .all(|b| *b == 0)
            .then_some(Self { version, frames })
    }
    /// The whole tag, followed by `padding` zeros. None when it is too large for an ID3v2 tag.
    pub fn encode(&self, padding: usize) -> Option<Vec<u8>> {
        let body = self.frames.concat();
        let size = synchsafe(body.len() + padding)?;
        let mut out = [b"ID3", &[self.version, 0, 0][..], &size, &body].concat();
        out.resize(out.len() + padding, 0);
        Some(out)
    }
    /// The first value of a text frame.
    fn text(&self, id: &str) -> Option<String> {
        let frame = self.frames.iter().find(|f| f.starts_with(id.as_bytes()))?;
        let (encoding, text) = frame[10..].split_first()?;
        Some(decode(*encoding, text))
    }
    /// Replaces every frame `ids` names with one under the first of them, where it was.
    fn set(&mut self, ids: &[&str], value: &str) -> Result<()> {
        let named = |f: &Vec<u8>| ids.iter().any(|id| f.starts_with(id.as_bytes()));
        let at = self.frames.iter().position(named);
        self.frames.retain(|f| !named(f));
        let text = if self.version == 4 {
            [&[3], value.as_bytes()].concat()
        } else if value.chars().all(|c| u32::from(c) < 256) {
            // ID3v2.3 has no UTF-8: Latin-1, or UTF-16 with a byte order mark.
            [0].into_iter()
                .chain(value.chars().map(|c| c as u8))
                .collect()
        } else {
            [1, 0xFF, 0xFE]
                .into_iter()
                .chain(value.encode_utf16().flat_map(u16::to_le_bytes))
                .collect()
        };
        let size = if self.version == 4 {
            synchsafe(text.len()).ok_or("The value is too long")?
        } else {
            (text.len() as u32).to_be_bytes()
        };
        let frame = [ids[0].as_bytes(), &size, &[0, 0], &text].concat();
        self.frames.insert(at.unwrap_or(self.frames.len()), frame);
        Ok(())
    }
    fn edit(&mut self, e: &Edits) -> Result<()> {
        for (id, new) in [
            ("TIT2", &e.title),
            ("TPE1", &e.artist),
            ("TALB", &e.album),
            ("TPE2", &e.album_artist),
            ("TCON", &e.genre),
        ] {
            if let Some(new) = new {
                self.set(&[id], new)?;
            }
        }
        if e.album_artist.is_some() {
            // Custom frames some programs write it to as well.
            self.frames.retain(|f| {
                let name = f.starts_with(b"TXXX").then(|| f[10..].split_first());
                !name.flatten().is_some_and(|(encoding, text)| {
                    let name = decode(*encoding, text).to_uppercase();
                    name == "ALBUMARTIST" || name == "ALBUM ARTIST"
                })
            });
        }
        if let Some(year) = e.year {
            if self.version == 4 {
                let date = self.text("TDRC").and_then(|v| v.trim().parse().ok());
                self.set(&["TDRC", "TYER"], &in_year(date, year)?.to_string())?;
            } else {
                self.set(&["TYER", "TDRC"], &format!("{year:04}"))?;
            }
        }
        for (id, new) in [("TRCK", e.track), ("TPOS", e.disc)] {
            if let Some(new) = new {
                self.set(&[id], &with_total(new, self.text(id)))?;
            }
        }
        Ok(())
    }
}

/// A size in four bytes of seven bits each.
fn synchsafe(size: usize) -> Option<[u8; 4]> {
    (size < 1 << 28).then(|| [21, 14, 7, 0].map(|shift| (size >> shift & 0x7F) as u8))
}

/// ID3v2 text up to its first terminator.
fn decode(encoding: u8, bytes: &[u8]) -> String {
    if encoding == 1 || encoding == 2 {
        let end = bytes.as_chunks::<2>().0.iter().position(|c| *c == [0, 0]);
        let end = end.map_or(bytes.len(), |n| n * 2);
        let text = &bytes[..end];
        let big = encoding == 2 || text.starts_with(&[0xFE, 0xFF]);
        let units = text.as_chunks::<2>().0.iter().map(|c| match big {
            true => u16::from_be_bytes(*c),
            false => u16::from_le_bytes(*c),
        });
        let units: Vec<u16> = units.filter(|u| *u != 0xFEFF).collect();
        return String::from_utf16_lossy(&units);
    }
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    match encoding {
        0 => bytes[..end].iter().map(|b| char::from(*b)).collect(),
        _ => String::from_utf8_lossy(&bytes[..end]).into_owned(),
    }
}

/// A track or disc number that keeps the total of the value it replaces ("9/16").
fn with_total(new: u32, old: Option<String>) -> String {
    match old.as_deref().and_then(|v| v.split_once('/')) {
        Some((_, total)) => format!("{new}/{total}"),
        None => new.to_string(),
    }
}

/// A file's main tag, in its own format.
pub(super) enum Native {
    Flac(Comments),
    /// An ID3v2 tag at the start of the file.
    Frames(Frames),
    Ogg(VorbisComments),
    Id3v2(Id3v2Tag),
    Ape(ApeTag),
    Mp4(Ilst),
}

impl Native {
    /// The file's main tag, or a new one holding what its other tags say (an MP3 with only
    /// ID3v1, a WAV with only RIFF INFO), because a main tag hides those when read.
    pub fn read(path: &Path) -> Result<Self> {
        // Covers must be read: a tag is saved whole.
        let options = ParseOptions::new().read_properties(false);
        let probe = Probe::open(path).map_err(|e| Error::file(&e))?;
        let kind = probe.file_type().ok_or("This format has no writable tag")?;
        let mut file = BufReader::new(File::open(path).map_err(err)?);
        macro_rules! tag {
            ($file:ty, $tag:ident) => {
                <$file>::read_from(&mut file, options)
                    .map_err(|e| Error::file(&e))?
                    .$tag()
                    .cloned()
            };
        }
        Ok(match kind {
            FileType::Flac => Self::Flac(
                match tagpatch::flac_comments(&mut File::open(path).map_err(err)?)? {
                    Some(comments) => comments,
                    None => Comments {
                        vendor: Vec::new(),
                        entries: entries(&VorbisComments::from(other_tags(
                            path,
                            TagType::VorbisComments,
                        )?)),
                    },
                },
            ),
            FileType::Opus | FileType::Vorbis | FileType::Speex => {
                let read = |e| Error::file(&e);
                Self::Ogg(match kind {
                    FileType::Opus => OpusFile::read_from(&mut file, options)
                        .map_err(read)?
                        .vorbis_comments()
                        .clone(),
                    FileType::Vorbis => VorbisFile::read_from(&mut file, options)
                        .map_err(read)?
                        .vorbis_comments()
                        .clone(),
                    _ => SpeexFile::read_from(&mut file, options)
                        .map_err(read)?
                        .vorbis_comments()
                        .clone(),
                })
            }
            FileType::Mpeg | FileType::Aac | FileType::Wav | FileType::Aiff => {
                let frames = tagpatch::id3v2_tag(&mut File::open(path).map_err(err)?)?;
                if let Some(frames) = frames.as_deref().and_then(Frames::parse) {
                    return Ok(Self::Frames(frames));
                }
                let tag = match kind {
                    FileType::Mpeg => tag!(MpegFile, id3v2),
                    FileType::Aac => tag!(AacFile, id3v2),
                    FileType::Wav => tag!(WavFile, id3v2),
                    _ => tag!(AiffFile, id3v2),
                };
                Self::Id3v2(match tag {
                    Some(tag) => tag,
                    None => other_tags(path, TagType::Id3v2)?.into(),
                })
            }
            FileType::Ape | FileType::WavPack | FileType::Mpc => {
                let tag = match kind {
                    FileType::Ape => tag!(ApeFile, ape),
                    FileType::WavPack => tag!(WavPackFile, ape),
                    _ => tag!(MpcFile, ape),
                };
                Self::Ape(match tag {
                    Some(tag) => tag,
                    None => other_tags(path, TagType::Ape)?.into(),
                })
            }
            FileType::Mp4 => Self::Mp4(tag!(Mp4File, ilst).unwrap_or_default()),
            _ => return Err("This format has no writable tag".into()),
        })
    }

    /// Sets the edited fields and nothing else.
    pub fn edit(&mut self, e: &Edits) -> Result<()> {
        match self {
            Self::Flac(comments) => edit_entries(&mut comments.entries, e),
            Self::Frames(frames) => frames.edit(e),
            Self::Ogg(tag) => {
                let mut list = entries(tag);
                edit_entries(&mut list, e)?;
                tag.take_items().for_each(drop);
                for entry in list {
                    let entry = String::from_utf8(entry).map_err(err)?;
                    if let Some((key, value)) = entry.split_once('=') {
                        tag.push(key.to_owned(), value.to_owned());
                    }
                }
                Ok(())
            }
            Self::Id3v2(tag) => {
                edit_fields(tag, e)?;
                if let Some(v) = &e.album_artist {
                    for other in ["ALBUMARTIST", "ALBUM ARTIST"] {
                        let _ = tag.remove_user_text(other);
                    }
                    let id = FrameId::Valid("TPE2".into());
                    let frame = TextInformationFrame::new(id, TextEncoding::UTF8, v.clone());
                    tag.insert(Frame::Text(frame));
                }
                Ok(())
            }
            Self::Ape(tag) => {
                edit_fields(tag, e)?;
                if let Some(v) = &e.album_artist {
                    tag.remove("ALBUMARTIST");
                    let item = ApeItem::new("Album Artist".into(), ItemValue::Text(v.clone()));
                    tag.insert(item.map_err(err)?);
                }
                Ok(())
            }
            Self::Mp4(tag) => {
                edit_fields(tag, e)?;
                if let Some(v) = &e.album_artist {
                    let key = AtomIdent::Fourcc(*b"aART");
                    tag.replace_atom(Atom::new(key, AtomData::UTF8(v.clone())));
                }
                Ok(())
            }
        }
    }

    /// Lets lofty save the tag, rewriting the file if it has to.
    pub fn save(&self, path: &Path) -> Result<()> {
        let options = WriteOptions::default();
        match self {
            // Always planned by `tagpatch`.
            Self::Flac(_) | Self::Frames(_) => return Err("The tag could not be placed".into()),
            Self::Ogg(tag) => tag.save_to_path(path, options),
            Self::Id3v2(tag) => tag.save_to_path(path, options),
            Self::Ape(tag) => tag.save_to_path(path, options),
            Self::Mp4(tag) => tag.save_to_path(path, options),
        }
        .map_err(|e| Error::file(&e))
    }
}

/// What a file without a main tag says in its other tags, as a tag of type `kind`.
fn other_tags(path: &Path, kind: TagType) -> Result<Tag> {
    let tagged = lofty::read_from_path(path).map_err(|e| Error::file(&e))?;
    let mut tag = tagged
        .first_tag()
        .cloned()
        .unwrap_or_else(|| Tag::new(kind));
    tag.re_map(kind);
    Ok(tag)
}

fn entries(tag: &VorbisComments) -> Vec<Vec<u8>> {
    tag.items()
        .map(|(key, value)| format!("{key}={value}").into_bytes())
        .collect()
}

/// The same date with another year.
fn in_year(date: Option<Timestamp>, year: u32) -> Result<Timestamp> {
    let mut date = date.unwrap_or_default();
    date.year = u16::try_from(year).map_err(err)?;
    Ok(date)
}

/// Every edited field but the album artist, which lofty has no common setter for.
fn edit_fields(tag: &mut impl Accessor, e: &Edits) -> Result<()> {
    if let Some(v) = &e.title {
        tag.set_title(v.clone());
    }
    if let Some(v) = &e.artist {
        tag.set_artist(v.clone());
    }
    if let Some(v) = &e.album {
        tag.set_album(v.clone());
    }
    if let Some(v) = &e.genre {
        tag.set_genre(v.clone());
    }
    if let Some(v) = e.year {
        let date = in_year(tag.date(), v)?;
        // Set alone, an ID3v2 date is added next to the old one.
        tag.remove_date();
        tag.set_date(date);
    }
    if let Some(v) = e.track {
        tag.set_track(v);
    }
    if let Some(v) = e.disc {
        tag.set_disk(v);
    }
    Ok(())
}

fn value<'a>(entry: &'a [u8], keys: &[&str]) -> Option<&'a [u8]> {
    let at = entry.iter().position(|b| *b == b'=')?;
    keys.iter()
        .any(|key| entry[..at].eq_ignore_ascii_case(key.as_bytes()))
        .then_some(&entry[at + 1..])
}

/// Writes a field under the first of its keys, where the field was. Its other spellings and
/// values go, so players agree on the new one.
fn replace(entries: &mut Vec<Vec<u8>>, keys: &[&str], new: &str) {
    let at = entries.iter().position(|x| value(x, keys).is_some());
    entries.retain(|x| value(x, keys).is_none());
    let at = at.unwrap_or(entries.len());
    entries.insert(at, format!("{}={new}", keys[0]).into_bytes());
}

fn edit_entries(entries: &mut Vec<Vec<u8>>, e: &Edits) -> Result<()> {
    for (keys, new) in [
        (&["TITLE"][..], &e.title),
        (&["ARTIST"], &e.artist),
        (&["ALBUM"], &e.album),
        (&["ALBUMARTIST", "ALBUM ARTIST"], &e.album_artist),
        (&["GENRE"], &e.genre),
    ] {
        if let Some(new) = new {
            replace(entries, keys, new);
        }
    }
    let current = |entries: &[Vec<u8>], keys: &[&str]| {
        let found = entries.iter().find_map(|x| value(x, keys));
        found.map(|v| String::from_utf8_lossy(v).into_owned())
    };
    if let Some(year) = e.year {
        let keys = ["DATE", "YEAR"];
        let date = current(entries, &keys).and_then(|v| v.trim().parse().ok());
        let date = in_year(date, year)?.to_string();
        replace(entries, &keys, &date);
    }
    for (keys, new) in [
        (&["TRACKNUMBER", "TRACKNUM"][..], e.track),
        (&["DISCNUMBER"], e.disc),
    ] {
        if let Some(new) = new {
            let new = with_total(new, current(entries, keys));
            replace(entries, keys, &new);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_fields() -> Edits {
        Edits {
            title: Some("Été".into()),
            artist: Some("Артист".into()),
            album: Some("Album".into()),
            album_artist: Some("Various".into()),
            genre: Some("Soul".into()),
            year: Some(1987),
            track: Some(7),
            disc: Some(2),
            ..Default::default()
        }
    }

    #[test]
    fn comment_edits_replace_every_spelling_and_keep_the_rest() {
        let list = |lines: &[&str]| -> Vec<Vec<u8>> {
            lines.iter().map(|l| l.as_bytes().to_vec()).collect()
        };
        let mut entries = list(&[
            "title=Old",
            "ORGANIZATION=Label",
            "ALBUM ARTIST=A",
            "TRACKNUMBER=9/16",
            "DATE=2001-05-03",
            "YEAR=2001",
            "albumartist=B",
            "no separator",
            "ORGANIZATION=Second",
        ]);
        edit_entries(&mut entries, &all_fields()).unwrap();
        let expected = list(&[
            "TITLE=Été",
            "ORGANIZATION=Label",
            "ALBUMARTIST=Various",
            "TRACKNUMBER=7/16",
            "DATE=1987-05-03",
            "no separator",
            "ORGANIZATION=Second",
            "ARTIST=Артист",
            "ALBUM=Album",
            "GENRE=Soul",
            "DISCNUMBER=2",
        ]);
        assert_eq!(entries, expected);
        let comments = Comments {
            vendor: b"v".to_vec(),
            entries,
        };
        let bytes = comments.encode();
        assert_eq!(Comments::parse(&bytes), Some(comments));
        assert_eq!(Comments::parse(&bytes[..bytes.len() - 1]), None);
    }

    #[test]
    fn id3v2_edits_keep_the_version_and_every_other_frame() {
        for version in [3, 4] {
            let frame = |id: &str, body: &[u8]| {
                let size = [0, 0, 0, body.len() as u8];
                [id.as_bytes(), &size, &[0x40, 0], body].concat()
            };
            let link = frame("WXXX", b"\x01\xFF\xFE\0\0http://example.com");
            let custom = frame("TXXX", b"\0LOVE RATING\0L");
            let other = frame("XYZ1", &[0, 1, 2, 255]);
            let body = [
                link.clone(),
                frame("TIT2", b"\0Old"),
                frame(
                    "TXXX",
                    b"\x01\xFF\xFEA\0l\0b\0u\0m\0 \0A\0r\0t\0i\0s\0t\0\0\0\xFF\xFEB\0",
                ),
                custom.clone(),
                frame("TRCK", b"\x0009/16"),
                other.clone(),
            ]
            .concat();
            let size = synchsafe(body.len() + 20).unwrap();
            let tag = [b"ID3", &[version, 0, 0][..], &size, &body, &[0; 20]].concat();
            let mut frames = Frames::parse(&tag).unwrap();
            assert_eq!(frames.encode(20).unwrap(), tag);
            frames.edit(&all_fields()).unwrap();
            let frames = Frames::parse(&frames.encode(5).unwrap()).unwrap();
            assert_eq!(frames.version, version);
            for kept in [&link, &custom, &other] {
                assert!(frames.frames.contains(kept));
            }
            let year = if version == 4 { "TDRC" } else { "TYER" };
            for (id, value) in [
                ("TIT2", "Été"),
                ("TPE1", "Артист"),
                ("TALB", "Album"),
                ("TPE2", "Various"),
                ("TCON", "Soul"),
                (year, "1987"),
                ("TRCK", "7/16"),
                ("TPOS", "2"),
            ] {
                assert_eq!(frames.text(id).as_deref(), Some(value), "{id} v2.{version}");
            }
            assert_eq!(frames.frames.len(), 11, "the custom album artist is gone");
        }
        // Left to lofty: 2.2, tag flags, and sizes that do not add up.
        for tag in [
            &b"ID3\x02\0\0\0\0\0\0"[..],
            b"ID3\x04\0\x80\0\0\0\0",
            b"ID3\x04\0\0\0\0\0\x0CTIT2\0\0\0\x7F\0\0\0A",
        ] {
            assert_eq!(Frames::parse(tag), None);
        }
    }
}
