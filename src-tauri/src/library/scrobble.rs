//! Opt-in scrobbling to ListenBrainz and Last.fm. Counted plays that meet the scrobble rule are
//! queued in the library database once for each service that is on, and a background worker
//! submits them to that service's one fixed endpoint. Only artist, title, album, start time and
//! duration are sent (never paths or file names). A track that keeps playing for a few seconds is
//! also announced as "playing now", which both services show on the profile but do not keep. The
//! credentials (a ListenBrainz user token, a Last.fm session key) are DPAPI-encrypted in
//! `preferences.sqlite3`; the UI can save or remove them but never reads them back.
use super::*;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

pub mod lastfm;

const API: &str = "https://api.listenbrainz.org/1";
const QUEUE_CAP: i64 = 5000;
const BATCH: i64 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    ListenBrainz,
    LastFm,
}
impl Service {
    const ALL: [Service; 2] = [Service::ListenBrainz, Service::LastFm];
    /// The queue's `service` value and the DPAPI purpose of the credential.
    fn id(self) -> &'static str {
        match self {
            Service::ListenBrainz => "listenbrainz",
            Service::LastFm => "lastfm",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Service::ListenBrainz => "ListenBrainz",
            Service::LastFm => "Last.fm",
        }
    }
    /// The `library_meta` switch.
    fn flag(self) -> &'static str {
        match self {
            Service::ListenBrainz => "scrobble_enabled",
            Service::LastFm => "lastfm_enabled",
        }
    }
    /// The `preferences.sqlite3` table holding the encrypted credential and account name.
    fn account(self) -> &'static str {
        match self {
            Service::ListenBrainz => "scrobble_account",
            Service::LastFm => "lastfm_account",
        }
    }
    fn base(self) -> &'static str {
        match self {
            Service::ListenBrainz => API,
            Service::LastFm => lastfm::API,
        }
    }
    /// Plays older than this are refused by the service, so they are dropped instead of sent.
    fn max_age(self) -> Option<i64> {
        match self {
            Service::ListenBrainz => None,
            // Last.fm ignores plays more than 14 days old; an hour of margin for the trip.
            Service::LastFm => Some(14 * 86_400 - 3_600),
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

struct State {
    error: String,
    last_ok: Option<i64>,
    /// The credential was refused; nothing is sent until a new one is saved.
    rejected: bool,
    next_try: i64,
    failures: u32,
}
impl State {
    const fn new() -> Self {
        State {
            error: String::new(),
            last_ok: None,
            rejected: false,
            next_try: 0,
            failures: 0,
        }
    }
}
static STATES: [Mutex<State>; 2] = [Mutex::new(State::new()), Mutex::new(State::new())];
fn state(service: Service) -> std::sync::MutexGuard<'static, State> {
    STATES[service.index()]
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The track to announce as playing now; `key` is (track id, listen start) so a repeat counts again.
#[derive(Clone)]
struct Announce {
    key: (i64, i64),
    row: Row,
    since: std::time::Instant,
    /// Per service, in `Service` order.
    sent: [bool; 2],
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
        sent: [false; 2],
    });
}
/// The announcement to send to `service` now, if one has played long enough and is not sent yet.
fn due_announce(service: Service) -> Option<Row> {
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let a = now.as_mut()?;
    let sent = &mut a.sent[service.index()];
    if *sent || a.since.elapsed() < NOW_DELAY {
        return None;
    }
    *sent = true;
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
fn enabled(db: &Connection, service: Service) -> bool {
    db.query_row(
        "SELECT value FROM library_meta WHERE key=?1",
        [service.flag()],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|v| v != 0)
}
/// Called inside the transaction that records listens, so a queued scrobble and its play commit together.
pub(super) fn enqueue(db: &Connection, listens: &[listens::Listen]) -> rusqlite::Result<()> {
    for service in Service::ALL {
        if !enabled(db, service) {
            continue;
        }
        for l in listens.iter().filter(|l| eligible(l)) {
            db.execute(
                "INSERT INTO scrobble_queue(listened_at,artist,title,album,duration_ms,service) VALUES(?1,?2,?3,?4,?5,?6)",
                params![l.started_at, l.artist, l.title, l.album, l.duration_ms, service.id()],
            )?;
        }
        db.execute(
            "DELETE FROM scrobble_queue WHERE service=?1 AND id NOT IN(SELECT id FROM scrobble_queue WHERE service=?1 ORDER BY id DESC LIMIT ?2)",
            params![service.id(), QUEUE_CAP],
        )?;
    }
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
    /// Sent. `keep` lists queued plays the service put off, to send again later; `note` says what
    /// it ignored or put off.
    Accepted { keep: Vec<i64>, note: String },
    /// The credential was refused.
    Rejected(String),
    /// The payload was refused as malformed; retrying can't help.
    Invalid(String),
    /// Network trouble, rate limit or server error; try again later.
    Retry(String),
}
impl Outcome {
    fn accepted() -> Self {
        Outcome::Accepted {
            keep: Vec::new(),
            note: String::new(),
        }
    }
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
        200..=299 => Outcome::accepted(),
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
    for service in Service::ALL {
        db.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {}(id INTEGER PRIMARY KEY CHECK(id=1),encrypted BLOB NOT NULL,user TEXT NOT NULL)",
            service.account()
        ))
        .map_err(err)?;
    }
    Ok(db)
}
/// The decrypted credential and the account name, if one is saved.
fn load_secret(lib: &Library, service: Service) -> Result<Option<(String, String)>> {
    let row: Option<(Vec<u8>, String)> = prefs(lib)?
        .query_row(
            &format!(
                "SELECT encrypted,user FROM {} WHERE id=1",
                service.account()
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    row.map(|(blob, user)| {
        let raw = crate::discovery::credentials::dpapi(&lib.profile, service.id(), &blob, false)?;
        Ok((
            String::from_utf8(raw).map_err(|_| "Invalid stored credential")?,
            user,
        ))
    })
    .transpose()
}
/// Encrypts and saves a checked credential, and clears any earlier refusal.
fn store_secret(lib: &Library, service: Service, secret: &str, user: &str) -> Result<()> {
    let blob =
        crate::discovery::credentials::dpapi(&lib.profile, service.id(), secret.as_bytes(), true)?;
    prefs(lib)?
        .execute(
            &format!(
                "INSERT INTO {} VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET encrypted=excluded.encrypted,user=excluded.user",
                service.account()
            ),
            params![blob, user],
        )
        .map_err(err)?;
    *state(service) = State::new();
    Ok(())
}
fn set_flag(lib: &Library, service: Service, on: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT INTO library_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![service.flag(), on as i64],
        )
        .map(|_| ())
        .map_err(err)
}

pub fn status(lib: &Library, service: Service) -> Result<Value> {
    let db = lib.connect()?;
    let queued: i64 = db
        .query_row(
            "SELECT count(*) FROM scrobble_queue WHERE service=?1",
            [service.id()],
            |r| r.get(0),
        )
        .map_err(err)?;
    let user: Option<String> = prefs(lib)?
        .query_row(
            &format!("SELECT user FROM {} WHERE id=1", service.account()),
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let (available, pending) = match service {
        Service::ListenBrainz => (true, false),
        Service::LastFm => (lastfm::available(), lastfm::pending()),
    };
    let s = state(service);
    Ok(json!({
        "enabled": enabled(&db, service) && user.is_some(),
        "user": user,
        "queued": queued,
        "error": s.error,
        "lastSubmitted": s.last_ok,
        "available": available,
        "pending": pending,
    }))
}
/// Checks the ListenBrainz token, then stores it encrypted.
pub async fn set_token(lib: std::sync::Arc<Library>, token: &str) -> Result<Value> {
    let token = token.trim().to_owned();
    if !valid_token_shape(&token) {
        return Err("That doesn't look like a ListenBrainz user token".into());
    }
    let user = validate(API, &token).await?;
    blocking(move || {
        store_secret(&lib, Service::ListenBrainz, &token, &user)?;
        status(&lib, Service::ListenBrainz)
    })
    .await
}
/// Forgets the credential, turns the service off and drops anything not yet submitted to it.
pub fn remove(lib: &Library, service: Service) -> Result<Value> {
    prefs(lib)?
        .execute(&format!("DELETE FROM {}", service.account()), [])
        .map_err(err)?;
    set_flag(lib, service, false)?;
    lib.connect()?
        .execute(
            "DELETE FROM scrobble_queue WHERE service=?1",
            [service.id()],
        )
        .map_err(err)?;
    if service == Service::LastFm {
        lastfm::cancel();
    }
    *state(service) = State::new();
    status(lib, service)
}
pub fn set_enabled(lib: &Library, service: Service, on: bool) -> Result<Value> {
    if on && load_secret(lib, service)?.is_none() {
        return Err(match service {
            Service::ListenBrainz => "Save a ListenBrainz token first",
            Service::LastFm => "Connect a Last.fm account first",
        }
        .into());
    }
    set_flag(lib, service, on)?;
    status(lib, service)
}

fn now() -> i64 {
    listens::unix_now()
}
fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}
async fn submit(service: Service, base: &str, secret: &str, rows: &[Row]) -> Outcome {
    match service {
        Service::ListenBrainz => post(base, secret, &payload(rows)).await,
        Service::LastFm => lastfm::scrobble(base, secret, rows).await,
    }
}
/// Submits a service's queued scrobbles, oldest first, until its queue is empty or something goes wrong.
fn submit_queue(lib: &Library, service: Service, base: &str) -> Result<()> {
    for _ in 0..20 {
        let db = lib.connect()?;
        if !enabled(&db, service) {
            return Ok(());
        }
        {
            let s = state(service);
            if s.rejected || now() < s.next_try {
                return Ok(());
            }
        }
        let Some((secret, _)) = load_secret(lib, service)? else {
            return Ok(());
        };
        let mut notes = Vec::new();
        if let Some(age) = service.max_age() {
            let old = db
                .execute(
                    "DELETE FROM scrobble_queue WHERE service=?1 AND listened_at<?2",
                    params![service.id(), now() - age],
                )
                .map_err(err)?;
            if old > 0 {
                notes.push(format!(
                    "{} older than 14 days {} dropped; {} doesn't accept them.",
                    plural(old, "play"),
                    if old == 1 { "was" } else { "were" },
                    service.name()
                ));
            }
        }
        let rows = db
            .prepare("SELECT id,listened_at,artist,title,album,duration_ms FROM scrobble_queue WHERE service=?1 ORDER BY id LIMIT ?2")
            .map_err(err)?
            .query_map(params![service.id(), BATCH], |r| {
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
            if !notes.is_empty() {
                state(service).error = notes.join(" ");
            }
            return Ok(());
        }
        let outcome = tauri::async_runtime::block_on(submit(service, base, &secret, &rows));
        // Drops the batch from the queue, except the plays the service put off.
        let drop_batch = |keep: &[i64]| -> Result<()> {
            let last = rows.last().map_or(0, |r| r.id);
            let keep = keep
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            db.execute(
                &format!(
                    "DELETE FROM scrobble_queue WHERE service=?1 AND id<=?2 AND id NOT IN({keep})"
                ),
                params![service.id(), last],
            )
            .map(|_| ())
            .map_err(err)
        };
        match outcome {
            Outcome::Accepted { keep, note } => {
                drop_batch(&keep)?;
                if !note.is_empty() {
                    notes.push(note);
                }
                let mut s = state(service);
                s.failures = 0;
                s.next_try = 0;
                s.error = notes.join(" ");
                s.last_ok = Some(now());
                if !keep.is_empty() {
                    // Put off by a daily limit: try again in an hour.
                    s.next_try = now() + 3_600;
                    return Ok(());
                }
            }
            Outcome::Invalid(message) => {
                drop_batch(&[])?;
                state(service).error = message;
            }
            Outcome::Rejected(message) => {
                let mut s = state(service);
                s.rejected = true;
                s.error = message;
                return Ok(());
            }
            Outcome::Retry(message) => {
                let mut s = state(service);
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
/// and only a refused credential is reported.
fn announce(lib: &Library, service: Service, base: &str) -> Result<()> {
    let Some(row) = due_announce(service) else {
        return Ok(());
    };
    let db = lib.connect()?;
    if !enabled(&db, service)
        || listens::paused(&db)
        || !announceable(&row)
        || state(service).rejected
    {
        return Ok(());
    }
    let Some((secret, _)) = load_secret(lib, service)? else {
        return Ok(());
    };
    let outcome = tauri::async_runtime::block_on(async {
        match service {
            Service::ListenBrainz => post(base, &secret, &now_payload(&row)).await,
            Service::LastFm => lastfm::now_playing(base, &secret, &row).await,
        }
    });
    if let Outcome::Rejected(message) = outcome {
        let mut s = state(service);
        s.rejected = true;
        s.error = message;
    }
    Ok(())
}

/// Background worker: checks for "playing now" announcements every 0.25 s and submits the
/// queues every 15 s; it does nothing for a service unless it is on with a saved credential.
pub fn start(lib: &Arc<Library>, stop: Arc<AtomicBool>) {
    let weak = Arc::downgrade(lib);
    std::thread::spawn(move || {
        // The first queue submission waits 30 s after launch.
        let mut ticks: u32 = 60;
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            let Some(lib) = weak.upgrade() else { break };
            for service in Service::ALL {
                let _ = announce(&lib, service, service.base());
            }
            ticks += 1;
            if ticks >= 120 {
                ticks = 60;
                for service in Service::ALL {
                    let _ = submit_queue(&lib, service, service.base());
                }
            }
        }
    });
}

#[cfg(test)]
pub(super) mod tests {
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
             CREATE TABLE scrobble_queue(id INTEGER PRIMARY KEY AUTOINCREMENT,listened_at INTEGER NOT NULL,artist TEXT NOT NULL,title TEXT NOT NULL,album TEXT NOT NULL,duration_ms INTEGER NOT NULL,service TEXT NOT NULL DEFAULT 'listenbrainz');",
        )
        .unwrap();
        let plays = [listen(true, 100, 200), listen(true, 10, 200)];
        enqueue(&db, &plays).unwrap();
        let count = |db: &Connection, service: Service| -> i64 {
            db.query_row(
                "SELECT count(*) FROM scrobble_queue WHERE service=?1",
                [service.id()],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count(&db, Service::ListenBrainz), 0, "off by default");
        db.execute("INSERT INTO library_meta VALUES('scrobble_enabled',1)", [])
            .unwrap();
        enqueue(&db, &plays).unwrap();
        assert_eq!(
            count(&db, Service::ListenBrainz),
            1,
            "only the eligible play is queued"
        );
        assert_eq!(
            count(&db, Service::LastFm),
            0,
            "only for services that are on"
        );
        db.execute("INSERT INTO library_meta VALUES('lastfm_enabled',1)", [])
            .unwrap();
        enqueue(&db, &plays).unwrap();
        assert_eq!(count(&db, Service::ListenBrainz), 2);
        assert_eq!(
            count(&db, Service::LastFm),
            1,
            "each service gets its own copy"
        );
        let many: Vec<_> = (0..QUEUE_CAP + 10)
            .map(|_| listen(true, 100, 200))
            .collect();
        enqueue(&db, &many).unwrap();
        assert_eq!(count(&db, Service::ListenBrainz), QUEUE_CAP);
        assert_eq!(count(&db, Service::LastFm), QUEUE_CAP, "capped per service");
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
    pub(super) fn stub(
        status: u16,
        body: &'static str,
    ) -> (String, std::thread::JoinHandle<String>) {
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
        assert!(matches!(outcome, Outcome::Accepted { .. }));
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
                sent: [false; 2],
            });
        };
        set(Duration::from_secs(1));
        assert!(
            due_announce(Service::ListenBrainz).is_none(),
            "a quick skip sends nothing"
        );
        set(NOW_DELAY + Duration::from_secs(1));
        assert!(due_announce(Service::ListenBrainz).is_some());
        assert!(
            due_announce(Service::ListenBrainz).is_none(),
            "announced once"
        );
        assert!(
            due_announce(Service::LastFm).is_some(),
            "each service is announced to once"
        );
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
