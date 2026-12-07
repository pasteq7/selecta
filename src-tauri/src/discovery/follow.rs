//! Followed artists: catalog (Deezer) artists the listener chose to follow from their discography page.
//! Only the artist is kept here; checking for new releases builds on this list.
use super::*;

pub const MAX_FOLLOWED: usize = 2000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    pub id: i64,
    pub name: String,
    pub added: u64,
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
        self.lib
            .connect()?
            .execute("DELETE FROM followed_artists WHERE deezer_id=?", [id])
            .map_err(err)?;
        Ok(())
    }
    /// Followed artists, most recently followed first.
    pub fn following(&self) -> Result<Vec<Followed>> {
        let db = self.lib.connect()?;
        let mut q = db
            .prepare("SELECT deezer_id,name,added FROM followed_artists ORDER BY added DESC,name COLLATE NOCASE")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok(Followed {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    added: r.get::<_, i64>(2)? as u64,
                })
            })
            .map_err(err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(err)
    }
}
