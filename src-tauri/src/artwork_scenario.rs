//! Opt-in generated music/artwork only; never visits the user's profile.
// Compiled for unit tests without the harness feature, where only part of it is exercised.
#![cfg_attr(not(feature = "harness"), allow(dead_code))]
use crate::library::{self, fixtures};
use serde_json::{json, Value};
use std::{io::Cursor, sync::Arc};

fn detail_png(edge: u32, seed: u32) -> library::Result<Vec<u8>> {
    let image = image::RgbImage::from_fn(edge, edge, |x, y| {
        let line = x % 23 < 2 || y % 29 < 2;
        image::Rgb(if line {
            [20, 20, 25]
        } else {
            [
                ((x / 5 + seed * 41) % 230 + 20) as u8,
                ((y / 7 + seed * 13) % 230 + 20) as u8,
                180,
            ]
        })
    });
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}
pub(crate) fn append_front(path: &std::path::Path, bytes: Vec<u8>) -> library::Result<()> {
    use lofty::file::{AudioFile, TaggedFileExt};
    let mut tagged = lofty::probe::Probe::open(path)
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())?;
    let tag = tagged
        .primary_tag_mut()
        .ok_or("Generated primary tag missing")?;
    tag.push_picture(
        lofty::picture::Picture::unchecked(bytes)
            .pic_type(lofty::picture::PictureType::CoverFront)
            .mime_type(lofty::picture::MimeType::Png)
            .description("full-size front")
            .build(),
    );
    tagged
        .save_to_path(path, lofty::config::WriteOptions::default())
        .map_err(|e| e.to_string().into())
}
pub fn prepare_repair(lib: &Arc<library::Library>) -> library::Result<Value> {
    if !lib.roots()?.is_empty() {
        return Err("Artwork repair requires a fresh generated profile".into());
    }
    let root = lib.profile.join("generated/Artwork repair");
    let mut fixtures = Vec::new();
    for (i, label) in [
        "Named folder alternatives",
        "Disc parent cover",
        "Embedded alternatives",
        "Embedded full source",
        "Explicit selection",
    ]
    .iter()
    .enumerate()
    {
        let folder = root.join(format!("{i} {label}"));
        let audio = folder.join(if i == 1 { "Disc 1/one.wav" } else { "one.wav" });
        fixtures::create_wav(&audio, 0.2)?;
        let full = detail_png(1400, i as u32)?;
        let mut small = Cursor::new(Vec::new());
        image::load_from_memory(&full)
            .map_err(|e| e.to_string())?
            .resize_exact(128, 128, image::imageops::FilterType::Lanczos3)
            .write_to(&mut small, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let small = small.into_inner();
        if i == 0 {
            std::fs::write(folder.join("cover.png"), &small).map_err(|e| e.to_string())?;
            std::fs::write(folder.join("folder.png"), &full).map_err(|e| e.to_string())?;
        }
        if i == 1 {
            std::fs::write(folder.join("cover.png"), &full).map_err(|e| e.to_string())?;
            std::fs::write(folder.join("Disc 1/cover.png"), &small).map_err(|e| e.to_string())?;
        }
        fixtures::tag(
            &audio,
            fixtures::Tags {
                title: label,
                artist: "Generated Quality Ensemble",
                album: label,
                genre: if i % 2 == 0 { "Ambient" } else { "Jazz" },
                year: 2026,
                track: 1,
                disc: 1,
                edition: "",
                picture: if i == 1 || i == 2 {
                    Some(small.clone())
                } else if i >= 3 {
                    Some(full.clone())
                } else {
                    None
                },
            },
        )?;
        if i == 2 {
            append_front(&audio, full.clone())?;
        }
        let high =
            library::artwork::cache(&lib.art_dir, &full)?.ok_or("Generated full cover missing")?;
        fixtures.push((label.to_string(), high, small));
    }
    lib.add_root(&root)?;
    lib.scan(None)?;
    let page = library::query::browse(lib, library::query::Request::default())?;
    let mut expected = Vec::new();
    let db = lib.connect()?;
    db.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| e.to_string())?;
    for (i, (label, high, small)) in fixtures.iter().enumerate() {
        let track = page
            .tracks
            .iter()
            .find(|track| &track.title == label)
            .ok_or("Generated track missing")?;
        if track.art_key.as_deref() != Some(high) {
            return Err(format!("Source selection is still wrong for {label}").into());
        }
        let old = if i == 4 {
            db.execute(
                "INSERT INTO selected_artwork(track_id,art_key) VALUES(?1,?2)",
                rusqlite::params![track.id, high],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "UPDATE library_tracks SET art_origin='selected' WHERE id=?1",
                [track.id],
            )
            .map_err(|e| e.to_string())?;
            high.clone()
        } else {
            // Two unrelated albums share a current tiny preview. They must
            // resolve to their own sources, despite master/completion markers.
            let old = format!("{:064x}", 10000 + if i == 1 { 0 } else { i });
            std::fs::write(lib.art_dir.join(format!("{old}.png")), small)
                .map_err(|e| e.to_string())?;
            std::fs::write(lib.art_dir.join(format!("{old}.hq")), b"v4")
                .map_err(|e| e.to_string())?;
            // Simulate the previous worker having already marked this attempt.
            std::fs::write(lib.art_dir.join(format!("{old}.upgrade")), b"checked")
                .map_err(|e| e.to_string())?;
            std::fs::write(lib.art_dir.join(format!("{old}.upgrade-v2")), b"checked")
                .map_err(|e| e.to_string())?;
            db.execute(
                "UPDATE library_tracks SET art_key=?1 WHERE id=?2",
                rusqlite::params![old, track.id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "UPDATE folders SET art_key=?1 WHERE art_key=?2",
                rusqlite::params![old, high],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "UPDATE library_groups SET art_key=?1 WHERE art_key=?2",
                rusqlite::params![old, high],
            )
            .map_err(|e| e.to_string())?;
            old
        };
        expected.push(json!({"label":label,"albumKey":track.album_key,"highKey":high,"oldKey":old,"selected":i==4}));
    }
    db.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(|e| e.to_string())?;
    db.execute("UPDATE library_meta SET value=(SELECT value FROM library_meta WHERE key='revision') WHERE key='summary_revision'",[]).map_err(|e|e.to_string())?;
    let revision: i64 = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='revision'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    db.execute_batch("COMMIT").map_err(|e| e.to_string())?;
    let report = json!({"passed":true,"expected":expected,"fixtureRevision":revision,"sourceEdge":1400,"legacyEdge":128});
    std::fs::write(
        lib.profile.join("artwork-repair-fixtures.json"),
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
pub fn prepare(lib: &Arc<library::Library>) -> library::Result<Value> {
    if !lib.roots()?.is_empty() {
        return Err("Artwork verification requires a fresh generated profile".into());
    }
    let root = lib.profile.join("generated/Artwork performance");
    let began = std::time::Instant::now();
    let mut source_bytes = 0;
    let mut largest_source_bytes = 0;
    for i in 0..180u32 {
        let folder = root.join(format!("Detail {i:03}"));
        let audio = folder.join("tone.wav");
        fixtures::create_wav(&audio, 0.1)?;
        let edge = if i == 0 { 3000 } else { 1024 };
        let image = image::RgbImage::from_fn(edge, edge, |x, y| {
            if i > 0 && i % 3 == 0 {
                // Photo-like entropy exercises multi-megabyte sources rather
                // than only trivially compressed gradients/solid colors.
                let mut noise = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b) ^ i;
                noise = (noise ^ (noise >> 16)).wrapping_mul(0x7feb352d);
                noise = (noise ^ (noise >> 15)).wrapping_mul(0x846ca68b);
                noise ^= noise >> 16;
                return image::Rgb([noise as u8, (noise >> 8) as u8, (noise >> 16) as u8]);
            }
            let stripe = if (x / 13 + y / 17 + i) % 7 == 0 {
                210
            } else {
                20
            };
            image::Rgb([
                ((x / 3 + i * 11) % 256) as u8,
                ((y / 4 + i * 29) % 256) as u8,
                stripe,
            ])
        });
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        source_bytes += png.get_ref().len();
        largest_source_bytes = largest_source_bytes.max(png.get_ref().len());
        if i != 0 {
            std::fs::write(folder.join("cover.png"), png.get_ref()).map_err(|e| e.to_string())?;
        }
        fixtures::tag(
            &audio,
            fixtures::Tags {
                title: "Detail tone",
                artist: "Generated Detail Ensemble",
                album: &format!("Detail {i:03}"),
                genre: if i % 2 == 0 { "Ambient" } else { "Jazz" },
                year: 2026,
                track: 1,
                disc: 1,
                edition: "",
                picture: if i == 0 { Some(png.into_inner()) } else { None },
            },
        )?;
    }
    lib.add_root(&root)?;
    lib.scan(None)?;
    Ok(
        json!({"passed":true,"albums":180,"uniqueCovers":180,"sourceEdges":[1024,3000],"sourceBytes":source_bytes,"largestSourceBytes":largest_source_bytes,"prepareMs":began.elapsed().as_secs_f64()*1000.,"network":"none"}),
    )
}
