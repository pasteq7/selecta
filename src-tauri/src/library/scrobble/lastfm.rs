//! Last.fm's side of scrobbling: signed calls to the one fixed Audioscrobbler endpoint, and the
//! desktop sign-in. Selecta asks Last.fm for a token, the user allows Selecta on last.fm in their
//! browser, and Selecta trades the token for a session key that does not expire.
use super::*;

pub(super) const API: &str = "https://ws.audioscrobbler.com/2.0/";
const AUTH: &str = "https://www.last.fm/api/auth/";
/// Selecta's Last.fm API account, read when Selecta is built (see CONTRIBUTING.md). A build
/// without it offers no Last.fm.
const KEY: Option<&str> = option_env!("SELECTA_LASTFM_API_KEY");
const SECRET: Option<&str> = option_env!("SELECTA_LASTFM_SHARED_SECRET");
const NO_KEY: &str = "This build of Selecta has no Last.fm API key.";
/// Last.fm keeps an unused sign-in token for 60 minutes.
const TOKEN_LIFE: Duration = Duration::from_secs(55 * 60);

fn credentials() -> Option<(&'static str, &'static str)> {
    let key = KEY?.trim();
    let secret = SECRET?.trim();
    (plain(key) && plain(secret)).then_some((key, secret))
}
pub fn available() -> bool {
    credentials().is_some()
}
/// Keys, secrets, tokens and session keys are short runs of letters and digits; anything else
/// is refused before it goes into a URL or a signature.
fn plain(s: &str) -> bool {
    (8..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn md5_hex(data: &[u8]) -> Result<String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_MD5_ALG_HANDLE};
    let length = u32::try_from(data.len()).map_err(|_| "Request too large to sign")?;
    let mut digest = [0u8; 16];
    // SAFETY: the input and output buffers are valid for the lengths given; MD5 takes no secret.
    let status = unsafe {
        BCryptHash(
            BCRYPT_MD5_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            length,
            digest.as_mut_ptr(),
            digest.len() as u32,
        )
    };
    if status != 0 {
        return Err("Windows could not sign the Last.fm request".into());
    }
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}
/// Last.fm's request signature: every parameter but `format`, sorted by name, each name followed
/// by its value, then the shared secret, MD5-hashed.
fn signature(params: &[(String, String)], secret: &str) -> Result<String> {
    let mut sorted: Vec<&(String, String)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut text = String::new();
    for (name, value) in sorted {
        text.push_str(name);
        text.push_str(value);
    }
    text.push_str(secret);
    md5_hex(text.as_bytes())
}
fn form(params: &[(String, String)]) -> String {
    let mut url = reqwest::Url::parse("http://form.invalid/").expect("fixed URL");
    url.query_pairs_mut().extend_pairs(params);
    url.query().unwrap_or_default().to_owned()
}

enum Reply {
    Ok(Value),
    /// Last.fm's own error code and message.
    Error(i64, String),
    /// Could not reach Last.fm, or it answered without a Last.fm error.
    Failed(String),
}
/// Sends one signed call. `params` holds the method and its arguments; the key, signature and
/// format are added here.
async fn call(base: &str, mut params: Vec<(String, String)>) -> Reply {
    let Some((key, secret)) = credentials() else {
        return Reply::Error(10, NO_KEY.into());
    };
    params.push(("api_key".into(), key.into()));
    match signature(&params, secret) {
        Ok(sig) => params.push(("api_sig".into(), sig)),
        Err(e) => return Reply::Failed(e.to_string()),
    }
    params.push(("format".into(), "json".into()));
    let sent = async {
        client()?
            .post(base)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(form(&params))
            .send()
            .await
            .map_err(err)
    }
    .await;
    let response = match sent {
        Ok(r) => r,
        Err(e) => return Reply::Failed(format!("Could not reach Last.fm: {e}")),
    };
    let status = response.status().as_u16();
    let body: Option<Value> = match response.bytes().await {
        Ok(bytes) if bytes.len() <= 256 * 1024 => serde_json::from_slice(&bytes).ok(),
        _ => None,
    };
    match body {
        Some(body) if body["error"].is_i64() => Reply::Error(
            body["error"].as_i64().unwrap_or(0),
            text(body["message"].as_str().unwrap_or_default()),
        ),
        Some(body) if (200..300).contains(&status) => Reply::Ok(body),
        _ => Reply::Failed(format!("Last.fm answered HTTP {status}")),
    }
}

/// How a refused call affects sending.
fn outcome(code: i64, message: &str) -> Outcome {
    match code {
        9 => Outcome::Rejected("Last.fm signed Selecta out. Connect again.".into()),
        4 | 10 | 13 | 26 => {
            Outcome::Rejected(format!("Last.fm refused Selecta's API key: {message}"))
        }
        6 | 7 => Outcome::Invalid("Last.fm refused a batch as malformed; it was dropped.".into()),
        29 => Outcome::Retry("Last.fm asked to slow down; retrying later.".into()),
        _ => Outcome::Retry(format!(
            "Last.fm answered: {message} ({code}); retrying later."
        )),
    }
}
fn param(name: &str, value: impl Into<String>) -> (String, String) {
    (name.to_owned(), value.into())
}
/// A play's fields; `suffix` is `[i]` for the i-th play of a batch.
fn track_params(params: &mut Vec<(String, String)>, suffix: &str, r: &Row) {
    params.push(param(&format!("artist{suffix}"), clip(&r.artist)));
    params.push(param(&format!("track{suffix}"), clip(&r.title)));
    if !r.album.trim().is_empty() {
        params.push(param(&format!("album{suffix}"), clip(&r.album)));
    }
    params.push(param(
        &format!("duration{suffix}"),
        (r.duration_ms / 1000).to_string(),
    ));
}

/// Submits up to 50 plays. Plays Last.fm puts off because of its daily limit are kept for later;
/// plays it ignores for other reasons (a bad name, a wrong time) are reported and dropped.
pub(super) async fn scrobble(base: &str, session: &str, rows: &[Row]) -> Outcome {
    let mut params = vec![param("method", "track.scrobble"), param("sk", session)];
    for (i, r) in rows.iter().enumerate().take(BATCH as usize) {
        track_params(&mut params, &format!("[{i}]"), r);
        params.push(param(&format!("timestamp[{i}]"), r.listened_at.to_string()));
    }
    let body = match call(base, params).await {
        Reply::Ok(body) => body,
        Reply::Error(code, message) => return outcome(code, &message),
        Reply::Failed(message) => return Outcome::Retry(format!("{message}; retrying later.")),
    };
    let results = match &body["scrobbles"]["scrobble"] {
        Value::Array(items) => items.clone(),
        Value::Object(_) => vec![body["scrobbles"]["scrobble"].clone()],
        _ => Vec::new(),
    };
    let mut keep = Vec::new();
    let mut ignored = 0;
    let mut reason = String::new();
    for (row, result) in rows.iter().zip(&results) {
        let message = &result["ignoredMessage"];
        // The code comes as a string ("0" = accepted); 5 is the daily scrobble limit.
        let code = message["code"]
            .as_str()
            .and_then(|c| c.parse::<i64>().ok())
            .or_else(|| message["code"].as_i64())
            .unwrap_or(0);
        match code {
            0 => {}
            5 => keep.push(row.id),
            _ => {
                ignored += 1;
                if reason.is_empty() {
                    reason = text(message["#text"].as_str().unwrap_or_default());
                }
            }
        }
    }
    let mut notes = Vec::new();
    if ignored > 0 {
        let mut note = format!("Last.fm ignored {}", plural(ignored, "play"));
        if !reason.is_empty() {
            note.push_str(&format!(" ({reason})"));
        }
        notes.push(note + ".");
    }
    if !keep.is_empty() {
        notes.push("Last.fm's daily scrobble limit is reached; the rest are sent later.".into());
    }
    Outcome::Accepted {
        keep,
        note: notes.join(" "),
    }
}
pub(super) async fn now_playing(base: &str, session: &str, row: &Row) -> Outcome {
    let mut params = vec![
        param("method", "track.updateNowPlaying"),
        param("sk", session),
    ];
    track_params(&mut params, "", row);
    match call(base, params).await {
        Reply::Ok(_) => Outcome::accepted(),
        Reply::Error(code, message) => outcome(code, &message),
        Reply::Failed(message) => Outcome::Retry(message),
    }
}

/// A sign-in waiting for the user to allow Selecta on last.fm.
struct Pending {
    token: String,
    since: std::time::Instant,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
fn pending_token() -> Option<String> {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if pending
        .as_ref()
        .is_some_and(|p| p.since.elapsed() >= TOKEN_LIFE)
    {
        *pending = None;
    }
    pending.as_ref().map(|p| p.token.clone())
}
pub fn pending() -> bool {
    pending_token().is_some()
}
pub fn cancel() {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Starts a sign-in: gets a token and opens last.fm in the browser to allow Selecta.
pub async fn connect(lib: Arc<Library>) -> Result<Value> {
    let Some((key, _)) = credentials() else {
        return Err(NO_KEY.into());
    };
    let token = match call(API, vec![param("method", "auth.getToken")]).await {
        Reply::Ok(body) => body["token"].as_str().unwrap_or_default().to_owned(),
        Reply::Error(_, message) => return Err(format!("Last.fm answered: {message}").into()),
        Reply::Failed(message) => return Err(message.into()),
    };
    if !plain(&token) {
        return Err("Unexpected Last.fm response".into());
    }
    crate::discovery::open_browser(&format!("{AUTH}?api_key={key}&token={token}"))?;
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending {
        token,
        since: std::time::Instant::now(),
    });
    blocking(move || status(&lib, Service::LastFm)).await
}
/// Checks whether the user has allowed Selecta yet; once they have, saves the session key.
/// Until then it returns the status with `pending` still set.
pub async fn finish(lib: Arc<Library>) -> Result<Value> {
    let Some(token) = pending_token() else {
        return blocking(move || status(&lib, Service::LastFm)).await;
    };
    let body = match call(
        API,
        vec![param("method", "auth.getSession"), param("token", token)],
    )
    .await
    {
        Reply::Ok(body) => body,
        // Not allowed yet.
        Reply::Error(14, _) => return blocking(move || status(&lib, Service::LastFm)).await,
        Reply::Error(4 | 15, _) => {
            cancel();
            return Err("The Last.fm sign-in expired. Connect again.".into());
        }
        Reply::Error(_, message) => {
            cancel();
            return Err(format!("Last.fm answered: {message}").into());
        }
        Reply::Failed(message) => return Err(message.into()),
    };
    let session = body["session"]["key"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let user = text(body["session"]["name"].as_str().unwrap_or_default());
    if !plain(&session) || user.is_empty() {
        cancel();
        return Err("Unexpected Last.fm response".into());
    }
    cancel();
    blocking(move || {
        store_secret(&lib, Service::LastFm, &session, &user)?;
        status(&lib, Service::LastFm)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::super::tests::stub;
    use super::*;

    #[test]
    fn md5_matches_known_digests() {
        assert_eq!(md5_hex(b"").unwrap(), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog").unwrap(),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn signature_sorts_names_and_leaves_out_format() {
        let params = [
            ("method".to_owned(), "auth.getSession".to_owned()),
            ("api_key".to_owned(), "k".to_owned()),
            ("token".to_owned(), "t".to_owned()),
        ];
        assert_eq!(
            signature(&params, "s").unwrap(),
            md5_hex(b"api_keykmethodauth.getSessiontokents").unwrap()
        );
    }

    #[test]
    fn form_encodes_brackets_and_spaces() {
        let params = [("artist[0]".to_owned(), "A & B/C".to_owned())];
        assert_eq!(form(&params), "artist%5B0%5D=A+%26+B%2FC");
    }

    #[test]
    fn only_letters_and_digits_go_into_urls() {
        assert!(plain("0123456789abcdefABCDEF0123456789"));
        assert!(!plain("short"));
        assert!(!plain("token&api_key=other"));
    }

    #[test]
    fn errors_map_to_outcomes() {
        assert!(matches!(outcome(9, "x"), Outcome::Rejected(_)));
        assert!(matches!(outcome(26, "x"), Outcome::Rejected(_)));
        assert!(matches!(outcome(6, "x"), Outcome::Invalid(_)));
        assert!(matches!(outcome(11, "x"), Outcome::Retry(_)));
        assert!(matches!(outcome(29, "x"), Outcome::Retry(_)));
    }

    fn row(id: i64) -> Row {
        Row {
            id,
            listened_at: 1_700_000_000 + id,
            artist: "A".into(),
            title: format!("T{id}"),
            album: String::new(),
            duration_ms: 200_000,
        }
    }

    /// Needs a build with a Last.fm key; without one every call stops before the network.
    #[test]
    fn scrobble_reads_ignored_and_put_off_plays() {
        if !available() {
            let outcome =
                tauri::async_runtime::block_on(scrobble("http://127.0.0.1:9/", "s", &[row(1)]));
            assert!(
                matches!(outcome, Outcome::Rejected(_)),
                "no key, no request"
            );
            return;
        }
        let (base, server) = stub(
            200,
            r##"{"scrobbles":{"@attr":{"accepted":1,"ignored":2},"scrobble":[
                {"ignoredMessage":{"code":"0","#text":""}},
                {"ignoredMessage":{"code":"3","#text":"Timestamp too old"}},
                {"ignoredMessage":{"code":"5","#text":"Daily scrobble limit exceeded"}}]}}"##,
        );
        let outcome = tauri::async_runtime::block_on(scrobble(
            &format!("{base}/"),
            "session0001",
            &[row(1), row(2), row(3)],
        ));
        let request = server.join().unwrap();
        assert!(request.contains("method=track.scrobble"));
        assert!(request.contains("artist%5B2%5D=A"));
        assert!(request.contains("api_sig="));
        assert!(!request.contains("album%5B0%5D"), "empty album is left out");
        match outcome {
            Outcome::Accepted { keep, note } => {
                assert_eq!(keep, vec![3]);
                assert!(
                    note.contains("ignored 1 play (Timestamp too old)"),
                    "{note}"
                );
            }
            _ => panic!("expected accepted"),
        }
        let (base, server) = stub(403, r#"{"error":9,"message":"Invalid session key"}"#);
        let outcome =
            tauri::async_runtime::block_on(scrobble(&format!("{base}/"), "s0000000", &[row(1)]));
        server.join().unwrap();
        assert!(matches!(outcome, Outcome::Rejected(_)));
    }
}
