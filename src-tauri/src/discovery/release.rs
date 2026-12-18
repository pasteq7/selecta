//! Same-release clips are fetched and validated natively. The renderer selects an
//! opaque catalog track key, never a URL or an audio command.
use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrack {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub disc: u32,
    pub number: u32,
    pub preview: Option<String>,
    /// Deezer's score for the track, kept in the cache; Apple listings have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<u32>,
    /// Where the track stands on its release, added as a page is served while Show popular tracks is on.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub popularity: Option<library::popularity::Score>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedRelease {
    #[serde(default)]
    version: u8,
    #[serde(default)]
    release_title: Option<String>,
    country: String,
    provider: String,
    catalog_id: i64,
    checked: u64,
    tracks: Vec<ReleaseTrack>,
    truncated: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePage {
    pub release_title: Option<String>,
    pub tracks: Vec<ReleaseTrack>,
    pub total: usize,
    pub truncated: bool,
    pub provider: String,
    /// Some track of the release has a popularity score, so every row keeps room for one.
    pub popular: bool,
}
impl Service {
    async fn containing_release(
        &self,
        record: &Record,
        cancel: &AtomicBool,
    ) -> Result<Option<(i64, String)>> {
        let catalog = &record.catalog;
        let track_id = catalog.id.ok_or("Missing matched track ID")?;
        let value = if catalog.provider.as_deref() == Some("Apple") {
            let response = self
                .catalog_json(
                    "apple",
                    "lookup",
                    &[
                        ("id", track_id.to_string()),
                        ("entity", "song".into()),
                        ("country", self.discovery_preferences()?.country),
                    ],
                    cancel,
                )
                .await?;
            response["results"]
                .as_array()
                .and_then(|rows| {
                    rows.iter().find(|v| {
                        v["trackId"].as_i64() == Some(track_id)
                            && catalog::identity(
                                &record.candidate,
                                v["artistName"].as_str().unwrap_or(""),
                                v["trackName"].as_str().unwrap_or(""),
                            )
                    })
                })
                .cloned()
                .ok_or("Matched track identity changed; retry catalog matching")?
        } else if catalog.provider.as_deref() == Some("Deezer") {
            let value = self
                .catalog_json("deezer", &format!("track/{track_id}"), &[], cancel)
                .await?;
            if value["id"].as_i64() != Some(track_id)
                || !catalog::identity(
                    &record.candidate,
                    value["artist"]["name"].as_str().unwrap_or(""),
                    value["title"].as_str().unwrap_or(""),
                )
            {
                return Err("Matched track identity changed; retry catalog matching".into());
            }
            value
        } else {
            return Ok(None);
        };
        let (id, title) = if catalog.provider.as_deref() == Some("Apple") {
            (
                value["collectionId"].as_i64(),
                value["collectionName"].as_str(),
            )
        } else {
            (
                value["album"]["id"].as_i64(),
                value["album"]["title"].as_str(),
            )
        };
        Ok(id
            .zip(title)
            .filter(|(id, title)| *id > 0 && !title.trim().is_empty())
            .map(|(id, title)| (id, library::text(title))))
    }

    async fn release_cache(
        &self,
        id: &str,
        retry: bool,
        cancel: &AtomicBool,
    ) -> Result<CachedRelease> {
        let record = self.record(id)?;
        let catalog = &record.catalog;
        // A release from direct search lists its tracks from its own Deezer id, no lookup needed.
        let (catalog_id, provider) = match (catalog.id, catalog.provider.as_deref()) {
            (Some(id), Some(provider)) => (id, provider),
            (Some(_), None) => return Err("No matched catalog provider".into()),
            (None, _) => match catalog
                .deezer_album
                .filter(|_| record.candidate.kind != "track")
            {
                Some(id) => (id, "Deezer"),
                None => {
                    return Err(
                        "Release is still being matched. Retry catalog lookup first.".into(),
                    )
                }
            },
        };
        let country = self.discovery_preferences()?.country;
        let raw: Option<String> = self
            .preferences()?
            .query_row("SELECT json FROM release_previews WHERE id=?", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        if !retry {
            if let Some(cache) = raw
                .and_then(|s| serde_json::from_str::<CachedRelease>(&s).ok())
                .filter(|c| {
                    c.version == 2
                        && c.country == country
                        && c.provider == provider
                        && c.catalog_id == catalog_id
                        && timestamp().saturating_sub(c.checked) < 3600
                })
            {
                return Ok(cache);
            }
        }
        self.cancelled(cancel)?;
        let related = if record.candidate.kind == "track" {
            self.containing_release(&record, cancel).await?
        } else {
            None
        };
        let listing_id = related.as_ref().map_or(catalog_id, |r| r.0);
        let mut listing_candidate = record.candidate.clone();
        if let Some((_, title)) = &related {
            listing_candidate.title = title.clone();
            listing_candidate.kind = "album".into();
            listing_candidate.edition = None;
            listing_candidate.year = None;
        }
        let mut tracks = Vec::new();
        let mut truncated = false;
        if record.candidate.kind == "track" && related.is_none() {
            tracks.push(ReleaseTrack {
                key: format!("{provider}:{catalog_id}"),
                title: record.candidate.title.clone(),
                artist: record.candidate.artist.clone(),
                disc: 1,
                number: 1,
                preview: catalog.preview.clone(),
                rank: None,
                popularity: None,
            });
        } else if provider == "Apple" {
            let result = self
                .catalog_json(
                    "apple",
                    "lookup",
                    &[
                        ("id", listing_id.to_string()),
                        ("entity", "song".into()),
                        ("limit", "200".into()),
                        ("country", country.clone()),
                    ],
                    cancel,
                )
                .await?;
            let values = result["results"]
                .as_array()
                .ok_or("Invalid release track response")?;
            // Verify the release itself as well as each track's album identity.
            for value in values
                .iter()
                .filter(|v| v["wrapperType"] == "track" || v["trackId"].is_number())
            {
                if value["collectionId"].as_i64() != Some(listing_id)
                    || if related.is_some() {
                        norm(value["collectionName"].as_str().unwrap_or(""))
                            != norm(&listing_candidate.title)
                    } else {
                        !catalog::identity(
                            &listing_candidate,
                            value["artistName"].as_str().unwrap_or(""),
                            value["collectionName"].as_str().unwrap_or(""),
                        )
                    }
                {
                    continue;
                }
                let Some(key) = value["trackId"].as_i64() else {
                    continue;
                };
                let title = library::text(value["trackName"].as_str().unwrap_or(""));
                if title.is_empty() {
                    continue;
                }
                tracks.push(ReleaseTrack {
                    key: format!("Apple:{key}"),
                    title,
                    artist: library::text(value["artistName"].as_str().unwrap_or("")),
                    disc: value["discNumber"].as_u64().unwrap_or(1).min(999) as u32,
                    number: value["trackNumber"]
                        .as_u64()
                        .unwrap_or(tracks.len() as u64 + 1)
                        .min(9999) as u32,
                    preview: self.preview_url(value["previewUrl"].as_str()),
                    rank: None,
                    popularity: None,
                });
                if tracks.len() == 200 {
                    truncated = true;
                    break;
                }
            }
        } else if provider == "Deezer" {
            let album = self
                .catalog_json("deezer", &format!("album/{listing_id}"), &[], cancel)
                .await?;
            if album["id"].as_i64() != Some(listing_id)
                || if related.is_some() {
                    norm(album["title"].as_str().unwrap_or("")) != norm(&listing_candidate.title)
                } else {
                    !catalog::identity(
                        &listing_candidate,
                        album["artist"]["name"].as_str().unwrap_or(""),
                        album["title"].as_str().unwrap_or(""),
                    )
                }
            {
                return Err("Catalog release identity changed; retry matching".into());
            }
            for page in 0..2 {
                let result = self
                    .catalog_json(
                        "deezer",
                        &format!("album/{listing_id}/tracks"),
                        &[("limit", "100".into()), ("index", (page * 100).to_string())],
                        cancel,
                    )
                    .await?;
                let values = result["data"]
                    .as_array()
                    .ok_or("Invalid release track response")?;
                let received = page * 100 + values.len();
                let total = result["total"].as_u64().unwrap_or(received as u64) as usize;
                truncated = total > received;
                for value in values.iter().take(100) {
                    let Some(key) = value["id"].as_i64() else {
                        continue;
                    };
                    let title = library::text(value["title"].as_str().unwrap_or(""));
                    if title.is_empty() {
                        continue;
                    }
                    tracks.push(ReleaseTrack {
                        key: format!("Deezer:{key}"),
                        title,
                        artist: library::text(
                            value["artist"]["name"]
                                .as_str()
                                .unwrap_or(&record.candidate.artist),
                        ),
                        disc: value["disk_number"].as_u64().unwrap_or(1).min(999) as u32,
                        number: value["track_position"]
                            .as_u64()
                            .unwrap_or(tracks.len() as u64 + 1)
                            .min(9999) as u32,
                        preview: self.preview_url(value["preview"].as_str()),
                        rank: value["rank"].as_u64().and_then(|n| u32::try_from(n).ok()),
                        popularity: None,
                    });
                }
                if values.len() < 100 || !truncated {
                    break;
                }
            }
        } else {
            return Err("This catalog has no track preview listing".into());
        }
        self.cancelled(cancel)?;
        tracks.sort_by_key(|t| (t.disc, t.number));
        let mut seen = std::collections::HashSet::new();
        tracks.retain(|t| seen.insert(t.key.clone()));
        let cache = CachedRelease {
            version: 2,
            release_title: related.map(|r| r.1),
            country,
            provider: provider.into(),
            catalog_id,
            checked: timestamp(),
            tracks,
            truncated,
        };
        self.preferences()?
            .execute(
                "INSERT OR REPLACE INTO release_previews VALUES(?1,?2)",
                params![id, serde_json::to_string(&cache).map_err(err)?],
            )
            .map_err(err)?;
        Ok(cache)
    }
    /// How many tracks a record's release has, from the same listing the release panel shows
    /// (cached for an hour). None for single tracks, partial listings or a failed lookup.
    async fn expected_tracks(&self, id: &str) -> Option<u32> {
        if self.record(id).ok()?.candidate.kind == "track" {
            return None;
        }
        let cache = self
            .release_cache(id, false, &AtomicBool::new(false))
            .await
            .ok()?;
        (!cache.truncated && !cache.tracks.is_empty()).then_some(cache.tracks.len() as u32)
    }
    /// Gives a program run sent from Discover its expected track count once it is known, without
    /// holding up the send itself.
    pub fn count_run_tracks(
        self: &Arc<Self>,
        transfers: Arc<crate::transfer::Service>,
        id: String,
        run: u64,
    ) {
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(count) = s.expected_tracks(&id).await {
                transfers.set_expected_tracks(run, count);
            }
        });
    }
    /// The track count, artist and title of a Deezer or Apple Music album link: what a program
    /// run started from Run a URL fetches. None for other stores, track links or a failed lookup.
    async fn link_release(&self, link: &str) -> Option<LinkRelease> {
        let cancel = AtomicBool::new(false);
        let (count, artist, title) = match album_link(link)? {
            AlbumLink::Deezer(id) => {
                let album = self
                    .catalog_json("deezer", &format!("album/{id}"), &[], &cancel)
                    .await
                    .ok()?;
                if album["id"].as_i64() != Some(id) {
                    return None;
                }
                (
                    album["nb_tracks"].as_u64(),
                    album["artist"]["name"].as_str().map(library::text),
                    album["title"].as_str().map(library::text),
                )
            }
            AlbumLink::Apple { id, country } => {
                let country = match country {
                    Some(c) => c,
                    None => self.discovery_preferences().ok()?.country,
                };
                let found = self
                    .catalog_json(
                        "apple",
                        "lookup",
                        &[("id", id.to_string()), ("country", country)],
                        &cancel,
                    )
                    .await
                    .ok()?;
                let album = found["results"]
                    .as_array()?
                    .iter()
                    .find(|v| v["collectionId"].as_i64() == Some(id))?;
                (
                    album["trackCount"].as_u64(),
                    album["artistName"].as_str().map(library::text),
                    album["collectionName"].as_str().map(library::text),
                )
            }
        };
        let named = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
        Some(LinkRelease {
            count: count.filter(|c| (1..=999).contains(c)).map(|c| c as u32),
            artist: named(artist),
            title: named(title),
        })
    }
    /// Gives a program run started from a store link its artist, album and expected track count,
    /// when the link is a Deezer or Apple Music album.
    pub fn describe_link_run(
        self: &Arc<Self>,
        transfers: Arc<crate::transfer::Service>,
        link: String,
        run: u64,
    ) {
        if album_link(&link).is_none() {
            return;
        }
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(r) = s.link_release(&link).await {
                transfers.set_link_release(run, r.count, r.artist, r.title);
            }
        });
    }
    pub async fn release_tracks(
        &self,
        id: &str,
        offset: usize,
        retry: bool,
    ) -> Result<ReleasePage> {
        if offset > 200 {
            return Err("Release offset exceeds bounds".into());
        }
        // Rapid release browsing must not queue obsolete catalog requests ahead
        // of the current release. Audio preview cancellation remains independent.
        let cancel = {
            let mut current = self
                .release_cancel
                .lock()
                .map_err(|_| "Release listing unavailable")?;
            current.store(true, Ordering::Relaxed);
            let next = Arc::new(AtomicBool::new(false));
            *current = next.clone();
            next
        };
        let cache = self.release_cache(id, retry, &cancel).await?;
        let mut tracks = cache.tracks;
        // Ranked across the whole release, not the page, like an album in the library. Deezer was
        // already asked for the listing, so the setting only decides whether the scores show.
        let shown = self
            .lib
            .connect()
            .and_then(|db| library::popularity::enabled(&db))
            .unwrap_or(false);
        let mut popular = false;
        if shown {
            let ranks: Vec<(i64, u32)> = tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| Some((i as i64, t.rank?)))
                .collect();
            for score in library::popularity::ranked(&ranks) {
                popular = true;
                let at = score.id as usize;
                tracks[at].popularity = Some(score);
            }
        }
        Ok(ReleasePage {
            release_title: cache.release_title,
            total: tracks.len(),
            tracks: tracks.into_iter().skip(offset).take(50).collect(),
            truncated: cache.truncated,
            provider: cache.provider,
            popular,
        })
    }
    pub async fn track_preview_file(
        &self,
        id: &str,
        key: &str,
        cancel: &AtomicBool,
    ) -> Result<(PathBuf, String)> {
        if key.len() > 80 {
            return Err("Invalid preview track key".into());
        }
        for retry in [false, true] {
            let cache = self.release_cache(id, retry, cancel).await?;
            let track = cache
                .tracks
                .iter()
                .find(|t| t.key == key)
                .ok_or("Track no longer belongs to this release. Refresh tracks.")?;
            let url = track
                .preview
                .as_deref()
                .ok_or("No preview for this track")?;
            match self.cache_clip(id, url, cancel).await {
                Ok(path) => return Ok((path, format!("{} · {}", track.artist, track.title))),
                Err(_) if !retry && !cancel.load(Ordering::Relaxed) => continue,
                Err(e) => return Err(e),
            }
        }
        Err("Preview unavailable".into())
    }
    pub(super) async fn cache_clip(
        &self,
        id: &str,
        url: &str,
        cancel: &AtomicBool,
    ) -> Result<PathBuf> {
        self.cancelled(cancel)?;
        if self.preview_url(Some(url)).is_none() {
            return Err("Invalid preview source".into());
        }
        let directory = self.lib.profile.join("previews");
        crate::profile::reject_reparse(&directory)?;
        std::fs::create_dir_all(&directory).map_err(err)?;
        let path = directory.join(format!(
            "{id}-{}.audio",
            &hash(catalog::clip_key(url))[..16]
        ));
        crate::profile::reject_reparse(&path)?;
        if fallback::cached(&path) {
            return Ok(path);
        }
        if catalog::clip_expired(url) {
            return Err("Preview link expired".into());
        }
        let (code, bytes) = self
            .request(
                self.client.get(url).timeout(Duration::from_secs(25)),
                cancel,
                15 * 1024 * 1024,
            )
            .await?;
        if code != 200 || bytes.is_empty() {
            return Err(format!("Preview download failed (HTTP {code})").into());
        }
        lofty::probe::Probe::new(std::io::Cursor::new(&bytes))
            .guess_file_type()
            .map_err(err)?
            .read()
            .map_err(|e| format!("Official preview is not usable audio: {e}"))?;
        self.cancelled(cancel)?;
        use std::io::Write;
        let temp = directory.join(format!("{id}-{}.part", self.id()));
        let result = (|| -> Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(err)?;
            f.write_all(&bytes).map_err(err)?;
            f.sync_all().map_err(err)?;
            drop(f);
            std::fs::rename(&temp, &path).map_err(err)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result?;
        fallback::prune(&directory);
        Ok(path)
    }
}
struct LinkRelease {
    count: Option<u32>,
    artist: Option<String>,
    title: Option<String>,
}
#[derive(Debug, PartialEq)]
enum AlbumLink {
    Deezer(i64),
    Apple { id: i64, country: Option<String> },
}
/// Reads an album id from a Deezer or Apple Music album link. A link to one track of an
/// album (Apple's `?i=`, Deezer's `/track/`) is not an album, so it gives None.
fn album_link(link: &str) -> Option<AlbumLink> {
    let url = tauri::Url::parse(link.trim()).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let after_album = segments
        .iter()
        .position(|s| s.eq_ignore_ascii_case("album"))
        .map(|i| &segments[i + 1..])?;
    if host == "deezer.com" || host.ends_with(".deezer.com") {
        let id = after_album.first()?.parse::<i64>().ok()?;
        return (id > 0).then_some(AlbumLink::Deezer(id));
    }
    if host == "music.apple.com" || host == "itunes.apple.com" {
        if url.query_pairs().any(|(k, _)| k == "i") {
            return None;
        }
        let id = after_album
            .last()?
            .trim_start_matches("id")
            .parse::<i64>()
            .ok()?;
        let country = segments
            .first()
            .filter(|s| s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic()))
            .map(|s| s.to_ascii_uppercase());
        return (id > 0).then_some(AlbumLink::Apple { id, country });
    }
    None
}
#[cfg(test)]
mod link_tests {
    use super::*;
    #[test]
    fn album_links_from_deezer_and_apple() {
        assert_eq!(
            album_link("https://www.deezer.com/fr/album/302127"),
            Some(AlbumLink::Deezer(302127))
        );
        assert_eq!(
            album_link("https://deezer.com/album/302127?utm=x"),
            Some(AlbumLink::Deezer(302127))
        );
        assert_eq!(
            album_link("https://music.apple.com/gb/album/discovery/697194953"),
            Some(AlbumLink::Apple {
                id: 697194953,
                country: Some("GB".into())
            })
        );
        assert_eq!(
            album_link("https://itunes.apple.com/album/id697194953"),
            Some(AlbumLink::Apple {
                id: 697194953,
                country: None
            })
        );
        for other in [
            "https://music.apple.com/gb/album/discovery/697194953?i=697195462",
            "https://www.deezer.com/track/3135556",
            "https://music.amazon.com/albums/B00AB12CDE",
            "https://open.spotify.com/album/2noRn2Aes5aoNVsU6iWThc",
            "https://evil.example/deezer.com/album/1",
            "not a link",
        ] {
            assert_eq!(album_link(other), None, "{other}");
        }
    }
}
