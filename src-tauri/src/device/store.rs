//! What Selecta remembers about each device: its settings and the files copied to it.
use super::*;
use rusqlite::{params, Connection, OptionalExtension};

pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS device_targets(id INTEGER PRIMARY KEY AUTOINCREMENT,device TEXT NOT NULL,storage TEXT NOT NULL,phone TEXT NOT NULL,label TEXT NOT NULL,settings TEXT NOT NULL,synced INTEGER NOT NULL DEFAULT 0,UNIQUE(device,storage));
         -- size 0: the copy was started and never confirmed.
         CREATE TABLE IF NOT EXISTS device_files(target_id INTEGER NOT NULL REFERENCES device_targets(id) ON DELETE CASCADE,path TEXT NOT NULL,track_id INTEGER NOT NULL,stamp TEXT NOT NULL,size INTEGER NOT NULL,PRIMARY KEY(target_id,path));",
    )
    .map_err(err)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    pub path: String,
    /// Or a playlist file, see [`lists::is_list`].
    pub track: i64,
    pub stamp: String,
    /// 0 when the copy was never confirmed.
    pub size: u64,
}

/// A storage of a device that was connected at least once.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub id: i64,
    #[serde(skip)]
    pub device: String,
    #[serde(skip)]
    pub storage_id: String,
    pub phone: String,
    /// The storage's name, as the phone gives it.
    pub label: String,
    pub settings: Settings,
    /// Unix seconds of the last finished sync, or 0.
    pub synced: i64,
    /// Songs Selecta copied there.
    pub files: usize,
}
pub fn all(db: &Connection) -> Result<Vec<Known>> {
    db.prepare("SELECT id,device,storage,phone,label,settings,synced,(SELECT count(*) FROM device_files f WHERE f.target_id=t.id AND f.size>0 AND f.track_id>0) FROM device_targets t ORDER BY id")
        .map_err(err)?
        .query_map([], |r| {
            Ok(Known {
                id: r.get(0)?,
                device: r.get(1)?,
                storage_id: r.get(2)?,
                phone: r.get(3)?,
                label: r.get(4)?,
                // Settings of a newer version: choose again.
                settings: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                synced: r.get(6)?,
                files: r.get::<_, i64>(7)?.max(0) as usize,
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)
}

/// The record of one storage of one device, made with default settings the first time.
pub fn target(
    db: &Connection,
    device: &str,
    storage: &str,
    phone: &str,
    label: &str,
) -> Result<i64> {
    let settings = serde_json::to_string(&Settings::default()).map_err(err)?;
    db.query_row(
        "INSERT INTO device_targets(device,storage,phone,label,settings) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(device,storage) DO UPDATE SET phone=excluded.phone,label=excluded.label RETURNING id",
        params![device, storage, phone, label, settings],
        |r| r.get(0),
    )
    .map_err(err)
}

pub fn settings(db: &Connection, target: i64) -> Result<Settings> {
    let json: String = db
        .query_row(
            "SELECT settings FROM device_targets WHERE id=?1",
            [target],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .ok_or("This device is not set up")?;
    serde_json::from_str(&json).map_err(err)
}

pub fn save_settings(db: &Connection, target: i64, settings: &Settings) -> Result<()> {
    settings.check()?;
    let json = serde_json::to_string(settings).map_err(err)?;
    match db
        .execute(
            "UPDATE device_targets SET settings=?2 WHERE id=?1",
            params![target, json],
        )
        .map_err(err)?
    {
        0 => Err("This device is not set up".into()),
        _ => Ok(()),
    }
}

pub fn recorded(db: &Connection, target: i64) -> Result<Vec<Recorded>> {
    db.prepare("SELECT path,track_id,stamp,size FROM device_files WHERE target_id=?1 ORDER BY path")
        .map_err(err)?
        .query_map([target], |r| {
            Ok(Recorded {
                path: r.get(0)?,
                track: r.get(1)?,
                stamp: r.get(2)?,
                size: r.get::<_, i64>(3)?.max(0) as u64,
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)
}

/// Saves a file's record. Written with size 0 before its copy starts, so that whatever an
/// interrupted copy leaves at that path is known to be Selecta's.
pub fn record(db: &Connection, target: i64, file: &Recorded) -> Result<()> {
    db.execute(
        "INSERT INTO device_files VALUES(?1,?2,?3,?4,?5) ON CONFLICT(target_id,path) DO UPDATE SET track_id=excluded.track_id,stamp=excluded.stamp,size=excluded.size",
        params![target, file.path, file.track, file.stamp, file.size as i64],
    )
    .map(|_| ())
    .map_err(err)
}

pub fn forget(db: &Connection, target: i64, paths: &[&str]) -> Result<()> {
    let tx = db.unchecked_transaction().map_err(err)?;
    for path in paths {
        tx.execute(
            "DELETE FROM device_files WHERE target_id=?1 AND path=?2",
            params![target, path],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}

pub fn finished(db: &Connection, target: i64) -> Result<()> {
    db.execute(
        "UPDATE device_targets SET synced=CAST(strftime('%s','now') AS INTEGER) WHERE id=?1",
        [target],
    )
    .map(|_| ())
    .map_err(err)
}
