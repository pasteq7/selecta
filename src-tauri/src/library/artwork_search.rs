//! Explicit catalog image search. Fixed endpoints and allowlisted image hosts; no renderer URLs.
use super::*;
use serde_json::Value;

fn host_allowed(host: &str) -> bool {
    [".mzstatic.com", ".dzcdn.net", ".archive.org"]
        .iter()
        .any(|s| host.ends_with(s))
        || host == "coverartarchive.org"
        || host == "archive.org"
}
pub(super) fn client() -> Result<reqwest::Client> {
    // Redirects are followed only to https image hosts on the fixed allowlist
    // (Cover Art Archive redirects to archive.org).
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        let url = attempt.url();
        if attempt.previous().len() < 5
            && url.scheme() == "https"
            && url.host_str().is_some_and(host_allowed)
            && url.port().is_none()
        {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    reqwest::Client::builder()
        .no_proxy()
        .redirect(policy)
        .timeout(Duration::from_secs(15))
        .user_agent("Selecta/0.0 artwork search")
        .build()
        .map_err(err)
}
pub(super) async fn bounded(response: reqwest::Response, maximum: usize) -> Result<Vec<u8>> {
    let mut response = response.error_for_status().map_err(err)?;
    if response
        .content_length()
        .is_some_and(|n| n > maximum as u64)
    {
        return Err("Artwork response exceeds its bound".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        if bytes.len() + chunk.len() > maximum {
            return Err("Artwork response exceeds its bound".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
/// Validates an image URL returned by a catalog against the fixed host list.
pub(super) fn checked_url(raw: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(raw).map_err(err)?;
    if url.scheme() != "https"
        || !url.host_str().is_some_and(host_allowed)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("Artwork catalog returned an unsupported image host".into());
    }
    Ok(url)
}
fn image_url(raw: &str, size: u32) -> Result<String> {
    let url = checked_url(raw)?;
    if !url.host_str().is_some_and(|h| h.ends_with(".mzstatic.com")) {
        return Err("Artwork catalog returned an unsupported image host".into());
    }
    Ok(raw.replace("100x100bb", &format!("{size}x{size}bb")))
}
fn album(lib: &Library, key: &str) -> Result<(String, String)> {
    if key.len() > 8192 {
        return Err("Invalid album identifier".into());
    }
    lib.connect()?.query_row("SELECT min(album_artist),min(album) FROM library_tracks WHERE removed=0 AND album_key=? HAVING count(*)>0",[key],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)
}
struct Candidate {
    id: String,
    artist: String,
    title: String,
    thumb: String,
}
pub(super) async fn get_json(client: &reqwest::Client, url: reqwest::Url) -> Result<Value> {
    let bytes = bounded(client.get(url).send().await.map_err(err)?, 512 * 1024).await?;
    serde_json::from_slice(&bytes).map_err(err)
}
async fn itunes_candidates(client: &reqwest::Client, query: &str) -> Result<Vec<Candidate>> {
    let mut endpoint = reqwest::Url::parse("https://itunes.apple.com/search").map_err(err)?;
    endpoint
        .query_pairs_mut()
        .extend_pairs([("term", query), ("entity", "album"), ("limit", "6")]);
    let json = get_json(client, endpoint).await?;
    let mut out = vec![];
    for row in json["results"]
        .as_array()
        .ok_or("Invalid data")?
        .iter()
        .take(6)
    {
        let (Some(id), Some(raw)) = (
            row["collectionId"].as_u64().filter(|i| *i > 0),
            row["artworkUrl100"].as_str(),
        ) else {
            continue;
        };
        let Ok(thumb) = image_url(raw, 300) else {
            continue;
        };
        out.push(Candidate {
            id: format!("itunes:{id}"),
            artist: text(row["artistName"].as_str().unwrap_or("Unknown artist")),
            title: text(row["collectionName"].as_str().unwrap_or("Unknown album")),
            thumb,
        });
    }
    Ok(out)
}
async fn deezer_candidates(client: &reqwest::Client, query: &str) -> Result<Vec<Candidate>> {
    let mut endpoint = reqwest::Url::parse("https://api.deezer.com/search/album").map_err(err)?;
    endpoint
        .query_pairs_mut()
        .extend_pairs([("q", query), ("limit", "6")]);
    let json = get_json(client, endpoint).await?;
    let mut out = vec![];
    for row in json["data"]
        .as_array()
        .ok_or("Invalid data")?
        .iter()
        .take(6)
    {
        let (Some(id), Some(thumb)) = (
            row["id"].as_u64().filter(|i| *i > 0),
            row["cover_medium"].as_str(),
        ) else {
            continue;
        };
        if checked_url(thumb).is_err() {
            continue;
        }
        out.push(Candidate {
            id: format!("deezer:{id}"),
            artist: text(row["artist"]["name"].as_str().unwrap_or("Unknown artist")),
            title: text(row["title"].as_str().unwrap_or("Unknown album")),
            thumb: thumb.to_owned(),
        });
    }
    Ok(out)
}
pub(super) fn is_mbid(id: &str) -> bool {
    id.len() == 36
        && id
            .chars()
            .all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c))
}
async fn musicbrainz_candidates(client: &reqwest::Client, query: &str) -> Result<Vec<Candidate>> {
    // Lucene syntax characters would make the query fail; search plain words.
    let plain: String = query
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut endpoint =
        reqwest::Url::parse("https://musicbrainz.org/ws/2/release-group/").map_err(err)?;
    endpoint.query_pairs_mut().extend_pairs([
        ("query", plain.as_str()),
        ("fmt", "json"),
        ("limit", "6"),
    ]);
    let json = get_json(client, endpoint).await?;
    let mut out = vec![];
    for row in json["release-groups"]
        .as_array()
        .ok_or("Invalid data")?
        .iter()
        .take(6)
    {
        let Some(id) = row["id"].as_str().filter(|i| is_mbid(i)) else {
            continue;
        };
        let artist = row["artist-credit"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["name"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "Unknown artist".into());
        out.push(Candidate {
            id: format!("mb:{id}"),
            artist: text(&artist),
            title: text(row["title"].as_str().unwrap_or("Unknown album")),
            thumb: format!("https://coverartarchive.org/release-group/{id}/front-250"),
        });
    }
    Ok(out)
}
async fn with_thumbnails(
    lib: &Library,
    client: &reqwest::Client,
    source: &str,
    candidates: Result<Vec<Candidate>>,
) -> (Vec<Value>, Option<String>) {
    let candidates = match candidates {
        Ok(c) => c,
        Err(e) => return (vec![], Some(format!("{source}: {e}"))),
    };
    let mut out = vec![];
    for c in candidates {
        let Ok(response) = client.get(&c.thumb).send().await else {
            continue;
        };
        let Ok(bytes) = bounded(response, 2 * 1024 * 1024).await else {
            continue;
        };
        let dir = lib.art_dir.clone();
        let Ok(Some(art)) = super::blocking(move || artwork::cache(&dir, &bytes)).await else {
            continue;
        };
        out.push(serde_json::json!({"id":c.id,"source":source,"artist":c.artist,"title":c.title,"artKey":art}));
    }
    (out, None)
}
pub async fn search(lib: &Library, key: &str, query: &str) -> Result<serde_json::Value> {
    let (artist, title) = album(lib, key)?;
    if query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err("Search must contain at most 256 plain characters".into());
    }
    let query = if query.trim().is_empty() {
        format!("{artist} {title}")
    } else {
        query.trim().to_owned()
    };
    let client = client()?;
    let results = tokio::join!(
        async {
            let c = itunes_candidates(&client, &query).await;
            with_thumbnails(lib, &client, "Apple Music", c).await
        },
        async {
            let c = deezer_candidates(&client, &query).await;
            with_thumbnails(lib, &client, "Deezer", c).await
        },
        async {
            let c = musicbrainz_candidates(&client, &query).await;
            with_thumbnails(lib, &client, "MusicBrainz", c).await
        }
    );
    let mut lists = vec![];
    let mut failures = vec![];
    for (rows, failed) in [results.0, results.1, results.2] {
        failures.extend(failed);
        lists.push(rows);
    }
    // Interleave so the best match from each source is visible first.
    let mut merged = vec![];
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for rows in &lists {
            if let Some(row) = rows.get(i) {
                merged.push(row.clone());
            }
        }
    }
    if merged.is_empty() && failures.len() == 3 {
        return Err(format!("Artwork sources are unreachable ({})", failures.join("; ")).into());
    }
    Ok(serde_json::json!({"choices":merged,"failed":failures}))
}
async fn full_image(client: &reqwest::Client, id: &str) -> Result<Vec<u8>> {
    let (source, reference) = id.split_once(':').ok_or("Invalid catalog album")?;
    let url = match source {
        "itunes" => {
            let n: u64 = reference.parse().map_err(err)?;
            if n == 0 || n > i64::MAX as u64 {
                return Err("Invalid catalog album".into());
            }
            let mut endpoint =
                reqwest::Url::parse("https://itunes.apple.com/lookup").map_err(err)?;
            endpoint.query_pairs_mut().append_pair("id", reference);
            let json = get_json(client, endpoint).await?;
            let row = json["results"]
                .as_array()
                .and_then(|rows| {
                    rows.iter().find(|r| {
                        r["collectionId"].as_u64() == Some(n) && r["wrapperType"] == "collection"
                    })
                })
                .ok_or("Selected catalog album is unavailable")?;
            image_url(
                row["artworkUrl100"]
                    .as_str()
                    .ok_or("Selected image is unavailable")?,
                1000,
            )?
        }
        "deezer" => {
            let n: u64 = reference.parse().map_err(err)?;
            if n == 0 || n > i64::MAX as u64 {
                return Err("Invalid catalog album".into());
            }
            let json = get_json(
                client,
                reqwest::Url::parse(&format!("https://api.deezer.com/album/{n}")).map_err(err)?,
            )
            .await?;
            let raw = json["cover_xl"]
                .as_str()
                .or_else(|| json["cover_big"].as_str())
                .ok_or("Selected image is unavailable")?;
            checked_url(raw)?.to_string()
        }
        "mb" => {
            if !is_mbid(reference) {
                return Err("Invalid catalog album".into());
            }
            format!("https://coverartarchive.org/release-group/{reference}/front-1200")
        }
        _ => return Err("Invalid catalog album".into()),
    };
    bounded(client.get(url).send().await.map_err(err)?, 10 * 1024 * 1024).await
}
/// Downloads the full-size cover of a catalog result, for [`use_image`].
pub async fn download(lib: &Library, key: &str, id: &str) -> Result<Vec<u8>> {
    album(lib, key)?;
    if id.len() > 64 {
        return Err("Invalid catalog album".into());
    }
    let client = client()?;
    full_image(&client, id).await
}
/// Applies image bytes the user supplied (file picker, drop or paste) or a
/// catalog returned. Undecodable or oversized data is rejected.
pub fn use_image(lib: &Library, key: &str, bytes: &[u8]) -> Result<Option<String>> {
    album(lib, key)?;
    let bytes = bytes.to_vec();
    let art = artwork::cache(&lib.art_dir, &bytes)?
        .ok_or("That file is not a usable image (JPEG, PNG, WebP or similar, up to 10 MB)")?;
    apply(lib, key, &art)?;
    // The app cache always keeps the image; the album folder copy is opt-in.
    Ok(save_to_folder(lib, key, &bytes, replace_existing(lib))
        .unwrap_or_else(|e| Some(format!("Artwork applied; folder copy skipped: {e}"))))
}
const COVER_NAMES: [&str; 3] = ["cover.jpg", "cover.jpeg", "cover.png"];
/// Album folder (inside its music root) when the folder-copy option is on.
fn folder_dir(lib: &Library, key: &str) -> Result<Option<std::path::PathBuf>> {
    let db = lib.connect()?;
    let on: bool = db
        .query_row(
            "SELECT value FROM library_meta WHERE key='save_artwork_to_folders'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !on {
        return Ok(None);
    }
    let (root, folder): (String, String) = db
        .query_row(
            "SELECT r.path,f.relative FROM library_tracks t JOIN roots r ON r.id=t.root_id JOIN folders f ON f.id=t.folder_id WHERE t.album_key=?1 AND t.removed=0 ORDER BY t.id LIMIT 1",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let relative = Path::new(&folder);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Album folder is outside its music root".into());
    }
    let dir = Path::new(&root).join(relative);
    crate::profile::reject_reparse(&dir)?;
    Ok(Some(dir))
}
/// "Replace existing folder cover" setting (off by default).
fn replace_existing(lib: &Library) -> bool {
    lib.connect()
        .and_then(|db| {
            db.query_row(
                "SELECT value FROM library_meta WHERE key='replace_folder_artwork'",
                [],
                |r| r.get(0),
            )
            .map_err(err)
        })
        .unwrap_or(false)
}
/// Opt-in copy of chosen artwork as cover.jpg/png. An existing cover is left
/// unchanged unless `replace` is set; replacing writes the new file beside it,
/// keeps the old one as `<name>.<time>.bak`, and restores it on failure.
pub(super) fn save_to_folder(
    lib: &Library,
    key: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<Option<String>> {
    let Some(dir) = folder_dir(lib, key)? else {
        return Ok(None);
    };
    let ext = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Png) => "png",
        _ => {
            return Ok(Some(
                "Artwork applied; it is not JPEG or PNG, so it stays in the app cache only.".into(),
            ))
        }
    };
    let existing = COVER_NAMES.iter().find(|n| dir.join(n).exists());
    if existing.is_some() && !replace {
        return Ok(Some(
            "Artwork applied; the album folder already has a cover file, which was left unchanged."
                .into(),
        ));
    }
    let name = format!("cover.{ext}");
    let path = dir.join(&name);
    crate::profile::reject_reparse(&path)?;
    // Write to a temp name first so a failure never damages the old cover.
    let temp = dir.join(format!("{name}.selecta-new"));
    crate::profile::reject_reparse(&temp)?;
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
    {
        Ok(file) => file,
        Err(e) => {
            return Ok(Some(format!(
                "Artwork applied; the album folder is not writable ({e}), so it stays in the app cache only."
            )))
        }
    };
    use std::io::Write;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&temp);
        return Ok(Some(format!(
            "Artwork applied; writing {name} failed ({e})."
        )));
    }
    drop(file);
    let mut backup = None;
    if let Some(old_name) = existing {
        let old = dir.join(old_name);
        crate::profile::reject_reparse(&old)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let kept = dir.join(format!("{old_name}.{stamp}.bak"));
        if kept.exists() || std::fs::rename(&old, &kept).is_err() {
            let _ = std::fs::remove_file(&temp);
            return Ok(Some(
                "Artwork applied; the old folder cover could not be backed up, so it was left unchanged."
                    .into(),
            ));
        }
        backup = Some((old, kept));
    }
    if let Err(e) = std::fs::rename(&temp, &path) {
        let _ = std::fs::remove_file(&temp);
        if let Some((old, kept)) = backup {
            let _ = std::fs::rename(kept, old);
        }
        return Ok(Some(format!(
            "Artwork applied; writing {name} failed ({e}); the old cover was restored."
        )));
    }
    Ok(Some(match backup {
        Some((_, kept)) => format!(
            "Artwork applied; {name} in the album folder was replaced (old copy kept as {}).",
            kept.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("a .bak file")
        ),
        None => format!("Artwork applied and saved as {name} in the album folder."),
    }))
}
pub fn apply(lib: &Library, key: &str, art: &str) -> Result<()> {
    album(lib, key)?;
    if artwork::read(&lib.art_dir, art)?.is_none() {
        return Err("Selected artwork is unavailable".into());
    }
    let db = lib.connect()?;
    db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
    db.execute("INSERT INTO selected_artwork(track_id,art_key) SELECT id,?1 FROM library_tracks WHERE album_key=?2 AND removed=0 ON CONFLICT(track_id) DO UPDATE SET art_key=excluded.art_key",params![art,key]).map_err(err)?;
    db.execute("UPDATE library_tracks SET art_key=?1,art_origin='selected' WHERE album_key=?2 AND removed=0",params![art,key]).map_err(err)?;
    db.execute(
        "UPDATE library_meta SET value=value+1 WHERE key='revision'",
        [],
    )
    .map_err(err)?;
    groups::rebuild(&db)?;
    db.execute_batch("COMMIT").map_err(err)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_hosts_and_ids_are_fixed() {
        assert!(checked_url("https://e-cdns-images.dzcdn.net/a.jpg").is_ok());
        assert!(checked_url("https://ia800000.us.archive.org/a.jpg").is_ok());
        assert!(checked_url("https://archive.org.evil.test/a.jpg").is_err());
        assert!(checked_url("http://cdn-images.dzcdn.net/a.jpg").is_err());
        assert!(is_mbid("76df3287-6cda-33eb-8e9a-044b5e15ffdd"));
        assert!(!is_mbid("../../etc"));
    }
    #[test]
    fn image_hosts_are_fixed() {
        assert!(
            image_url("https://is1-ssl.mzstatic.com/image/100x100bb.jpg", 1000)
                .unwrap()
                .contains("1000x1000")
        );
        for url in [
            "http://is1.mzstatic.com/a",
            "https://is1.mzstatic.com.evil.test/a",
            "https://user@is1.mzstatic.com/a",
            "https://127.0.0.1/a",
            "https://is1.mzstatic.com:444/a",
        ] {
            assert!(image_url(url, 1000).is_err(), "{url}");
        }
    }
}
