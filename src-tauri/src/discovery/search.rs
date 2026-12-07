//! Direct catalog search: find an artist or album by name and list their releases,
//! flagging what the library already owns. Results are staged as ordinary discovery
//! records so previews, the inspector and the Wishlist work unchanged.
use super::context::{core_title, Owned};
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistHit {
    pub id: i64,
    pub name: String,
    pub fans: u64,
}
#[derive(Serialize, Default, Clone, Copy)]
pub struct Counts {
    pub album: usize,
    pub ep: usize,
    pub single: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub artists: Vec<ArtistHit>,
    pub records: Vec<Record>,
    /// Ids of `records` the library already contains.
    pub owned: Vec<String>,
    /// How many releases of each type the artist has (artist pages only).
    pub counts: Counts,
    /// Which type `records` holds: album, ep, single or all ("" for album searches).
    pub kind: String,
}
pub struct Release {
    pub(super) candidate: Candidate,
    cover: Option<String>,
    pub(super) deezer: Option<i64>,
    kind: &'static str,
}

/// Releases from a Deezer album list: duplicate editions and remixes collapsed, newest first.
pub(super) fn releases(data: &Value, artist: Option<&str>, limit: usize) -> Vec<Release> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for a in data["data"].as_array().into_iter().flatten() {
        let title = a["title"].as_str().unwrap_or("").trim();
        let name = artist
            .or_else(|| a["artist"]["name"].as_str())
            .unwrap_or("")
            .trim();
        let kind = match a["record_type"].as_str().unwrap_or("album") {
            "single" => "single",
            "ep" => "ep",
            _ => "album",
        };
        if title.is_empty()
            || name.is_empty()
            || title.len() > 200
            || name.len() > 200
            || !seen.insert((norm(name), core_title(title), kind))
        {
            continue;
        }
        let year = a["release_date"]
            .as_str()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse::<u32>().ok())
            .filter(|y| *y > 1000);
        out.push(Release {
            candidate: Candidate {
                artist: name.to_owned(),
                title: title.to_owned(),
                kind: if kind == "album" { "album" } else { "ep" }.into(),
                year,
                edition: None,
                genre: String::new(),
                connections: vec![],
                key_track: None,
                alt_artist: None,
                album: None,
                reason: None,
            },
            cover: a["cover_xl"]
                .as_str()
                .or_else(|| a["cover_big"].as_str())
                .map(str::to_owned),
            deezer: a["id"].as_i64().filter(|id| *id > 0),
            kind,
        });
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.candidate.year));
    out.truncate(limit);
    out
}

impl Service {
    pub(super) async fn stage(
        self: &Arc<Self>,
        found: Vec<Release>,
        artists: Vec<ArtistHit>,
        counts: Counts,
        kind: &str,
        label: &str,
    ) -> Result<Found> {
        let provider = self.active_provider()?;
        let model = self.config(provider)?.model;
        let owned = Owned::load(&*self.lib.connect()?)?;
        let (mut records, mut flags, mut covers) = (vec![], vec![], vec![]);
        for release in found {
            let id = release.candidate.key();
            let is_owned = owned.contains(&release.candidate);
            self.store_record(&Record {
                id: id.clone(),
                candidate: release.candidate,
                scope_label: label.into(),
                origin: None,
                context_hash: "search".into(),
                provider,
                model: model.clone(),
                catalog: Catalog {
                    status: "unverified".into(),
                    detail: "Catalog verification has not run".into(),
                    deezer_album: release.deezer,
                    ..Default::default()
                },
                created: timestamp(),
                state: "available".into(),
            })?;
            let mut record = self.record(&id)?;
            // Records staged before the Deezer id was kept get it now.
            if record.catalog.deezer_album.is_none() && release.deezer.is_some() {
                record.catalog.deezer_album = release.deezer;
                self.save_catalog(&id, &record.catalog)?;
            }
            if record.catalog.artwork.is_none() {
                if let Some(url) = release.cover {
                    covers.push((id.clone(), url));
                }
            }
            if is_owned {
                flags.push(id);
            }
            records.push(record);
        }
        // Covers arrive in the background; the page refreshes records while they land.
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            let cancel = AtomicBool::new(false);
            for (id, url) in covers {
                let Ok(data) = s.artwork(&url, &cancel).await else {
                    continue;
                };
                if let Ok(mut r) = s.record(&id) {
                    if r.catalog.checked_at == 0 && r.catalog.artwork.is_none() {
                        r.catalog.artwork = Some(data);
                        let _ = s.save_catalog(&id, &r.catalog);
                    }
                }
            }
        });
        Ok(Found {
            artists,
            records,
            owned: flags,
            counts,
            kind: kind.into(),
        })
    }
    /// Artists matching the text, plus albums whose title matches it.
    pub async fn search_catalog(self: &Arc<Self>, query: &str) -> Result<Found> {
        let q = query.trim();
        if q.is_empty() || q.chars().count() > 120 {
            return Err("Type 1–120 characters to search".into());
        }
        let cancel = AtomicBool::new(false);
        let artists = self
            .catalog_json(
                "deezer",
                "search/artist",
                &[("q", q.into()), ("limit", "8".into())],
                &cancel,
            )
            .await?;
        let albums = self
            .catalog_json(
                "deezer",
                "search/album",
                &[("q", q.into()), ("limit", "24".into())],
                &cancel,
            )
            .await
            .unwrap_or(Value::Null);
        let mut hits: Vec<ArtistHit> = artists["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let name = a["name"].as_str()?.trim();
                let id = a["id"].as_i64().filter(|id| *id > 0)?;
                (!name.is_empty() && name.len() <= 200).then(|| ArtistHit {
                    id,
                    name: name.to_owned(),
                    fans: a["nb_fan"].as_u64().unwrap_or(0),
                })
            })
            .collect();
        // Deezer's order is not by popularity: an exact name match with the most fans is the artist meant.
        let wanted = norm(q);
        hits.sort_by_key(|h| std::cmp::Reverse((norm(&h.name) == wanted, h.fans)));
        self.stage(
            releases(&albums, None, 24),
            hits,
            Counts::default(),
            "",
            "Search",
        )
        .await
    }
    /// Albums, EPs or singles the catalog lists for one artist (`kind` none = pick a sensible default).
    pub async fn artist_albums(
        self: &Arc<Self>,
        id: i64,
        name: &str,
        kind: Option<&str>,
    ) -> Result<Found> {
        let name = name.trim();
        if id <= 0 || name.is_empty() || name.len() > 200 {
            return Err("Invalid artist".into());
        }
        let data = self
            .catalog_json(
                "deezer",
                &format!("artist/{id}/albums"),
                &[("limit", "100".into())],
                &AtomicBool::new(false),
            )
            .await?;
        let mut all = releases(&data, Some(name), usize::MAX);
        let count = |k: &str| all.iter().filter(|r| r.kind == k).count();
        let counts = Counts {
            album: count("album"),
            ep: count("ep"),
            single: count("single"),
        };
        let kind = match kind {
            Some(k @ ("album" | "ep" | "single" | "all")) => k,
            _ if counts.album > 0 => "album",
            _ if counts.ep > 0 => "ep",
            _ => "single",
        };
        all.retain(|r| kind == "all" || r.kind == kind);
        all.truncate(48);
        self.stage(all, vec![], counts, kind, "Search").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releases_collapse_editions_and_keep_types() {
        let data = json!({"data":[
            {"id":1,"title":"Alpha","record_type":"album","release_date":"2001-05-01","cover_xl":"https://cdn-images.dzcdn.net/a.jpg"},
            {"id":2,"title":"Alpha (Deluxe Edition)","record_type":"album","release_date":"2011-05-01"},
            {"id":3,"title":"Beta","record_type":"ep","release_date":"2010-01-01"},
            {"id":4,"title":"Gamma","record_type":"single","release_date":"2012-01-01"},
            {"id":5,"title":"Gamma (Some Remix)","record_type":"single","release_date":"2012-02-01"},
            {"id":6,"title":"Delta","record_type":"album"}
        ]});
        let out = releases(&data, Some("Band"), 10);
        let names: Vec<_> = out.iter().map(|r| r.candidate.title.as_str()).collect();
        assert_eq!(names, ["Gamma", "Beta", "Alpha", "Delta"]);
        assert_eq!(out[0].kind, "single");
        assert_eq!(out[0].candidate.kind, "ep");
        assert_eq!(out[2].candidate.year, Some(2001));
        assert_eq!(out[2].deezer, Some(1));
        assert!(out[2].cover.is_some());
        assert_eq!(out[3].candidate.year, None);
    }
}
