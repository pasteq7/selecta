use super::*;
#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    pub exact: bool,
    pub label: String,
}
fn music_host(host: &str) -> bool {
    amazon_host(host, "music.")
}
fn validate_amazon(raw: &str, kind: &str) -> Result<()> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return Err("Invalid Amazon Music URL".into());
    }
    let u = tauri::Url::parse(raw).map_err(err)?;
    let parts = u.path().trim_matches('/').split('/').collect::<Vec<_>>();
    let valid = matches!(parts.as_slice(),["albums",asin] if asin.len()==10&&asin.chars().all(|c|c.is_ascii_alphanumeric()))
        || kind == "track"
            && matches!(parts.as_slice(),["tracks",asin] if asin.len()==10&&asin.chars().all(|c|c.is_ascii_alphanumeric()));
    if u.scheme() != "https"
        || !u.host_str().is_some_and(music_host)
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || !valid
    {
        return Err("Use an HTTPS music.amazon…/albums/ASIN (or /tracks/ASIN for a track) link, without tracking parameters".into());
    }
    Ok(())
}
fn sharing_host(u: &tauri::Url) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && matches!(u.host_str(), Some("album.link" | "song.link" | "odesli.co"))
}
fn page_data(html: &str) -> Result<Value> {
    let marker = html
        .find("id=\"__NEXT_DATA__\"")
        .or_else(|| html.find("id='__NEXT_DATA__'"))
        .ok_or("Sharing page format changed")?;
    let rest = &html[marker..];
    let start = rest.find('>').ok_or("Invalid sharing page")? + 1;
    let end = rest[start..]
        .find("</script>")
        .ok_or("Invalid sharing data")?
        + start;
    let v: Value =
        serde_json::from_str(&rest[start..end]).map_err(|_| "Invalid sharing page data")?;
    Ok(v["props"]["pageProps"]["pageData"].clone())
}
/// True when a sharing page describes this release (or track).
/// `trusted`: the page was fetched from an exact catalog id, so only the entity type is checked
/// (names such as "AC/DC" or "Beyoncé" may be spelled differently by the sharing service).
pub(super) fn page_matches(c: &Candidate, v: &Value, trusted: bool) -> bool {
    let entity = &v["entityData"];
    entity["type"].as_str() == Some(if c.kind == "track" { "song" } else { "album" })
        && (trusted
            || catalog::identity(
                c,
                entity["artistName"].as_str().unwrap_or(""),
                entity["title"].as_str().unwrap_or(""),
            ))
}
/// Only what link matching reads: the entity and each platform link.
fn trimmed_page(v: &Value) -> Value {
    let e = &v["entityData"];
    let links = v["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["links"].as_array())
        .flatten()
        .filter(|l| l["platform"].is_string() && l["url"].is_string())
        .map(|l| json!({"platform": l["platform"], "url": l["url"]}))
        .collect::<Vec<_>>();
    json!({
        "entityData": {"type": e["type"], "artistName": e["artistName"], "title": e["title"]},
        "sections": [{"links": links}],
    })
}
/// Amazon domain suffix for a store region.
pub(super) fn amazon_suffix(country: &str) -> &'static str {
    match country {
        "FR" => "fr",
        "DE" => "de",
        "GB" => "co.uk",
        "IT" => "it",
        "ES" => "es",
        "JP" => "co.jp",
        "CA" => "ca",
        "AU" => "com.au",
        "BR" => "com.br",
        "MX" => "com.mx",
        "IN" => "in",
        _ => "com",
    }
}
pub(super) fn amazon_host(host: &str, prefix: &str) -> bool {
    [
        "com", "fr", "de", "co.uk", "it", "es", "ca", "co.jp", "com.au", "com.br", "com.mx", "in",
    ]
    .iter()
    .any(|s| host == format!("{prefix}amazon.{s}"))
}
fn mapped_link(c: &Candidate, v: &Value, trusted: bool) -> Option<String> {
    if !page_matches(c, v, trusted) {
        return None;
    }
    v["sections"]
        .as_array()?
        .iter()
        .filter_map(|s| s["links"].as_array())
        .flatten()
        .filter(|l| l["platform"] == "amazonMusic")
        .filter_map(|l| l["url"].as_str())
        .find_map(|raw| {
            // Sharing pages commonly attach tracking parameters; keep only the validated resource.
            let mut u = tauri::Url::parse(raw).ok()?;
            if c.kind != "track" && u.query_pairs().any(|(k, _)| k == "trackAsin") {
                return None;
            }
            u.set_query(None);
            u.set_fragment(None);
            let url = u.to_string();
            validate_amazon(&url, &c.kind).ok().map(|_| url)
        })
}
/// The Amazon album a sharing page for one track points at (`/albums/ASIN?trackAsin=…`).
fn track_album(v: &Value) -> Option<String> {
    v["sections"]
        .as_array()?
        .iter()
        .filter_map(|s| s["links"].as_array())
        .flatten()
        .filter(|l| l["platform"] == "amazonMusic")
        .filter_map(|l| l["url"].as_str())
        .find_map(|raw| {
            let u = tauri::Url::parse(raw).ok()?;
            let parts = u.path().trim_matches('/').split('/').collect::<Vec<_>>();
            let ["albums", asin] = parts.as_slice() else {
                return None;
            };
            let url = format!("https://{}/albums/{asin}", u.host_str()?);
            validate_amazon(&url, "album").ok().map(|_| url)
        })
}
impl Service {
    fn music_search(&self, r: &Record, label: &str) -> Result<Link> {
        let suffix = amazon_suffix(&self.discovery_preferences()?.country);
        let mut u =
            tauri::Url::parse(&format!("https://music.amazon.{suffix}/search/")).map_err(err)?;
        u.path_segments_mut()
            .map_err(|_| "Invalid search URL")?
            .pop_if_empty()
            .push(
                &format!(
                    "{} {} {}",
                    r.candidate.artist,
                    r.candidate.title,
                    r.candidate.edition.as_deref().unwrap_or("")
                )
                .replace(['/', '\\', '?', '#', '%'], " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            );
        Ok(Link {
            url: u.into(),
            exact: false,
            label: format!("Amazon Music search — {label}"),
        })
    }
    fn cached_music_link(&self, r: &Record) -> Result<Option<Link>> {
        let db = self.lib.connect()?;
        let confirmed: Option<String> = db
            .query_row(
                "SELECT url FROM amazon_links WHERE id=? AND confirmed=1",
                [&r.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if let Some(url) = confirmed {
            if validate_amazon(&url, &r.candidate.kind).is_ok() {
                return Ok(Some(Link {
                    url,
                    exact: true,
                    label: "Confirmed Amazon Music edition".into(),
                }));
            }
        }
        let key = format!(
            "amazon-music-v2:{}:{}",
            self.discovery_preferences()?.country,
            r.id
        );
        let cached: Option<(String, i64)> = db
            .query_row(
                "SELECT json,created FROM discovery_cache WHERE key=?",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        if let Some((raw, at)) = cached {
            if let Ok(link) = serde_json::from_str::<Link>(&raw) {
                if timestamp().saturating_sub(at.max(0) as u64)
                    < if link.exact { 7 * 86400 } else { 120 }
                    && (!link.exact || validate_amazon(&link.url, &r.candidate.kind).is_ok())
                {
                    return Ok(Some(link));
                }
            }
        }
        Ok(None)
    }
    pub fn resolve(&self, id: &str) -> Result<Link> {
        let r = self.record(id)?;
        self.cached_music_link(&r)?.map_or_else(
            || self.music_search(&r, "direct release not yet matched"),
            Ok,
        )
    }
    pub async fn resolve_music(&self, id: &str, cancel: &AtomicBool) -> Result<Link> {
        let mut r = self.record(id)?;
        if let Some(link) = self.cached_music_link(&r)? {
            return Ok(link);
        }
        let mut gate = tokio::select! {g=self.link_gate.lock()=>g,_=self.interrupted(cancel)=>return Err("Cancelled".into())};
        if let Some(link) = self.cached_music_link(&r)? {
            return Ok(link);
        }
        if self.test_base.is_none() {
            let wait = Duration::from_millis(6100).saturating_sub(gate.elapsed());
            tokio::select! {_=tokio::time::sleep(wait)=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
        }
        *gate = Instant::now();
        // A release found by direct search keeps its exact Deezer id: try it first, no guessing.
        if r.catalog.url.is_none() && r.catalog.deezer_album.is_none() {
            let (c, _) = self.lookup(&r, cancel).await?;
            self.save_catalog(id, &c)?;
            r.catalog = c;
        }
        let result = async {
            // Both sources come from an exact catalog id (a search hit, or a lookup that already
            // passed the artist/title identity check), so the sharing page is trusted for names.
            let direct = r.catalog.deezer_album.map(|id| ("d", id.to_string(), true));
            let matched = self
                .songlink_source(&r)
                .map(|(p, id)| (p, id, r.catalog.status == "verified"));
            let mut last = Error::from("No matched catalog identifier");
            for (platform, source_id, trusted) in direct.into_iter().chain(matched) {
                match self
                    .amazon_via_sharing(&r, platform, &source_id, trusted, cancel)
                    .await
                {
                    Ok(url) => {
                        return Ok::<_, Error>(Link {
                            url,
                            exact: true,
                            label: "Amazon Music · matched artist and release via Songlink".into(),
                        })
                    }
                    Err(e) => last = e,
                }
            }
            // Songlink often lacks an album-level Amazon mapping for reissues but maps tracks exactly.
            let deezer = r.catalog.deezer_album.or_else(|| {
                (r.catalog.provider.as_deref() == Some("Deezer"))
                    .then_some(r.catalog.id)
                    .flatten()
            });
            if let (Some(album), false) = (deezer, r.candidate.kind == "track") {
                match self.amazon_via_tracks(album, cancel).await {
                    Ok(url) => {
                        return Ok(Link {
                            url,
                            exact: true,
                            label:
                                "Amazon Music · matched through tracks of this release (Songlink)"
                                    .into(),
                        })
                    }
                    Err(e) => last = e,
                }
            }
            Err(last)
        }
        .await;
        self.cancelled(cancel)?;
        let link = match result {
            Ok(l) => l,
            Err(e) => self.music_search(&r, e.message())?,
        };
        self.cache(
            &format!(
                "amazon-music-v2:{}:{}",
                self.discovery_preferences()?.country,
                id
            ),
            &serde_json::to_value(&link).map_err(err)?,
        )?;
        Ok(link)
    }
    /// The catalog identifier a lookup matched, as a sharing-service (platform, id) pair.
    pub(super) fn songlink_source(&self, r: &Record) -> Option<(&'static str, String)> {
        let source = r
            .catalog
            .url
            .as_deref()
            .filter(|s| catalog::provider_url(s))?;
        let u = tauri::Url::parse(source).ok()?;
        let track = r.candidate.kind == "track";
        let (platform, source_id) =
            if matches!(u.host_str(), Some("music.apple.com" | "itunes.apple.com")) {
                (
                    "i",
                    if track {
                        u.query_pairs()
                            .find(|(k, _)| k == "i")
                            .map(|(_, v)| v.into_owned())
                            .or_else(|| r.catalog.id.map(|id| id.to_string()))
                    } else {
                        r.catalog.id.map(|id| id.to_string())
                    },
                )
            } else {
                ("d", r.catalog.id.map(|id| id.to_string()))
            };
        source_id
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .map(|id| (platform, id))
    }
    async fn amazon_via_sharing(
        &self,
        r: &Record,
        platform: &str,
        source_id: &str,
        trusted: bool,
        cancel: &AtomicBool,
    ) -> Result<String> {
        let kind = if r.candidate.kind == "track" {
            "song"
        } else {
            "album"
        };
        let data = self.sharing_page(platform, kind, source_id, cancel).await?;
        mapped_link(&r.candidate, &data, trusted)
            .ok_or_else(|| "No Amazon Music link for this artist and edition".into())
    }
    /// Two of up to three tracks of a Deezer release must map to the same Amazon album.
    async fn amazon_via_tracks(&self, album: i64, cancel: &AtomicBool) -> Result<String> {
        let list = self
            .catalog_json(
                "deezer",
                &format!("album/{album}/tracks"),
                &[("limit", "100".into())],
                cancel,
            )
            .await?;
        let ids: Vec<i64> = list["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["id"].as_i64().filter(|id| *id > 0))
            .collect();
        let Some(last) = ids.len().checked_sub(1) else {
            return Err("No tracks listed for this release".into());
        };
        let mut picks = vec![0, ids.len() / 2, last];
        picks.dedup();
        let need = picks.len().min(2);
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (n, pick) in picks.iter().enumerate() {
            if n > 0 && self.test_base.is_none() {
                tokio::select! {_=tokio::time::sleep(Duration::from_millis(1500))=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
            }
            let page = self
                .sharing_page("d", "song", &ids[*pick].to_string(), cancel)
                .await;
            if let Some(url) = page.ok().as_ref().and_then(track_album) {
                let count = seen.entry(url.clone()).or_default();
                *count += 1;
                if *count >= need {
                    return Ok(url);
                }
            }
        }
        Err("Amazon Music does not list this release, even by track".into())
    }
    fn sharing_key(platform: &str, kind: &str, source_id: &str) -> String {
        format!("sharing-v1:{kind}:{platform}:{source_id}")
    }
    /// A sharing page fetched in the last week, without touching the network.
    pub(super) fn cached_sharing(
        &self,
        platform: &str,
        kind: &str,
        source_id: &str,
    ) -> Result<Option<Value>> {
        self.cached_json(&Self::sharing_key(platform, kind, source_id), 7 * 86400)
    }
    pub(super) async fn sharing_page(
        &self,
        platform: &str,
        kind: &str,
        source_id: &str,
        cancel: &AtomicBool,
    ) -> Result<Value> {
        if let Some(v) = self.cached_sharing(platform, kind, source_id)? {
            return Ok(v);
        }
        {
            let url = if let Some(base) = &self.test_base {
                format!("{base}/sharing/{platform}/{source_id}")
            } else {
                format!("https://{}.link/{platform}/{source_id}", kind)
            };
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(20))
                .user_agent("SelectaIndependent/0.1 (music release links)")
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() < 4 && sharing_host(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
                .map_err(err)?;
            let (code, bytes) = self
                .request(client.get(url), cancel, 2 * 1024 * 1024)
                .await?;
            if code != 200 {
                return Err(format!("Sharing lookup HTTP {code}").into());
            }
            let html = std::str::from_utf8(&bytes).map_err(err)?;
            let page = trimmed_page(&page_data(html)?);
            self.cache(&Self::sharing_key(platform, kind, source_id), &page)?;
            Ok(page)
        }
    }
    pub fn confirm_link(&self, id: &str, url: &str) -> Result<()> {
        let r = self.record(id)?;
        validate_amazon(url, &r.candidate.kind)?;
        self.lib
            .connect()?
            .execute(
                "INSERT OR REPLACE INTO amazon_links VALUES(?1,?2,1)",
                params![id, url],
            )
            .map_err(err)?;
        self.forget_store_links(id)
    }
    pub fn clear_link(&self, id: &str) -> Result<()> {
        let db = self.lib.connect()?;
        db.execute("DELETE FROM amazon_links WHERE id=?", [id])
            .map_err(err)?;
        db.execute(
            "DELETE FROM discovery_cache WHERE key LIKE ?",
            [format!("amazon-music-v2:%:{id}")],
        )
        .map_err(err)?;
        self.forget_store_links(id)
    }
    pub fn browser_link(&self, id: &str, kind: &str) -> Result<String> {
        let r = self.record(id)?;
        match kind {
            "amazon" => Ok(self.resolve(id)?.url),
            "provider" => r
                .catalog
                .url
                .filter(|u| catalog::provider_url(u))
                .ok_or("No matched provider link".into()),
            "youtube" => {
                let mut u = tauri::Url::parse("https://www.youtube.com/results").map_err(err)?;
                u.query_pairs_mut().append_pair(
                    "search_query",
                    &format!("{} {}", r.candidate.artist, r.candidate.title),
                );
                Ok(u.into())
            }
            _ => Err("Invalid link action".into()),
        }
    }
    pub fn run_record(
        self: &Arc<Self>,
        transfers: Arc<crate::transfer::Service>,
        id: String,
        program: u64,
        root: Option<i64>,
    ) -> Result<u64> {
        let r = self.record(&id)?;
        let (job, cancel) = self.start_job("link", r.provider, r.model)?;
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            let began = Instant::now();
            let result=async{tokio::select!{_=tokio::time::sleep(Duration::from_millis(80))=>(),_=s.interrupted(&cancel)=>return Err("Cancelled".into())}let link=s.resolve_music(&id,&cancel).await?;s.cancelled(&cancel)?;let run=transfers.enqueue_run(program,link.url.clone(),root)?;s.count_run_tracks(transfers.clone(),id.clone(),run);Ok::<_,String>(format!("{}; queued external run {run}; URL: {}",link.label,link.url))}.await;
            s.update(job, |j| {
                j.elapsed_ms = began.elapsed().as_secs_f64() * 1000.;
                j.attempts = 1;
                match result {
                    Ok(d) => {
                        j.state = "success".into();
                        j.detail = d
                    }
                    Err(e) => {
                        j.state = if cancel.load(Ordering::Relaxed) {
                            "cancelled"
                        } else {
                            "failed"
                        }
                        .into();
                        j.error = Some(e)
                    }
                }
            });
        });
        Ok(job)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_page_yields_its_amazon_album() {
        let page = json!({"sections":[{"links":[
            {"platform":"amazonStore","url":"https://amazon.com/dp/B00O6I1YNO"},
            {"platform":"amazonMusic","url":"https://music.amazon.com/albums/B00O6I1QP0?trackAsin=B00O6I1YNO"}]}]});
        assert_eq!(
            track_album(&page).as_deref(),
            Some("https://music.amazon.com/albums/B00O6I1QP0")
        );
        let unmapped = json!({"sections":[{"links":[{"platform":"amazonMusic"}]}]});
        assert!(track_album(&unmapped).is_none());
    }
    #[test]
    fn amazon_music_only_and_mapping_identity() {
        assert!(validate_amazon("https://music.amazon.fr/albums/B000000001", "album").is_ok());
        for u in [
            "https://www.amazon.fr/dp/B000000001",
            "https://music.amazon.fr.evil.test/albums/B000000001",
            "https://user@music.amazon.fr/albums/B000000001",
            "https://music.amazon.fr/albums/B000000001?trackAsin=B000000002",
            "http://music.amazon.fr/albums/B000000001",
        ] {
            assert!(validate_amazon(u, "album").is_err());
        }
        let c = Candidate {
            artist: "Artist".into(),
            title: "Album".into(),
            kind: "album".into(),
            year: None,
            edition: None,
            genre: String::new(),
            connections: vec![],
            key_track: None,
            alt_artist: None,
            album: None,
            reason: None,
        };
        let mut v = json!({"entityData":{"type":"album","artistName":"Artist","title":"Album"},"sections":[{"links":[{"platform":"amazonMusic","url":"https://music.amazon.fr/albums/B000000001?ref=x"}]}]});
        assert_eq!(
            mapped_link(&c, &v, false).as_deref(),
            Some("https://music.amazon.fr/albums/B000000001")
        );
        v["entityData"]["title"] = json!("Album (Deluxe)");
        assert!(mapped_link(&c, &v, false).is_none());
        assert!(page_data("<script id=\"__NEXT_DATA__\">{\"props\":{\"pageProps\":{\"pageData\":{\"ok\":true}}}}</script>").unwrap()["ok"]==true);
    }
}
