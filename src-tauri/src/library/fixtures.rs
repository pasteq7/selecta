//! Generated test media only. No writers from this module are used on selected music roots.
use super::*;
use lofty::{
    config::WriteOptions,
    tag::{Accessor, ItemKey, Tag, TagExt, TagType},
};
use std::{fs, io::Cursor};

pub fn create_wav(path: &Path, seconds: f64) -> Result<()> {
    crate::profile::reject_reparse(path)?;
    fs::create_dir_all(path.parent().ok_or("Missing generated parent")?).map_err(err)?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec).map_err(err)?;
    for n in 0..(8000. * seconds) as u32 {
        wav.write_sample(((n as f64 / 8000. * 220. * std::f64::consts::TAU).sin() * 700.) as i16)
            .map_err(err)?;
    }
    wav.finalize().map_err(err)
}
pub struct Tags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub genre: &'a str,
    pub year: u32,
    pub track: u32,
    pub disc: u32,
    pub edition: &'a str,
    pub picture: Option<Vec<u8>>,
}
pub fn tag(path: &Path, t: Tags<'_>) -> Result<()> {
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(t.title.into());
    tag.set_artist(t.artist.into());
    tag.set_album(t.album.into());
    tag.set_genre(t.genre.into());
    tag.insert_text(ItemKey::RecordingDate, t.year.to_string());
    tag.set_track(t.track);
    tag.set_disk(t.disc);
    tag.insert_text(ItemKey::AlbumArtist, t.artist.into());
    tag.insert_text(ItemKey::CatalogNumber, t.edition.into());
    if let Some(bytes) = t.picture {
        tag.push_picture(
            lofty::picture::Picture::unchecked(bytes)
                .pic_type(lofty::picture::PictureType::CoverFront)
                .mime_type(lofty::picture::MimeType::Png)
                .build(),
        );
    }
    tag.save_to_path(path, WriteOptions::default()).map_err(err)
}
pub fn cover(seed: u8) -> Result<Vec<u8>> {
    let mut img = image::RgbImage::new(160, 160);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let stripe = ((x + y + u32::from(seed) * 3) / 18) % 2;
        *pixel = image::Rgb([
            seed.wrapping_mul(31).wrapping_add((x / 2) as u8),
            80 + (y / 3) as u8,
            if stripe == 0 { 140 } else { 60 },
        ]);
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(err)?;
    Ok(out.into_inner())
}
