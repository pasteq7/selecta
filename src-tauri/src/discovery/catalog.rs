pub use super::platform::{clipboard, open_browser};
use super::*;
const VERSION: u8 = 3;
fn safe_https(raw: &str, hosts: &[&str], suffix: Option<&str>) -> bool {
    tauri::Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && u.host_str()
                .is_some_and(|h| hosts.contains(&h) || suffix.is_some_and(|s| h.ends_with(s)))
    })
}
pub(super) fn provider_url(raw: &str) -> bool {
    safe_https(
        raw,
        &[
            "music.apple.com",
            "itunes.apple.com",
            "www.deezer.com",
            "deezer.com",
        ],
        None,
    ) || fallback::bandcamp_page(raw)
}
fn media_url(raw: &str) -> bool {
    safe_https(raw, &["audio-ssl.itunes.apple.com"], Some(".mzstatic.com"))
        || safe_https(raw, &[], Some(".dzcdn.net"))
        || safe_https(raw, &[], Some(".bcbits.com"))
}
/// Deezer clip links are signed with a short expiry (`hdnea=exp=<unix seconds>`, about 15 minutes).
fn deezer_expiry(url: &str) -> Option<u64> {
    let u = tauri::Url::parse(url).ok()?;
    if !u.host_str()?.ends_with(".dzcdn.net") {
        return None;
    }
    let q = u.query()?;
    q[q.find("exp=")? + 4..]
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}
pub(super) fn clip_expired(url: &str) -> bool {
    deezer_expiry(url).is_some_and(|e| e <= timestamp() + 30)
}
/// Clip cache key: a renewed Deezer link is the same audio.
pub(super) fn clip_key(url: &str) -> &str {
    if deezer_expiry(url).is_some() {
        url.split('?').next().unwrap_or(url)
    } else {
        url
    }
}
fn image_url(raw: &str) -> bool {
    safe_https(raw, &[], Some(".mzstatic.com"))
        || safe_https(raw, &[], Some(".dzcdn.net"))
        || safe_https(raw, &[], Some(".bcbits.com"))
}
fn secure_url(raw: Option<&str>, check: fn(&str) -> bool) -> Option<String> {
    let raw = raw?;
    let upgraded = raw.strip_prefix("http:").map(|s| format!("https:{s}"));
    let url = upgraded.as_deref().unwrap_or(raw);
    check(url).then(|| url.to_owned())
}
// Remaster formatting is not a different composition. Live, deluxe, remix,
// expanded and explicitly requested editions must still match.
fn release_name(title: &str) -> String {
    let title = title.trim().trim_end_matches(" - EP");
    let harmless = |s: &str| {
        let s = s.to_lowercase();
        s.contains("remaster")
            && !["deluxe", "live", "remix", "expanded", "bonus"]
                .iter()
                .any(|w| s.contains(w))
    };
    for opener in ['(', '['] {
        if let Some((base, tail)) = title.rsplit_once(opener) {
            if harmless(tail.trim_end_matches([')', ']'])) {
                return norm(base.trim_end_matches([' ', '-']));
            }
        }
    }
    if let Some((base, label)) = title.rsplit_once(" - ") {
        if harmless(label) {
            return norm(base);
        }
    }
    norm(title)
}
pub(super) fn identity(c: &Candidate, artist: &str, title: &str) -> bool {
    if norm(artist) != norm(&c.artist)
        && c.alt_artist
            .as_deref()
            .is_none_or(|a| norm(a).is_empty() || norm(a) != norm(artist))
    {
        return false;
    }
    if let Some(e) = c.edition.as_deref().filter(|e| !e.trim().is_empty()) {
        let requested = if norm(&c.title).contains(&norm(e)) {
            c.title.clone()
        } else {
            format!("{} ({e})", c.title)
        };
        norm(title.trim_end_matches(" - EP")) == norm(&requested)
    } else if c.kind == "track" {
        norm(title) == norm(&c.title)
    } else {
        release_name(title) == release_name(&c.title)
    }
}
fn apple_match(c: &Candidate, v: &Value) -> bool {
    identity(
        c,
        v["artistName"].as_str().unwrap_or(""),
        v[if c.kind == "track" {
            "trackName"
        } else {
            "collectionName"
        }]
        .as_str()
        .unwrap_or(""),
    )
}
fn year(v: &Value) -> Option<u32> {
    v["releaseDate"].as_str()?.get(..4)?.parse().ok()
}
impl Service {
    #[cfg(test)]
    pub(super) async fn artwork_for_test(&self, url: &str) -> Result<String> {
        self.artwork(url, &AtomicBool::new(false)).await
    }
    pub(super) async fn catalog_json(
        &self,
        provider: &str,
        endpoint: &str,
        query: &[(&str, String)],
        cancel: &AtomicBool,
    ) -> Result<Value> {
        let gate = if provider == "apple" {
            &self.apple_gate
        } else {
            &self.deezer_gate
        };
        let mut gate = self.gate(gate, cancel).await?;
        let base = self.test_base.as_deref().unwrap_or(if provider == "apple" {
            "https://itunes.apple.com"
        } else {
            "https://api.deezer.com"
        });
        let path = if self.test_base.is_some() && provider == "deezer" {
            format!("deezer/{endpoint}")
        } else {
            endpoint.to_owned()
        };
        let mut u = tauri::Url::parse(&format!("{base}/{path}")).map_err(err)?;
        for (k, v) in query {
            u.query_pairs_mut().append_pair(k, v);
        }
        // Metadata GETs are idempotent. One bounded retry handles a dropped
        // connection or transient server failure; cancellation and rate limits remain explicit.
        for attempt in 0..2 {
            let wait = if self.test_base.is_none() {
                Duration::from_millis(if provider == "apple" { 3100 } else { 300 })
                    .saturating_sub(gate.elapsed())
            } else if attempt > 0 {
                Duration::from_millis(100)
            } else {
                Duration::ZERO
            };
            tokio::select! {_=tokio::time::sleep(wait)=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
            *gate = Instant::now();
            let response = self
                .request(
                    self.client.get(u.clone()).timeout(Duration::from_secs(20)),
                    cancel,
                    2 * 1024 * 1024,
                )
                .await;
            let (code, bytes) = match response {
                Ok((code, _)) if code >= 500 && attempt == 0 => continue,
                Ok(value) => value,
                Err(e) => {
                    self.cancelled(cancel)?;
                    if attempt == 0 && e.is_network() {
                        continue;
                    }
                    return Err(e.context(format!("{provider} catalog: ")));
                }
            };
            if code != 200 {
                return Err(format!("{provider} catalog HTTP {code}").into());
            }
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|_| format!("{provider} catalog returned invalid JSON"))?;
            if !v["error"].is_null() {
                return Err(format!("{provider} catalog reported an error").into());
            }
            return Ok(v);
        }
        Err(format!("{provider} catalog unavailable after retry").into())
    }
    pub(super) fn preview_url(&self, raw: Option<&str>) -> Option<String> {
        let raw = raw?;
        if self
            .test_base
            .as_ref()
            .is_some_and(|b| raw.starts_with(&format!("{b}/preview/")))
        {
            Some(raw.to_owned())
        } else {
            secure_url(Some(raw), media_url)
        }
    }
    fn artwork_url(&self, raw: Option<&str>) -> Option<String> {
        let raw = raw?;
        if self
            .test_base
            .as_ref()
            .is_some_and(|b| raw.starts_with(&format!("{b}/artwork/")))
        {
            Some(raw.to_owned())
        } else {
            secure_url(Some(raw), image_url).map(|u| u.replace("100x100bb", "300x300bb"))
        }
    }
    fn apple_catalog(&self, c: &Candidate, v: &Value) -> Catalog {
        Catalog {
            version: VERSION,
            status: "verified".into(),
            provider: Some("Apple".into()),
            id: v[if c.kind == "track" {
                "trackId"
            } else {
                "collectionId"
            }]
            .as_i64(),
            url: secure_url(
                v[if c.kind == "track" {
                    "trackViewUrl"
                } else {
                    "collectionViewUrl"
                }]
                .as_str(),
                provider_url,
            ),
            preview: self.preview_url(v["previewUrl"].as_str()),
            preview_title: v["trackName"].as_str().map(str::to_owned),
            title: v[if c.kind == "track" {
                "trackName"
            } else {
                "collectionName"
            }]
            .as_str()
            .map(str::to_owned),
            year: year(v),
            album: v["collectionName"].as_str().map(str::to_owned),
            detail: "Matched artist and release; no matching catalog clip.".into(),
            checked_at: timestamp(),
            ..Default::default()
        }
    }
    async fn apple_lookup(
        &self,
        c: &Candidate,
        cancel: &AtomicBool,
    ) -> Result<(Catalog, Option<String>)> {
        let country = self.discovery_preferences()?.country;
        self.apple_lookup_in(c, &country, true, cancel).await
    }
    /// `full` adds the release search and track listing; other storefronts only get the song search.
    pub(super) async fn apple_lookup_in(
        &self,
        c: &Candidate,
        country: &str,
        full: bool,
        cancel: &AtomicBool,
    ) -> Result<(Catalog, Option<String>)> {
        let country = country.to_owned();
        let term = format!(
            "{} {} {}",
            c.artist,
            c.title,
            c.edition.as_deref().unwrap_or("")
        );
        // Song search first, then release lookup: multiple reissues are normal.
        let songs = self
            .catalog_json(
                "apple",
                "search",
                &[
                    ("term", term.clone()),
                    ("media", "music".into()),
                    ("entity", "song".into()),
                    ("limit", "50".into()),
                    ("country", country.clone()),
                ],
                cancel,
            )
            .await?;
        let mut candidates = songs["results"]
            .as_array()
            .ok_or("Invalid Apple search response")?
            .iter()
            .filter(|v| apple_match(c, v))
            .collect::<Vec<_>>();
        candidates.sort_by_key(|v| {
            (
                self.preview_url(v["previewUrl"].as_str()).is_none(),
                norm(
                    v[if c.kind == "track" {
                        "trackName"
                    } else {
                        "collectionName"
                    }]
                    .as_str()
                    .unwrap_or(""),
                ) != norm(&c.title),
                c.year.is_some() && year(v) != c.year,
                fallback::key_first(c, v["trackName"].as_str().unwrap_or("")),
            )
        });
        if let Some(v) = candidates.first() {
            let cat = self.apple_catalog(c, v);
            if cat.preview.is_some() || c.kind == "track" {
                return Ok((cat, self.artwork_url(v["artworkUrl100"].as_str())));
            }
        }
        if c.kind == "track" {
            return Err(Error::not_found("No matching Apple track"));
        }
        if !full {
            return Err(Error::not_found("No matching Apple release"));
        }
        let albums = self
            .catalog_json(
                "apple",
                "search",
                &[
                    ("term", term),
                    ("media", "music".into()),
                    ("entity", "album".into()),
                    ("limit", "25".into()),
                    ("country", country.clone()),
                ],
                cancel,
            )
            .await?;
        let mut matches = albums["results"]
            .as_array()
            .ok_or("Invalid Apple search response")?
            .iter()
            .filter(|v| apple_match(c, v))
            .collect::<Vec<_>>();
        matches.sort_by_key(|v| {
            (
                norm(v["collectionName"].as_str().unwrap_or("")) != norm(&c.title),
                c.year.is_some() && year(v) != c.year,
            )
        });
        let Some(found) = matches.first() else {
            return Err(Error::not_found("No matching Apple release"));
        };
        let mut cat = self.apple_catalog(c, found);
        if let Some(id) = cat.id {
            let tracks = self
                .catalog_json(
                    "apple",
                    "lookup",
                    &[
                        ("id", id.to_string()),
                        ("entity", "song".into()),
                        ("limit", "200".into()),
                        ("country", country),
                    ],
                    cancel,
                )
                .await?;
            if let Some(t) = tracks["results"].as_array().and_then(|a| {
                a.iter()
                    .filter(|v| {
                        v["collectionId"].as_i64() == Some(id)
                            && apple_match(c, v)
                            && self.preview_url(v["previewUrl"].as_str()).is_some()
                    })
                    .min_by_key(|v| fallback::key_first(c, v["trackName"].as_str().unwrap_or("")))
            }) {
                cat.preview = self.preview_url(t["previewUrl"].as_str());
                cat.preview_title = t["trackName"].as_str().map(str::to_owned);
            }
        }
        Ok((cat, self.artwork_url(found["artworkUrl100"].as_str())))
    }
    pub(super) async fn deezer_lookup(
        &self,
        c: &Candidate,
        cancel: &AtomicBool,
    ) -> Result<(Catalog, Option<String>)> {
        let v = self
            .catalog_json(
                "deezer",
                "search",
                &[
                    (
                        "q",
                        format!(
                            "{} {} {}",
                            c.artist,
                            c.title,
                            c.edition.as_deref().unwrap_or("")
                        ),
                    ),
                    ("limit", "100".into()),
                ],
                cancel,
            )
            .await?;
        let found = v["data"]
            .as_array()
            .ok_or("Invalid Deezer search response")?
            .iter()
            .filter(|v| {
                identity(
                    c,
                    v["artist"]["name"].as_str().unwrap_or(""),
                    if c.kind == "track" {
                        v["title"].as_str().unwrap_or("")
                    } else {
                        v["album"]["title"].as_str().unwrap_or("")
                    },
                )
            })
            .min_by_key(|v| {
                (
                    self.preview_url(v["preview"].as_str()).is_none(),
                    fallback::key_first(c, v["title"].as_str().unwrap_or("")),
                )
            })
            .ok_or_else(|| Error::not_found("No matching Deezer release"))?;
        let album = &found["album"];
        let id = if c.kind == "track" {
            found["id"].as_i64()
        } else {
            album["id"].as_i64()
        };
        let url = if c.kind == "track" {
            secure_url(found["link"].as_str(), provider_url)
        } else {
            id.map(|id| format!("https://www.deezer.com/album/{id}"))
        };
        let clip = |t: &Value| {
            self.preview_url(t["preview"].as_str()).map(|url| {
                (
                    url,
                    t["title"].as_str().map(str::to_owned),
                    t["id"].as_i64(),
                )
            })
        };
        let mut preview = clip(found);
        if preview.is_none() && c.kind != "track" {
            if let Some(album_id) = id {
                if let Ok(t) = self
                    .catalog_json("deezer", &format!("album/{album_id}/tracks"), &[], cancel)
                    .await
                {
                    preview = t["data"].as_array().and_then(|a| {
                        a.iter()
                            .filter(|t| self.preview_url(t["preview"].as_str()).is_some())
                            .min_by_key(|t| {
                                fallback::key_first(c, t["title"].as_str().unwrap_or(""))
                            })
                            .and_then(clip)
                    });
                }
            }
        }
        let (preview, preview_title, preview_track) = match preview {
            Some((url, title, track)) => (Some(url), title, track),
            None => (None, None, None),
        };
        Ok((
            Catalog {
                version: VERSION,
                status: "verified".into(),
                provider: Some("Deezer".into()),
                id,
                url,
                preview,
                preview_title,
                preview_track,
                title: if c.kind == "track" {
                    found["title"].as_str()
                } else {
                    album["title"].as_str()
                }
                .map(str::to_owned),
                album: album["title"].as_str().map(str::to_owned),
                detail: "Matched artist and release in Deezer.".into(),
                checked_at: timestamp(),
                ..Default::default()
            },
            secure_url(
                album["cover_medium"]
                    .as_str()
                    .or_else(|| album["cover_big"].as_str()),
                image_url,
            ),
        ))
    }
    pub(super) async fn lookup(
        &self,
        r: &Record,
        cancel: &AtomicBool,
    ) -> Result<(Catalog, Option<String>)> {
        let mut found = match self.primary_lookup(r, None, cancel).await? {
            (found, true) => found,
            (found, false) => self.backup_lookup(r, found, None, cancel).await?,
        };
        self.keep_choice(r, &mut found.0, cancel).await;
        Ok(found)
    }
    /// Deezer first (one fast request, clips for nearly every release), then Apple.
    /// `true` when a clip was found; otherwise the slower backup search is still due.
    pub(super) async fn primary_lookup(
        &self,
        r: &Record,
        job: Option<u64>,
        cancel: &AtomicBool,
    ) -> Result<((Catalog, Option<String>), bool)> {
        let country = self.discovery_preferences()?.country;
        self.lookup_step(job, &r.id, "Deezer");
        let deezer = self.deezer_lookup(&r.candidate, cancel).await;
        self.cancelled(cancel)?;
        if deezer.as_ref().is_ok_and(|(c, _)| c.preview.is_some()) {
            return Ok((Self::describe(r, deezer?, country), true));
        }
        self.lookup_step(job, &r.id, "Apple Music");
        let apple = self.apple_lookup(&r.candidate, cancel).await;
        self.cancelled(cancel)?;
        let found = match (apple, deezer) {
            (Ok(a), _) if a.0.preview.is_some() => {
                return Ok((Self::describe(r, a, country), true))
            }
            (Ok(a), _) => a,
            (_, Ok(d)) => d,
            (Err(a), Err(d)) => (
                Catalog {
                    version: VERSION,
                    status: if a.is_not_found() && d.is_not_found() {
                        "unverified"
                    } else {
                        "error"
                    }
                    .into(),
                    detail: format!("{a}; {d}. Retry catalog lookup."),
                    checked_at: timestamp(),
                    country: country.clone(),
                    ..Default::default()
                },
                None,
            ),
        };
        Ok((found, false))
    }
    /// Bandcamp, MusicBrainz, other storefronts and an artist sample, for releases without a clip.
    pub(super) async fn backup_lookup(
        &self,
        r: &Record,
        mut found: (Catalog, Option<String>),
        job: Option<u64>,
        cancel: &AtomicBool,
    ) -> Result<(Catalog, Option<String>)> {
        let country = self.discovery_preferences()?.country;
        let (clip, youtube) = self.fallback_clip(r, job, cancel).await;
        self.cancelled(cancel)?;
        let c = &mut found.0;
        c.youtube = youtube.or_else(|| r.catalog.youtube.clone());
        if let Some(clip) = clip {
            if clip.matched == "release" && c.status != "verified" {
                c.status = "verified".into();
                c.provider = Some(clip.provider.into());
                c.url = clip.page.clone().filter(|u| provider_url(u));
                c.id = None;
            }
            if c.provider.as_deref() != Some(clip.provider) || clip.matched != "release" {
                c.preview_provider = Some(clip.provider.into());
            }
            c.preview_match = Some(clip.matched.into());
            c.preview = Some(clip.url);
            c.preview_track = clip.track;
            c.preview_title = Some(clip.title).filter(|t| !t.is_empty());
            if found.1.is_none() && clip.matched == "release" {
                found.1 = clip.artwork.filter(|u| image_url(u));
            }
        } else if r.catalog.preview_provider.as_deref() == Some("YouTube") {
            c.preview_provider = r.catalog.preview_provider.clone();
            c.preview_title = r.catalog.preview_title.clone();
        }
        Ok(Self::describe(r, found, country))
    }
    fn describe(
        r: &Record,
        (mut c, art): (Catalog, Option<String>),
        country: String,
    ) -> (Catalog, Option<String>) {
        c.country = country;
        c.deezer_album = r.catalog.deezer_album;
        if c.preview.is_some() {
            let source = c
                .preview_provider
                .as_deref()
                .or(c.provider.as_deref())
                .unwrap_or("Official");
            c.detail = if c.preview_match.as_deref() == Some("artist") {
                format!(
                    "Release not found. {source} sample by the same artist: {}.",
                    c.preview_title.as_deref().unwrap_or("a track")
                )
            } else {
                format!(
                    "Matched artist and release. {source} clip: {}.",
                    c.preview_title.as_deref().unwrap_or("representative track")
                )
            };
        }
        if let Some(y) = c.year.filter(|y| r.candidate.year.is_some_and(|n| n != *y)) {
            c.detail.push_str(&format!(" Catalog release year {y}; recommendation year {}. Original physical edition unconfirmed.",r.candidate.year.unwrap_or_default()));
        }
        (c, art)
    }
    pub(super) fn save_catalog(&self, id: &str, catalog: &Catalog) -> Result<()> {
        if !catalog.country.is_empty() && catalog.country != self.discovery_preferences()?.country {
            return Ok(());
        }
        // Atomic catalog-only write cannot overwrite a concurrent Save / Hide.
        self.lib
            .connect()?
            .execute(
                "UPDATE discovery_records SET json=json_set(json,'$.catalog',json(?1)) WHERE id=?2",
                params![serde_json::to_string(catalog).map_err(err)?, id],
            )
            .map_err(err)?;
        Ok(())
    }
    pub(super) async fn artwork(&self, url: &str, cancel: &AtomicBool) -> Result<String> {
        use base64::Engine;
        if self.artwork_url(Some(url)).is_none() {
            return Err("Invalid artwork source".into());
        }
        let (code, bytes) = self
            .request(
                self.client.get(url).timeout(Duration::from_secs(12)),
                cancel,
                2 * 1024 * 1024,
            )
            .await?;
        if code != 200 {
            return Err("Artwork unavailable".into());
        }
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(err)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let img = reader.decode().map_err(err)?.thumbnail(240, 240).to_rgb8();
        let mut data = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut data, image::ImageFormat::Jpeg)
            .map_err(err)?;
        Ok(format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(data.into_inner())
        ))
    }
    /// Save one checked record, then its optional artwork (the clip is usable first).
    async fn store_checked(
        &self,
        job: u64,
        rid: String,
        (mut catalog, art): (Catalog, Option<String>),
        failures: &mut u32,
        cancel: &AtomicBool,
    ) -> Result<()> {
        self.cancelled(cancel)?;
        if catalog.status == "error" {
            *failures += 1;
        }
        let failures = *failures;
        self.save_catalog(&rid, &catalog)?;
        self.update(job, |j| {
            j.result_ids.push(rid.clone());
            j.attempts = 1;
            j.detail = format!(
                "{} records checked · {failures} lookup failures",
                j.result_ids.len()
            );
        });
        if let Some(url) = art {
            if let Ok(data) = self.artwork(&url, cancel).await {
                self.cancelled(cancel)?;
                catalog.artwork = Some(data);
                self.save_catalog(&rid, &catalog)?;
            }
        }
        Ok(())
    }
    pub fn hydrate(self: &Arc<Self>, ids: Vec<String>, retry: bool) -> Result<u64> {
        if ids.is_empty() || ids.len() > 50 {
            return Err("Verify 1–50 records at a time".into());
        }
        let first = self.record(&ids[0])?;
        let (id, cancel) = self.start_job("catalog", first.provider, first.model)?;
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            let began = Instant::now();
            let result = async {
                let mut failures = 0;
                let mut backups = vec![];
                for rid in ids {
                    s.cancelled(&cancel)?;
                    let record = s.record(&rid)?;
                    let age = timestamp().saturating_sub(record.catalog.checked_at);
                    let ttl = if record.catalog.status == "error" {
                        60
                    } else if record.catalog.preview.is_some() {
                        86400
                    } else {
                        900
                    };
                    if !retry
                        && record.catalog.version == VERSION
                        && record.catalog.country == s.discovery_preferences()?.country
                        && record.catalog.checked_at > 0
                        && age < ttl
                    {
                        s.update(id, |j| j.result_ids.push(rid));
                        continue;
                    }
                    match s.primary_lookup(&record, Some(id), &cancel).await? {
                        (mut found, true) => {
                            s.keep_choice(&record, &mut found.0, &cancel).await;
                            s.store_checked(id, rid, found, &mut failures, &cancel)
                                .await?
                        }
                        (found, false) => {
                            s.update(id, |j| j.deeper.push(rid.clone()));
                            backups.push((rid, record, found))
                        }
                    }
                }
                // The slow backup ladder runs last, so releases with a catalog clip play sooner.
                for (rid, record, found) in backups {
                    s.cancelled(&cancel)?;
                    let mut found = s.backup_lookup(&record, found, Some(id), &cancel).await?;
                    s.keep_choice(&record, &mut found.0, &cancel).await;
                    s.update(id, |j| j.deeper.retain(|d| *d != rid));
                    s.store_checked(id, rid, found, &mut failures, &cancel)
                        .await?;
                }
                Ok::<_, String>(failures)
            }
            .await;
            s.update(id, |j| {
                j.current = None;
                j.source.clear();
                j.deeper.clear();
                j.elapsed_ms = began.elapsed().as_secs_f64() * 1000.;
                j.state = match &result {
                    Ok(_) => "success",
                    Err(_) if cancel.load(Ordering::Relaxed) => "cancelled",
                    _ => "failed",
                }
                .into();
                match result {
                    Ok(n) if n > 0 => j.detail.push_str(". Retry failed records individually."),
                    Err(e) => j.error = Some(e),
                    _ => (),
                }
            });
        });
        Ok(id)
    }
    /// One request for a fresh signed link to the same Deezer track.
    async fn renew_clip(&self, r: &mut Record, cancel: &AtomicBool) -> bool {
        let Some(track) = r.catalog.preview_track else {
            return false;
        };
        let Ok(v) = self
            .catalog_json("deezer", &format!("track/{track}"), &[], cancel)
            .await
        else {
            return false;
        };
        let Some(url) = self
            .preview_url(v["preview"].as_str())
            .filter(|_| v["id"].as_i64() == Some(track))
        else {
            return false;
        };
        r.catalog.preview = Some(url);
        self.save_catalog(&r.id, &r.catalog).is_ok()
    }
    #[cfg(test)]
    pub async fn preview_file(&self, id: &str) -> Result<PathBuf> {
        self.preview_file_for(id, &AtomicBool::new(false)).await
    }
    pub async fn preview_file_for(&self, id: &str, cancel: &AtomicBool) -> Result<PathBuf> {
        self.cancelled(cancel)?;
        let mut r = self.record(id)?;
        let prefs = self.discovery_preferences()?;
        let directory = self.lib.profile.join("previews");
        crate::profile::reject_reparse(&directory)?;
        std::fs::create_dir_all(&directory).map_err(err)?;
        // A YouTube clip fetched earlier plays straight from the cache.
        if r.catalog.preview.is_none() {
            if let Some(page) = r.catalog.youtube.as_deref() {
                let path = directory.join(format!("{id}-{}.audio", &hash(page)[..16]));
                crate::profile::reject_reparse(&path)?;
                if fallback::cached(&path) {
                    return Ok(path);
                }
            }
        }
        let current = r.catalog.version == VERSION
            && (r.catalog.country.is_empty() || r.catalog.country == prefs.country);
        // So does an official clip played earlier: no catalog lookup stands between the click
        // and the sound.
        if let Some(url) = r.catalog.preview.as_deref().filter(|_| current) {
            let path = directory.join(format!("{id}-{}.audio", &hash(clip_key(url))[..16]));
            crate::profile::reject_reparse(&path)?;
            if fallback::cached(&path) {
                return Ok(path);
            }
        }
        let youtube = prefs.youtube && fallback::youtube_ready();
        // An old Deezer clip only needs a fresh link, not a new match.
        let renewable = r.catalog.preview_track.is_some()
            && r.catalog
                .preview
                .as_deref()
                .and_then(deezer_expiry)
                .is_some();
        // A clip stays good for as long as background verification trusts it; a link that went
        // stale anyway is caught by the download below, which looks the release up again.
        let ttl = if r.catalog.preview.is_some() {
            86400
        } else {
            3600
        };
        if !current
            || (timestamp().saturating_sub(r.catalog.checked_at) > ttl
                && !renewable
                && (r.catalog.preview.is_some() || !youtube))
        {
            let (c, _) = self.lookup(&r, cancel).await?;
            self.save_catalog(id, &c)?;
            r.catalog = c;
        }
        if r.catalog.preview.is_none() && youtube {
            let exact = r.catalog.youtube.is_some();
            let (path, page, title) = self.youtube_file(&r, &directory, cancel).await?;
            r.catalog.youtube = Some(page);
            r.catalog.preview_provider = Some("YouTube".into());
            r.catalog.preview_match = Some(if exact { "release" } else { "search" }.into());
            r.catalog.preview_title = Some(title);
            self.save_catalog(id, &r.catalog)?;
            fallback::prune(&directory);
            return Ok(path);
        }
        for attempt in 0..2 {
            let url = r
                .catalog
                .preview
                .clone()
                .ok_or("No matching preview. Retry catalog lookup or use a provider link.")?;
            if self.preview_url(Some(&url)).is_none() {
                return Err("Invalid preview source".into());
            }
            let directory = self.lib.profile.join("previews");
            crate::profile::reject_reparse(&directory)?;
            std::fs::create_dir_all(&directory).map_err(err)?;
            let path = directory.join(format!("{id}-{}.audio", &hash(clip_key(&url))[..16]));
            crate::profile::reject_reparse(&path)?;
            if fallback::cached(&path) {
                return Ok(path);
            }
            let (code, bytes) = if clip_expired(&url) {
                (410, vec![])
            } else {
                self.request(
                    self.client.get(url).timeout(Duration::from_secs(60)),
                    cancel,
                    40 * 1024 * 1024,
                )
                .await?
            };
            if code != 200 || bytes.is_empty() {
                if attempt == 0 {
                    if !self.renew_clip(&mut r, cancel).await {
                        let (c, _) = self.lookup(&r, cancel).await?;
                        self.save_catalog(id, &c)?;
                        r.catalog = c;
                    }
                    continue;
                }
                return Err(format!(
                    "Preview download failed (HTTP {code}); retry catalog lookup."
                )
                .into());
            }
            lofty::probe::Probe::new(std::io::Cursor::new(&bytes))
                .guess_file_type()
                .map_err(err)?
                .read()
                .map_err(|e| format!("Official preview is not usable audio: {e}"))?;
            use std::io::Write;
            let temp = directory.join(format!("{id}-{}.part", self.id()));
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(err)?;
            let result = (|| -> Result<()> {
                f.write_all(&bytes).map_err(err)?;
                f.sync_all().map_err(err)?;
                drop(f);
                std::fs::rename(&temp, &path).map_err(err)
            })();
            if let Err(e) = result {
                let _ = std::fs::remove_file(&temp);
                return Err(e);
            }
            fallback::prune(&directory);
            return Ok(path);
        }
        Err("Preview unavailable".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_identity_handles_reissues_without_matching_wrong_editions() {
        let mut c = Candidate {
            artist: "Artist".into(),
            title: "Album".into(),
            kind: "album".into(),
            year: Some(1999),
            edition: None,
            genre: String::new(),
            connections: vec![],
            key_track: None,
            alt_artist: None,
            album: None,
            reason: None,
        };
        assert!(apple_match(
            &c,
            &json!({"artistName":"Artist","collectionName":"Album","releaseDate":"2024-01-01"})
        ));
        assert!(identity(&c, "Artist", "Album (2011 Remastered)"));
        for t in [
            "Album (Deluxe)",
            "Album (Live)",
            "Album (Remix)",
            "Another Album",
        ] {
            assert!(!identity(&c, "Artist", t));
        }
        assert!(!identity(&c, "Other", "Album"));
        c.edition = Some("Deluxe".into());
        assert!(identity(&c, "Artist", "Album (Deluxe)"));
        assert!(!identity(&c, "Artist", "Album"));
        c.edition = None;
        c.kind = "ep".into();
        assert!(identity(&c, "Artist", "Album - EP"));
        assert!(!media_url(
            "https://audio-ssl.itunes.apple.com.evil.test/audio.mp3"
        ));
        assert!(media_url("https://audio-ssl.itunes.apple.com/audio.m4a"));
        assert!(media_url("https://cdnt-preview.dzcdn.net/api/a.mp3"));
        assert!(!media_url("https://user@cdnt-preview.dzcdn.net/a"));
    }
    #[test]
    fn deezer_clip_links_expire_and_share_one_cache_key() {
        let old =
            "https://cdnt-preview.dzcdn.net/api/1/a.mp3?hdnea=exp=100~acl=/api/1/a.mp3*~hmac=1";
        let fresh = format!(
            "https://cdnt-preview.dzcdn.net/api/1/a.mp3?hdnea=exp={}~hmac=2",
            timestamp() + 900
        );
        assert!(clip_expired(old));
        assert!(!clip_expired(&fresh));
        assert_eq!(clip_key(old), clip_key(&fresh));
        let apple = "https://audio-ssl.itunes.apple.com/a.m4a?exp=1";
        assert!(!clip_expired(apple), "Only Deezer links carry this expiry");
        assert_eq!(clip_key(apple), apple);
    }
}
