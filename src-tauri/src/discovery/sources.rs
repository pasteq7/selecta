//! Choices the release inspector offers: which catalog plays the preview clip, and which store a
//! release link opens. Every option says whether it works for this release, so the user can see
//! at a glance which sources have a clip and which stores have an exact page.
use super::*;
use links::{amazon_host, amazon_suffix, page_matches};

/// Preview sources the inspector can switch between, in the order the automatic ladder tries them.
const PREVIEWS: [(&str, &str); 4] = [
    ("deezer", "Deezer"),
    ("apple", "Apple Music"),
    ("bandcamp", "Bandcamp"),
    ("youtube", "YouTube"),
];
/// Stores a release link can open. Ids match the sharing service's platform keys.
const STORES: [(&str, &str); 9] = [
    ("amazonMusic", "Amazon Music"),
    ("spotify", "Spotify"),
    ("appleMusic", "Apple Music"),
    ("deezer", "Deezer"),
    ("tidal", "Tidal"),
    ("youtubeMusic", "YouTube Music"),
    ("bandcamp", "Bandcamp"),
    ("amazonStore", "Amazon Store"),
    ("discogs", "Discogs"),
];
/// How long a probe of the preview sources stays fresh.
const PROBE_TTL: u64 = 3600;

/// The name a clip's provider has in `Catalog::preview_provider`.
fn provider_name(source: &str) -> &'static str {
    match source {
        "deezer" => "Deezer",
        "apple" => "Apple",
        "bandcamp" => "Bandcamp",
        _ => "YouTube",
    }
}
fn source_of(provider: &str) -> Option<&'static str> {
    match provider {
        "Deezer" => Some("deezer"),
        "Apple" => Some("apple"),
        "Bandcamp" => Some("bandcamp"),
        "YouTube" => Some("youtube"),
        _ => None,
    }
}

/// What one catalog offers for a release: a clip ("ready"), nothing ("missing") or a failure ("error").
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Probe {
    id: String,
    state: String,
    detail: String,
    url: Option<String>,
    title: Option<String>,
    /// "release": a clip from this release.
    matched: String,
    page: Option<String>,
    /// Deezer track id, so the expiring Deezer link can be renewed.
    track: Option<i64>,
}
impl Probe {
    fn missing(id: &str, detail: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            state: "missing".into(),
            detail: detail.into(),
            ..Default::default()
        }
    }
    fn failed(id: &str, e: &Error) -> Self {
        Self {
            id: id.into(),
            state: if e.is_not_found() { "missing" } else { "error" }.into(),
            detail: e.message().into(),
            ..Default::default()
        }
    }
    fn ready(id: &str, url: String, title: Option<String>, detail: String) -> Self {
        Self {
            id: id.into(),
            state: "ready".into(),
            detail,
            url: Some(url),
            title,
            matched: "release".into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Probes {
    sources: Vec<Probe>,
    /// Exact YouTube page MusicBrainz links to this release.
    youtube: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewOption {
    id: &'static str,
    label: &'static str,
    /// "ready", "missing", "off" (YouTube turned off or yt-dlp absent) or "error".
    state: String,
    detail: String,
    title: Option<String>,
    /// The source the release's preview plays from now.
    current: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreLink {
    id: String,
    label: String,
    pub(super) url: String,
    /// True for a page of this exact release; false for a store search.
    exact: bool,
    detail: String,
}

/// A link from a sharing page or catalog, kept only when it points at that store over plain HTTPS.
/// Tracking parameters are dropped; the few query keys a store needs to find the page are kept.
fn store_url(store: &str, raw: &str) -> Option<String> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return None;
    }
    let mut u = tauri::Url::parse(raw).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    let host = u.host_str()?.to_owned();
    let allowed = match store {
        "spotify" => host == "open.spotify.com",
        "appleMusic" => matches!(host.as_str(), "music.apple.com" | "geo.music.apple.com"),
        "deezer" => matches!(host.as_str(), "www.deezer.com" | "deezer.com"),
        "tidal" => matches!(host.as_str(), "listen.tidal.com" | "tidal.com"),
        "youtubeMusic" => host == "music.youtube.com",
        "amazonStore" => amazon_host(&host, "") || amazon_host(&host, "www."),
        "bandcamp" => fallback::bandcamp_page(raw),
        _ => false,
    };
    if !allowed {
        return None;
    }
    let keep: &[&str] = match store {
        "youtubeMusic" => &["list", "v"],
        "appleMusic" => &["i"],
        _ => &[],
    };
    let pairs = u
        .query_pairs()
        .filter(|(k, _)| keep.contains(&k.as_ref()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect::<Vec<_>>();
    if pairs.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(pairs);
    }
    u.set_fragment(None);
    Some(u.into())
}
fn search_terms(r: &Record) -> String {
    format!(
        "{} {} {}",
        r.candidate.artist,
        r.candidate.title,
        r.candidate.edition.as_deref().unwrap_or("")
    )
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}
/// A store search for the release, for stores without an exact page.
fn store_search(store: &str, r: &Record, country: &str) -> Option<String> {
    let q = search_terms(r);
    let path_query = |base: &str| -> Option<String> {
        let mut u = tauri::Url::parse(base).ok()?;
        u.path_segments_mut()
            .ok()?
            .pop_if_empty()
            .push(&q.replace(['/', '\\', '?', '#', '%'], " "));
        Some(u.into())
    };
    let with_query = |base: &str, pairs: &[(&str, &str)]| -> Option<String> {
        let mut u = tauri::Url::parse(base).ok()?;
        u.query_pairs_mut().extend_pairs(pairs);
        Some(u.into())
    };
    let track = r.candidate.kind == "track";
    match store {
        "spotify" => path_query("https://open.spotify.com/search/"),
        "deezer" => path_query("https://www.deezer.com/search/"),
        "appleMusic" => {
            let cc = if country.len() == 2 {
                country.to_ascii_lowercase()
            } else {
                "us".into()
            };
            with_query(
                &format!("https://music.apple.com/{cc}/search"),
                &[("term", &q)],
            )
        }
        "tidal" => with_query("https://listen.tidal.com/search", &[("q", &q)]),
        "youtubeMusic" => with_query("https://music.youtube.com/search", &[("q", &q)]),
        "bandcamp" => with_query(
            "https://bandcamp.com/search",
            &[("q", &q), ("item_type", if track { "t" } else { "a" })],
        ),
        "discogs" => with_query(
            "https://www.discogs.com/search/",
            &[("q", &q), ("type", "release")],
        ),
        "amazonStore" => with_query(
            &format!("https://www.amazon.{}/s", amazon_suffix(country)),
            &[("k", &q), ("i", "popular")],
        ),
        _ => None,
    }
}

impl Service {
    /// A cached JSON value younger than `ttl` seconds.
    pub(super) fn cached_json<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
        ttl: u64,
    ) -> Result<Option<T>> {
        let row: Option<(String, i64)> = self
            .lib
            .connect()?
            .query_row(
                "SELECT json,created FROM discovery_cache WHERE key=?",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        Ok(row
            .filter(|(_, at)| timestamp().saturating_sub((*at).max(0) as u64) < ttl)
            .and_then(|(raw, _)| serde_json::from_str(&raw).ok()))
    }
    fn begin_sources(&self) -> Result<Arc<AtomicBool>> {
        let mut current = self
            .sources_cancel
            .lock()
            .map_err(|_| "Preview sources unavailable")?;
        current.store(true, Ordering::Relaxed);
        let next = Arc::new(AtomicBool::new(false));
        *current = next.clone();
        Ok(next)
    }
    async fn probe_deezer(&self, c: &Candidate, cancel: &AtomicBool) -> Probe {
        match self.deezer_lookup(c, cancel).await {
            Ok((cat, _)) => match cat.preview {
                Some(url) => Probe {
                    page: cat.url,
                    track: cat.preview_track,
                    ..Probe::ready(
                        "deezer",
                        url,
                        cat.preview_title.clone(),
                        format!(
                            "Clip from this release: {}",
                            cat.preview_title.as_deref().unwrap_or("a track")
                        ),
                    )
                },
                None => Probe::missing("deezer", "Deezer lists this release without a clip"),
            },
            Err(e) => Probe::failed("deezer", &e),
        }
    }
    /// The home storefront first, then two others, as the automatic ladder does.
    async fn probe_apple(&self, c: &Candidate, cancel: &AtomicBool) -> Probe {
        let home = self.discovery_preferences().unwrap_or_default().country;
        let mut last = Probe::missing("apple", "Not found on Apple Music");
        let stores = std::iter::once(home.as_str()).chain(
            ["US", "JP", "GB"]
                .into_iter()
                .filter(|s| *s != home)
                .take(2),
        );
        for (n, store) in stores.enumerate() {
            if self.cancelled(cancel).is_err() {
                break;
            }
            match self.apple_lookup_in(c, store, n == 0, cancel).await {
                Ok((cat, _)) => {
                    if let Some(url) = cat.preview {
                        let title = cat.preview_title.clone();
                        let shown = title.as_deref().unwrap_or("a track").to_owned();
                        return Probe {
                            page: cat.url,
                            ..Probe::ready(
                                "apple",
                                url,
                                title,
                                if n == 0 {
                                    format!("Clip from this release: {shown}")
                                } else {
                                    format!("Clip from the {store} storefront: {shown}")
                                },
                            )
                        };
                    }
                    if n == 0 {
                        last = Probe::missing(
                            "apple",
                            "Apple Music lists this release without a clip",
                        );
                    }
                }
                Err(e) if n == 0 => last = Probe::failed("apple", &e),
                Err(_) => (),
            }
        }
        last
    }
    /// Bandcamp search, then a Bandcamp page MusicBrainz links to. Also returns MusicBrainz's YouTube page.
    async fn probe_bandcamp(&self, c: &Candidate, cancel: &AtomicBool) -> (Probe, Option<String>) {
        let mut youtube = None;
        let mut clip = self.bandcamp_search(c, cancel).await;
        if clip.is_none() && self.cancelled(cancel).is_ok() {
            let (page, yt) = self.musicbrainz_links(c, cancel).await;
            youtube = yt;
            if let Some(page) = page {
                clip = self.bandcamp_clip(c, &page, cancel).await;
            }
        }
        let probe = match clip {
            Some(clip) => Probe {
                page: clip.page,
                ..Probe::ready(
                    "bandcamp",
                    clip.url,
                    Some(clip.title.clone()).filter(|t| !t.is_empty()),
                    format!("Stream from this release: {}", clip.title),
                )
            },
            None => Probe::missing("bandcamp", "Not found on Bandcamp"),
        };
        (probe, youtube)
    }
    async fn probe(&self, c: &Candidate, source: &str, cancel: &AtomicBool) -> Probe {
        match source {
            "deezer" => self.probe_deezer(c, cancel).await,
            "apple" => self.probe_apple(c, cancel).await,
            "bandcamp" => self.probe_bandcamp(c, cancel).await.0,
            _ => Probe::missing(source, "Unknown preview source"),
        }
    }
    fn probes_key(&self, id: &str) -> Result<String> {
        Ok(format!(
            "preview-sources-v1:{}:{id}",
            self.discovery_preferences()?.country
        ))
    }
    async fn probes(&self, r: &Record, retry: bool) -> Result<Probes> {
        let key = self.probes_key(&r.id)?;
        if !retry {
            if let Some(p) = self.cached_json::<Probes>(&key, PROBE_TTL)? {
                return Ok(p);
            }
        }
        let cancel = self.begin_sources()?;
        let c = &r.candidate;
        // One pacing gate per catalog, so the three probes run side by side.
        let (deezer, apple, (bandcamp, youtube)) = tokio::join!(
            self.probe_deezer(c, &cancel),
            self.probe_apple(c, &cancel),
            self.probe_bandcamp(c, &cancel)
        );
        self.cancelled(&cancel)?;
        let probes = Probes {
            sources: vec![deezer, apple, bandcamp],
            youtube,
        };
        if probes.sources.iter().all(|p| p.state != "error") {
            self.cache(&key, &serde_json::to_value(&probes).map_err(err)?)?;
        }
        Ok(probes)
    }
    fn youtube_option(&self, r: &Record, youtube: Option<&str>) -> (&'static str, &'static str) {
        if !self.discovery_preferences().unwrap_or_default().youtube {
            (
                "off",
                "Turn on the YouTube fallback in Find records options",
            )
        } else if !fallback::youtube_ready() {
            (
                "off",
                "Needs yt-dlp: turn on the YouTube fallback to install it",
            )
        } else if r.catalog.youtube.is_some() || youtube.is_some() {
            (
                "ready",
                "Video linked to this release on MusicBrainz, fetched on play",
            )
        } else {
            ("ready", "Best YouTube search match, fetched on play")
        }
    }
    /// The source the release's own preview plays from, if it is a clip of this release.
    fn current_source(c: &Catalog) -> Option<&'static str> {
        if c.preview.is_none() {
            return (c.preview_provider.as_deref() == Some("YouTube")).then_some("youtube");
        }
        if c.preview_match.as_deref() == Some("artist") {
            return None;
        }
        source_of(c.preview_provider.as_deref().or(c.provider.as_deref())?)
    }
    /// Every preview source with whether it has a clip for this release.
    pub async fn preview_sources(&self, id: &str, retry: bool) -> Result<Vec<PreviewOption>> {
        let r = self.record(id)?;
        let probes = self.probes(&r, retry).await?;
        let current = Self::current_source(&r.catalog);
        Ok(PREVIEWS
            .iter()
            .map(|(source, label)| {
                let (state, detail, title) = if *source == "youtube" {
                    let (state, detail) = self.youtube_option(&r, probes.youtube.as_deref());
                    let title = r
                        .catalog
                        .preview_title
                        .clone()
                        .filter(|_| current == Some("youtube"));
                    (state.to_owned(), detail.to_owned(), title)
                } else {
                    let p = probes.sources.iter().find(|p| p.id == *source);
                    (
                        p.map_or("missing".into(), |p| p.state.clone()),
                        p.map_or(String::new(), |p| p.detail.clone()),
                        p.and_then(|p| p.title.clone()),
                    )
                };
                PreviewOption {
                    id: source,
                    label,
                    state,
                    detail,
                    title,
                    current: current == Some(*source),
                }
            })
            .collect())
    }
    /// Points the catalog's preview at one source's clip.
    fn apply_choice(&self, r: &Record, c: &mut Catalog, source: &str, p: &Probes) -> Result<()> {
        if source == "youtube" {
            let youtube = c
                .youtube
                .clone()
                .or_else(|| r.catalog.youtube.clone())
                .or_else(|| p.youtube.clone());
            let (state, detail) = self.youtube_option(r, youtube.as_deref());
            if state != "ready" {
                return Err(detail.into());
            }
            if c.preview_provider.as_deref() != Some("YouTube") {
                c.preview_title = None;
            }
            c.preview = None;
            c.preview_track = None;
            c.preview_provider = Some("YouTube".into());
            c.preview_match = Some(
                if youtube.is_some() {
                    "release"
                } else {
                    "search"
                }
                .into(),
            );
            c.youtube = youtube;
            c.detail = "Preview plays from YouTube, chosen in the release panel.".into();
        } else {
            let probe = p
                .sources
                .iter()
                .find(|s| s.id == source)
                .ok_or("Unknown preview source")?;
            let url = self
                .preview_url(probe.url.as_deref())
                .filter(|_| probe.state == "ready")
                .ok_or_else(|| Error::from(probe.detail.clone()))?;
            c.preview = Some(url);
            c.preview_title = probe.title.clone();
            c.preview_track = probe.track;
            c.preview_provider = Some(provider_name(source).into());
            c.preview_match = Some(probe.matched.clone());
            c.detail = format!(
                "Preview plays from {}, chosen in the release panel: {}.",
                provider_name(source),
                probe.title.as_deref().unwrap_or("a track")
            );
        }
        c.preview_choice = Some(source.into());
        Ok(())
    }
    /// Plays this release's preview from `source` from now on. Returns the updated catalog.
    pub async fn choose_preview(&self, id: &str, source: &str) -> Result<Catalog> {
        if !PREVIEWS.iter().any(|(s, _)| *s == source) {
            return Err("Unknown preview source".into());
        }
        let mut r = self.record(id)?;
        let probes = if source == "youtube" {
            self.cached_json::<Probes>(&self.probes_key(id)?, PROBE_TTL)?
                .unwrap_or_default()
        } else {
            self.probes(&r, false).await?
        };
        let mut catalog = r.catalog.clone();
        self.apply_choice(&r, &mut catalog, source, &probes)?;
        self.save_catalog(id, &catalog)?;
        r.catalog = catalog;
        Ok(r.catalog)
    }
    /// After a fresh catalog lookup, keeps the preview source the user chose while it still has a
    /// clip; otherwise the automatic choice stands.
    pub(super) async fn keep_choice(&self, r: &Record, found: &mut Catalog, cancel: &AtomicBool) {
        let Some(choice) = r.catalog.preview_choice.clone() else {
            return;
        };
        if found.preview.is_some()
            && found.preview_match.as_deref() == Some("release")
            && Self::current_source(found) == Some(choice.as_str())
        {
            found.preview_choice = Some(choice);
            return;
        }
        let probes = if choice == "youtube" {
            Probes::default()
        } else {
            Probes {
                sources: vec![self.probe(&r.candidate, &choice, cancel).await],
                youtube: None,
            }
        };
        if self.apply_choice(r, found, &choice, &probes).is_err() {
            found.preview_choice = None;
        }
    }

    fn store_key(&self, id: &str) -> Result<String> {
        Ok(format!(
            "store-links-v1:{}:{id}",
            self.discovery_preferences()?.country
        ))
    }
    pub(super) fn forget_store_links(&self, id: &str) -> Result<()> {
        self.lib
            .connect()?
            .execute(
                "DELETE FROM discovery_cache WHERE key LIKE ?",
                [format!("store-links-v1:%:{id}")],
            )
            .map_err(err)?;
        Ok(())
    }
    /// Sharing pages for this release: cached ones are free; at most one is fetched, paced like
    /// the Amazon match so the sharing service's rate limit holds.
    async fn store_pages(&self, r: &Record, cancel: &AtomicBool) -> Vec<Value> {
        let kind = if r.candidate.kind == "track" {
            "song"
        } else {
            "album"
        };
        let direct = r
            .catalog
            .deezer_album
            .filter(|_| r.candidate.kind != "track")
            .map(|id| ("d", id.to_string(), true));
        let matched = self
            .songlink_source(r)
            .map(|(p, id)| (p, id, r.catalog.status == "verified"));
        let mut pages = vec![];
        let mut fetched = false;
        for (platform, source_id, trusted) in direct.into_iter().chain(matched) {
            let page = match self.cached_sharing(platform, kind, &source_id) {
                Ok(Some(page)) => Some(page),
                _ if fetched || self.cancelled(cancel).is_err() => None,
                _ => {
                    fetched = true;
                    let mut gate = tokio::select! {g=self.link_gate.lock()=>g,_=self.interrupted(cancel)=>return pages};
                    if self.test_base.is_none() {
                        let wait = Duration::from_millis(6100).saturating_sub(gate.elapsed());
                        tokio::select! {_=tokio::time::sleep(wait)=>(),_=self.interrupted(cancel)=>return pages}
                    }
                    *gate = Instant::now();
                    self.sharing_page(platform, kind, &source_id, cancel)
                        .await
                        .ok()
                }
            };
            if let Some(page) = page.filter(|p| page_matches(&r.candidate, p, trusted)) {
                pages.push(page);
            }
        }
        pages
    }
    /// Every store with an exact page for this release where one is known, else a store search.
    pub async fn store_links(&self, id: &str, retry: bool) -> Result<Vec<StoreLink>> {
        let key = self.store_key(id)?;
        if !retry {
            if let Some(v) = self.cached_json::<Value>(&key, 7 * 86400)? {
                let fresh = timestamp().saturating_sub(v["at"].as_u64().unwrap_or(0))
                    < v["ttl"].as_u64().unwrap_or(0);
                if let (true, Ok(links)) = (fresh, serde_json::from_value(v["links"].clone())) {
                    return Ok(links);
                }
            }
        }
        let cancel = AtomicBool::new(false);
        let amazon = self.resolve_music(id, &cancel).await?;
        let r = self.record(id)?;
        let country = self.discovery_preferences()?.country;
        let pages = self.store_pages(&r, &cancel).await;
        let probes = self
            .cached_json::<Probes>(&self.probes_key(id)?, 7 * 86400)?
            .unwrap_or_default();
        let catalog_page = |store: &str| {
            r.catalog
                .url
                .as_deref()
                .filter(|_| r.catalog.status == "verified")
                .and_then(|u| store_url(store, u))
        };
        let mut links = vec![StoreLink {
            id: "amazonMusic".into(),
            label: "Amazon Music".into(),
            url: amazon.url,
            exact: amazon.exact,
            detail: amazon.label,
        }];
        for (store, label) in STORES.iter().skip(1) {
            let shared = pages.iter().find_map(|p| {
                p["sections"]
                    .as_array()?
                    .iter()
                    .filter_map(|s| s["links"].as_array())
                    .flatten()
                    .filter(|l| l["platform"] == *store)
                    .filter_map(|l| l["url"].as_str())
                    .find_map(|u| store_url(store, u))
            });
            let exact = shared
                .map(|u| (u, "Matched release via Songlink"))
                .or_else(|| {
                    let from_bandcamp_probe = || {
                        probes
                            .sources
                            .iter()
                            .filter(|p| p.id == "bandcamp" && p.state == "ready")
                            .find_map(|p| store_url("bandcamp", p.page.as_deref()?))
                    };
                    match *store {
                        "deezer" | "appleMusic" => catalog_page(store),
                        "bandcamp" => catalog_page(store).or_else(from_bandcamp_probe),
                        _ => None,
                    }
                    .map(|u| (u, "Matched release in the catalog"))
                });
            let link = match exact {
                Some((url, detail)) => Some(StoreLink {
                    id: (*store).into(),
                    label: (*label).into(),
                    url,
                    exact: true,
                    detail: detail.into(),
                }),
                None => store_search(store, &r, &country).map(|url| StoreLink {
                    id: (*store).into(),
                    label: (*label).into(),
                    url,
                    exact: false,
                    detail: if *store == "discogs" {
                        "Discogs search for physical editions".into()
                    } else {
                        format!("No exact {label} page found; opens a search")
                    },
                }),
            };
            links.extend(link);
        }
        // A complete answer keeps for a week; a partial one is retried soon.
        let ttl = if links[0].exact && !pages.is_empty() {
            7 * 86400
        } else {
            120
        };
        self.cache(
            &key,
            &json!({"at": timestamp(), "ttl": ttl, "links": links}),
        )?;
        Ok(links)
    }
    /// One store's link for this release, from the list the inspector shows.
    pub async fn store_link(&self, id: &str, store: &str) -> Result<StoreLink> {
        self.store_links(id, false)
            .await?
            .into_iter()
            .find(|l| l.id == store)
            .ok_or_else(|| "Unknown store".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_links_keep_only_their_store_and_needed_parameters() {
        assert_eq!(
            store_url("spotify", "https://open.spotify.com/album/abc?si=track").as_deref(),
            Some("https://open.spotify.com/album/abc")
        );
        assert_eq!(
            store_url(
                "youtubeMusic",
                "https://music.youtube.com/playlist?list=OLAK5&feature=x"
            )
            .as_deref(),
            Some("https://music.youtube.com/playlist?list=OLAK5")
        );
        assert_eq!(
            store_url("amazonStore", "https://amazon.fr/dp/B000000001?tag=x").as_deref(),
            Some("https://amazon.fr/dp/B000000001")
        );
        for (store, url) in [
            ("spotify", "http://open.spotify.com/album/abc"),
            ("spotify", "https://open.spotify.com.evil.test/album/abc"),
            ("tidal", "https://user@listen.tidal.com/album/1"),
            ("amazonStore", "https://amazon.evil/dp/B000000001"),
            ("discogs", "https://www.discogs.com/release/1"),
        ] {
            assert!(store_url(store, url).is_none(), "{url}");
        }
    }
    #[test]
    fn preview_source_follows_the_clip_not_an_artist_sample() {
        let mut c = Catalog {
            preview: Some("https://a.mzstatic.com/x.m4a".into()),
            provider: Some("Deezer".into()),
            preview_provider: Some("Apple".into()),
            preview_match: Some("release".into()),
            ..Default::default()
        };
        assert_eq!(Service::current_source(&c), Some("apple"));
        c.preview_match = Some("artist".into());
        assert_eq!(Service::current_source(&c), None);
        c.preview = None;
        c.preview_provider = Some("YouTube".into());
        assert_eq!(Service::current_source(&c), Some("youtube"));
    }
}
