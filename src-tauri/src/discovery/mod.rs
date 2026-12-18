//! Backend-owned discovery, credentials, catalog verification and shelves.
pub mod api;
mod catalog;
mod context;
pub(crate) mod credentials;
mod fallback;
mod follow;
mod links;
mod platform;
pub(crate) use platform::open_browser;
mod preferences;
mod providers;
mod release;
#[cfg(test)]
pub(crate) mod scenario;
mod search;
mod seeds;
pub(crate) mod shelf;
mod sources;
#[cfg(test)]
mod tests;
mod workflow;
mod ytdlp;

/// Trims the preview clips in `dir` to their share of the cache limit.
pub fn prune_previews(dir: &std::path::Path) {
    if crate::profile::reject_reparse(dir).is_ok() {
        fallback::prune(dir);
    }
}
use crate::library::err;
use crate::library::{self, Error, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
tokio::task_local! {
    /// Set while fetching a preview the user clicked: its catalog requests go ahead of
    /// background lookups.
    static URGENT: ();
}
/// Runs `work` as a preview the user is waiting on.
async fn urgent<F: std::future::Future>(work: F) -> F::Output {
    URGENT.scope((), work).await
}
/// Counts an urgent request for as long as it waits for a pacing gate.
struct Queued<'a>(&'a AtomicUsize);
impl Drop for Queued<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}
pub fn norm(s: &str) -> String {
    library::fold(s)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
pub fn hash(s: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Gemini,
    Openai,
    Ollama,
    Anthropic,
    Openrouter,
    Mistral,
    Groq,
    Deepseek,
    Xai,
    Lmstudio,
}
/// The wire format a provider speaks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// OpenAI Responses API.
    Responses,
    Gemini,
    Ollama,
    /// Anthropic Messages API.
    Anthropic,
    /// OpenAI-compatible Chat Completions.
    Chat,
}
impl Provider {
    /// Every provider, in settings order. The position is the stored active-provider index.
    pub const ALL: [Provider; 10] = [
        Self::Gemini,
        Self::Openai,
        Self::Ollama,
        Self::Anthropic,
        Self::Openrouter,
        Self::Mistral,
        Self::Groq,
        Self::Deepseek,
        Self::Xai,
        Self::Lmstudio,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Openai => "openai",
            Self::Ollama => "ollama",
            Self::Anthropic => "anthropic",
            Self::Openrouter => "openrouter",
            Self::Mistral => "mistral",
            Self::Groq => "groq",
            Self::Deepseek => "deepseek",
            Self::Xai => "xai",
            Self::Lmstudio => "lmstudio",
        }
    }
    pub fn index(self) -> i64 {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as i64
    }
    pub fn from_index(i: Option<i64>) -> Self {
        i.and_then(|i| usize::try_from(i).ok())
            .and_then(|i| Self::ALL.get(i).copied())
            .unwrap_or(Self::Gemini)
    }
    /// Runs on this computer at a loopback origin, without an API key.
    pub fn local(self) -> bool {
        matches!(self, Self::Ollama | Self::Lmstudio)
    }
    pub fn dialect(self) -> Dialect {
        match self {
            Self::Openai => Dialect::Responses,
            Self::Gemini => Dialect::Gemini,
            Self::Ollama => Dialect::Ollama,
            Self::Anthropic => Dialect::Anthropic,
            _ => Dialect::Chat,
        }
    }
    /// The loopback origin a local provider listens on by default.
    pub fn default_url(self) -> &'static str {
        match self {
            Self::Lmstudio => "http://127.0.0.1:1234",
            _ => "http://127.0.0.1:11434",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub provider: Provider,
    pub model: String,
    pub ollama_url: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub config: Config,
    pub credential_present: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scope {
    #[serde(default)]
    pub reference: Option<Reference>,
    pub root_id: Option<i64>,
    pub folder_id: Option<i64>,
    pub genre: Option<String>,
    /// A playlist (plain, smart or mood mix): its tracks, in order, are the seeds.
    #[serde(default)]
    pub playlist_id: Option<i64>,
    pub distance: String,
    pub direction: String,
    pub count: u8,
    /// A remembered scene, film or mood to find tracks for; replaces album seeds.
    #[serde(default)]
    pub memory: Option<String>,
    /// What to suggest: "" for anything, "albums" (albums and EPs) or "tracks".
    #[serde(default)]
    pub want: String,
    /// Base suggestions only on the liked tracks in the scope, sent as a track list.
    #[serde(default)]
    pub liked_only: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Reference {
    Track { id: i64 },
    Album { key: String },
    Artist { key: String },
    Genre { name: String },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Connection {
    pub owned_key: String,
    pub reason: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Candidate {
    pub artist: String,
    pub title: String,
    pub kind: String,
    pub year: Option<u32>,
    pub edition: Option<String>,
    pub genre: String,
    #[serde(default)]
    pub connections: Vec<Connection>,
    /// Album a suggested track appears on (memory search only).
    #[serde(default)]
    pub album: Option<String>,
    /// Why the track fits a remembered scene (memory search only).
    #[serde(default)]
    pub reason: Option<String>,
    /// A standout track used to pick the clip; never part of the identity key.
    #[serde(default)]
    pub key_track: Option<String>,
    /// The artist's name in another script or romanization, for matching only.
    #[serde(default)]
    pub alt_artist: Option<String>,
}
impl Candidate {
    pub fn key(&self) -> String {
        hash(&format!(
            "{}|{}|{}|{:?}|{}",
            norm(&self.artist),
            norm(&self.title),
            self.kind,
            self.year,
            norm(self.edition.as_deref().unwrap_or(""))
        ))
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Catalog {
    pub status: String,
    pub provider: Option<String>,
    pub id: Option<i64>,
    pub url: Option<String>,
    pub preview: Option<String>,
    pub preview_title: Option<String>,
    pub artwork: Option<String>,
    pub title: Option<String>,
    pub year: Option<u32>,
    pub version: u8,
    pub country: String,
    pub detail: String,
    pub checked_at: u64,
    /// Where the clip comes from when it differs from the matched catalog (Bandcamp, Deezer…).
    pub preview_provider: Option<String>,
    /// "release" for this release, "artist" for a sample by the same artist.
    pub preview_match: Option<String>,
    /// Exact YouTube page from MusicBrainz, used by the opt-in YouTube fallback.
    pub youtube: Option<String>,
    /// Deezer album id when the release came from a direct catalog search (a reliable link source).
    pub deezer_album: Option<i64>,
    /// Album title the catalog lists the matched track on.
    pub album: Option<String>,
    /// Deezer track behind the clip: its signed link expires after minutes, so it is renewed by id.
    pub preview_track: Option<i64>,
    /// Preview source the user picked in the inspector ("deezer", "apple", "bandcamp", "youtube");
    /// later catalog lookups keep it while that source still has a clip.
    pub preview_choice: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub candidate: Candidate,
    pub scope_label: String,
    #[serde(default)]
    pub origin: Option<Scope>,
    pub context_hash: String,
    pub provider: Provider,
    pub model: String,
    pub catalog: Catalog,
    pub created: u64,
    #[serde(default)]
    pub state: String,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub total: Option<u64>,
    pub cached: Option<u64>,
    pub reasoning: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FilterCounts {
    pub received: usize,
    pub invalid: usize,
    pub owned: usize,
    pub shelved: usize,
    pub rejected: usize,
    pub duplicate: usize,
    pub prior: usize,
    pub accepted: usize,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub kind: String,
    pub state: String,
    pub provider: Provider,
    pub model: String,
    pub attempts: u8,
    pub elapsed_ms: f64,
    pub usage: Usage,
    pub cached: bool,
    pub error: Option<String>,
    pub result_ids: Vec<String>,
    pub counts: FilterCounts,
    pub detail: String,
    /// Catalog jobs: the record being looked up now and where (Deezer, Bandcamp…), so the page can
    /// show which find is slow and why instead of a spinner on every card.
    #[serde(default)]
    pub current: Option<String>,
    #[serde(default)]
    pub source: String,
    /// Catalog jobs: records the quick pass found no clip for, waiting for the slower store search.
    #[serde(default)]
    pub deeper: Vec<String>,
}
#[derive(Clone)]
pub struct Context {
    pub id: u64,
    pub provider: Provider,
    pub model: String,
    pub scope: Scope,
    pub label: String,
    pub hash: String,
    pub revision: i64,
    pub feedback_revision: i64,
    pub albums: Vec<context::Album>,
    /// Playlist tracks sent as seeds, in order (playlist scopes only).
    pub tracks: Vec<seeds::SeedTrack>,
    pub feedback: Vec<Value>,
    pub prompt: String,
}
struct Data {
    contexts: HashMap<u64, Context>,
    jobs: Vec<Job>,
    cancels: HashMap<u64, Arc<AtomicBool>>,
    active_generation: Option<u64>,
    cleared_generation: Option<Job>,
}
pub struct Service {
    pub lib: Arc<library::Library>,
    client: reqwest::Client,
    data: Mutex<Data>,
    sequence: AtomicU64,
    stop: AtomicBool,
    pub(crate) test_base: Option<String>,
    // One pacing gate per catalog: Apple's strict limit must not delay Deezer or the backups.
    apple_gate: tokio::sync::Mutex<Instant>,
    deezer_gate: tokio::sync::Mutex<Instant>,
    web_gate: tokio::sync::Mutex<Instant>,
    link_gate: tokio::sync::Mutex<Instant>,
    /// Previews waiting for a gate; background lookups hold back while any are.
    urgent: AtomicUsize,
    preview_cancel: Mutex<Arc<AtomicBool>>,
    sources_cancel: Mutex<Arc<AtomicBool>>,
    release_cancel: Mutex<Arc<AtomicBool>>,
    /// Reused connections to preferences.sqlite3: Discover reads its status every second.
    prefs: Arc<crate::sqlite::Pool>,
}
pub fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Service {
    pub fn new(lib: Arc<library::Library>) -> Result<Arc<Self>> {
        // Clips from earlier sessions are trimmed at startup, not only when the next one is fetched.
        let previews = lib.profile.join("previews");
        if crate::profile::reject_reparse(&previews).is_ok() {
            std::thread::spawn(move || fallback::prune(&previews));
        }
        Self::with_test_base(lib, None)
    }
    pub(crate) fn with_test_base(
        lib: Arc<library::Library>,
        test_base: Option<String>,
    ) -> Result<Arc<Self>> {
        if let Some(base) = &test_base {
            let url = tauri::Url::parse(base).map_err(err)?;
            if url.scheme() != "http"
                || url.host_str() != Some("127.0.0.1")
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("Test transport must use loopback".into());
            }
        }
        let db = lib.connect()?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS discovery_records(id TEXT PRIMARY KEY,json TEXT NOT NULL,context_hash TEXT NOT NULL,created INTEGER NOT NULL);CREATE INDEX IF NOT EXISTS idx_discovery_context ON discovery_records(context_hash,created);CREATE TABLE IF NOT EXISTS shelf(id TEXT PRIMARY KEY REFERENCES discovery_records(id),state TEXT NOT NULL,json TEXT NOT NULL,undo TEXT,updated INTEGER NOT NULL);CREATE INDEX IF NOT EXISTS idx_shelf_state ON shelf(state,updated);CREATE TABLE IF NOT EXISTS discovery_meta(key TEXT PRIMARY KEY,value INTEGER NOT NULL);INSERT OR IGNORE INTO discovery_meta VALUES('feedback_revision',0);CREATE TABLE IF NOT EXISTS discovery_cache(key TEXT PRIMARY KEY,json TEXT NOT NULL,created INTEGER NOT NULL);CREATE TABLE IF NOT EXISTS amazon_links(id TEXT PRIMARY KEY,url TEXT NOT NULL,confirmed INTEGER NOT NULL);").map_err(err)?;
        follow::migrate(&db)?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(90))
            .user_agent("SelectaIndependent/0.1 (local music application)")
            .build()
            .map_err(|_| "Cannot initialize HTTPS client")?;
        db.execute_batch("CREATE INDEX IF NOT EXISTS idx_library_owned_album ON library_tracks(removed,json_extract(album_key,'$[2]'),album_sort,year);CREATE INDEX IF NOT EXISTS idx_library_owned_track ON library_tracks(removed,artist_sort,title_sort,year);").map_err(err)?;
        prune_cache(&db)?;
        let service = Arc::new(Self {
            lib,
            client,
            data: Mutex::new(Data {
                contexts: HashMap::new(),
                jobs: vec![],
                cancels: HashMap::new(),
                active_generation: None,
                cleared_generation: None,
            }),
            sequence: AtomicU64::new(timestamp() * 1000),
            stop: AtomicBool::new(false),
            test_base,
            apple_gate: tokio::sync::Mutex::new(Instant::now() - Duration::from_secs(4)),
            deezer_gate: tokio::sync::Mutex::new(Instant::now() - Duration::from_secs(4)),
            web_gate: tokio::sync::Mutex::new(Instant::now() - Duration::from_secs(4)),
            link_gate: tokio::sync::Mutex::new(Instant::now() - Duration::from_secs(7)),
            urgent: AtomicUsize::new(0),
            preview_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            sources_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            release_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            prefs: Arc::default(),
        });
        service.initialize_preferences()?;
        Ok(service)
    }
    fn data(&self) -> Result<std::sync::MutexGuard<'_, Data>> {
        self.data.lock().map_err(|_| "Discovery unavailable".into())
    }
    fn id(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }
    pub fn configurations(&self) -> Result<Vec<ProviderStatus>> {
        Provider::ALL
            .into_iter()
            .map(|p| {
                Ok(ProviderStatus {
                    config: self.config(p)?,
                    credential_present: self
                        .preferences()?
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM provider_credentials WHERE provider=?)",
                            [p.key()],
                            |r| r.get(0),
                        )
                        .map_err(err)?,
                })
            })
            .collect()
    }
    pub fn config(&self, p: Provider) -> Result<Config> {
        let raw: Option<String> = self
            .preferences()?
            .query_row(
                "SELECT json FROM provider_configs WHERE provider=?",
                [p.key()],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        raw.map(|s| serde_json::from_str(&s).map_err(err))
            .unwrap_or_else(|| {
                Ok(Config {
                    provider: p,
                    model: String::new(),
                    ollama_url: p.default_url().into(),
                })
            })
    }
    pub fn save_config(&self, c: Config, key: Option<String>) -> Result<()> {
        if c.model.len() > 128
            || c.model
                .chars()
                .any(|ch| !ch.is_ascii_alphanumeric() && !"-_.:/@".contains(ch))
        {
            return Err("Invalid model identifier".into());
        }
        providers::local_url(&c.ollama_url)?;
        if let Some(key) = &key {
            if key.len() > 4096 || key.chars().any(char::is_control) {
                return Err("Invalid API key".into());
            }
            if self.test_base.is_some() && !key.starts_with("dummy-") && !key.is_empty() {
                return Err("Verification accepts dummy keys only".into());
            }
        }
        let encrypted = key
            .as_ref()
            .filter(|s| !s.is_empty())
            .map(|s| self.crypt(c.provider, s.as_bytes(), true))
            .transpose()?;
        let mut db = self.preferences()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        if let Some(key) = key {
            if key.is_empty() {
                tx.execute(
                    "DELETE FROM provider_credentials WHERE provider=?",
                    [c.provider.key()],
                )
                .map_err(err)?;
            } else {
                tx.execute("INSERT INTO provider_credentials VALUES(?1,?2) ON CONFLICT(provider) DO UPDATE SET encrypted=excluded.encrypted",params![c.provider.key(),encrypted]).map_err(err)?;
            }
        }
        tx.execute("INSERT INTO provider_configs VALUES(?1,?2) ON CONFLICT(provider) DO UPDATE SET json=excluded.json",params![c.provider.key(),serde_json::to_string(&c).map_err(err)?]).map_err(err)?;
        tx.execute(
            "INSERT OR REPLACE INTO settings_meta VALUES('active_provider',?)",
            [c.provider.index()],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.cancel_generation();
        Ok(())
    }
    pub fn active_provider(&self) -> Result<Provider> {
        let value: Option<i64> = self
            .preferences()?
            .query_row(
                "SELECT value FROM settings_meta WHERE key='active_provider'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        Ok(Provider::from_index(value))
    }
    pub fn select_provider(&self, p: Provider) -> Result<()> {
        self.preferences()?
            .execute(
                "INSERT OR REPLACE INTO settings_meta VALUES('active_provider',?)",
                [p.index()],
            )
            .map_err(err)?;
        self.cancel_generation();
        Ok(())
    }
    /// Marks which record a catalog job is looking up and where; no job (a single lookup) is a no-op.
    fn lookup_step(&self, job: Option<u64>, record: &str, source: &str) {
        if let Some(id) = job {
            self.update(id, |j| {
                j.current = Some(record.to_owned());
                j.source = source.to_owned();
            });
        }
    }
    fn update(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Ok(mut d) = self.data() {
            if let Some(j) = d.jobs.iter_mut().find(|j| j.id == id) {
                f(j);
            }
        }
    }
    fn start_job(&self, kind: &str, p: Provider, model: String) -> Result<(u64, Arc<AtomicBool>)> {
        let mut d = self.data()?;
        if d.jobs
            .iter()
            .filter(|j| ["running", "retrying"].contains(&j.state.as_str()))
            .count()
            >= 8
        {
            return Err("Wait for current discovery work".into());
        }
        if d.jobs.len() >= 100 {
            let at = d
                .jobs
                .iter()
                .position(|j| !["running", "retrying"].contains(&j.state.as_str()))
                .ok_or("Discovery activity is full")?;
            let old = d.jobs.remove(at);
            d.cancels.remove(&old.id);
        }
        let id = self.id();
        let cancel = Arc::new(AtomicBool::new(false));
        d.cancels.insert(id, cancel.clone());
        d.jobs.push(Job {
            id,
            kind: kind.into(),
            state: "running".into(),
            provider: p,
            model,
            attempts: 0,
            elapsed_ms: 0.,
            usage: Usage::default(),
            cached: false,
            error: None,
            result_ids: vec![],
            counts: FilterCounts::default(),
            detail: String::new(),
            current: None,
            source: String::new(),
            deeper: vec![],
        });
        Ok((id, cancel))
    }
    pub fn jobs(&self) -> Result<Vec<Job>> {
        Ok(self.data()?.jobs.iter().rev().take(50).cloned().collect())
    }
    pub fn current_generation(&self) -> Result<Option<Job>> {
        let data = self.data()?;
        Ok(data
            .jobs
            .iter()
            .find(|job| Some(job.id) == data.active_generation)
            .cloned()
            .or_else(|| {
                data.cleared_generation
                    .as_ref()
                    .filter(|job| Some(job.id) == data.active_generation)
                    .cloned()
            }))
    }
    pub fn cancel(&self, id: u64) -> Result<()> {
        self.data()?
            .cancels
            .get(&id)
            .ok_or("Unknown discovery job")?
            .store(true, Ordering::Relaxed);
        Ok(())
    }
    pub fn clear_finished(&self) -> Result<usize> {
        let mut d = self.data()?;
        // History is presentation. Keep one canonical completion so a renderer
        // polling after Clear can still consume the generation's actual results.
        let generation = d
            .jobs
            .iter()
            .find(|job| {
                Some(job.id) == d.active_generation
                    && !["running", "retrying"].contains(&job.state.as_str())
            })
            .cloned();
        let ids: Vec<_> = d
            .jobs
            .iter()
            .filter(|j| !["running", "retrying"].contains(&j.state.as_str()))
            .map(|j| j.id)
            .collect();
        let mut db = self.lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        for id in &ids {
            tx.execute(
                "DELETE FROM discovery_cache WHERE key=?",
                [format!("job:{id}")],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        if let Some(generation) = generation {
            d.cleared_generation = Some(generation);
        }
        d.jobs.retain(|j| !ids.contains(&j.id));
        for id in &ids {
            d.cancels.remove(id);
        }
        Ok(ids.len())
    }
    pub fn cancel_generation(&self) {
        if let Ok(d) = self.data() {
            if let Some(id) = d.active_generation {
                if let Some(c) = d.cancels.get(&id) {
                    c.store(true, Ordering::Relaxed);
                }
            }
        }
    }
    pub fn cancel_discovery(&self) {
        self.cancel_generation();
        self.cancel_preview();
        if let Ok(d) = self.data() {
            for job in &d.jobs {
                if job.kind == "catalog" && ["running", "retrying"].contains(&job.state.as_str()) {
                    if let Some(c) = d.cancels.get(&job.id) {
                        c.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    pub fn cancel_preview(&self) {
        if let Ok(cancel) = self.preview_cancel.lock() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    fn begin_preview(&self) -> Result<Arc<AtomicBool>> {
        let mut current = self
            .preview_cancel
            .lock()
            .map_err(|_| "Preview unavailable")?;
        current.store(true, Ordering::Relaxed);
        let next = Arc::new(AtomicBool::new(false));
        *current = next.clone();
        Ok(next)
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(d) = self.data() {
            for c in d.cancels.values() {
                c.store(true, Ordering::Relaxed);
            }
        }
    }
    /// Takes a catalog's pacing gate. A preview the user is waiting on goes first: background
    /// lookups hold back while one is queued, so it waits at most for the request in flight.
    pub(super) async fn gate<'a>(
        &self,
        gate: &'a tokio::sync::Mutex<Instant>,
        cancel: &AtomicBool,
    ) -> Result<tokio::sync::MutexGuard<'a, Instant>> {
        let _queued = if URGENT.try_with(|_| ()).is_ok() {
            self.urgent.fetch_add(1, Ordering::SeqCst);
            Some(Queued(&self.urgent))
        } else {
            while self.urgent.load(Ordering::SeqCst) > 0 {
                tokio::select! {_=tokio::time::sleep(Duration::from_millis(25))=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
            }
            None
        };
        tokio::select! {g=gate.lock()=>Ok(g),_=self.interrupted(cancel)=>Err("Cancelled".into())}
    }
    fn cancelled(&self, c: &AtomicBool) -> Result<()> {
        if c.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed) {
            Err("Cancelled".into())
        } else {
            Ok(())
        }
    }
    pub fn record(&self, id: &str) -> Result<Record> {
        if id.len() != 64 {
            return Err("Invalid discovery record".into());
        }
        let db = self.lib.connect()?;
        let raw: String = db
            .query_row("SELECT json FROM discovery_records WHERE id=?", [id], |r| {
                r.get(0)
            })
            .map_err(err)?;
        let mut record: Record = serde_json::from_str(&raw).map_err(err)?;
        record.state = db
            .query_row("SELECT state FROM shelf WHERE id=?", [id], |r| r.get(0))
            .optional()
            .map_err(err)?
            .unwrap_or("available".into());
        Ok(record)
    }
    pub fn records(&self, ids: Vec<String>) -> Result<Vec<Record>> {
        if ids.len() > 50 {
            return Err("Record pages contain at most 50 items".into());
        }
        // A page never fails over this: a busy library is checked on the next one.
        let _ = self.release_unowned();
        ids.iter().map(|id| self.record(id)).collect()
    }
    fn store_record(&self, r: &Record) -> Result<()> {
        self.lib
            .connect()?
            .execute(
                "INSERT OR IGNORE INTO discovery_records VALUES(?1,?2,?3,?4)",
                params![
                    r.id,
                    serde_json::to_string(r).map_err(err)?,
                    r.context_hash,
                    r.created as i64
                ],
            )
            .map_err(err)?;
        Ok(())
    }
    fn cache(&self, key: &str, value: &Value) -> Result<()> {
        let mut db = self.lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        tx.execute(
            "INSERT OR REPLACE INTO discovery_cache VALUES(?1,?2,?3)",
            params![key, value.to_string(), timestamp() as i64],
        )
        .map_err(err)?;
        prune_cache(&tx)?;
        tx.commit().map_err(err)
    }
}

/// Keep the discovery cache to entries from the last day, at most 200.
fn prune_cache(db: &rusqlite::Connection) -> Result<()> {
    db.execute("DELETE FROM discovery_cache WHERE created<?1 OR key NOT IN (SELECT key FROM discovery_cache ORDER BY created DESC,rowid DESC LIMIT 200)",[timestamp().saturating_sub(86400)as i64]).map_err(err)?;
    Ok(())
}
