//! Shared SQLite connection setup.
//!
//! Rule: never hold a write transaction across filesystem, network or tag-reading
//! work. Do the slow work first, then write briefly (or commit in short batches),
//! so interactive writes (settings, likes) are never starved by a busy-timeout.

use rusqlite::Connection;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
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
    .map_err(|e| e.to_string())?;
    Ok(db)
}

/// Run a short user-initiated database write, retrying while a scan or other writer holds
/// the lock. Each attempt already waits `BUSY_TIMEOUT`; retrying only covers the rare case
/// where a writer re-acquires the lock before this one gets its turn. Only use it for
/// operations that change nothing outside SQLite before they fail.
pub fn retry_busy<T>(mut op: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    const ATTEMPTS: u32 = 4;
    let mut last = String::new();
    for attempt in 0..ATTEMPTS {
        match op() {
            Err(e) if e.contains("locked") || e.contains("busy") => {
                last = e;
                if attempt + 1 < ATTEMPTS {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            other => return other,
        }
    }
    busy_message(&last)
}

fn busy_message<T>(_last: &str) -> Result<T, String> {
    Err("The library is busy with a scan. Nothing was changed; try again in a moment.".into())
}
