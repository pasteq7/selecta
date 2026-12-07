//! Followed artists: catalog (Deezer) artists the listener follows, and the releases seen for each.
//! The first check of an artist records its whole discography as already known; later checks flag
//! releases that appear since, so the Following feed shows only what is new.
use super::context::core_title;
use super::search::{releases, Counts};
use super::*;
use std::collections::HashSet;

pub const MAX_FOLLOWED: usize = 2000;
/// How often each followed artist is checked in the background.
pub(super) const CHECK_EVERY: u64 = 12 * 3600;
/// "Check now" skips artists checked this recently.
const CHECK_NOW: u64 = 10 * 60;
/// A newly listed release counts as new only when dated within this many days (or upcoming):
/// back-catalogue added to the store later is recorded quietly.
const FRESH_DAYS: i64 = 120;
const FEED_SIZE: usize = 60;
/// One pass over the followed artists at a time (background or Check now).
static CHECKS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    pub id: i64,
    pub name: String,
    pub added: u64,
    /// When the artist's releases were last checked (none yet: the first check is pending).
    pub checked: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub artists: Vec<Followed>,
    /// New releases from followed artists, newest first; owned and hidden ones are left out.
    pub records: Vec<Record>,
    /// Ids of `records` that arrived since the feed was last opened.
    pub fresh: Vec<String>,
}

pub fn migrate(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS followed_artists(deezer_id INTEGER PRIMARY KEY,name TEXT NOT NULL,added INTEGER NOT NULL,checked INTEGER);CREATE TABLE IF NOT EXISTS followed_releases(artist_id INTEGER NOT NULL,kind TEXT NOT NULL,title_key TEXT NOT NULL,deezer_id INTEGER NOT NULL,release_date TEXT NOT NULL,json TEXT NOT NULL,first_seen INTEGER NOT NULL,fresh INTEGER NOT NULL,seen INTEGER NOT NULL,PRIMARY KEY(artist_id,kind,title_key));CREATE INDEX IF NOT EXISTS idx_followed_fresh ON followed_releases(fresh,release_date);").map_err(err)?;
    // The first version of the table had no check time.
    let checked = db
        .prepare("SELECT 1 FROM pragma_table_info('followed_artists') WHERE name='checked'")
        .and_then(|mut q| q.exists([]))
        .map_err(err)?;
    if !checked {
        db.execute_batch("ALTER TABLE followed_artists ADD COLUMN checked INTEGER")
            .map_err(err)?;
    }
    Ok(())
}

/// The UTC calendar date `days` days after 1970-01-01, as YYYY-MM-DD.
pub(super) fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl Service {
    pub fn follow(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if id <= 0 || name.is_empty() || name.len() > 200 {
            return Err("Invalid artist".into());
        }
        let db = self.lib.connect()?;
        let count: i64 = db
            .query_row("SELECT count(*) FROM followed_artists", [], |r| r.get(0))
            .map_err(err)?;
        let known: bool = db
            .query_row(
                "SELECT 1 FROM followed_artists WHERE deezer_id=?",
                [id],
                |_| Ok(true),
            )
            .optional()
            .map_err(err)?
            .unwrap_or(false);
        if !known && count as usize >= MAX_FOLLOWED {
            return Err(format!("You can follow up to {MAX_FOLLOWED} artists").into());
        }
        // Following again keeps the original date; a renamed catalog artist takes the new name.
        db.execute(
            "INSERT INTO followed_artists(deezer_id,name,added) VALUES(?1,?2,?3) ON CONFLICT(deezer_id) DO UPDATE SET name=excluded.name",
            params![id, name, timestamp() as i64],
        )
        .map_err(err)?;
        Ok(())
    }
    pub fn unfollow(&self, id: i64) -> Result<()> {
        let mut db = self.lib.connect()?;
        let tx = db.transaction().map_err(err)?;
        tx.execute("DELETE FROM followed_artists WHERE deezer_id=?", [id])
            .map_err(err)?;
        tx.execute("DELETE FROM followed_releases WHERE artist_id=?", [id])
            .map_err(err)?;
        tx.commit().map_err(err)
    }
    /// Followed artists, most recently followed first.
    pub fn following(&self) -> Result<Vec<Followed>> {
        let db = self.lib.connect()?;
        let mut q = db
            .prepare("SELECT deezer_id,name,added,checked FROM followed_artists ORDER BY added DESC,name COLLATE NOCASE")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok(Followed {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    added: r.get::<_, i64>(2)? as u64,
                    checked: r.get::<_, Option<i64>>(3)?.map(|t| t as u64),
                })
            })
            .map_err(err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(err)
    }
    /// New releases not yet shown in the feed (the Discover tab's badge).
    pub fn following_new(&self) -> Result<u64> {
        self.lib
            .connect()?
            .query_row(
                "SELECT count(*) FROM followed_releases WHERE fresh=1 AND seen=0",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n as u64)
            .map_err(err)
    }
    /// Records the artist's current releases; returns how many new ones were found.
    async fn check_artist(&self, id: i64, name: &str, cancel: &AtomicBool) -> Result<usize> {
        let data = self
            .catalog_json(
                "deezer",
                &format!("artist/{id}/albums"),
                &[("limit", "100".into())],
                cancel,
            )
            .await?;
        let now = timestamp();
        let cutoff = civil(now as i64 / 86_400 - FRESH_DAYS);
        let mut db = self.lib.connect()?;
        let tx = db.transaction().map_err(err)?;
        // Unfollowed while the request was out: nothing to record.
        let Some(baseline) = tx
            .query_row(
                "SELECT checked IS NULL FROM followed_artists WHERE deezer_id=?",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .optional()
            .map_err(err)?
        else {
            return Ok(0);
        };
        let mut found = 0;
        for a in data["data"].as_array().into_iter().flatten() {
            let title = a["title"].as_str().unwrap_or("").trim();
            let Some(deezer) = a["id"].as_i64().filter(|id| *id > 0) else {
                continue;
            };
            let kind = match a["record_type"].as_str().unwrap_or("album") {
                "single" => "single",
                "ep" => "ep",
                "compile" => continue,
                _ => "album",
            };
            if title.is_empty() || title.len() > 200 {
                continue;
            }
            let date = a["release_date"]
                .as_str()
                .filter(|d| d.len() == 10)
                .unwrap_or("");
            // Singles are recorded but not announced; the album or EP they lead to is.
            let fresh =
                !baseline && kind != "single" && !date.is_empty() && date >= cutoff.as_str();
            let mut album = a.clone();
            album["artist"] = json!({ "name": name });
            let added = tx
                .execute(
                    "INSERT OR IGNORE INTO followed_releases VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![
                        id,
                        kind,
                        core_title(title),
                        deezer,
                        date,
                        album.to_string(),
                        now as i64,
                        fresh,
                        !fresh
                    ],
                )
                .map_err(err)?;
            if fresh {
                found += added;
            }
        }
        tx.execute(
            "UPDATE followed_artists SET checked=? WHERE deezer_id=?",
            params![now as i64, id],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(found)
    }
    /// Checks every followed artist not checked within `older_than` seconds, oldest first.
    pub(super) async fn check_followed(&self, older_than: u64) -> Result<usize> {
        let _pass = CHECKS.lock().await;
        let due: Vec<(i64, String)> = {
            let db = self.lib.connect()?;
            let mut q = db
                .prepare("SELECT deezer_id,name FROM followed_artists WHERE checked IS NULL OR checked<? ORDER BY checked IS NOT NULL,checked")
                .map_err(err)?;
            let rows = q
                .query_map([timestamp().saturating_sub(older_than) as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .map_err(err)?;
            rows.collect::<std::result::Result<_, _>>().map_err(err)?
        };
        let cancel = AtomicBool::new(false);
        let (mut found, mut checked, mut failures) = (0, 0, 0);
        let mut last = None;
        for (id, name) in due {
            match self.check_artist(id, &name, &cancel).await {
                Ok(n) => {
                    found += n;
                    checked += 1;
                }
                // Offline or refused: stop and try again on the next pass.
                Err(e) => {
                    failures += 1;
                    last = Some(e);
                    if failures >= 3 {
                        break;
                    }
                }
            }
        }
        match last {
            Some(e) if checked == 0 => Err(e),
            _ => Ok(found),
        }
    }
    /// Checks followed artists a minute after start, then hourly for those due.
    pub fn watch_followed(self: &Arc<Self>) {
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(60)).await;
            loop {
                let _ = s.check_followed(CHECK_EVERY).await;
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }
    /// Records a newly followed artist's discography in the background, so only later releases are new.
    pub fn baseline_followed(self: &Arc<Self>) {
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = s.check_followed(CHECK_EVERY).await;
        });
    }
    /// The Following feed. Opening it marks its releases as seen.
    pub async fn following_feed(self: &Arc<Self>, check: bool) -> Result<Feed> {
        if check {
            self.check_followed(CHECK_NOW).await?;
        }
        let rows: Vec<(String, i64, bool)> = {
            let db = self.lib.connect()?;
            let mut q = db
                .prepare("SELECT json,deezer_id,seen FROM followed_releases WHERE fresh=1 ORDER BY release_date DESC,first_seen DESC LIMIT ?")
                .map_err(err)?;
            let rows = q
                .query_map([(FEED_SIZE * 2) as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(err)?;
            rows.collect::<std::result::Result<_, _>>().map_err(err)?
        };
        let unseen: HashSet<i64> = rows.iter().filter(|r| !r.2).map(|r| r.1).collect();
        let albums: Vec<Value> = rows
            .iter()
            .filter_map(|r| serde_json::from_str(&r.0).ok())
            .collect();
        let found = releases(&json!({ "data": albums }), None, FEED_SIZE);
        let fresh: Vec<String> = found
            .iter()
            .filter(|r| r.deezer.is_some_and(|d| unseen.contains(&d)))
            .map(|r| r.candidate.key())
            .collect();
        let staged = self
            .stage(found, vec![], Counts::default(), "following", "Following")
            .await?;
        let owned: HashSet<&String> = staged.owned.iter().collect();
        let records = staged
            .records
            .iter()
            .filter(|r| !owned.contains(&r.id) && r.state != "rejected")
            .cloned()
            .collect();
        self.lib
            .connect()?
            .execute(
                "UPDATE followed_releases SET seen=1 WHERE fresh=1 AND seen=0",
                [],
            )
            .map_err(err)?;
        Ok(Feed {
            artists: self.following()?,
            records,
            fresh,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::civil;
    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(11_016), "2000-02-29");
        assert_eq!(civil(20_794), "2026-12-07");
        assert_eq!(civil(-1), "1969-12-31");
    }
}
