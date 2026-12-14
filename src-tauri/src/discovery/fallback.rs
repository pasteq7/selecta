//! Preview fallbacks for releases the official catalogs miss: Bandcamp streams,
//! MusicBrainz links, other Apple storefronts, artist samples and an opt-in
//! YouTube clip through the user's own yt-dlp. Every step is soft: a failure
//! skips to the next source and never changes the catalog match status.
use super::*;
use catalog::identity;

pub(super) struct Clip {
    pub provider: &'static str,
    pub url: String,
    pub title: String,
    pub page: Option<String>,
    pub artwork: Option<String>,
    pub matched: &'static str,
    /// Deezer track id, so an expiring Deezer link can be renewed.
    pub track: Option<i64>,
}

fn https_host(raw: &str, suffix: &str) -> Option<tauri::Url> {
    let u = tauri::Url::parse(raw).ok()?;
    (u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && u.host_str()
            .is_some_and(|h| h == suffix.trim_start_matches('.') || h.ends_with(suffix)))
    .then_some(u)
}
pub(super) fn bandcamp_page(raw: &str) -> bool {
    https_host(raw, ".bandcamp.com")
        .is_some_and(|u| u.path().starts_with("/album/") || u.path().starts_with("/track/"))
}
pub(super) fn youtube_url(raw: &str) -> Option<String> {
    let u = tauri::Url::parse(raw).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.port().is_some() {
        return None;
    }
    let id = match u.host_str()? {
        "www.youtube.com" | "youtube.com" | "music.youtube.com" | "m.youtube.com"
            if u.path() == "/watch" =>
        {
            u.query_pairs().find(|(k, _)| k == "v")?.1.into_owned()
        }
        "youtu.be" => u.path().trim_start_matches('/').to_owned(),
        _ => return None,
    };
    (id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| format!("https://www.youtube.com/watch?v={id}"))
}
fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
/// Track title and stream URL pairs from a Bandcamp album or track page.
pub(super) fn bandcamp_tracks(html: &str) -> Vec<(String, String)> {
    let Some(start) = html.find("data-tralbum=\"") else {
        return vec![];
    };
    let rest = &html[start + 14..];
    let Some(end) = rest.find('"') else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<Value>(&unescape(&rest[..end])) else {
        return vec![];
    };
    v["trackinfo"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| {
                    let url = t["file"]["mp3-128"].as_str()?;
                    https_host(url, ".bcbits.com")?;
                    Some((t["title"].as_str().unwrap_or("").to_owned(), url.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}
/// Prefer the AI's key track, then the requested track, then the first streamable one.
fn pick<'a>(c: &Candidate, tracks: &'a [(String, String)]) -> Option<&'a (String, String)> {
    let wanted = if c.kind == "track" {
        Some(c.title.as_str())
    } else {
        c.key_track.as_deref()
    };
    wanted
        .and_then(|w| tracks.iter().find(|(t, _)| norm(t) == norm(w)))
        .or_else(|| (c.kind != "track").then(|| tracks.first()).flatten())
}
pub(super) fn key_first(c: &Candidate, title: &str) -> bool {
    c.key_track
        .as_deref()
        .is_none_or(|k| norm(k) != norm(title))
}
fn lucene(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '"' | '\\')).collect()
}
/// Find `exe` on the absolute PATH entries or in `%LOCALAPPDATA%\Microsoft\<extra>`.
pub(super) fn find_exe(exe: &str, extra: &[&str]) -> Option<PathBuf> {
    let mut dirs = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|d| d.is_absolute())
        .collect::<Vec<_>>();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            extra
                .iter()
                .fold(PathBuf::from(local).join("Microsoft"), |p, d| p.join(d)),
        );
    }
    dirs.into_iter().map(|d| d.join(exe)).find(|p| p.is_file())
}
pub(super) fn yt_dlp() -> Option<PathBuf> {
    find_exe("yt-dlp.exe", &["WinGet", "Links"]).or_else(|| {
        // If winget cannot create a link, it adds the package directory to the registry PATH.
        // A running Selecta still has its old PATH, so look in the portable package roots too.
        let user = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("Microsoft/WinGet/Packages"));
        let machine =
            std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("WinGet/Packages"));
        [user, machine]
            .into_iter()
            .flatten()
            .find_map(|packages| winget_yt_dlp(&packages))
    })
}
fn winget_yt_dlp(packages: &Path) -> Option<PathBuf> {
    std::fs::read_dir(packages)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.split_once('_'))
                .is_some_and(|(id, _)| id.eq_ignore_ascii_case("yt-dlp.yt-dlp"))
        })
        .map(|entry| entry.path().join("yt-dlp.exe"))
        .find(|path| path.is_file())
}
pub(super) fn youtube_ready() -> bool {
    yt_dlp().is_some()
}
/// A clip already in the cache, marked as just played so pruning drops the least recently
/// played first.
pub(super) fn cached(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let _ = std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(std::time::SystemTime::now()));
    true
}
/// Keep the clip cache small: a clip is cheap to fetch again, and Bandcamp and YouTube clips are
/// full tracks. Past their share of the cache limit the least recently played go first, and a
/// clip not played for three days goes.
pub(super) fn prune(dir: &Path) {
    prune_to(
        dir,
        crate::storage::budget(crate::storage::Cache::Previews),
        Duration::from_secs(3 * 86400),
    );
}
fn prune_to(dir: &Path, budget: u64, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut files = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file()
                .then(|| (m.modified().unwrap_or(now), m.len(), e.path()))
        })
        .collect::<Vec<_>>();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (modified, len, path) in files {
        let age = now.duration_since(modified).unwrap_or_default();
        if (total > budget || age > max_age) && std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}
impl Service {
    async fn fetch(
        &self,
        provider: &str,
        request: reqwest::RequestBuilder,
        max: usize,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        if self.test_base.is_some() {
            return Err(format!("{provider} is offline in tests").into());
        }
        let mut gate = self.gate(&self.web_gate, cancel).await?;
        let spacing = if provider == "musicbrainz" { 1600 } else { 800 };
        for attempt in 0..2 {
            let wait = Duration::from_millis(spacing).saturating_sub(gate.elapsed())
                + Duration::from_millis(if attempt > 0 { 2000 } else { 0 });
            tokio::select! {_=tokio::time::sleep(wait)=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
            *gate = Instant::now();
            let request = request
                .try_clone()
                .ok_or("Request cannot be retried")?
                .timeout(Duration::from_secs(20));
            let (code, bytes) = self.request(request, cancel, max).await?;
            if code == 503 && attempt == 0 {
                continue;
            }
            if code != 200 {
                return Err(format!("{provider} HTTP {code}").into());
            }
            return Ok(bytes);
        }
        Err(format!("{provider} busy").into())
    }
    pub(super) async fn bandcamp_clip(
        &self,
        c: &Candidate,
        page: &str,
        cancel: &AtomicBool,
    ) -> Option<Clip> {
        if !bandcamp_page(page) {
            return None;
        }
        let html = self
            .fetch("bandcamp", self.client.get(page), 4 * 1024 * 1024, cancel)
            .await
            .ok()?;
        let tracks = bandcamp_tracks(&String::from_utf8_lossy(&html));
        let (title, url) = pick(c, &tracks)?;
        Some(Clip {
            provider: "Bandcamp",
            url: url.clone(),
            title: title.clone(),
            page: Some(page.to_owned()),
            artwork: None,
            matched: "release",
            track: None,
        })
    }
    pub(super) async fn bandcamp_search(&self, c: &Candidate, cancel: &AtomicBool) -> Option<Clip> {
        let mut names = vec![c.artist.clone()];
        names.extend(c.alt_artist.clone().filter(|a| norm(a) != norm(&c.artist)));
        for artist in names {
            let body = json!({"search_text":format!("{artist} {}",c.title),"search_filter":if c.kind=="track"{"t"}else{"a"},"full_page":false,"fan_id":null});
            let Ok(bytes) = self
                .fetch(
                    "bandcamp",
                    self.client
                        .post("https://bandcamp.com/api/bcsearch_public_api/1/autocomplete_elastic")
                        .json(&body),
                    512 * 1024,
                    cancel,
                )
                .await
            else {
                return None;
            };
            let v: Value = serde_json::from_slice(&bytes).ok()?;
            let hit = v["auto"]["results"].as_array().and_then(|a| {
                a.iter().find(|r| {
                    identity(
                        c,
                        r["band_name"].as_str().unwrap_or(""),
                        r["name"].as_str().unwrap_or(""),
                    ) && r["item_url_path"].as_str().is_some_and(bandcamp_page)
                })
            });
            if let Some(hit) = hit {
                let mut clip = self
                    .bandcamp_clip(c, hit["item_url_path"].as_str()?, cancel)
                    .await?;
                clip.artwork = hit["img"]
                    .as_str()
                    .filter(|u| https_host(u, ".bcbits.com").is_some())
                    .map(str::to_owned);
                return Some(clip);
            }
        }
        None
    }
    /// MusicBrainz release links: an exact Bandcamp page, or a YouTube page for later.
    pub(super) async fn musicbrainz_links(
        &self,
        c: &Candidate,
        cancel: &AtomicBool,
    ) -> (Option<String>, Option<String>) {
        let mut out = (None, None);
        if c.kind == "track" {
            return out;
        }
        let mut u = tauri::Url::parse("https://musicbrainz.org/ws/2/release/").expect("static url");
        u.query_pairs_mut()
            .append_pair(
                "query",
                &format!(
                    "artist:\"{}\" AND release:\"{}\"",
                    lucene(&c.artist),
                    lucene(&c.title)
                ),
            )
            .append_pair("fmt", "json")
            .append_pair("limit", "5");
        let Ok(bytes) = self
            .fetch("musicbrainz", self.client.get(u), 1024 * 1024, cancel)
            .await
        else {
            return out;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            return out;
        };
        let ids = v["releases"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|r| {
                        identity(
                            c,
                            r["artist-credit"][0]["name"].as_str().unwrap_or(""),
                            r["title"].as_str().unwrap_or(""),
                        )
                    })
                    .filter_map(|r| r["id"].as_str())
                    .filter(|id| {
                        id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
                    })
                    .take(2)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for id in ids {
            let Ok(bytes) = self
                .fetch(
                    "musicbrainz",
                    self.client.get(format!(
                        "https://musicbrainz.org/ws/2/release/{id}?inc=url-rels&fmt=json"
                    )),
                    1024 * 1024,
                    cancel,
                )
                .await
            else {
                break;
            };
            let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
                break;
            };
            for rel in v["relations"].as_array().into_iter().flatten() {
                let Some(url) = rel["url"]["resource"].as_str() else {
                    continue;
                };
                if out.0.is_none() && bandcamp_page(url) {
                    out.0 = Some(url.to_owned());
                }
                if out.1.is_none() {
                    out.1 = youtube_url(url);
                }
            }
            if out.0.is_some() {
                break;
            }
        }
        out
    }
    async fn deezer_artist_sample(&self, c: &Candidate, cancel: &AtomicBool) -> Option<Clip> {
        let v = self
            .catalog_json(
                "deezer",
                "search",
                &[
                    ("q", format!("artist:\"{}\"", lucene(&c.artist))),
                    ("limit", "25".into()),
                ],
                cancel,
            )
            .await
            .ok()?;
        let t = v["data"].as_array()?.iter().find(|t| {
            norm(t["artist"]["name"].as_str().unwrap_or("")) == norm(&c.artist)
                && self.preview_url(t["preview"].as_str()).is_some()
        })?;
        Some(Clip {
            provider: "Deezer",
            url: self.preview_url(t["preview"].as_str())?,
            title: t["title"].as_str().unwrap_or("").to_owned(),
            page: None,
            artwork: None,
            matched: "artist",
            track: t["id"].as_i64(),
        })
    }
    /// The ladder after Deezer and Apple (home storefront) found no clip.
    pub(super) async fn fallback_clip(
        &self,
        r: &Record,
        job: Option<u64>,
        cancel: &AtomicBool,
    ) -> (Option<Clip>, Option<String>) {
        let c = &r.candidate;
        self.lookup_step(job, &r.id, "Bandcamp");
        if let Some(clip) = self.bandcamp_search(c, cancel).await {
            return (Some(clip), None);
        }
        self.lookup_step(job, &r.id, "MusicBrainz");
        let (page, youtube) = self.musicbrainz_links(c, cancel).await;
        if let Some(page) = page {
            self.lookup_step(job, &r.id, "Bandcamp");
            if let Some(clip) = self.bandcamp_clip(c, &page, cancel).await {
                return (Some(clip), youtube);
            }
        }
        let prefs = self.discovery_preferences().unwrap_or_default();
        let home = prefs.country.clone();
        for store in ["US", "JP", "GB"]
            .into_iter()
            .filter(|s| *s != home)
            .take(2)
        {
            if self.cancelled(cancel).is_err() {
                break;
            }
            self.lookup_step(job, &r.id, &format!("Apple Music {store}"));
            if let Ok((cat, art)) = self.apple_lookup_in(c, store, false, cancel).await {
                if let Some(url) = cat.preview {
                    return (
                        Some(Clip {
                            provider: "Apple",
                            url,
                            title: cat.preview_title.unwrap_or_default(),
                            page: cat.url,
                            artwork: art,
                            matched: "release",
                            track: None,
                        }),
                        youtube,
                    );
                }
            }
        }
        // A real YouTube copy of this release beats a different song by the artist.
        if prefs.youtube && youtube_ready() {
            return (None, youtube);
        }
        self.lookup_step(job, &r.id, "Deezer, same artist");
        (self.deezer_artist_sample(c, cancel).await, youtube)
    }
    /// Opt-in: one audio-only YouTube download through the user's own yt-dlp.
    pub(super) async fn youtube_file(
        &self,
        r: &Record,
        directory: &Path,
        cancel: &AtomicBool,
    ) -> Result<(PathBuf, String, String)> {
        let exe =
            yt_dlp().ok_or("YouTube clips need yt-dlp. Install it with: winget install --id yt-dlp.yt-dlp --exact --source winget")?;
        let target = match r.catalog.youtube.as_deref().and_then(youtube_url) {
            Some(url) => url,
            None => format!(
                "ytsearch1:{} {}",
                r.candidate.artist,
                r.candidate
                    .key_track
                    .as_deref()
                    .filter(|_| r.candidate.kind != "track")
                    .unwrap_or(&r.candidate.title)
            ),
        };
        let stem = format!("{}-yt-{}", r.id, self.id());
        let out = directory.join(format!("{stem}.txt"));
        crate::profile::reject_reparse(&out)?;
        let log = std::fs::File::create(&out).map_err(err)?;
        let mut command = std::process::Command::new(exe);
        command
            .args([
                "--ignore-config",
                "--no-playlist",
                "--no-warnings",
                "--quiet",
                "--no-progress",
                "--no-mtime",
                "--no-cache-dir",
                "-f",
                "bestaudio[ext=m4a]/bestaudio",
                "--max-filesize",
                "40M",
                "--match-filter",
                "duration<1200 & !is_live",
                "-o",
            ])
            .arg(directory.join(format!("{stem}.%(ext)s")))
            .args([
                "--print",
                "after_move:%(filepath)s",
                "--print",
                "after_move:%(webpage_url)s",
                "--print",
                "after_move:%(title)s",
                "--",
            ])
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(log)
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.spawn().map_err(|_| "yt-dlp could not start")?;
        let began = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(err)? {
                break status;
            }
            if self.cancelled(cancel).is_err() || began.elapsed() > Duration::from_secs(90) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out);
                return Err(if self.cancelled(cancel).is_err() {
                    "Cancelled".into()
                } else {
                    "YouTube clip timed out".into()
                });
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        };
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        let mut lines = text.lines();
        let (Some(file), Some(page), title) = (lines.next(), lines.next(), lines.next()) else {
            return Err(if status.success() {
                "No YouTube match for this record".into()
            } else {
                "yt-dlp failed to fetch a clip".into()
            });
        };
        let file = std::fs::canonicalize(file.trim()).map_err(|_| "YouTube clip missing")?;
        if file.parent() != Some(std::fs::canonicalize(directory).map_err(err)?.as_path())
            || !file
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&stem))
        {
            let _ = std::fs::remove_file(&file);
            return Err("YouTube clip outside the preview cache".into());
        }
        let page = youtube_url(page.trim()).ok_or("Unexpected YouTube page")?;
        let path = directory.join(format!("{}-{}.audio", r.id, &hash(&page)[..16]));
        crate::profile::reject_reparse(&path)?;
        std::fs::rename(&file, &path).map_err(err)?;
        Ok((
            path,
            page,
            title
                .unwrap_or("YouTube")
                .trim()
                .chars()
                .take(300)
                .collect(),
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prune_drops_least_recently_played_clips_first() {
        let dir = std::env::temp_dir().join(format!("selecta-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        let clip = |name: &str, hours: u64| {
            let path = dir.join(name);
            std::fs::write(&path, [0u8; 100]).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(now - Duration::from_secs(hours * 3600))
                .unwrap();
            path
        };
        let stale = clip("stale.audio", 100);
        let old = clip("old.audio", 3);
        let replayed = clip("replayed.audio", 5);
        let fresh = clip("fresh.audio", 1);
        assert!(cached(&replayed) && !cached(&dir.join("missing.audio")));
        prune_to(&dir, 250, Duration::from_secs(72 * 3600));
        assert!(!stale.exists() && !old.exists());
        assert!(replayed.exists() && fresh.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn winget_portable_is_found_without_a_link_or_path_refresh() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "yt-dlp-packages-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let packages = root.join("Microsoft/WinGet/Packages");
        assert!(winget_yt_dlp(&packages).is_none());
        for name in ["other.yt-dlp_source", "yt-dlp.yt-dlp-extra_source"] {
            let dir = packages.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("yt-dlp.exe"), b"unrelated").unwrap();
        }
        let package = packages.join("YT-DLP.yt-dlp_Microsoft.Winget.Source_8wekyb3d8bbwe");
        std::fs::create_dir_all(&package).unwrap();
        assert!(winget_yt_dlp(&packages).is_none());
        let exe = package.join("yt-dlp.exe");
        std::fs::write(&exe, b"fixture").unwrap();
        assert_eq!(winget_yt_dlp(&packages), Some(exe.clone()));
        std::fs::remove_file(exe).unwrap();
        assert!(winget_yt_dlp(&packages).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bandcamp_pages_streams_and_youtube_links_are_validated() {
        assert!(bandcamp_page("https://artist.bandcamp.com/album/x"));
        assert!(!bandcamp_page(
            "https://artist.bandcamp.com.evil.test/album/x"
        ));
        assert!(!bandcamp_page("http://artist.bandcamp.com/album/x"));
        assert!(!bandcamp_page("https://artist.bandcamp.com/merch"));
        let html = r#"<script data-tralbum="{&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;One&quot;,&quot;file&quot;:{&quot;mp3-128&quot;:&quot;https://t4.bcbits.com/stream/a/mp3-128/1?p=0&amp;t=x&quot;}},{&quot;title&quot;:&quot;Two&quot;,&quot;file&quot;:{&quot;mp3-128&quot;:&quot;https://evil.test/a&quot;}},{&quot;title&quot;:&quot;Three&quot;,&quot;file&quot;:null}]}" x="1">"#;
        let tracks = bandcamp_tracks(html);
        assert_eq!(tracks.len(), 1);
        assert_eq!(
            tracks[0].1,
            "https://t4.bcbits.com/stream/a/mp3-128/1?p=0&t=x"
        );
        assert_eq!(
            youtube_url("https://music.youtube.com/watch?v=abcdefghijk&list=x").as_deref(),
            Some("https://www.youtube.com/watch?v=abcdefghijk")
        );
        assert!(youtube_url("https://youtu.be/abcdefghijk").is_some());
        assert!(youtube_url("https://www.youtube.com.evil.test/watch?v=abcdefghijk").is_none());
        assert!(youtube_url("https://www.youtube.com/watch?v=short").is_none());
    }
    #[test]
    fn key_track_is_preferred_for_releases() {
        let mut c = Candidate {
            artist: "A".into(),
            title: "Album".into(),
            kind: "album".into(),
            year: None,
            edition: None,
            genre: String::new(),
            connections: vec![],
            key_track: Some("Two".into()),
            alt_artist: None,
            album: None,
            reason: None,
        };
        let tracks = vec![("One".into(), "1".into()), ("Two".into(), "2".into())];
        assert_eq!(pick(&c, &tracks).unwrap().1, "2");
        c.key_track = None;
        assert_eq!(pick(&c, &tracks).unwrap().1, "1");
        c.kind = "track".into();
        c.title = "Missing".into();
        assert!(pick(&c, &tracks).is_none());
    }
}
