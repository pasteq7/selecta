//! Immutable run context connects discovery to a real, validated import folder.
use super::*;
use crate::transfer::{RunDestination, RunOrigin};
impl Service {
    pub(super) fn destination_scope(&self, record: &Record) -> Result<String> {
        Ok(if let Some(s) = &record.origin {
            serde_json::to_string(&(s.root_id, s.folder_id, &s.genre, &s.reference)).map_err(err)?
        } else {
            format!("label:{}", record.scope_label)
        })
    }
    pub fn run_targets(&self, transfers: &crate::transfer::Service, id: &str) -> Result<Value> {
        let record = self.record(id)?;
        let key = self.destination_scope(&record)?;
        let saved: Option<String> = self
            .preferences()?
            .query_row(
                "SELECT json FROM discovery_destinations WHERE scope=?",
                [&key],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if let Some(choice) = saved.and_then(|s| serde_json::from_str::<RunDestination>(&s).ok()) {
            if let Ok(valid) = transfers.validate_destination(choice.root_id, &choice.destination) {
                return Ok(json!({"choices":[valid],"remembered":true}));
            }
        }
        let origin = record.origin.as_ref();
        let mut choices = Vec::new();
        let db = self.lib.connect()?;
        if let Some(folder) = origin.and_then(|s| s.folder_id) {
            let found: Option<(i64, String)> = db
                .query_row(
                    "SELECT root_id,relative FROM folders WHERE id=? AND removed=0",
                    [folder],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(err)?;
            if let Some((root, relative)) = found {
                if let Ok(c) = transfers.validate_destination(root, &relative.replace('\\', "/")) {
                    choices.push(c);
                }
            }
        } else {
            let genre = origin.and_then(|s| match &s.reference {
                Some(Reference::Genre { name }) => Some(name.as_str()),
                None => s.genre.as_deref(),
                _ => None,
            });
            if let Some(genre) = genre.filter(|s| !s.is_empty()) {
                let root = origin.and_then(|s| s.root_id);
                let mut stmt = db.prepare("SELECT root_id,relative FROM folders WHERE removed=0 AND name=?1 COLLATE NOCASE AND (?2 IS NULL OR root_id=?2) ORDER BY root_id,relative LIMIT 50").map_err(err)?;
                let folders = stmt
                    .query_map(params![genre, root], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                    })
                    .map_err(err)?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(err)?;
                for (root, relative) in folders {
                    if let Ok(c) =
                        transfers.validate_destination(root, &relative.replace('\\', "/"))
                    {
                        choices.push(c);
                    }
                }
            } else if let Some(root) = origin.and_then(|s| s.root_id) {
                if let Ok(c) = transfers.validate_destination(root, "") {
                    choices.push(c);
                }
            }
        }
        if choices.is_empty() {
            // Releases from direct search have no scope: offer where this artist already lives, else each music root.
            let mut stmt = db
                .prepare("SELECT DISTINCT t.root_id,f.relative FROM library_tracks t JOIN folders f ON f.id=t.folder_id WHERE t.removed=0 AND (lower(t.album_artist)=lower(?1) OR lower(t.artist)=lower(?1)) LIMIT 200")
                .map_err(err)?;
            let owned = stmt
                .query_map([&record.candidate.artist], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(err)?;
            let mut seen = std::collections::HashSet::new();
            let artist = crate::library::fold(record.candidate.artist.trim());
            for (root, relative) in owned {
                let relative = relative.replace('\\', "/");
                // Programs create Artist/Album themselves, so suggest the top-level folder the artist
                // already lives in (Genre/Artist/…), or the root itself when that top-level folder
                // is the artist's own (Artist/Album).
                let top = relative
                    .trim_matches('/')
                    .split('/')
                    .next()
                    .unwrap_or_default();
                let parent = if top.is_empty() || crate::library::fold(top) == artist {
                    ""
                } else {
                    top
                };
                if seen.insert((root, parent.to_owned())) && choices.len() < 5 {
                    if let Ok(c) = transfers.validate_destination(root, parent) {
                        choices.push(c);
                    }
                }
            }
            if choices.is_empty() {
                for root in self.lib.roots()? {
                    if let Ok(c) = transfers.validate_destination(root.id, "") {
                        choices.push(c);
                    }
                }
            }
        }
        Ok(json!({"choices":choices,"remembered":false}))
    }
    pub fn send_record(
        &self,
        transfers: &crate::transfer::Service,
        id: &str,
        program: u64,
        root: i64,
        destination: &str,
    ) -> Result<u64> {
        let record = self.record(id)?;
        let link = self.resolve(id)?;
        if !link.exact {
            return Err("Confirm an exact provider release before sending to a program. Search links cannot be sent automatically.".into());
        }
        let target = transfers.validate_destination(root, destination)?;
        let origin = RunOrigin {
            record_id: id.into(),
            release: record.candidate.title.clone(),
            artist: record.candidate.artist.clone(),
            scope_label: record.scope_label.clone(),
            provider_label: link.label,
            destination: target.clone(),
        };
        let run = transfers.enqueue_context_run(program, link.url, Some(root), Some(origin))?;
        // A failed preference write must not make the user launch the same run again.
        if let Ok(db) = self.preferences() {
            let _ = db.execute(
                "INSERT OR REPLACE INTO discovery_destinations VALUES(?1,?2)",
                params![
                    self.destination_scope(&record)?,
                    serde_json::to_string(&target).map_err(err)?
                ],
            );
        }
        Ok(run)
    }
}
