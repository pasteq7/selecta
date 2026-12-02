#[cfg(any(test, feature = "harness"))]
use rusqlite::params;
#[cfg(any(test, feature = "harness"))]
use rusqlite::Connection;
#[cfg(any(test, feature = "harness"))]
use serde::Serialize;
#[cfg(any(test, feature = "harness"))]
use std::path::Path;
#[cfg(any(test, feature = "harness"))]
use std::time::Instant;

#[cfg(any(test, feature = "harness"))]
pub const ROWS: u32 = 50_000;
#[cfg(any(test, feature = "harness"))]
const SQL: &str =
    "SELECT id,title,artist,album,genre FROM tracks WHERE genre=?1 AND id>?2 ORDER BY id LIMIT ?3";
#[cfg(any(test, feature = "harness"))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: u32,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
}
#[cfg(any(test, feature = "harness"))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub rows: Vec<Track>,
    pub next_after: Option<u32>,
    pub elapsed_ms: f64,
    pub plan: String,
}

#[cfg(any(test, feature = "harness"))]
pub fn open(path: &Path) -> Result<Connection, String> {
    let db = crate::sqlite::open(path)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS tracks(id INTEGER PRIMARY KEY,title TEXT NOT NULL,artist TEXT NOT NULL,album TEXT NOT NULL,genre TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_tracks_genre_id ON tracks(genre,id);
        PRAGMA user_version=1;").map_err(|e| e.to_string())?;
    Ok(db)
}
#[cfg(any(test, feature = "harness"))]
pub fn count(db: &Connection) -> Result<u32, String> {
    db.query_row("SELECT count(*) FROM tracks", [], |r| r.get(0))
        .map_err(|e| e.to_string())
}
#[cfg(any(test, feature = "harness"))]
pub fn seed(db: &mut Connection) -> Result<(), String> {
    if count(db)? == ROWS {
        return Ok(());
    }
    if count(db)? != 0 {
        return Err("Unexpected fixture database contents; choose a fresh isolated profile".into());
    }
    let tx = db.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx
            .prepare("INSERT INTO tracks VALUES(?1,?2,?3,?4,?5)")
            .map_err(|e| e.to_string())?;
        for id in 1..=ROWS {
            stmt.execute(params![
                id,
                format!("Study {:05}", id),
                format!("Fixture Artist {:03}", id % 500),
                format!("Synthetic Album {:04}", (id - 1) / 10 + 1),
                ["Ambient", "Jazz", "Electronic"][(id as usize - 1) % 3]
            ])
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}
#[cfg(any(test, feature = "harness"))]
pub fn query(db: &Connection, genre: &str, after: u32, limit: u32) -> Result<Page, String> {
    if !(1..=50).contains(&limit)
        || after > ROWS
        || !["Ambient", "Jazz", "Electronic"].contains(&genre)
    {
        return Err("Invalid bounded catalog request".into());
    }
    let start = Instant::now();
    let mut stmt = db.prepare_cached(SQL).map_err(|e| e.to_string())?;
    let rows: Vec<Track> = stmt
        .query_map(params![genre, after, limit], |r| {
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                album: r.get(3)?,
                genre: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
    let plan = db
        .query_row(
            &format!("EXPLAIN QUERY PLAN {SQL}"),
            params![genre, after, limit],
            |r| r.get(3),
        )
        .map_err(|e| e.to_string())?;
    let next_after = if rows.len() == limit as usize {
        rows.last().map(|r| r.id)
    } else {
        None
    };
    Ok(Page {
        rows,
        next_after,
        elapsed_ms,
        plan,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_catalog_is_bounded_and_indexed() {
        let mut db = open(Path::new(":memory:")).unwrap();
        seed(&mut db).unwrap();
        seed(&mut db).unwrap();
        assert_eq!(count(&db).unwrap(), ROWS);
        let first = query(&db, "Ambient", 0, 50).unwrap();
        let next = query(&db, "Ambient", first.next_after.unwrap(), 50).unwrap();
        assert!(first.plan.contains("idx_tracks_genre_id"));
        assert_eq!(first.rows.len(), 50);
        assert!(next.rows[0].id > first.rows.last().unwrap().id);
        assert!(next.rows.iter().all(|r| r.genre == "Ambient"));
        assert!(query(&db, "Ambient", 0, 51).is_err());
        assert!(query(&db, "Ambient", 0, 0).is_err());
        assert!(query(&db, "' OR 1=1", 0, 50).is_err());
        assert!(query(&db, "Ambient", ROWS, 50).unwrap().rows.is_empty());
    }
}
