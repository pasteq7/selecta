//! Tag edits that leave the audio where it is.
//!
//! lofty rewrites the whole file whenever a tag changes size, and never uses the padding FLAC
//! files reserve for this. On a hard drive that is seconds per track. Most edits fit
//! where the old tag was: FLAC and ID3v2 tags have padding after them, and an APE tag sits at
//! the end of the file. [`plan`] finds the few bytes to replace; anything it does not recognise
//! is left to lofty.
use super::*;
use lofty::{ape::ApeTag, config::WriteOptions, tag::TagExt};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};
use tagedit::{Comments, Frames, Native};

/// Larger tags (huge embedded pictures) go the ordinary way instead of through memory.
const MAX_TAG: u64 = 64 * 1024 * 1024;
/// Room left after the tags when a file has to be rewritten, so its next edits fit in place.
const ROOM: usize = 8 * 1024;
const FLAC_PADDING: u8 = 1;
const FLAC_COMMENTS: u8 = 4;
/// A FLAC metadata block's length is 24-bit.
const FLAC_MAX_BLOCK: usize = 0xFF_FFFF;

/// Bytes to replace. Either both sides have the same length, or `old` runs to the end of the file.
#[derive(Debug)]
pub(super) struct Patch {
    pub at: u64,
    pub old: Vec<u8>,
    new: Vec<u8>,
    /// Length of the file before the edit.
    len: u64,
}
impl Patch {
    /// Leaves out the unchanged bytes at both ends, so as little as possible is written.
    fn new(at: u64, mut old: Vec<u8>, mut new: Vec<u8>, len: u64) -> Self {
        if old.len() == new.len() {
            let same = old.iter().rev().zip(new.iter().rev());
            let end = old.len() - same.take_while(|(a, b)| a == b).count();
            old.truncate(end);
            new.truncate(end);
        }
        let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        old.drain(..start);
        new.drain(..start);
        Self {
            at: at + start as u64,
            old,
            new,
            len,
        }
    }
    pub fn apply(&self, file: &mut File) -> std::io::Result<()> {
        let len = self.len - self.old.len() as u64 + self.new.len() as u64;
        Self::put(file, self.at, &self.new, len)
    }
    pub fn revert(&self, file: &mut File) -> std::io::Result<()> {
        Self::put(file, self.at, &self.old, self.len)
    }
    fn put(file: &mut File, at: u64, bytes: &[u8], len: u64) -> std::io::Result<()> {
        file.seek(SeekFrom::Start(at))?;
        file.write_all(bytes)?;
        if file.metadata()?.len() != len {
            file.set_len(len)?;
        }
        file.flush()
    }
}

pub(super) enum Plan {
    /// The new tag fits where the old one was.
    Patch(Patch),
    /// Not enough room: `head` replaces everything before the audio, which starts at `audio`.
    Grow { head: Vec<u8>, audio: u64 },
    /// Not handled here; lofty saves it.
    Other,
}

/// How to store `tag`, the file's edited main tag. Reads only the tag's part of the file.
pub(super) fn plan(file: &mut File, tag: &Native) -> Result<Plan> {
    match tag {
        Native::Flac(comments) => flac(file, comments),
        Native::Frames(frames) => id3v2(file, frames),
        Native::Ape(tag) => ape(file, tag),
        Native::Id3v2(_) | Native::Ogg(_) | Native::Mp4(_) => Ok(Plan::Other),
    }
}

/// Reads `len` bytes at `at`, or None when the file is shorter.
fn read_at(file: &mut File, at: u64, len: u64) -> Result<Option<Vec<u8>>> {
    if at + len > file.metadata().map_err(err)?.len() {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(at)).map_err(err)?;
    let mut bytes = vec![0; usize::try_from(len).map_err(err)?];
    file.read_exact(&mut bytes).map_err(err)?;
    Ok(Some(bytes))
}

/// Length of the ID3v2 tag the file starts with, or 0.
fn id3v2_size(file: &mut File) -> Result<u64> {
    let Some(header) = read_at(file, 0, 10)?.filter(|h| h.starts_with(b"ID3")) else {
        return Ok(0);
    };
    let size = header[6..10]
        .iter()
        .fold(0u64, |n, b| n << 7 | u64::from(b & 0x7F));
    let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
    Ok(10 + size + footer)
}

/// Everything before a FLAC's audio: where it starts (some files have an ID3v2 tag first) and
/// its metadata blocks, as (type, body).
struct FlacHead {
    start: u64,
    end: u64,
    blocks: Vec<(u8, Vec<u8>)>,
}
fn flac_head(file: &mut File) -> Result<FlacHead> {
    let broken = "FLAC metadata could not be read";
    let start = id3v2_size(file)?;
    if read_at(file, start, 4)?.as_deref() != Some(b"fLaC") {
        return Err(broken.into());
    }
    let mut blocks = Vec::new();
    let mut at = start + 4;
    loop {
        let header = read_at(file, at, 4)?.ok_or(broken)?;
        let size = u64::from(u32::from_be_bytes([0, header[1], header[2], header[3]]));
        if at + size > start + MAX_TAG {
            return Err("FLAC metadata is too large".into());
        }
        blocks.push((
            header[0] & 0x7F,
            read_at(file, at + 4, size)?.ok_or(broken)?,
        ));
        at += 4 + size;
        if header[0] & 0x80 != 0 {
            return Ok(FlacHead {
                start,
                end: at,
                blocks,
            });
        }
    }
}

/// The comments of a FLAC, or None when it has no comment block.
pub(super) fn flac_comments(file: &mut File) -> Result<Option<Comments>> {
    let head = flac_head(file)?;
    let body = head.blocks.iter().find(|(kind, _)| *kind == FLAC_COMMENTS);
    body.map(|(_, body)| {
        Comments::parse(body).ok_or_else(|| "FLAC comments could not be read".into())
    })
    .transpose()
}

/// Replaces the comment block and takes the difference from the padding, which goes last.
/// Covers, cue sheets and every other block stay as they are.
fn flac(file: &mut File, comments: &Comments) -> Result<Plan> {
    let FlacHead { start, end, blocks } = flac_head(file)?;
    let comments = comments.encode();
    if comments.len() > FLAC_MAX_BLOCK {
        return Err("The tags are too large for a FLAC file".into());
    }
    let mut kept: Vec<_> = blocks
        .into_iter()
        .filter(|(kind, _)| *kind != FLAC_PADDING)
        .collect();
    match kept.iter_mut().find(|(kind, _)| *kind == FLAC_COMMENTS) {
        Some((_, body)) => *body = comments,
        // Stream info always comes first.
        None => kept.insert(1.min(kept.len()), (FLAC_COMMENTS, comments)),
    }
    let used = 4 + kept.iter().map(|(_, body)| 4 + body.len()).sum::<usize>();
    let old = usize::try_from(end - start).map_err(err)?;
    let padding = match old.checked_sub(used) {
        Some(0) => None,
        // A padding block needs four bytes for its own header.
        Some(room) if (4..=FLAC_MAX_BLOCK + 4).contains(&room) => Some(room - 4),
        _ => Some(ROOM),
    };
    kept.extend(padding.map(|size| (FLAC_PADDING, vec![0; size])));
    let mut head = b"fLaC".to_vec();
    let last = kept.len() - 1;
    for (n, (kind, body)) in kept.iter().enumerate() {
        head.extend((body.len() as u32).to_be_bytes());
        let header = head.len() - 4;
        head[header] = kind | if n == last { 0x80 } else { 0 };
        head.extend(body);
    }
    if head.len() != old {
        let before = read_at(file, 0, start)?.unwrap_or_default();
        return Ok(Plan::Grow {
            head: [before, head].concat(),
            audio: end,
        });
    }
    let old = read_at(file, start, end - start)?.unwrap_or_default();
    let len = file.metadata().map_err(err)?.len();
    Ok(Plan::Patch(Patch::new(start, old, head, len)))
}

/// The ID3v2 tag the file starts with, padding included.
pub(super) fn id3v2_tag(file: &mut File) -> Result<Option<Vec<u8>>> {
    match id3v2_size(file)? {
        size if size == 0 || size > MAX_TAG => Ok(None),
        size => read_at(file, 0, size),
    }
}

fn id3v2(file: &mut File, frames: &Frames) -> Result<Plan> {
    let large = "The tags are too large for this file";
    let old = id3v2_tag(file)?.ok_or("The tag could not be read")?;
    let new = frames.encode(0).ok_or(large)?;
    let Some(room) = old.len().checked_sub(new.len()) else {
        return Ok(Plan::Grow {
            head: frames.encode(ROOM).ok_or(large)?,
            audio: old.len() as u64,
        });
    };
    let new = frames.encode(room).ok_or(large)?;
    let len = file.metadata().map_err(err)?.len();
    Ok(Plan::Patch(Patch::new(0, old, new, len)))
}

/// An APE tag at the very end of the file. One followed by an ID3v1 tag is left to lofty.
fn ape(file: &mut File, tag: &ApeTag) -> Result<Plan> {
    const MARK: &[u8] = b"APETAGEX";
    let len = file.metadata().map_err(err)?.len();
    let Some(footer) = len.checked_sub(32) else {
        return Ok(Plan::Other);
    };
    let footer = read_at(file, footer, 32)?.unwrap_or_default();
    // A second tag at the start of the file has to go too.
    if !footer.starts_with(MARK) || read_at(file, 0, 8)?.as_deref() == Some(MARK) {
        return Ok(Plan::Other);
    }
    let word = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|n| footer[at + n]));
    let has_header = word(20) & 1 << 31 != 0;
    let size = u64::from(word(12)) + if has_header { 32 } else { 0 };
    let (true, Some(at)) = ((32..=MAX_TAG).contains(&size), len.checked_sub(size)) else {
        return Ok(Plan::Other);
    };
    let old = read_at(file, at, size)?.unwrap_or_default();
    if has_header && !old.starts_with(MARK) {
        return Ok(Plan::Other);
    }
    let mut new = Vec::new();
    tag.dump_to(&mut new, WriteOptions::default())
        .map_err(|e| Error::file(&e))?;
    Ok(Plan::Patch(Patch::new(at, old, new, len)))
}

/// Writes a file again as `head` followed by the audio of `original`, a copy of the same file,
/// from front to back: much faster on a hard drive than moving the audio within one file.
pub(super) fn rewrite(
    file: &mut File,
    head: &[u8],
    audio: u64,
    original: &Path,
) -> std::io::Result<()> {
    let mut source = File::open(original)?;
    source.seek(SeekFrom::Start(audio))?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(head)?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut len = head.len() as u64;
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        len += n as u64;
    }
    file.set_len(len)?;
    file.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::tag::Accessor;
    use std::fs;

    #[test]
    fn ape_tags_change_the_end_of_the_file_only() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!("tagpatch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.bin");
        let audio: Vec<u8> = (0..50_000u32).map(|n| (n * 7 % 251) as u8).collect();
        let tag = |genre: &str| {
            let mut tag = ApeTag::new();
            tag.set_title("Title".into());
            tag.set_genre(genre.into());
            tag
        };
        let dump = |tag: &ApeTag| {
            let mut out = Vec::new();
            tag.dump_to(&mut out, WriteOptions::default()).unwrap();
            out
        };
        let original = [audio.clone(), dump(&tag("Soul"))].concat();
        fs::write(&path, &original).unwrap();
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        for genre in ["R", "Soul", "Rhythm & Blues"] {
            let Plan::Patch(patch) = plan(&mut file, &Native::Ape(tag(genre))).unwrap() else {
                panic!("{genre} was not patched")
            };
            assert!(patch.at >= audio.len() as u64);
            patch.apply(&mut file).unwrap();
            let expected = [audio.clone(), dump(&tag(genre))].concat();
            assert!(fs::read(&path).unwrap() == expected);
            patch.revert(&mut file).unwrap();
            assert!(fs::read(&path).unwrap() == original);
        }
        // Followed by an ID3v1 tag, or no tag at all: left to lofty.
        let mut id3v1 = b"TAG".to_vec();
        id3v1.resize(128, 0);
        for bytes in [[original, id3v1].concat(), audio, vec![1; 8]] {
            fs::write(&path, bytes).unwrap();
            let plan = plan(&mut file, &Native::Ape(tag("Soul"))).unwrap();
            assert!(matches!(plan, Plan::Other));
        }
        drop(file);
        let _ = fs::remove_dir_all(folder);
    }
}
