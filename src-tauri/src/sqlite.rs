//! Shared SQLite connection setup.
//!
//! Rule: never hold a write transaction across filesystem, network or tag-reading
//! work. Do the slow work first, then write briefly (or commit in short batches),
//! so interactive writes (settings, likes) are never starved by a busy-timeout.

use rusqlite::Connection;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a connection waits for another writer before "database is locked".
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(3);

/// Bumped every time any connection in this process waits on a lock. Long writers (the
/// library scan) compare it across a batch and only pause for others when it moved.
static WAITS: AtomicU64 = AtomicU64::new(0);

/// A counter that changes whenever some connection had to wait for the write lock.
pub fn waits() -> u64 {
    WAITS.load(Ordering::Relaxed)
}

/// Open `path` with the standard busy timeout. Callers add their own pragmas/schema.
pub fn open(path: &Path) -> Result<Connection, String> {
    let mut db = Connection::open(path).map_err(|e| e.to_string())?;
    install_busy_handler(&mut db)?;
    Ok(db)
}

/// The standard busy handler. `busy_timeout` and `PRAGMA busy_timeout` replace it, so
/// pooled connections get it back each time they are handed out.
fn install_busy_handler(db: &mut Connection) -> Result<(), String> {
    // Same backoff as SQLite's own busy_timeout handler, but it also records the wait.
    const DELAYS_MS: [u64; 12] = [1, 2, 5, 10, 15, 20, 25, 25, 25, 50, 50, 100];
    let mut started = Instant::now();
    db.busy_handler(Some(move |count: i32| {
        WAITS.fetch_add(1, Ordering::Relaxed);
        if count == 0 {
            started = Instant::now();
        }
        let left = BUSY_TIMEOUT.saturating_sub(started.elapsed());
        if left.is_zero() {
            return false;
        }
        let delay = DELAYS_MS[(count.max(0) as usize).min(DELAYS_MS.len() - 1)];
        std::thread::sleep(Duration::from_millis(delay).min(left));
        true
    }))
    .map_err(|e| e.to_string())
}

/// Idle connections kept for reuse; more than this many at once are simply closed.
const MAX_IDLE: usize = 8;

/// Idle connections to one database file, handed out again instead of reopening the file on
/// every call. A connection comes back only when it is outside a transaction (an early return
/// after a manual `BEGIN` closes it, which rolls the transaction back), and it gets the
/// standard busy handler again before reuse. Other per-connection state (TEMP tables,
/// ATTACH, pragmas) is not reset: drop it before returning, or use a connection of its own.
#[derive(Default)]
pub struct Pool {
    idle: Mutex<Vec<Connection>>,
}

impl Pool {
    /// An idle connection, or a new one from `open` when none is idle.
    pub fn get<E: From<String>>(
        self: &Arc<Self>,
        open: impl FnOnce() -> Result<Connection, E>,
    ) -> Result<Pooled, E> {
        let idle = self
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let db = match idle {
            Some(mut db) => {
                install_busy_handler(&mut db).map_err(E::from)?;
                db
            }
            None => open()?,
        };
        Ok(Pooled {
            db: Some(db),
            pool: Arc::clone(self),
        })
    }

    #[cfg(test)]
    fn idle(&self) -> usize {
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

/// A connection borrowed from a [`Pool`]; it goes back when dropped.
pub struct Pooled {
    db: Option<Connection>,
    pool: Arc<Pool>,
}

impl Deref for Pooled {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.db
            .as_ref()
            .expect("pooled connection is present until drop")
    }
}

impl DerefMut for Pooled {
    fn deref_mut(&mut self) -> &mut Connection {
        self.db
            .as_mut()
            .expect("pooled connection is present until drop")
    }
}

impl Drop for Pooled {
    fn drop(&mut self) {
        let Some(db) = self.db.take() else {
            return;
        };
        if !db.is_autocommit() || std::thread::panicking() {
            return;
        }
        let mut idle = self
            .pool
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if idle.len() < MAX_IDLE {
            idle.push(db);
        }
        // Otherwise `db` closes here.
    }
}

/// Run a short user-initiated database write, retrying while a scan or other writer holds
/// the lock. Each attempt already waits `BUSY_TIMEOUT`; retrying only covers the rare case
/// where a writer re-acquires the lock before this one gets its turn. Only use it for
/// operations that change nothing outside SQLite before they fail.
pub fn retry_busy<T>(
    mut op: impl FnMut() -> crate::library::Result<T>,
) -> crate::library::Result<T> {
    const ATTEMPTS: u32 = 4;
    for attempt in 0..ATTEMPTS {
        match op() {
            Err(e) if e.is_busy() => {
                if attempt + 1 < ATTEMPTS {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            other => return other,
        }
    }
    // A plain message, not a busy error: an enclosing retry_busy must not start over.
    Err("The library is busy with a scan. Nothing was changed; try again in a moment.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("selecta-pool-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn db(&self) -> std::path::PathBuf {
            self.0.join("pool.sqlite3")
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A marker only the connection that created it can see.
    fn marked(db: &Connection) -> bool {
        db.query_row(
            "SELECT count(*) FROM temp.sqlite_master WHERE name='marker'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    #[test]
    fn idle_connections_are_reused() {
        let scratch = Scratch::new("reuse");
        let pool = Arc::new(Pool::default());
        let path = scratch.db();
        let mut opened = 0;
        {
            let db = pool.get(|| {
                opened += 1;
                open(&path)
            });
            db.unwrap()
                .execute_batch("CREATE TEMP TABLE marker(x)")
                .unwrap();
        }
        assert_eq!(pool.idle(), 1);
        let db = pool
            .get(|| {
                opened += 1;
                open(&path)
            })
            .unwrap();
        assert_eq!(opened, 1, "the idle connection was handed out again");
        assert!(marked(&db));
    }

    #[test]
    fn a_connection_left_in_a_transaction_is_closed_not_reused() {
        let scratch = Scratch::new("tx");
        let pool = Arc::new(Pool::default());
        let path = scratch.db();
        {
            let db = pool.get(|| open(&path)).unwrap();
            db.execute_batch("CREATE TABLE t(x); BEGIN; INSERT INTO t VALUES(1);")
                .unwrap();
            // Dropped mid-transaction, as after an early `?` return.
        }
        assert_eq!(pool.idle(), 0);
        let db = pool.get(|| open(&path)).unwrap();
        assert!(db.is_autocommit());
        let rows: i64 = db
            .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "closing the connection rolled the insert back");
    }

    #[test]
    fn reused_connections_get_the_busy_handler_back() {
        let scratch = Scratch::new("busy");
        let pool = Arc::new(Pool::default());
        let path = scratch.db();
        {
            let db = pool.get(|| open(&path)).unwrap();
            db.execute_batch("CREATE TABLE t(x)").unwrap();
            // A caller that wanted to fail fast, and then gave the connection back.
            db.busy_timeout(Duration::ZERO).unwrap();
        }
        let writer = open(&path).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            writer.execute_batch("COMMIT").unwrap();
        });
        let db = pool.get(|| open(&path)).unwrap();
        let before = waits();
        db.execute("INSERT INTO t VALUES(1)", [])
            .expect("waits for the other writer instead of failing at once");
        assert!(waits() > before, "the standard handler did the waiting");
        release.join().unwrap();
    }

    #[test]
    fn at_most_max_idle_connections_are_kept() {
        let scratch = Scratch::new("cap");
        let pool = Arc::new(Pool::default());
        let path = scratch.db();
        let held: Vec<_> = (0..MAX_IDLE + 3)
            .map(|_| pool.get(|| open(&path)).unwrap())
            .collect();
        drop(held);
        assert_eq!(pool.idle(), MAX_IDLE);
    }

    fn busy_error() -> crate::library::Error {
        let scratch = Scratch::new("busy-error");
        let holder = Connection::open(scratch.db()).unwrap();
        holder
            .execute_batch("CREATE TABLE t(x); BEGIN IMMEDIATE;")
            .unwrap();
        let other = Connection::open(scratch.db()).unwrap();
        other.busy_timeout(Duration::ZERO).unwrap();
        crate::library::err(other.execute("INSERT INTO t VALUES(1)", []).unwrap_err())
    }

    #[test]
    fn retry_busy_retries_only_real_lock_errors() {
        let busy = busy_error();
        assert!(busy.is_busy());
        let mut calls = 0;
        let result = retry_busy(|| {
            calls += 1;
            if calls == 1 {
                Err(busy.clone())
            } else {
                Ok(calls)
            }
        });
        assert_eq!(result, Ok(2), "a lock error is retried");

        let mut calls = 0;
        let result: crate::library::Result<()> = retry_busy(|| {
            calls += 1;
            Err("Folder D:/locked/busy is offline".into())
        });
        assert_eq!(calls, 1, "text that only mentions busy is not retried");
        assert_eq!(
            result.unwrap_err().message(),
            "Folder D:/locked/busy is offline"
        );
    }
}
