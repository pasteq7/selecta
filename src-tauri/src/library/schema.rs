use super::*;
/// Playlist rows follow their playlist and track. Other per-track tables deliberately have no
/// foreign key: analysis caches clean themselves (features/loudness) and listening history
/// (`listens`, `track_stats`) must outlive a deleted track.
const PLAYLIST_TRACKS: &str = "CREATE TABLE IF NOT EXISTS playlist_tracks(playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,track_id INTEGER NOT NULL REFERENCES library_tracks(id) ON DELETE CASCADE,position INTEGER NOT NULL,PRIMARY KEY(playlist_id,track_id));
    CREATE INDEX IF NOT EXISTS idx_playlist_order ON playlist_tracks(playlist_id,position);";
/// Schema version of library.sqlite3 (`PRAGMA user_version`). `initialize` stays idempotent for
/// additive changes; anything it cannot express (rebuilds, data fixes) is a numbered step in
/// `migrate`. Bump this and add a step; never edit an old step.
const SCHEMA_VERSION: i64 = 7;
pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA journal_mode=WAL;
    CREATE TABLE IF NOT EXISTS source_metadata(track_id INTEGER PRIMARY KEY REFERENCES library_tracks(id),json TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS annotations(track_id INTEGER PRIMARY KEY REFERENCES library_tracks(id),json TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS playback_state(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS library_meta(key TEXT PRIMARY KEY,value INTEGER NOT NULL);
    INSERT OR IGNORE INTO library_meta VALUES('revision',0);
    INSERT OR IGNORE INTO library_meta VALUES('summary_revision',-1);
    INSERT OR IGNORE INTO library_meta VALUES('strict_album_grouping',0);
    INSERT OR IGNORE INTO library_meta VALUES('album_grouping_version',0);
    INSERT OR IGNORE INTO library_meta VALUES('save_artwork_to_folders',0);
    INSERT OR IGNORE INTO library_meta VALUES('replace_folder_artwork',0);
    INSERT OR IGNORE INTO library_meta VALUES('write_tags_to_files',1);
    INSERT OR IGNORE INTO library_meta VALUES('online_lyrics',0);
    INSERT OR IGNORE INTO library_meta VALUES('popular_tracks',0);
    INSERT OR IGNORE INTO library_meta VALUES('popular_library',0);
    CREATE TABLE IF NOT EXISTS album_popularity(album_key TEXT PRIMARY KEY,review TEXT NOT NULL,fetched INTEGER NOT NULL,scores TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS online_lyrics(track_id INTEGER PRIMARY KEY,query TEXT NOT NULL,fetched INTEGER NOT NULL,synced INTEGER NOT NULL,body TEXT);
    CREATE TABLE IF NOT EXISTS library_groups(view TEXT NOT NULL,root_scope INTEGER NOT NULL,group_key TEXT NOT NULL,label TEXT NOT NULL,detail TEXT NOT NULL,amount INTEGER NOT NULL,year INTEGER,art_key TEXT,sort_key TEXT NOT NULL,artist_sort TEXT NOT NULL,path_sort TEXT NOT NULL,album_count INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(view,root_scope,group_key));
    CREATE INDEX IF NOT EXISTS idx_groups_sort ON library_groups(view,root_scope,sort_key,group_key);
    CREATE INDEX IF NOT EXISTS idx_groups_artist ON library_groups(view,root_scope,artist_sort,sort_key,group_key);
    CREATE INDEX IF NOT EXISTS idx_groups_path ON library_groups(view,root_scope,path_sort,sort_key,group_key);
    CREATE INDEX IF NOT EXISTS idx_groups_year ON library_groups(view,root_scope,year,sort_key,group_key);
    CREATE TABLE IF NOT EXISTS roots(id INTEGER PRIMARY KEY,path TEXT NOT NULL,path_key TEXT NOT NULL UNIQUE,label TEXT NOT NULL,status TEXT NOT NULL,error TEXT,last_scan TEXT);
    CREATE TABLE IF NOT EXISTS folders(id INTEGER PRIMARY KEY,root_id INTEGER NOT NULL REFERENCES roots(id),relative TEXT NOT NULL,path_key TEXT NOT NULL,name TEXT NOT NULL,art_key TEXT,art_stamp TEXT,seen INTEGER NOT NULL DEFAULT 0,removed INTEGER NOT NULL DEFAULT 0,UNIQUE(root_id,path_key));
    CREATE INDEX IF NOT EXISTS idx_folders_root_path ON folders(root_id,path_key);
    CREATE TABLE IF NOT EXISTS library_tracks(
      id INTEGER PRIMARY KEY AUTOINCREMENT,root_id INTEGER NOT NULL REFERENCES roots(id),folder_id INTEGER NOT NULL REFERENCES folders(id),
      relative TEXT NOT NULL,path_key TEXT NOT NULL,folder_key TEXT NOT NULL,size INTEGER NOT NULL,mtime TEXT NOT NULL,created TEXT NOT NULL,
      title TEXT NOT NULL,artist TEXT NOT NULL,album TEXT NOT NULL,album_artist TEXT NOT NULL,genre TEXT NOT NULL,year INTEGER,track INTEGER NOT NULL DEFAULT 0,disc INTEGER NOT NULL DEFAULT 0,
      duration REAL NOT NULL DEFAULT 0,format TEXT NOT NULL,metadata_status TEXT NOT NULL,art_key TEXT,art_origin TEXT NOT NULL DEFAULT 'none',
      album_key TEXT NOT NULL,edition TEXT NOT NULL,title_sort TEXT NOT NULL,artist_sort TEXT NOT NULL,album_sort TEXT NOT NULL,genre_sort TEXT NOT NULL,
      search_text TEXT NOT NULL,favorite INTEGER NOT NULL DEFAULT 0 CHECK(favorite IN(0,1)),rating INTEGER NOT NULL DEFAULT 0 CHECK(rating BETWEEN 0 AND 5),
      seen INTEGER NOT NULL,removed INTEGER NOT NULL DEFAULT 0,UNIQUE(root_id,path_key));
    CREATE INDEX IF NOT EXISTS idx_library_title ON library_tracks(removed,title_sort,id);
    CREATE INDEX IF NOT EXISTS idx_library_album ON library_tracks(removed,album_key,disc,track,title_sort,id);
    CREATE INDEX IF NOT EXISTS idx_library_artist ON library_tracks(removed,artist_sort,album_sort,disc,track,id);
    CREATE INDEX IF NOT EXISTS idx_library_genre ON library_tracks(removed,genre_sort,year,artist_sort,id);
    CREATE INDEX IF NOT EXISTS idx_library_year ON library_tracks(removed,year,id);
    CREATE INDEX IF NOT EXISTS idx_library_personal ON library_tracks(removed,favorite,rating,id);
    CREATE INDEX IF NOT EXISTS idx_library_root_folder ON library_tracks(root_id,removed,folder_key,id);
    CREATE INDEX IF NOT EXISTS idx_library_folder ON library_tracks(folder_id,removed,id);
    CREATE INDEX IF NOT EXISTS idx_library_album_order ON library_tracks(removed,album_sort,album_key,disc,track,title_sort,id);
    CREATE VIRTUAL TABLE IF NOT EXISTS track_search USING fts5(search_text,content='library_tracks',content_rowid='id',tokenize='trigram case_sensitive 1');
    CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON library_tracks BEGIN INSERT INTO track_search(rowid,search_text) VALUES(new.id,new.search_text); END;
    CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON library_tracks BEGIN INSERT INTO track_search(track_search,rowid,search_text) VALUES('delete',old.id,old.search_text); END;
    CREATE TABLE IF NOT EXISTS scrobble_queue(id INTEGER PRIMARY KEY AUTOINCREMENT,listened_at INTEGER NOT NULL,artist TEXT NOT NULL,title TEXT NOT NULL,album TEXT NOT NULL,duration_ms INTEGER NOT NULL);
    CREATE TRIGGER IF NOT EXISTS tracks_au AFTER UPDATE OF search_text ON library_tracks WHEN old.search_text!=new.search_text BEGIN INSERT INTO track_search(track_search,rowid,search_text) VALUES('delete',old.id,old.search_text); INSERT INTO track_search(rowid,search_text) VALUES(new.id,new.search_text); END;
    ").map_err(err)?;
    for (table, column, declaration) in [
        // Which scrobbling service a queued play is for (see `scrobble::Service`).
        (
            "scrobble_queue",
            "service",
            "TEXT NOT NULL DEFAULT 'listenbrainz'",
        ),
        ("roots", "file_identity", "TEXT NOT NULL DEFAULT ''"),
        ("folders", "file_identity", "TEXT NOT NULL DEFAULT ''"),
        (
            "library_tracks",
            "file_identity",
            "TEXT NOT NULL DEFAULT ''",
        ),
        ("library_tracks", "added_at", "INTEGER NOT NULL DEFAULT 0"),
        (
            "library_tracks",
            "parse_version",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        // Audio properties from the file header; 0 = unknown (or not yet re-read).
        (
            "library_tracks",
            "sample_rate",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("library_tracks", "bit_depth", "INTEGER NOT NULL DEFAULT 0"),
        ("library_tracks", "bitrate", "INTEGER NOT NULL DEFAULT 0"),
        ("library_tracks", "channels", "INTEGER NOT NULL DEFAULT 0"),
        // CUE sheet tracks: `cue_index` 0 is an ordinary file; 1.. are the virtual tracks of one
        // audio image, which all share `relative` and play the [cue_start, cue_end) range.
        ("library_tracks", "cue_index", "INTEGER NOT NULL DEFAULT 0"),
        ("library_tracks", "cue_start", "REAL NOT NULL DEFAULT 0"),
        ("library_tracks", "cue_end", "REAL NOT NULL DEFAULT 0"),
        ("library_tracks", "cue_stamp", "TEXT NOT NULL DEFAULT ''"),
        // Classical tags from the file; '' / 0 when absent. `composer_sort` is the folded key.
        ("library_tracks", "composer", "TEXT NOT NULL DEFAULT ''"),
        (
            "library_tracks",
            "composer_sort",
            "TEXT NOT NULL DEFAULT ''",
        ),
        // Rip logs (EAC/XLD) of the folder: names/sizes/times, worst verdict, JSON summaries.
        ("folders", "rip_stamp", "TEXT NOT NULL DEFAULT ''"),
        ("folders", "rip_status", "INTEGER NOT NULL DEFAULT 0"),
        ("folders", "rip_json", "TEXT NOT NULL DEFAULT ''"),
        ("library_tracks", "conductor", "TEXT NOT NULL DEFAULT ''"),
        (
            "library_tracks",
            "conductor_sort",
            "TEXT NOT NULL DEFAULT ''",
        ),
        // All performer values of the file, joined with "; ".
        ("library_tracks", "performer", "TEXT NOT NULL DEFAULT ''"),
        // Unix seconds when the track was last flagged removed (set by trigger); 0 = unknown.
        ("library_tracks", "removed_at", "INTEGER NOT NULL DEFAULT 0"),
        // Unix seconds when the track was last liked (set by trigger); 0 = not liked, or liked
        // before this column existed.
        ("library_tracks", "liked_at", "INTEGER NOT NULL DEFAULT 0"),
        ("library_tracks", "work", "TEXT NOT NULL DEFAULT ''"),
        ("library_tracks", "movement", "TEXT NOT NULL DEFAULT ''"),
        (
            "library_tracks",
            "movement_number",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "library_tracks",
            "movement_total",
            "INTEGER NOT NULL DEFAULT 0",
        ),
    ] {
        let exists = db
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(err)?
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?
            .iter()
            .any(|c| c == column);
        if !exists {
            db.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} {declaration}"
            ))
            .map_err(err)?;
        }
    }
    db.execute_batch("CREATE INDEX IF NOT EXISTS idx_track_identity ON library_tracks(root_id,file_identity);
        CREATE INDEX IF NOT EXISTS idx_folder_identity ON folders(root_id,file_identity);
        CREATE INDEX IF NOT EXISTS idx_library_added ON library_tracks(removed,added_at DESC,id DESC);
        CREATE INDEX IF NOT EXISTS idx_library_art ON library_tracks(art_key,folder_id,id);
        CREATE TRIGGER IF NOT EXISTS tracks_removed_at AFTER UPDATE OF removed ON library_tracks WHEN new.removed=1 AND old.removed=0 BEGIN UPDATE library_tracks SET removed_at=CAST(strftime('%s','now') AS INTEGER) WHERE id=new.id; END;
        CREATE TRIGGER IF NOT EXISTS tracks_liked_at AFTER UPDATE OF favorite ON library_tracks WHEN new.favorite!=old.favorite BEGIN UPDATE library_tracks SET liked_at=CASE WHEN new.favorite=1 THEN CAST(strftime('%s','now') AS INTEGER) ELSE 0 END WHERE id=new.id; END;
        CREATE INDEX IF NOT EXISTS idx_library_liked ON library_tracks(removed,favorite,liked_at DESC,id DESC);
        CREATE INDEX IF NOT EXISTS idx_library_composer ON library_tracks(removed,composer_sort,album_sort,disc,track,id);
        CREATE INDEX IF NOT EXISTS idx_library_conductor ON library_tracks(removed,conductor_sort,album_sort,disc,track,id);
        -- Covers the genre facet: few distinct genres means it reads every row, and without `genre` in an index that is a full table read (about 1 s on a cold disk at 20k tracks).
        CREATE INDEX IF NOT EXISTS idx_library_genre_facet ON library_tracks(removed,genre_sort,genre);
        -- Covers the Stats formats breakdown, which also reads every row: same full-table read otherwise.
        CREATE INDEX IF NOT EXISTS idx_library_formats ON library_tracks(removed,format,size,duration);
        CREATE TABLE IF NOT EXISTS selected_artwork(track_id INTEGER PRIMARY KEY REFERENCES library_tracks(id),art_key TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS playlists(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL COLLATE NOCASE UNIQUE,created INTEGER NOT NULL);
        -- How a playlist's cover looks when it is not the usual way: the user's own image (an artwork key, '' for none), a style and the main album cover.
        CREATE TABLE IF NOT EXISTS playlist_looks(playlist_id INTEGER PRIMARY KEY REFERENCES playlists(id) ON DELETE CASCADE,image TEXT NOT NULL DEFAULT '',style TEXT NOT NULL DEFAULT '',lead TEXT NOT NULL DEFAULT '');
        CREATE TABLE IF NOT EXISTS listens(id INTEGER PRIMARY KEY,track_id INTEGER NOT NULL,started_at INTEGER NOT NULL,heard_ms INTEGER NOT NULL,duration_ms INTEGER NOT NULL,counted INTEGER NOT NULL CHECK(counted IN(0,1)),skipped INTEGER NOT NULL CHECK(skipped IN(0,1)),title TEXT NOT NULL,artist TEXT NOT NULL,album TEXT NOT NULL,genre TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_listens_time ON listens(started_at);
        CREATE INDEX IF NOT EXISTS idx_listens_track ON listens(track_id,started_at);
        CREATE TABLE IF NOT EXISTS track_stats(track_id INTEGER PRIMARY KEY,plays INTEGER NOT NULL DEFAULT 0,skips INTEGER NOT NULL DEFAULT 0,heard_ms INTEGER NOT NULL DEFAULT 0,first_played INTEGER,last_played INTEGER);") .map_err(err)?;
    db.execute_batch(PLAYLIST_TRACKS).map_err(err)
}

/// Apply versioned steps after every table has been initialised. 1 = the schema as first
/// versioned; 2 = playlist_tracks gains foreign keys (rows pointing at nothing are dropped);
/// 3 = annotation favorite flags become JSON booleans; 4 and 5 = albums saved as missing on
/// Deezer are asked about again, since sets of several discs, some editions and releases under another
/// artist were not recognised; 7 = the searched text loses its accents.
pub fn migrate(db: &mut Connection) -> Result<()> {
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    let tx = db.transaction().map_err(err)?;
    if version < 2 {
        let has_fk: i64 = tx
            .query_row(
                "SELECT count(*) FROM pragma_foreign_key_list('playlist_tracks')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        if has_fk == 0 {
            tx.execute_batch(
                "ALTER TABLE playlist_tracks RENAME TO playlist_tracks_old;DROP INDEX IF EXISTS idx_playlist_order;",
            )
            .map_err(err)?;
            tx.execute_batch(PLAYLIST_TRACKS).map_err(err)?;
            tx.execute_batch(
                "INSERT INTO playlist_tracks SELECT playlist_id,track_id,position FROM playlist_tracks_old WHERE playlist_id IN(SELECT id FROM playlists) AND track_id IN(SELECT id FROM library_tracks);DROP TABLE playlist_tracks_old;",
            )
            .map_err(err)?;
        }
    }
    if version < 3 {
        // Older builds stored the favorite flag in annotations as 0/1; it is a JSON boolean now.
        tx.execute_batch("UPDATE annotations SET json=json_set(json,'$.favorite',json(CASE WHEN json_extract(json,'$.favorite')=1 THEN 'true' ELSE 'false' END)) WHERE json_type(json,'$.favorite')='integer' AND json_extract(json,'$.favorite') IN(0,1);")
            .map_err(err)?;
    }
    if version < 6 {
        // Albums saved as "not on Deezer" by a stricter match (before 5: no sets; before 6: no other
        // editions) are asked about again.
        tx.execute_batch("DELETE FROM album_popularity WHERE scores='[]';")
            .map_err(err)?;
    }
    if version < 7 {
        search::rebuild(&tx)?;
        // Smart playlists with Words refill when the revision moves.
        tx.execute_batch("UPDATE library_meta SET value=value+1 WHERE key='revision';")
            .map_err(err)?;
    }
    tx.execute_batch(&format!("PRAGMA user_version={SCHEMA_VERSION};"))
        .map_err(err)?;
    tx.commit().map_err(err)
}

/// Tracks stay flagged removed this long (so a drive that comes back keeps its favourites,
/// ratings and playlists) before startup housekeeping deletes them and their dependent rows.
pub const PURGE_AFTER_SECS: i64 = 90 * 24 * 3600;

/// Delete tracks flagged removed before `cutoff` with their per-track rows, then folders that
/// are removed and empty. Listening history keeps its own title/artist and is left alone.
/// Rows removed before `removed_at` existed are stamped `now` first, so they get a full grace
/// period. Returns the number of tracks deleted.
pub fn purge_removed(db: &mut Connection, now: i64, cutoff: i64) -> Result<usize> {
    let tx = db.transaction().map_err(err)?;
    tx.execute(
        "UPDATE library_tracks SET removed_at=?1 WHERE removed=1 AND removed_at=0",
        [now],
    )
    .map_err(err)?;
    let old = "SELECT id FROM library_tracks WHERE removed=1 AND removed_at<?1";
    for table in [
        "source_metadata",
        "annotations",
        "selected_artwork",
        "playlist_tracks",
        "track_features",
        "track_loudness",
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE track_id IN ({old})"),
            [cutoff],
        )
        .map_err(err)?;
    }
    let tracks = tx
        .execute(
            "DELETE FROM library_tracks WHERE removed=1 AND removed_at<?1",
            [cutoff],
        )
        .map_err(err)?;
    tx.execute(
        "DELETE FROM album_popularity WHERE album_key NOT IN(SELECT album_key FROM library_tracks)",
        [],
    )
    .map_err(err)?;
    tx.execute(
        "DELETE FROM folders WHERE removed=1 AND NOT EXISTS(SELECT 1 FROM library_tracks t WHERE t.folder_id=folders.id)",
        [],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(tracks)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn purge_removes_only_long_removed_tracks_with_their_rows() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        initialize(&db).unwrap();
        super::super::features::initialize(&db).unwrap();
        super::super::loudness::initialize(&db).unwrap();
        db.execute_batch("INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'p','p','l','online');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','',''),(2,1,'x','x','x');
            INSERT INTO playlists VALUES(1,'p',0);").unwrap();
        for id in 1..=3 {
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(?1,1,?2,?1,?1,'',1,'1','1','t','a','b','a','g','wav','ok','k','','','','','','t',1)", params![id, if id == 3 { 2 } else { 1 }]).unwrap();
            db.execute("INSERT INTO annotations VALUES(?1,'{}')", [id])
                .unwrap();
            db.execute("INSERT INTO playlist_tracks VALUES(1,?1,?1)", [id])
                .unwrap();
        }
        // 1: kept; 2: removed long ago; 3: removed long ago, alone in a removed folder.
        db.execute("UPDATE library_tracks SET removed=1 WHERE id IN(2,3)", [])
            .unwrap();
        db.execute("UPDATE folders SET removed=1 WHERE id=2", [])
            .unwrap();
        let stamp: i64 = db
            .query_row(
                "SELECT removed_at FROM library_tracks WHERE id=2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(stamp > 0, "trigger stamps removal time");
        db.execute(
            "UPDATE library_tracks SET removed_at=100 WHERE id IN(2,3)",
            [],
        )
        .unwrap();
        db.execute_batch("INSERT INTO album_popularity VALUES('k','',0,'[]'),('gone','',0,'[]')")
            .unwrap();
        assert_eq!(purge_removed(&mut db, 1_000, 500).unwrap(), 2);
        fn count(db: &Connection, sql: &str) -> i64 {
            db.query_row(sql, [], |r| r.get(0)).unwrap()
        }
        assert_eq!(count(&db, "SELECT count(*) FROM library_tracks"), 1);
        assert_eq!(count(&db, "SELECT count(*) FROM annotations"), 1);
        assert_eq!(count(&db, "SELECT count(*) FROM playlist_tracks"), 1);
        assert_eq!(count(&db, "SELECT count(*) FROM folders"), 1);
        assert_eq!(count(&db, "SELECT count(*) FROM album_popularity"), 1);
        // Legacy removed rows (no stamp) get a fresh grace period instead of being purged.
        db.execute("UPDATE library_tracks SET removed=1 WHERE id=1", [])
            .unwrap();
        db.execute("UPDATE library_tracks SET removed_at=0", [])
            .unwrap();
        assert_eq!(purge_removed(&mut db, 1_000, 500).unwrap(), 0);
        assert_eq!(count(&db, "SELECT removed_at FROM library_tracks"), 1_000);
    }

    #[test]
    fn liking_stamps_and_unliking_clears_the_like_time() {
        let db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        db.execute_batch("INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'p','p','l','online');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','');
            INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(1,1,1,'1','1','',1,'1','1','t','a','b','a','g','wav','ok','k','','','','','','t',1);").unwrap();
        let at = |db: &Connection| {
            db.query_row("SELECT liked_at FROM library_tracks WHERE id=1", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        db.execute("UPDATE library_tracks SET favorite=1 WHERE id=1", [])
            .unwrap();
        assert!(at(&db) > 0, "trigger stamps like time");
        // Rewriting the same flag (an edit, a rescan) keeps the original time.
        db.execute("UPDATE library_tracks SET liked_at=5 WHERE id=1", [])
            .unwrap();
        db.execute("UPDATE library_tracks SET favorite=1 WHERE id=1", [])
            .unwrap();
        assert_eq!(at(&db), 5);
        db.execute("UPDATE library_tracks SET favorite=0 WHERE id=1", [])
            .unwrap();
        assert_eq!(at(&db), 0);
    }

    #[test]
    fn migrate_adds_playlist_foreign_keys_and_drops_dangling_rows() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        initialize(&db).unwrap();
        super::super::features::initialize(&db).unwrap();
        super::super::loudness::initialize(&db).unwrap();
        db.execute_batch("INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'p','p','l','online');
            INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','');
            INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(1,1,1,'1','1','',1,'1','1','t','a','b','a','g','wav','ok','k','','','','','','t',1);
            INSERT INTO playlists VALUES(1,'p',0);
            DROP TABLE playlist_tracks;
            CREATE TABLE playlist_tracks(playlist_id INTEGER NOT NULL,track_id INTEGER NOT NULL,position INTEGER NOT NULL,PRIMARY KEY(playlist_id,track_id));
            INSERT INTO playlist_tracks VALUES(1,1,1),(1,99,2),(7,1,3);
            INSERT INTO annotations VALUES(1,'{\"favorite\":1}');
            INSERT INTO album_popularity VALUES('k','',0,'[]'),('l','',0,'[[1,5]]');
            PRAGMA user_version=1;").unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            db.query_row("SELECT json FROM annotations", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "{\"favorite\":true}"
        );
        let n = |db: &Connection, sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(n(&db, "SELECT count(*) FROM playlist_tracks"), 1);
        assert_eq!(
            n(
                &db,
                "SELECT count(*) FROM pragma_foreign_key_list('playlist_tracks')"
            ),
            2
        );
        assert_eq!(n(&db, "SELECT count(*) FROM album_popularity"), 1);
        assert_eq!(n(&db, "PRAGMA user_version"), SCHEMA_VERSION);
        db.execute("DELETE FROM playlists WHERE id=1", []).unwrap();
        assert_eq!(n(&db, "SELECT count(*) FROM playlist_tracks"), 0);
        assert!(db
            .execute("INSERT INTO playlist_tracks VALUES(1,1,1)", [])
            .is_err());
    }
}
