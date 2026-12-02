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
pub fn demo(lib: &Library) -> Result<()> {
    for (root_index, name) in ["Collection A", "Collection B"].iter().enumerate() {
        let root = lib.profile.join("generated").join(name);
        crate::profile::reject_reparse(&root)?;
        fs::create_dir_all(&root).map_err(err)?;
        for album in 0..3 {
            let album_name: String = if album == 0 {
                "Shared".into()
            } else if album == 1 {
                "夜と音楽".into()
            } else {
                "Unsorted".into()
            };
            let folder = root.join(&album_name);
            fs::create_dir_all(&folder).map_err(err)?;
            let cover = cover((root_index * 4 + album) as u8)?;
            let cover_path = folder.join("cover.png");
            crate::profile::reject_reparse(&cover_path)?;
            if !cover_path.exists() {
                fs::write(cover_path, &cover).map_err(err)?;
            }
            for track in 1..=12 {
                lib.cancelled()?;
                let directory = if album == 1 {
                    folder.join(format!("Disc {}", if track <= 6 { 1 } else { 2 }))
                } else {
                    folder.clone()
                };
                let path = directory.join(format!(
                    "{track:02} - {}.wav",
                    if track == 1 {
                        "Éclat 東京"
                    } else {
                        "Signal"
                    }
                ));
                if !path.exists() {
                    create_wav(&path, 4.)?;
                    if album != 2 {
                        tag(
                            &path,
                            Tags {
                                title: &format!(
                                    "{} {track:02}",
                                    if album == 1 { "夜の歌" } else { "Signal" }
                                ),
                                artist: if root_index == 0 {
                                    "Atelier Écho"
                                } else {
                                    "Northern Rooms"
                                },
                                album: &album_name,
                                genre: if album == 1 { "Ambient" } else { "Jazz" },
                                year: 2020 + root_index as u32,
                                track: if album == 1 {
                                    (track - 1) % 6 + 1
                                } else {
                                    track
                                },
                                disc: if album == 1 && track > 6 { 2 } else { 1 },
                                edition: if root_index == 0 {
                                    "Original"
                                } else {
                                    "Alternate"
                                },
                                picture: if track == 1 {
                                    Some(cover.clone())
                                } else {
                                    None
                                },
                            },
                        )?;
                    }
                }
                lib.update(|j| {
                    j.phase = "Generating demo music".into();
                    j.visited += 1;
                });
            }
        }
        let exists = lib
            .roots()?
            .iter()
            .any(|r| fold(&r.path) == fold(&display_path(&root)));
        if !exists {
            lib.add_root(&root)?;
        }
    }
    Ok(())
}
pub fn benchmark(lib: &Library) -> Result<i64> {
    let root = lib.profile.join("generated/Benchmark 50000");
    crate::profile::reject_reparse(&root)?;
    fs::create_dir_all(&root).map_err(err)?;
    let image = cover(5)?;
    for album in 0..5000u32 {
        lib.cancelled()?;
        let folder = root
            .join(format!("Artist {:03}", album % 500))
            .join(format!("Album {album:04}"));
        fs::create_dir_all(&folder).map_err(err)?;
        let art = folder.join("cover.png");
        crate::profile::reject_reparse(&art)?;
        if !art.exists() {
            fs::write(art, &image).map_err(err)?;
        }
        for track in 1..=10 {
            let path = folder.join(format!("{track:02} - Signal {album:04}.wav"));
            if path.exists() {
                continue;
            }
            create_wav(&path, if album == 0 && track == 1 { 2. } else { 0.1 })?;
            tag(
                &path,
                Tags {
                    title: &format!("Signal {album:04}-{track:02}"),
                    artist: &format!("Fixture Artist {:03}", album % 500),
                    album: &format!("Synthetic Album {album:04}"),
                    genre: ["Ambient", "Jazz", "Electronic"][(album % 3) as usize],
                    year: 1980 + album % 46,
                    track,
                    disc: 1,
                    edition: "Generated",
                    picture: None,
                },
            )?;
        }
        if album % 10 == 0 {
            lib.update(|j| {
                j.phase = format!("Generating 50,000 WAVs · album {} / 5000", album + 1);
                j.visited = u64::from((album + 1) * 10);
            });
        }
    }
    if let Some(root) = lib
        .roots()?
        .into_iter()
        .find(|r| fold(&r.path) == fold(&display_path(&root)))
    {
        Ok(root.id)
    } else {
        Ok(lib.add_root(&root)?.id)
    }
}
