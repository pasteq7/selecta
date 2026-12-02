use super::*;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Cursor, Read, Seek};

pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
// The UI asks for one of these physical-pixel edges; 1024 is served from the master.
pub const SIZES: [u32; 4] = [192, 384, 768, 1024];
// Cached covers are JPEG: album art is photographic, so lossless PNG cost ~10x the disk
// for no visible gain. 1024 px keeps covers sharp at every size the app shows.
pub const MASTER_MAX: u32 = 1024;
const JPEG_QUALITY: u8 = 88;
// v4 audits source selection as well as the cached image's dimensions. Existing
// v3 masters/variants remain usable while their source is checked once.
pub const QUALITY_MARKER: &[u8] = b"v4";
static LOCKS: std::sync::LazyLock<[Mutex<()>; 16]> =
    std::sync::LazyLock::new(|| std::array::from_fn(|_| Mutex::new(())));
pub fn valid_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn master_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.jpg"))
}
// Masters written before the JPEG cache; read until the background conversion runs.
fn legacy_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.png"))
}
fn variant_path(dir: &Path, key: &str, size: u32) -> PathBuf {
    dir.join(format!("{key}.s{size}-v2.jpg"))
}
pub fn has_master(dir: &Path, key: &str) -> bool {
    master_path(dir, key).is_file() || legacy_path(dir, key).is_file()
}
/// The cached master and whether it is a legacy PNG. The JPEG is checked again after the
/// PNG because the conversion publishes the JPEG before it removes the PNG.
fn master_bytes(dir: &Path, key: &str) -> Result<Option<(Vec<u8>, bool)>> {
    if let Some(bytes) = read_bytes(&master_path(dir, key))? {
        return Ok(Some((bytes, false)));
    }
    if let Some(bytes) = read_bytes(&legacy_path(dir, key))? {
        return Ok(Some((bytes, true)));
    }
    Ok(read_bytes(&master_path(dir, key))?.map(|bytes| (bytes, false)))
}
fn encode_jpeg(image: &image::DynamicImage) -> Result<Vec<u8>> {
    // JPEG has no alpha: composite transparent covers over black.
    let rgb = if image.color().has_alpha() {
        let rgba = image.to_rgba8();
        image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let p = rgba.get_pixel(x, y);
            let a = u16::from(p[3]);
            image::Rgb([0, 1, 2].map(|c| ((u16::from(p[c]) * a + 127) / 255) as u8))
        })
    } else {
        image.to_rgb8()
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(err)?;
    Ok(out)
}
fn write_atomic(dir: &Path, path: &Path, temp_name: &str, bytes: &[u8]) -> Result<()> {
    crate::profile::reject_reparse(path)?;
    let temp = dir.join(temp_name);
    crate::profile::reject_reparse(&temp)?;
    std::fs::write(&temp, bytes).map_err(err)?;
    std::fs::rename(temp, path).map_err(err)
}
pub fn source_quality(bytes: &[u8]) -> Option<(u32, u64)> {
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
        return None;
    }
    let (w, h) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    (w > 0 && h > 0 && w <= 8192 && h <= 8192).then_some((w.min(h), u64::from(w) * u64::from(h)))
}
fn mark_quality(dir: &Path, key: &str) -> Result<()> {
    let marker = dir.join(format!("{key}.hq"));
    crate::profile::reject_reparse(&marker)?;
    // Every track of an album embeds the same cover; only write the marker once.
    if std::fs::read(&marker).is_ok_and(|current| current == QUALITY_MARKER) {
        return Ok(());
    }
    std::fs::write(marker, QUALITY_MARKER).map_err(err)
}
fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    crate::profile::reject_reparse(path)?;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(e)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Artwork exceeds its bound".into());
    }
    Ok(Some(bytes))
}
fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(err)
}
fn save_variant(dir: &Path, key: &str, size: u32, image: &image::DynamicImage) -> Result<Vec<u8>> {
    // Match the UI's centered square crop at full physical-pixel resolution.
    // Never enlarge a small source to pretend it contains additional detail.
    let edge = size.min(image.width()).min(image.height());
    let resized = image.resize_to_fill(edge, edge, image::imageops::FilterType::Lanczos3);
    write_variant(dir, key, size, &resized)
}
fn write_variant(
    dir: &Path,
    key: &str,
    size: u32,
    resized: &image::DynamicImage,
) -> Result<Vec<u8>> {
    let bytes = encode_jpeg(resized)?;
    // Per-key admission below and scan ownership prevent partial-file readers.
    write_atomic(
        dir,
        &variant_path(dir, key, size),
        &format!("{key}.s{size}-v2.partial"),
        &bytes,
    )?;
    Ok(bytes)
}
pub fn variant(dir: &Path, key: &str, size: u32) -> Result<Option<Vec<u8>>> {
    if !valid_key(key) || !SIZES.contains(&size) {
        return Err("Invalid artwork request".into());
    }
    let path = variant_path(dir, key, size);
    if let Some(bytes) = read_bytes(&path)? {
        return Ok(Some(bytes));
    }
    // Bound concurrent generation and coalesce identical native requests.
    let _lock = LOCKS[key.as_bytes()[0] as usize % 16].lock().map_err(err)?;
    if let Some(bytes) = read_bytes(&path)? {
        return Ok(Some(bytes));
    }
    let Some((bytes, legacy)) = master_bytes(dir, key)? else {
        return Ok(None);
    };
    let (width, height) = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(err)?
        .into_dimensions()
        .map_err(err)?;
    // A square JPEG master that fits is served as is, without a duplicate file.
    if !legacy && width == height && width <= size {
        return Ok(Some(bytes));
    }
    let image = decode(&bytes)?;
    save_variant(dir, key, size, &image).map(Some)
}

pub fn palette(dir: &Path, key: &str) -> Result<Option<String>> {
    if key.len() != 64
        || !key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("Invalid artwork identifier".into());
    }
    let cached = dir.join(format!("{key}.palette"));
    crate::profile::reject_reparse(&cached)?;
    if let Ok(color) = std::fs::read_to_string(&cached) {
        if color.len() == 7
            && color.starts_with('#')
            && color[1..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Ok(Some(color));
        }
    }
    let Some(bytes) = variant(dir, key, SIZES[0])? else {
        return Ok(None);
    };
    let image = decode(&bytes)?.thumbnail(32, 32).to_rgba8();
    let mut bins = std::collections::HashMap::<u16, (u32, u32, u32, u32)>::new();
    for p in image.pixels() {
        if p[3] < 128 {
            continue;
        }
        let key = ((p[0] as u16 >> 4) << 8) | ((p[1] as u16 >> 4) << 4) | (p[2] as u16 >> 4);
        let bin = bins.entry(key).or_default();
        bin.0 += 1;
        bin.1 += u32::from(p[0]);
        bin.2 += u32::from(p[1]);
        bin.3 += u32::from(p[2]);
    }
    let color = bins
        .values()
        .max_by_key(|v| v.0)
        .map(|v| format!("#{:02x}{:02x}{:02x}", v.1 / v.0, v.2 / v.0, v.3 / v.0));
    if let Some(color) = &color {
        std::fs::write(cached, color).map_err(err)?;
    }
    Ok(color)
}

pub fn cache(dir: &Path, bytes: &[u8]) -> Result<Option<String>> {
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    hash.update(b"selecta-artwork-2048-v3");
    hash.update(bytes);
    let key = hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let _lock = LOCKS[key.as_bytes()[0] as usize % 16].lock().map_err(err)?;
    crate::profile::reject_reparse(&master_path(dir, &key))?;
    crate::profile::reject_reparse(&legacy_path(dir, &key))?;
    if has_master(dir, &key) {
        mark_quality(dir, &key)?;
        return Ok(Some(key));
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(err)?;
    let image = decoded.resize(
        decoded.width().min(MASTER_MAX),
        decoded.height().min(MASTER_MAX),
        image::imageops::FilterType::Lanczos3,
    );
    let jpeg = encode_jpeg(&image)?;
    if jpeg.len() as u64 > MAX_BYTES {
        return Ok(None);
    }
    write_atomic(
        dir,
        &master_path(dir, &key),
        &format!("{key}.partial"),
        &jpeg,
    )?;
    mark_quality(dir, &key)?;
    // The common grid sizes are ready before the scan publishes this pointer. Each is
    // downscaled from the next larger square instead of the full master: the crop is the
    // same centred square, and resampling ~384 px instead of ~1024 px is far cheaper.
    let mut source = std::borrow::Cow::Borrowed(&image);
    for size in [384, 192] {
        if image.width().max(image.height()) > size || image.width() != image.height() {
            let edge = size.min(source.width()).min(source.height());
            let resized = source.resize_to_fill(edge, edge, image::imageops::FilterType::Lanczos3);
            write_variant(dir, &key, size, &resized)?;
            source = std::borrow::Cow::Owned(resized);
        }
    }
    Ok(Some(key))
}
/// One-time migration: convert PNG masters (shrinking any above `MASTER_MAX`) to JPEG under
/// the same key and delete the old PNG tiles. Keys do not change, so library pointers stay
/// valid. Runs in the background; a marker file records completion.
pub fn convert_masters(dir: &Path, should_stop: impl Fn() -> bool) -> Result<()> {
    let marker = dir.join(".jpeg-v1");
    if marker.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(err)?.flatten() {
        if should_stop() {
            return Ok(());
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        // Old derived tiles: `{key}.s{size}-v1.png`.
        if name.ends_with("-v1.png") && name.get(..64).is_some_and(valid_key) {
            if crate::profile::reject_reparse(&path).is_ok() {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        let Some(key) = name.strip_suffix(".png").filter(|k| valid_key(k)) else {
            continue;
        };
        let _lock = LOCKS[key.as_bytes()[0] as usize % 16].lock().map_err(err)?;
        if !master_path(dir, key).is_file() {
            let Some(bytes) = read_bytes(&path)? else {
                continue;
            };
            let Ok(image) = decode(&bytes) else {
                continue;
            };
            let image = if image.width().max(image.height()) > MASTER_MAX {
                image.resize(
                    MASTER_MAX,
                    MASTER_MAX,
                    image::imageops::FilterType::Lanczos3,
                )
            } else {
                image
            };
            let Ok(jpeg) = encode_jpeg(&image) else {
                continue;
            };
            write_atomic(
                dir,
                &master_path(dir, key),
                &format!("{key}.partial"),
                &jpeg,
            )?;
        }
        crate::profile::reject_reparse(&path)?;
        let _ = std::fs::remove_file(&path);
    }
    let _ = std::fs::remove_file(dir.join(".shrink-v1"));
    std::fs::write(marker, b"done").map_err(err)
}
const COVER_STEMS: [&str; 5] = ["cover", "folder", "front", "album", "artwork"];
const IMAGE_EXTS: [&str; 3] = ["jpg", "jpeg", "png"];
fn probe(
    root: &Path,
    folder: &Path,
    name: &str,
    candidates: &mut Vec<std::fs::File>,
    stamp: &mut String,
) -> Result<()> {
    let path = folder.join(name);
    if !path.is_file() {
        return Ok(());
    }
    let Ok(file) = super::safe_fs::open(root, &path) else {
        return Ok(());
    };
    let meta = file.metadata().map_err(err)?;
    if meta.len() > 10 * 1024 * 1024 {
        return Ok(());
    }
    stamp.push_str(&format!(
        ":{}:{}:{:?}",
        name,
        meta.len(),
        meta.modified().map_err(err)?
    ));
    candidates.push(file);
    Ok(())
}
pub fn folder(
    root: &Path,
    folder: &Path,
    dir: &Path,
    old_key: Option<String>,
    old_stamp: Option<String>,
) -> Result<(Option<String>, String)> {
    let mut candidates = Vec::new();
    let mut stamp = String::from("v6");
    // Conventional names win; any other image is used only when none exist.
    for stem in COVER_STEMS {
        for ext in IMAGE_EXTS {
            probe(
                root,
                folder,
                &format!("{stem}.{ext}"),
                &mut candidates,
                &mut stamp,
            )?;
        }
    }
    if candidates.is_empty() {
        let mut others: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                Path::new(n)
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| IMAGE_EXTS.iter().any(|e| x.eq_ignore_ascii_case(e)))
            })
            .collect();
        others.sort();
        others.truncate(16);
        for name in others {
            probe(root, folder, &name, &mut candidates, &mut stamp)?;
        }
    }
    if old_stamp.as_deref() == Some(&stamp)
        && old_key.as_ref().is_some_and(|key| has_master(dir, key))
    {
        return Ok((old_key, stamp));
    }
    let mut ranked = Vec::new();
    for mut file in candidates {
        // Probe headers through the validated held file; only the best decodable
        // source is then fully read/resized. Unchanged scans skip even this probe.
        let dimensions = image::ImageReader::new(BufReader::new(&mut file))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        if let Some((w, h)) =
            dimensions.filter(|(w, h)| *w > 0 && *h > 0 && *w <= 8192 && *h <= 8192)
        {
            file.rewind().map_err(err)?;
            ranked.push(((w.min(h), u64::from(w) * u64::from(h)), file));
        }
    }
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, file) in ranked {
        let mut bytes = Vec::new();
        file.take(10 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if let Ok(Some(key)) = cache(dir, &bytes) {
            return Ok((Some(key), stamp));
        }
    }
    Ok((None, stamp))
}
pub fn read(dir: &Path, key: &str) -> Result<Option<String>> {
    if key.len() != 64
        || !key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("Invalid thumbnail identifier".into());
    }
    let Some((bytes, legacy)) = master_bytes(dir, key)? else {
        return Ok(None);
    };
    Ok(Some(format!(
        "data:image/{};base64,{}",
        if legacy { "png" } else { "jpeg" },
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )))
}

// Prefer real resolution when a folder cover competes with a small embedded thumbnail.
pub fn prefer_embedded(dir: &Path, embedded: &str, folder: Option<&str>) -> bool {
    let quality = |key: &str| -> (u32, u64) {
        if key.len() != 64
            || !key
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return (0, 0);
        }
        let path = if master_path(dir, key).is_file() {
            master_path(dir, key)
        } else {
            legacy_path(dir, key)
        };
        if crate::profile::reject_reparse(&path).is_err() {
            return (0, 0);
        }
        image::image_dimensions(path)
            .map(|(w, h)| (w.min(h), u64::from(w) * u64::from(h)))
            .unwrap_or((0, 0))
    };
    quality(embedded) >= folder.map(quality).unwrap_or((0, 0))
}
