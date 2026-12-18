//! Opt-in ListenBrainz scrobbling. Counted plays that meet the scrobble rule are queued in the
//! library database while the setting is on, and a background worker submits them to the one
//! fixed ListenBrainz endpoint. Only artist, title, album, start time and duration are sent (never
//! paths or file names). A track that keeps playing for a few seconds is also announced as
//! "playing now", which ListenBrainz shows on the profile but does not keep. The user token is DPAPI-encrypted in `preferences.sqlite3`; the UI can
//! save or remove it but never reads it back.
use super::*;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

const API: &str = "https://api.listenbrainz.org/1";
const QUEUE_CAP: i64 = 5000;
const BATCH: i64 = 50;
const PURPOSE: &str = "listenbrainz";

#[derive(Default)]
struct State {
    error: String,
    last_ok: Option<i64>,
    /// The token was refused; nothing is sent until a new one is saved.
    rejected: bool,
    next_try: i64,
    failures: u32,
}
static STATE: Mutex<State> = Mutex::new(State {
    error: String::new(),
    last_ok: None,
    rejected: false,
    next_try: 0,
    failures: 0,
});
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The track to announce as playing now; `key` is (track id, listen start) so a repeat counts again.
#[derive(Clone)]
struct Announce {
    key: (i64, i64),
    row: Row,
    since: std::time::Instant,
    sent: bool,
}
static NOW: Mutex<Option<Announce>> = Mutex::new(None);
/// How long a track must keep playing before it is announced, so quick skips send nothing.
const NOW_DELAY: Duration = Duration::from_secs(5);

/// Called on every playback tick while a library track plays; cheap when nothing changed.
pub fn playing(track: &query::Track, started_at: i64) {
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let key = (track.id, started_at);
    if now.as_ref().is_some_and(|a| a.key == key) {
        return;
    }
    *now = Some(Announce {
        key,
        row: Row {
            id: 0,
            listened_at: started_at,
            artist: track.artist.clone(),
            title: track.title.clone(),
            album: track.album.clone(),
            duration_ms: (track.duration * 1000.) as i64,
        },
        since: std::time::Instant::now(),
        sent: false,
    });
}
/// The announcement to send now, if one has played long enough and is not sent yet.
fn due_announce() -> Option<Row> {
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let a = now.as_mut()?;
    if a.sent || a.since.elapsed() < NOW_DELAY {
        return None;
    }
    a.sent = true;
    Some(a.row.clone())
}

/// The usual scrobble rule: a track of at least 30 s, heard for half its length or 4 minutes.
pub fn eligible(l: &listens::Listen) -> bool {
    l.counted
        && l.duration_ms >= 30_000
        && l.heard_ms >= (l.duration_ms / 2).min(240_000)
        && !l.title.trim().is_empty()
        && !l.artist.trim().is_empty()
        && l.artist != "Unknown artist"
}
fn enabled(db: &Connection) -> bool {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='scrobble_enabled'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|v| v != 0)
}
/// Called inside the transaction that records listens, so a queued scrobble and its play commit together.
pub(super) fn enqueue(db: &Connection, listens: &[listens::Listen]) -> rusqlite::Result<()> {
    if !enabled(db) {
        return Ok(());
    }
    for l in listens.iter().filter(|l| eligible(l)) {
        db.execute(
            "INSERT INTO scrobble_queue(listened_at,artist,title,album,duration_ms) VALUES(?1,?2,?3,?4,?5)",
            params![l.started_at, l.artist, l.title, l.album, l.duration_ms],
        )?;
    }
    db.execute(
        "DELETE FROM scrobble_queue WHERE id <= (SELECT max(id) FROM scrobble_queue)-?1",
        [QUEUE_CAP],
    )?;
    Ok(())
}

#[derive(Clone)]
struct Row {
    id: i64,
    listened_at: i64,
    artist: String,
    title: String,
    album: String,
    duration_ms: i64,
}
fn clip(s: &str) -> String {
    s.chars().take(255).collect()
}
fn metadata(r: &Row) -> Value {
    let mut meta = json!({
        "artist_name": clip(&r.artist),
        "track_name": clip(&r.title),
        "additional_info": {
            "media_player": "Selecta",
            "submission_client": "Selecta",
            "duration_ms": r.duration_ms,
        },
    });
    if !r.album.trim().is_empty() {
        meta["release_name"] = json!(clip(&r.album));
    }
    meta
}
fn payload(rows: &[Row]) -> Value {
    let listens: Vec<Value> = rows
        .iter()
        .map(|r| json!({"listened_at": r.listened_at, "track_metadata": metadata(r)}))
        .collect();
    json!({"listen_type": "import", "payload": listens})
}
/// A "playing now" submission carries no timestamp.
fn now_payload(r: &Row) -> Value {
    json!({"listen_type": "playing_now", "payload": [{"track_metadata": metadata(r)}]})
}
/// Same names rule as a scrobble; the length rule is checked when the listen ends.
fn announceable(r: &Row) -> bool {
    r.duration_ms >= 30_000
        && !r.title.trim().is_empty()
        && !r.artist.trim().is_empty()
        && r.artist != "Unknown artist"
}

enum Outcome {
    Accepted,
    /// The token was refused (HTTP 401).
    Rejected(String),
    /// The payload was refused as malformed (HTTP 400); retrying can't help.
    Invalid(String),
    /// Network trouble, rate limit or server error; try again later.
    Retry(String),
}
fn valid_token_shape(token: &str) -> bool {
    (8..=128).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}
fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .user_agent("Selecta/0.0 scrobbler")
        .build()
        .map_err(err)
}
fn authorization(token: &str) -> Result<reqwest::header::HeaderValue> {
    let mut value =
        reqwest::header::HeaderValue::from_str(&format!("Token {token}")).map_err(err)?;
    value.set_sensitive(true);
    Ok(value)
}
async fn post(base: &str, token: &str, body: &Value) -> Outcome {
    let sent = async {
        client()?
            .post(format!("{base}/submit-listens"))
            .header(reqwest::header::AUTHORIZATION, authorization(token)?)
            .json(body)
            .send()
            .await
            .map_err(err)
    }
    .await;
    let response = match sent {
        Ok(r) => r,
        Err(e) => return Outcome::Retry(format!("Could not reach ListenBrainz: {e}")),
    };
    match response.status().as_u16() {
        200..=299 => Outcome::Accepted,
        401 => Outcome::Rejected("ListenBrainz rejected the token. Save a new one.".into()),
        400 => {
            Outcome::Invalid("ListenBrainz refused a batch as malformed; it was dropped.".into())
        }
        429 => Outcome::Retry("ListenBrainz asked to slow down; retrying later.".into()),
        code => Outcome::Retry(format!(
            "ListenBrainz answered HTTP {code}; retrying later."
        )),
    }
}
/// Returns the account name when the token is valid.
async fn validate(base: &str, token: &str) -> Result<String> {
    let response = client()?
        .get(format!("{base}/validate-token"))
        .header(reqwest::header::AUTHORIZATION, authorization(token)?)
        .send()
        .await
        .map_err(|e| format!("Could not reach ListenBrainz: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("ListenBrainz answered HTTP {}", response.status().as_u16()).into());
    }
    let bytes = response.bytes().await.map_err(err)?;
    if bytes.len() > 64 * 1024 {
        return Err("Unexpected ListenBrainz response".into());
    }
    let body: Value = serde_json::from_slice(&bytes).map_err(err)?;
    match (body["valid"].as_bool(), body["user_name"].as_str()) {
        (Some(true), Some(user)) if !user.is_empty() => Ok(text(user)),
        _ => Err("ListenBrainz does not accept that token".into()),
    }
}

fn prefs(lib: &Library) -> Result<Connection> {
    let path = lib.profile.join("preferences.sqlite3");
    crate::profile::reject_reparse(&path)?;
    let db = crate::sqlite::open(&path)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS scrobble_account(id INTEGER PRIMARY KEY CHECK(id=1),encrypted BLOB NOT NULL,user TEXT NOT NULL)",
    )
    .map_err(err)?;
    Ok(db)
}
fn load_token(lib: &Library) -> Result<Option<(String, String)>> {
    let row: Option<(Vec<u8>, String)> = prefs(lib)?
        .query_row(
            "SELECT encrypted,user FROM scrobble_account WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    row.map(|(blob, user)| {
        let raw = crate::discovery::credentials::dpapi(&lib.profile, PURPOSE, &blob, false)?;
        Ok((
            String::from_utf8(raw).map_err(|_| "Invalid stored token")?,
            user,
        ))
    })
    .transpose()
}
fn set_flag(lib: &Library, on: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT INTO library_meta VALUES('scrobble_enabled',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [on as i64],
        )
        .map(|_| ())
        .map_err(err)
}

pub fn status(lib: &Library) -> Result<Value> {
    let db = lib.connect()?;
    let queued: i64 = db
        .query_row("SELECT count(*) FROM scrobble_queue", [], |r| r.get(0))
        .map_err(err)?;
    let user: Option<String> = prefs(lib)?
        .query_row("SELECT user FROM scrobble_account WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(err)?;
    let s = state();
    Ok(json!({
        "enabled": enabled(&db) && user.is_some(),
        "user": user,
        "queued": queued,
        "error": s.error,
        "lastSubmitted": s.last_ok,
    }))
}
/// Checks the token with ListenBrainz, then stores it encrypted.
pub async fn set_token(lib: std::sync::Arc<Library>, token: &str) -> Result<Value> {
    let token = token.trim().to_owned();
    if !valid_token_shape(&token) {
        return Err("That doesn't look like a ListenBrainz user token".into());
    }
    let user = validate(API, &token).await?;
    blocking(move || {
        let blob =
            crate::discovery::credentials::dpapi(&lib.profile, PURPOSE, token.as_bytes(), true)?;
        prefs(&lib)?
            .execute(
                "INSERT INTO scrobble_account VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET encrypted=excluded.encrypted,user=excluded.user",
                params![blob, user],
            )
            .map_err(err)?;
        *state() = State::default();
        status(&lib)
    })
    .await
}
/// Forgets the token, turns scrobbling off and drops anything not yet submitted.
pub fn remove_token(lib: &Library) -> Result<Value> {
    prefs(lib)?
        .execute("DELETE FROM scrobble_account", [])
        .map_err(err)?;
    set_flag(lib, false)?;
    lib.connect()?
        .execute("DELETE FROM scrobble_queue", [])
        .map_err(err)?;
    *state() = State::default();
    status(lib)
}
pub fn set_enabled(lib: &Library, on: bool) -> Result<Value> {
    if on && load_token(lib)?.is_none() {
        return Err("Save a ListenBrainz token first".into());
    }
    set_flag(lib, on)?;
    status(lib)
}

fn now() -> i64 {
    listens::unix_now()
}
/// Submits queued scrobbles, oldest first, until the queue is empty or something goes wrong.
fn submit_queue(lib: &Library, base: &str) -> Result<()> {
    for _ in 0..20 {
        let db = lib.connect()?;
        if !enabled(&db) {
            return Ok(());
        }
        {
            let s = state();
            if s.rejected || now() < s.next_try {
                return Ok(());
            }
        }
        let Some((token, _)) = load_token(lib)? else {
            return Ok(());
        };
        let rows = db
            .prepare("SELECT id,listened_at,artist,title,album,duration_ms FROM scrobble_queue ORDER BY id LIMIT ?1")
            .map_err(err)?
            .query_map([BATCH], |r| {
                Ok(Row {
                    id: r.get(0)?,
                    listened_at: r.get(1)?,
                    artist: r.get(2)?,
                    title: r.get(3)?,
                    album: r.get(4)?,
                    duration_ms: r.get(5)?,
                })
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        if rows.is_empty() {
            return Ok(());
        }
        let outcome = tauri::async_runtime::block_on(post(base, &token, &payload(&rows)));
        let drop_batch = || -> Result<()> {
            let last = rows.last().map_or(0, |r| r.id);
            db.execute("DELETE FROM scrobble_queue WHERE id<=?1", [last])
                .map(|_| ())
                .map_err(err)
        };
        match outcome {
            Outcome::Accepted => {
                drop_batch()?;
                let mut s = state();
                s.failures = 0;
                s.next_try = 0;
                s.error.clear();
                s.last_ok = Some(now());
            }
            Outcome::Invalid(message) => {
                drop_batch()?;
                state().error = message;
            }
            Outcome::Rejected(message) => {
                let mut s = state();
                s.rejected = true;
                s.error = message;
                return Ok(());
            }
            Outcome::Retry(message) => {
                let mut s = state();
                s.failures = (s.failures + 1).min(10);
                s.next_try = now() + (30i64 << s.failures.min(5)).min(900);
                s.error = message;
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Sends a due "playing now" announcement. Failures are not retried (the moment has passed)
/// and only a refused token is reported.
fn announce(lib: &Library, base: &str) -> Result<()> {
    let Some(row) = due_announce() else {
        return Ok(());
    };
    let db = lib.connect()?;
    if !enabled(&db) || listens::paused(&db) || !announceable(&row) || state().rejected {
        return Ok(());
    }
    let Some((token, _)) = load_token(lib)? else {
        return Ok(());
    };
    if let Outcome::Rejected(message) =
        tauri::async_runtime::block_on(post(base, &token, &now_payload(&row)))
    {
        let mut s = state();
        s.rejected = true;
        s.error = message;
    }
    Ok(())
}

/// Background worker: checks for a "playing now" announcement every 0.25 s and submits the
/// queue every 15 s; it does nothing unless scrobbling is on with a saved token.
pub fn start(lib: &Arc<Library>, stop: Arc<AtomicBool>) {
    let weak = Arc::downgrade(lib);
    std::thread::spawn(move || {
        // The first queue submission waits 30 s after launch.
        let mut ticks: u32 = 60;
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            let Some(lib) = weak.upgrade() else { break };
            let _ = announce(&lib, API);
            ticks += 1;
            if ticks >= 120 {
                ticks = 60;
                let _ = submit_queue(&lib, API);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn listen(counted: bool, heard_s: i64, duration_s: i64) -> listens::Listen {
        listens::Listen {
            track_id: 1,
            started_at: 1_700_000_000,
            heard_ms: heard_s * 1000,
            duration_ms: duration_s * 1000,
            counted,
            skipped: false,
            title: "Generated Song".into(),
            artist: "Generated Artist".into(),
            album: "Generated Album".into(),
            genre: String::new(),
        }
    }

    #[test]
    fn scrobble_rule_needs_half_the_track_or_four_minutes() {
        assert!(eligible(&listen(true, 100, 200)));
        assert!(!eligible(&listen(true, 60, 200)), "under half");
        assert!(
            eligible(&listen(true, 240, 900)),
            "four minutes of a long track"
        );
        assert!(!eligible(&listen(true, 200, 900)));
        assert!(
            !eligible(&listen(true, 15, 20)),
            "tracks under 30 s never scrobble"
        );
        assert!(!eligible(&listen(false, 100, 200)));
        let mut unknown = listen(true, 100, 200);
        unknown.artist = "Unknown artist".into();
        assert!(!eligible(&unknown));
    }

    #[test]
    fn queue_fills_only_while_enabled_and_is_bounded() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE library_meta(key TEXT PRIMARY KEY,value INTEGER NOT NULL);
             CREATE TABLE scrobble_queue(id INTEGER PRIMARY KEY AUTOINCREMENT,listened_at INTEGER NOT NULL,artist TEXT NOT NULL,title TEXT NOT NULL,album TEXT NOT NULL,duration_ms INTEGER NOT NULL);",
        )
        .unwrap();
        let plays = [listen(true, 100, 200), listen(true, 10, 200)];
        enqueue(&db, &plays).unwrap();
        let count = |db: &Connection| -> i64 {
            db.query_row("SELECT count(*) FROM scrobble_queue", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count(&db), 0, "off by default");
        db.execute("INSERT INTO library_meta VALUES('scrobble_enabled',1)", [])
            .unwrap();
        enqueue(&db, &plays).unwrap();
        assert_eq!(count(&db), 1, "only the eligible play is queued");
        let many: Vec<_> = (0..QUEUE_CAP + 10)
            .map(|_| listen(true, 100, 200))
            .collect();
        enqueue(&db, &many).unwrap();
        assert_eq!(count(&db), QUEUE_CAP);
    }

    #[test]
    fn payload_sends_names_and_timing_only() {
        let rows = [Row {
            id: 7,
            listened_at: 1_700_000_000,
            artist: "A".into(),
            title: "T".into(),
            album: String::new(),
            duration_ms: 200_000,
        }];
        let body = payload(&rows);
        assert_eq!(body["listen_type"], "import");
        let meta = &body["payload"][0]["track_metadata"];
        assert_eq!(meta["artist_name"], "A");
        assert_eq!(meta["track_name"], "T");
        assert!(meta.get("release_name").is_none(), "empty album is omitted");
        assert_eq!(body["payload"][0]["listened_at"], 1_700_000_000);
        let now = now_payload(&rows[0]);
        assert_eq!(now["listen_type"], "playing_now");
        assert!(now["payload"][0].get("listened_at").is_none());
        assert_eq!(now["payload"][0]["track_metadata"]["track_name"], "T");
        assert!(announceable(&rows[0]));
        let short = Row {
            duration_ms: 20_000,
            ..rows[0].clone()
        };
        assert!(!announceable(&short));
    }

    /// One-shot local server: answers a single request with `status` and returns the raw request text.
    fn stub(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                if let Some(split) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if raw.len() >= split + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&raw).to_string()
        });
        (base, handle)
    }

    #[test]
    fn submission_outcomes_follow_the_http_status() {
        let body = payload(&[]);
        let (base, server) = stub(200, "{\"status\":\"ok\"}");
        let outcome = tauri::async_runtime::block_on(post(&base, "dummy-token-1234", &body));
        assert!(matches!(outcome, Outcome::Accepted));
        let request = server.join().unwrap().to_lowercase();
        assert!(request.starts_with("post /submit-listens"));
        assert!(request.contains("authorization: token dummy-token-1234"));
        for (code, check) in [(401u16, 0), (400, 1), (500, 2)] {
            let (base, server) = stub(code, "{}");
            let outcome = tauri::async_runtime::block_on(post(&base, "dummy-token-1234", &body));
            server.join().unwrap();
            let ok = match check {
                0 => matches!(outcome, Outcome::Rejected(_)),
                1 => matches!(outcome, Outcome::Invalid(_)),
                _ => matches!(outcome, Outcome::Retry(_)),
            };
            assert!(ok, "HTTP {code} mapped to the wrong outcome");
        }
    }

    #[test]
    fn playing_now_waits_and_is_sent_once() {
        let row = Row {
            id: 0,
            listened_at: 1,
            artist: "A".into(),
            title: "T".into(),
            album: String::new(),
            duration_ms: 200_000,
        };
        let set = |age: Duration| {
            *NOW.lock().unwrap() = Some(Announce {
                key: (1, 1),
                row: row.clone(),
                since: std::time::Instant::now() - age,
                sent: false,
            });
        };
        set(Duration::from_secs(1));
        assert!(due_announce().is_none(), "a quick skip sends nothing");
        set(NOW_DELAY + Duration::from_secs(1));
        assert!(due_announce().is_some());
        assert!(due_announce().is_none(), "announced once");
        *NOW.lock().unwrap() = None;
    }

    #[test]
    fn token_shape_is_checked_before_any_request() {
        assert!(valid_token_shape("12345678-aaaa-bbbb"));
        assert!(!valid_token_shape("short"));
        assert!(!valid_token_shape("has space in it 123"));
        assert!(!valid_token_shape(&"x".repeat(200)));
    }
}
