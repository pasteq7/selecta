//! DSD files (DSF and DSDIFF/DFF): the tag library can't read them, so their headers are
//! parsed here for rate, channels and length, and an embedded ID3v2 tag (DSF's metadata
//! chunk, DFF's unofficial `ID3 ` chunk) is handed to lofty on its own. Read-only; every
//! size and offset is bounded by the file length. Playback decodes DSD to PCM in mpv.
use super::Result;
use std::io::{Read, Seek, SeekFrom};

/// DSD64's rate (64 × 44.1 kHz).
pub const DSD64: u32 = 2_822_400;
const MAX_TAG: u64 = 16 * 1024 * 1024;

pub fn is_dsd(extension: &str) -> bool {
    matches!(extension, "dsf" | "dff")
}

#[derive(Debug, Default, PartialEq)]
pub struct Info {
    /// 1-bit sample rate in Hz (2 822 400 for DSD64).
    pub rate: u32,
    pub channels: u16,
    pub duration: f64,
    /// DST-compressed DSDIFF.
    pub compressed: bool,
    /// Raw ID3v2 tag bytes, if the file has one.
    pub tag: Option<Vec<u8>>,
}
impl Info {
    /// "DSD64", "DSD128", ...
    pub fn label(&self) -> String {
        format!("DSD{}", self.rate / 44_100)
    }
    /// PCM rate FFmpeg's DSD decoder delivers (one eighth of the bit rate).
    pub fn pcm_rate(&self) -> u32 {
        self.rate / 8
    }
    /// Stream bitrate in kbit/s (uncompressed).
    pub fn bitrate(&self) -> u32 {
        (u64::from(self.rate) * u64::from(self.channels) / 1000) as u32
    }
}

fn bad() -> super::Error {
    "Not a readable DSD file".into()
}
fn read<const N: usize>(r: &mut impl Read) -> Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b).map_err(|_| bad())?;
    Ok(b)
}
fn valid(rate: u32, channels: u16) -> bool {
    rate >= DSD64
        && rate.is_multiple_of(44_100)
        && rate <= DSD64 * 16
        && (1..=8).contains(&channels)
}
fn tag_at<R: Read + Seek>(r: &mut R, offset: u64, len: u64, file_len: u64) -> Option<Vec<u8>> {
    if offset == 0 || offset >= file_len || len < 10 {
        return None;
    }
    let len = len.min(file_len - offset).min(MAX_TAG);
    r.seek(SeekFrom::Start(offset)).ok()?;
    let mut tag = vec![0; len as usize];
    r.read_exact(&mut tag).ok()?;
    tag.starts_with(b"ID3").then_some(tag)
}

/// Reads a DSF or DFF header (and its tag) from the start of `r`.
pub fn probe<R: Read + Seek>(r: &mut R) -> Result<Info> {
    let file_len = r.seek(SeekFrom::End(0)).map_err(|_| bad())?;
    r.seek(SeekFrom::Start(0)).map_err(|_| bad())?;
    match &read::<4>(r)? {
        b"DSD " => dsf(r, file_len),
        b"FRM8" => dff(r, file_len),
        _ => Err(bad()),
    }
}

/// DSF (little-endian): "DSD " chunk with the metadata offset, then "fmt ".
fn dsf<R: Read + Seek>(r: &mut R, file_len: u64) -> Result<Info> {
    let _header_size = u64::from_le_bytes(read(r)?);
    let _total = u64::from_le_bytes(read(r)?);
    let metadata = u64::from_le_bytes(read(r)?);
    if &read::<4>(r)? != b"fmt " {
        return Err(bad());
    }
    let _size = u64::from_le_bytes(read(r)?);
    let _version = u32::from_le_bytes(read(r)?);
    let format = u32::from_le_bytes(read(r)?);
    let _channel_type = u32::from_le_bytes(read(r)?);
    let channels = u32::from_le_bytes(read(r)?);
    let rate = u32::from_le_bytes(read(r)?);
    let bits = u32::from_le_bytes(read(r)?);
    let samples = u64::from_le_bytes(read(r)?);
    let channels = u16::try_from(channels).map_err(|_| bad())?;
    if format != 0 || !matches!(bits, 1 | 8) || !valid(rate, channels) {
        return Err("Unsupported DSF format".into());
    }
    Ok(Info {
        rate,
        channels,
        duration: samples as f64 / f64::from(rate),
        compressed: false,
        tag: tag_at(r, metadata, file_len.saturating_sub(metadata), file_len),
    })
}

/// DSDIFF (big-endian): FRM8 form of type "DSD " holding PROP/SND (FS, CHNL, CMPR), then a
/// "DSD " (raw) or "DST " (compressed, with an FRTE frame count) sound chunk.
fn dff<R: Read + Seek>(r: &mut R, file_len: u64) -> Result<Info> {
    let form_end = (12 + u64::from_be_bytes(read(r)?)).min(file_len);
    if &read::<4>(r)? != b"DSD " {
        return Err(bad());
    }
    let (mut rate, mut channels, mut compressed) = (0u32, 0u16, false);
    let (mut data_bytes, mut dst_frames) = (None::<u64>, None::<(u32, u16)>);
    let mut tag = None;
    let mut at = 16u64;
    for _ in 0..1024 {
        if at + 12 > form_end {
            break;
        }
        r.seek(SeekFrom::Start(at)).map_err(|_| bad())?;
        let id = read::<4>(r)?;
        let size = u64::from_be_bytes(read(r)?);
        let body = at + 12;
        let end = body.saturating_add(size).min(form_end);
        match &id {
            b"PROP" => {
                if &read::<4>(r)? != b"SND " {
                    return Err(bad());
                }
                let mut sub = body + 4;
                for _ in 0..256 {
                    if sub + 12 > end {
                        break;
                    }
                    r.seek(SeekFrom::Start(sub)).map_err(|_| bad())?;
                    let sid = read::<4>(r)?;
                    let ssize = u64::from_be_bytes(read(r)?);
                    match &sid {
                        b"FS  " => rate = u32::from_be_bytes(read(r)?),
                        b"CHNL" => channels = u16::from_be_bytes(read(r)?),
                        b"CMPR" => compressed = &read::<4>(r)? == b"DST ",
                        _ => {}
                    }
                    sub = sub + 12 + ssize + (ssize & 1);
                }
            }
            b"DSD " => data_bytes = Some(end - body),
            b"DST " => {
                if &read::<4>(r)? == b"FRTE" {
                    let _ = u64::from_be_bytes(read(r)?);
                    dst_frames = Some((u32::from_be_bytes(read(r)?), u16::from_be_bytes(read(r)?)));
                }
            }
            b"ID3 " => tag = tag_at(r, body, size, file_len),
            _ => {}
        }
        at = body.saturating_add(size).saturating_add(size & 1);
    }
    if !valid(rate, channels) {
        return Err("Unsupported DSDIFF format".into());
    }
    let duration = match (data_bytes, dst_frames) {
        (Some(bytes), _) if !compressed => {
            bytes as f64 * 8. / (f64::from(rate) * f64::from(channels))
        }
        (_, Some((frames, per_second))) if per_second > 0 => {
            f64::from(frames) / f64::from(per_second)
        }
        _ => 0.,
    };
    Ok(Info {
        rate,
        channels,
        duration,
        compressed,
        tag,
    })
}

/// Parses raw ID3v2 bytes with lofty (as a bare MPEG stream with no audio).
pub fn read_tag(bytes: &[u8]) -> Option<lofty::file::TaggedFile> {
    let mut buffer = bytes.to_vec();
    // Room for lofty's look at the last 128 bytes (ID3v1/APE), which must not hit the start.
    buffer.extend_from_slice(&[0; 256]);
    lofty::probe::Probe::new(std::io::Cursor::new(buffer))
        .set_file_type(lofty::file::FileType::Mpeg)
        .options(lofty::config::ParseOptions::new().read_properties(false))
        .read()
        .ok()
}

/// Test material: DSF and DFF files holding a sine made by a sigma-delta modulator.
#[cfg(test)]
pub mod fixtures {
    use super::*;
    /// First-order sigma-delta bits (MSB-first bytes) of a `hz` sine at `amplitude`.
    fn modulate(rate: u32, seconds: f64, hz: f64, amplitude: f64) -> Vec<u8> {
        let n = (f64::from(rate) * seconds) as usize / 8 * 8;
        let mut out = vec![0u8; n / 8];
        let mut integrator = 0.;
        for i in 0..n {
            let x = amplitude * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin();
            let y = if integrator >= 0. { 1. } else { -1. };
            integrator += x - y;
            if y > 0. {
                out[i / 8] |= 0x80 >> (i % 8);
            }
        }
        out
    }
    /// Stereo DSF; `tag` (ID3v2 bytes) goes in the metadata chunk.
    pub fn dsf(seconds: f64, amplitude: f64, tag: Option<&[u8]>) -> Vec<u8> {
        let rate = DSD64;
        let bits = modulate(rate, seconds, 1000., amplitude);
        let samples = bits.len() as u64 * 8;
        // DSF is LSB-first, in 4096-byte blocks per channel.
        let lsb: Vec<u8> = bits.iter().map(|b| b.reverse_bits()).collect();
        let blocks = lsb.len().div_ceil(4096);
        let mut data = vec![];
        for b in 0..blocks {
            let mut block = lsb[b * 4096..((b + 1) * 4096).min(lsb.len())].to_vec();
            block.resize(4096, 0x69);
            data.extend_from_slice(&block);
            data.extend_from_slice(&block);
        }
        let data_chunk = 12 + data.len() as u64;
        let total = 28 + 52 + data_chunk + tag.map_or(0, |t| t.len() as u64);
        let mut out = b"DSD ".to_vec();
        out.extend(28u64.to_le_bytes());
        out.extend(total.to_le_bytes());
        out.extend(
            (if tag.is_some() {
                28 + 52 + data_chunk
            } else {
                0
            })
            .to_le_bytes(),
        );
        out.extend(b"fmt ");
        out.extend(52u64.to_le_bytes());
        for v in [1u32, 0, 2, 2, rate, 1] {
            out.extend(v.to_le_bytes());
        }
        out.extend(samples.to_le_bytes());
        out.extend(4096u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(b"data");
        out.extend(data_chunk.to_le_bytes());
        out.extend(data);
        if let Some(t) = tag {
            out.extend_from_slice(t);
        }
        out
    }
    /// Stereo uncompressed DFF with an `ID3 ` chunk when given.
    pub fn dff(seconds: f64, amplitude: f64, tag: Option<&[u8]>) -> Vec<u8> {
        let rate = DSD64;
        let bits = modulate(rate, seconds, 1000., amplitude);
        let data: Vec<u8> = bits.iter().flat_map(|b| [*b, *b]).collect();
        let chunk = |id: &[u8], body: &[u8]| {
            let mut c = id.to_vec();
            c.extend((body.len() as u64).to_be_bytes());
            c.extend_from_slice(body);
            if body.len() % 2 == 1 {
                c.push(0);
            }
            c
        };
        let mut snd = b"SND ".to_vec();
        snd.extend(chunk(b"FS  ", &rate.to_be_bytes()));
        let mut chnl = 2u16.to_be_bytes().to_vec();
        chnl.extend(b"SLFTSRGT");
        snd.extend(chunk(b"CHNL", &chnl));
        snd.extend(chunk(b"CMPR", b"DSD \x0enot compressed\x00"));
        let mut form = b"DSD ".to_vec();
        form.extend(chunk(b"FVER", &0x0105_0000u32.to_be_bytes()));
        form.extend(chunk(b"PROP", &snd));
        form.extend(chunk(b"DSD ", &data));
        if let Some(t) = tag {
            form.extend(chunk(b"ID3 ", t));
        }
        chunk(b"FRM8", &form)
    }
    /// A minimal ID3v2.4 tag with title, artist and album.
    pub fn id3(title: &str, artist: &str, album: &str) -> Vec<u8> {
        use lofty::config::WriteOptions;
        use lofty::id3::v2::Id3v2Tag;
        use lofty::tag::{Accessor, TagExt};
        let mut tag = Id3v2Tag::new();
        tag.set_title(title.into());
        tag.set_artist(artist.into());
        tag.set_album(album.into());
        let mut out = vec![];
        tag.dump_to(&mut out, WriteOptions::default()).unwrap();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::file::TaggedFileExt;
    use lofty::tag::Accessor;
    use std::io::Cursor;
    #[test]
    fn dsf_and_dff_headers_and_tags_are_read() {
        let tag = fixtures::id3("Ступень", "Ana Sol", "Quiet Rooms");
        for (name, bytes) in [
            ("dsf", fixtures::dsf(1.0, 0.5, Some(&tag))),
            ("dff", fixtures::dff(1.0, 0.5, Some(&tag))),
        ] {
            let info = probe(&mut Cursor::new(&bytes)).unwrap();
            assert_eq!((info.rate, info.channels), (DSD64, 2), "{name}");
            assert!(
                (info.duration - 1.0).abs() < 0.01,
                "{name}: {}",
                info.duration
            );
            assert_eq!(info.label(), "DSD64");
            assert_eq!(info.pcm_rate(), 352_800);
            let tagged = read_tag(info.tag.as_ref().unwrap()).unwrap();
            let t = tagged.primary_tag().unwrap();
            assert_eq!(t.title().as_deref(), Some("Ступень"), "{name}");
            assert_eq!(t.album().as_deref(), Some("Quiet Rooms"));
            // Without a tag, the header still reads.
            let plain = if name == "dsf" {
                fixtures::dsf(0.5, 0.5, None)
            } else {
                fixtures::dff(0.5, 0.5, None)
            };
            let info = probe(&mut Cursor::new(&plain)).unwrap();
            assert!(info.tag.is_none() && (info.duration - 0.5).abs() < 0.01);
        }
        // Truncated, foreign and absurd headers are refused, never trusted.
        let dsf = fixtures::dsf(0.2, 0.5, None);
        assert!(probe(&mut Cursor::new(&dsf[..40])).is_err());
        assert!(probe(&mut Cursor::new(b"RIFF0000WAVEfmt ".to_vec())).is_err());
        let mut odd = dsf.clone();
        odd[28 + 12 + 12..28 + 12 + 16].copy_from_slice(&999u32.to_le_bytes()); // channels
        assert!(probe(&mut Cursor::new(&odd)).is_err());
    }
}
