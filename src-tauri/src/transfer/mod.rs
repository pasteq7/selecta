//! Narrow native import/program service, one command/import chain at a time.
pub mod api;
mod command_line;
mod fs;
mod genre;
mod imports;
mod programs;
mod removal;
#[cfg(test)]
mod tests;
mod watch;
use crate::library::err;
use crate::library::{self, Result};
pub use genre::TopFolder;
pub use programs::{Program, ProgramDraft};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
};
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDestination {
    pub root_id: i64,
    pub destination: String,
    pub label: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOrigin {
    pub record_id: String,
    pub release: String,
    pub artist: String,
    pub scope_label: String,
    pub provider_label: String,
    pub destination: RunDestination,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: PathBuf,
    pub label: String,
    pub zip: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: u64,
    pub sources: Vec<Source>,
    pub from_run: Option<u64>,
    /// The program's working folder, when the files this run created there are still known and
    /// can be deleted after a verified import.
    #[serde(default)]
    pub working_folder: Option<PathBuf>,
}
/// What a program run created in its working folder, hashed when the run finished. Its import
/// reads exactly these files where the program left them, each only while its bytes still match;
/// the same list bounds what may be deleted after the import.
#[derive(Clone, Serialize, Deserialize)]
pub struct Working {
    pub folder: PathBuf,
    pub files: Vec<fs::Entry>,
    pub dirs: Vec<String>,
}
impl Working {
    /// Everything an import of the run copies: its new files and folders, plus the folders above
    /// them that predate the run, so the copy keeps the tree the program wrote.
    fn entries(&self) -> Vec<fs::Entry> {
        let mut dirs = self
            .dirs
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        for file in &self.files {
            let mut parent = Path::new(&file.relative).parent();
            while let Some(p) = parent.filter(|p| !p.as_os_str().is_empty()) {
                dirs.insert(p.to_string_lossy().replace('\\', "/"));
                parent = p.parent();
            }
        }
        let mut out = self.files.clone();
        out.extend(dirs.into_iter().map(|relative| fs::Entry {
            relative,
            directory: true,
            bytes: 0,
            sha256: String::new(),
            identity: String::new(),
        }));
        out.sort_by(|a, b| a.relative.cmp(&b.relative));
        out
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportOptions {
    pub review_id: u64,
    pub destination: String,
    pub root_id: i64,
    /// Older journals only: the genre came from the destination folder's name and replaced any
    /// genre the files had. New imports name the genre in `genre`.
    #[serde(default)]
    pub genre_from_destination: bool,
    /// The genre written into imported tracks; none leaves their genre tags as they are.
    #[serde(default)]
    pub genre: Option<String>,
    /// Replace genres the files already have, instead of only filling in missing ones.
    #[serde(default)]
    pub replace_genre: bool,
    pub clean_comments: bool,
    pub remove_sources: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub kind: String,
    pub label: String,
    pub state: String,
    pub phase: String,
    pub progress: u64,
    pub total: u64,
    pub error: Option<String>,
    pub stage: Option<PathBuf>,
    #[serde(default)]
    pub publication_stage: Option<PathBuf>,
    #[serde(default)]
    pub planned: Vec<PathBuf>,
    pub published: Vec<PathBuf>,
    pub warnings: Vec<String>,
    pub exit_code: Option<i32>,
    pub output_count: usize,
    pub auto_open: bool,
    pub root_id: Option<i64>,
    #[serde(default)]
    pub origin: Option<RunOrigin>,
    #[serde(default)]
    pub started_at: Option<u64>,
    #[serde(default)]
    pub retryable: bool,
    /// How many tracks the release has, when Discover sent it and its catalog listing is known.
    #[serde(default)]
    pub expected_tracks: Option<u32>,
    /// The link a program run was given; Activity can open it.
    #[serde(default)]
    pub url: Option<String>,
    /// The release a program run fetches, when known: from Discover, or looked up from an album link.
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct ImportRecord {
    job: Job,
    review: Review,
    options: ImportOptions,
    #[serde(default)]
    working: Option<Working>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub jobs: Vec<Job>,
    pub programs: Vec<Program>,
    pub review: Option<Review>,
    pub chain: Option<u64>,
    pub revision: u64,
    pub review_error: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub key: String,
    pub label: String,
}
#[derive(Clone)]
enum Task {
    Import(Box<ImportRecord>),
    Run {
        job: u64,
        program: Box<Program>,
        url: String,
        cwd: PathBuf,
        /// Start fresh: what the person confirmed deleting before the run starts over with a new
        /// baseline. None resumes in place.
        clear: Option<Vec<fs::Entry>>,
    },
}
// What a stopped or failed program run needs to start again in place.
#[derive(Clone)]
struct RetrySpec {
    program: Program,
    url: String,
    cwd: PathBuf,
    baseline: Vec<fs::Entry>,
    attempt: u32,
    /// What Start fresh last showed the person it would delete; only these entries may go.
    plan: Option<Vec<fs::Entry>>,
}
struct Data {
    jobs: Vec<Job>,
    review: Option<Review>,
    programs: Vec<Program>,
    queue: VecDeque<Task>,
    cancel: HashMap<u64, Arc<AtomicBool>>,
    logs: HashMap<u64, String>,
    outputs: HashMap<u64, Vec<Source>>,
    working: HashMap<u64, Working>,
    choices: HashMap<u64, PathBuf>,
    retries: HashMap<u64, RetrySpec>,
    chain: Option<u64>,
    revision: u64,
    review_error: Option<String>,
}
pub struct Service {
    pub lib: Arc<library::Library>,
    data: Mutex<Data>,
    wake: Condvar,
    sequence: AtomicU64,
    stop: AtomicBool,
    watchers: Mutex<HashMap<u64, watch::Tracker>>,
}
impl Service {
    pub fn new(lib: Arc<library::Library>) -> Result<Arc<Self>> {
        let db = lib.connect()?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS import_jobs(id INTEGER PRIMARY KEY,json TEXT NOT NULL);CREATE TABLE IF NOT EXISTS external_programs(id INTEGER PRIMARY KEY,json TEXT NOT NULL);CREATE TABLE IF NOT EXISTS import_publications(job_id INTEGER NOT NULL,path TEXT NOT NULL,json TEXT NOT NULL,PRIMARY KEY(job_id,path));").map_err(err)?;
        let mut jobs = vec![];
        let mut stmt = db
            .prepare("SELECT json FROM import_jobs ORDER BY id DESC LIMIT 50")
            .map_err(err)?;
        for row in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let mut record: ImportRecord = serde_json::from_str(&row.map_err(err)?).map_err(err)?;
            if ["queued", "running", "removing"].contains(&record.job.state.as_str()) {
                record.job.state = "interrupted".into();
                record.job.phase =
                    "Interrupted; sources, published albums and recovery copies retained".into();
                db.execute(
                    "UPDATE import_jobs SET json=? WHERE id=?",
                    rusqlite::params![
                        serde_json::to_string(&record).map_err(err)?,
                        record.job.id as i64
                    ],
                )
                .map_err(err)?;
            }
            jobs.push(record.job);
        }
        let mut programs = vec![];
        let mut stmt = db
            .prepare("SELECT json FROM external_programs ORDER BY id LIMIT 32")
            .map_err(err)?;
        for row in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let mut program: Program = serde_json::from_str(&row.map_err(err)?).map_err(err)?;
            if program.command_line.is_empty() {
                program.command_line = std::iter::once(command_line::quote(
                    &library::display_path(&program.executable),
                ))
                .chain(program.arguments.iter().map(|v| command_line::quote(v)))
                .collect::<Vec<_>>()
                .join(" ");
            }
            programs.push(program);
        }
        jobs.sort_by_key(|j| j.id);
        let service = Arc::new(Self {
            lib,
            data: Mutex::new(Data {
                jobs,
                review: None,
                programs,
                queue: VecDeque::new(),
                cancel: HashMap::new(),
                logs: HashMap::new(),
                outputs: HashMap::new(),
                working: HashMap::new(),
                choices: HashMap::new(),
                retries: HashMap::new(),
                chain: None,
                revision: 0,
                review_error: None,
            }),
            wake: Condvar::new(),
            sequence: AtomicU64::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
            ),
            stop: AtomicBool::new(false),
            watchers: Mutex::new(HashMap::new()),
        });
        let s = service.clone();
        std::thread::spawn(move || s.worker());
        let s = service.clone();
        std::thread::spawn(move || s.sweep_program_output());
        Ok(service)
    }
    fn id(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }
    /// Earlier versions copied each program run's output into the profile before importing
    /// it, and copies of retried, skipped or failed runs were never freed. Runs now import from
    /// their working folder, so those copies only duplicate files kept there or in the library.
    /// A copy an unfinished import still names as its source stays until that entry is cleared.
    fn sweep_program_output(&self) {
        let base = self.lib.profile.join("program-output");
        if crate::profile::reject_reparse(&base).is_err() || !base.is_dir() {
            return;
        }
        let mut held = vec![];
        if let Ok(db) = self.lib.connect() {
            if let Ok(mut stmt) = db.prepare("SELECT json FROM import_jobs") {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                    for record in rows
                        .flatten()
                        .filter_map(|raw| serde_json::from_str::<ImportRecord>(&raw).ok())
                        .filter(|r| !["complete", "removed"].contains(&r.job.state.as_str()))
                    {
                        held.extend(record.review.sources.into_iter().map(|s| s.path));
                    }
                }
            }
        } else {
            return;
        }
        for entry in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let run = entry.path();
            if held
                .iter()
                .any(|p| fs::within(p, &run) || fs::within(&run, p))
            {
                continue;
            }
            let _ = std::fs::remove_dir_all(&run);
        }
        let _ = std::fs::remove_dir(&base);
    }
    fn data(&self) -> Result<std::sync::MutexGuard<'_, Data>> {
        self.data
            .lock()
            .map_err(|_| "Transfer service unavailable".into())
    }
    /// Bumped on every job, program, review and log change; `push` watches it.
    pub fn revision(&self) -> Result<u64> {
        Ok(self.data()?.revision)
    }
    pub fn overview(&self) -> Result<Overview> {
        let d = self.data()?;
        Ok(Overview {
            jobs: d.jobs.iter().rev().take(50).cloned().collect(),
            programs: d.programs.clone(),
            review: d.review.clone(),
            chain: d.chain,
            revision: d.revision,
            review_error: d.review_error.clone(),
        })
    }
    fn update(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Ok(mut d) = self.data.lock() {
            if let Some(j) = d.jobs.iter_mut().find(|j| j.id == id) {
                f(j);
            }
            d.revision += 1;
        }
    }
    /// Discover fills this in once it has the release's track listing, after the run is queued.
    pub fn set_expected_tracks(&self, id: u64, count: u32) {
        self.update(id, |j| {
            if j.kind == "program" {
                j.expected_tracks = Some(count);
            }
        });
    }
    /// What a store lookup found for a run's album link; known names are never overwritten.
    pub fn set_link_release(
        &self,
        id: u64,
        count: Option<u32>,
        artist: Option<String>,
        album: Option<String>,
    ) {
        self.update(id, |j| {
            if j.kind == "program" {
                j.expected_tracks = j.expected_tracks.or(count);
                j.artist = j.artist.take().or(artist);
                j.album = j.album.take().or(album);
            }
        });
    }
    /// Opens a program run's own link in the browser; nothing else can be opened this way.
    pub fn open_run_link(&self, id: u64) -> Result<()> {
        let url = self
            .data()?
            .jobs
            .iter()
            .find(|j| j.id == id && j.kind == "program")
            .and_then(|j| j.url.clone())
            .ok_or("This run has no link")?;
        crate::discovery::open_browser(&url)
    }
    fn journal(&self, record: &mut ImportRecord) -> Result<()> {
        // Serialize the final checkpoint with history clearing. A terminal state
        // can be observed before this worker gets here; never resurrect it.
        let data = self.data()?;
        let Some(job) = data.jobs.iter().find(|j| j.id == record.job.id) else {
            return Ok(());
        };
        record.job = job.clone();
        self.lib.connect()?.execute("INSERT INTO import_jobs VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET json=excluded.json",rusqlite::params![record.job.id as i64,serde_json::to_string(record).map_err(err)?]).map_err(err)?;
        Ok(())
    }
    pub fn sources(&self, paths: Vec<PathBuf>, from_run: Option<u64>) -> Result<Review> {
        if paths.is_empty() || paths.len() > 32 {
            return Err("Choose 1–32 folders or ZIPs".into());
        }
        let mut sources = vec![];
        let mut names = std::collections::HashSet::new();
        for path in paths {
            let path = fs::canonical(&path)?;
            let zip = path.is_file()
                && path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("zip"));
            if !path.is_dir() && !zip {
                return Err("Choose music folders or ZIP archives".into());
            }
            let label = if zip {
                path.file_stem()
            } else {
                path.file_name()
            }
            .ok_or("Choose a named source folder")?
            .to_string_lossy()
            .into_owned();
            fs::component(&label)?;
            if !names.insert(label.to_lowercase()) {
                return Err("Source album names collide; choose them separately".into());
            }
            sources.push(Source { path, label, zip });
        }
        let mut d = self.data()?;
        let review = Review {
            id: self.id(),
            sources,
            from_run,
            working_folder: from_run
                .and_then(|run| d.working.get(&run))
                .map(|w| w.folder.clone()),
        };
        if d.review.is_some() {
            return Err("Finish or dismiss the current import review first".into());
        }
        if d.chain.is_some() && d.chain != from_run {
            return Err("Finish the active program/import chain first".into());
        }
        d.review = Some(review.clone());
        d.review_error = None;
        d.revision += 1;
        Ok(review)
    }
    pub fn dismiss(&self, id: u64) -> Result<()> {
        let mut d = self.data()?;
        let r = d.review.as_ref().ok_or("No import review")?;
        if r.id != id {
            return Err("Review changed".into());
        }
        if let Some(run) = r.from_run {
            if let Some(j) = d.jobs.iter_mut().find(|j| j.id == run) {
                j.state = "complete".into();
            }
            d.chain = None;
        }
        d.review = None;
        d.revision += 1;
        self.wake.notify_all();
        Ok(())
    }
    pub fn destinations(
        &self,
        root_id: i64,
        prefix: String,
        offset: usize,
    ) -> Result<Vec<Destination>> {
        if prefix.len() > 512 || offset > fs::MAX_FILES {
            return Err("Destination query exceeds bounds".into());
        }
        let root = self.root(root_id)?;
        let entries = imports::directories(&root)?;
        Ok(entries
            .into_iter()
            .filter(|p| p.to_lowercase().contains(&prefix.to_lowercase()))
            .skip(offset)
            .take(50)
            .map(|p| Destination {
                label: if p.is_empty() {
                    self.lib
                        .roots()
                        .ok()
                        .and_then(|r| r.into_iter().find(|r| r.id == root_id))
                        .map_or("Root".into(), |r| r.label)
                } else {
                    p.clone()
                },
                key: p,
            })
            .collect())
    }
    /// Top-level folders of every music root, each with the genre an import there is tagged
    /// with when it is a genre folder (see `genre::Known`).
    pub fn genre_folders(&self) -> Result<Vec<TopFolder>> {
        use std::os::windows::fs::MetadataExt;
        let known = genre::Known::load(&self.lib)?;
        let mut out = Vec::new();
        for r in self.lib.roots()? {
            let Ok(root) = fs::canonical(Path::new(&r.path)) else {
                continue;
            };
            let Ok(items) = std::fs::read_dir(&root) else {
                continue;
            };
            let mut names: Vec<String> = items
                .filter_map(|i| i.ok())
                .filter(|i| {
                    std::fs::symlink_metadata(i.path())
                        .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x406 == 0)
                })
                .map(|i| i.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.truncate(200);
            let genres = known.classify(&names);
            out.extend(names.into_iter().zip(genres).map(|(n, genre)| TopFolder {
                place: RunDestination {
                    root_id: r.id,
                    label: format!("{} / {n}", r.label),
                    destination: n,
                },
                genre,
            }));
        }
        Ok(out)
    }
    fn root(&self, id: i64) -> Result<PathBuf> {
        let root = self
            .lib
            .roots()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or("Choose a library root")?;
        fs::canonical(Path::new(&root.path))
    }
    pub fn validate_destination(&self, root_id: i64, destination: &str) -> Result<RunDestination> {
        if destination.len() > 2048 {
            return Err("Destination exceeds bounds".into());
        }
        let root = self.root(root_id)?;
        let path = if destination.is_empty() {
            root.clone()
        } else {
            root.join(fs::relative(destination)?)
        };
        let path = fs::canonical(&path)?;
        if !path.is_dir() || !fs::within(&path, &root) {
            return Err("Destination is unavailable or escaped its music root".into());
        }
        let label = self
            .lib
            .roots()?
            .into_iter()
            .find(|r| r.id == root_id)
            .ok_or("Missing root")?
            .label;
        Ok(RunDestination {
            root_id,
            destination: destination.into(),
            label: if destination.is_empty() {
                label
            } else {
                format!("{label} / {destination}")
            },
        })
    }
    pub fn import(&self, mut options: ImportOptions) -> Result<u64> {
        options.genre = genre::clean(options.genre.take())?;
        let review = {
            let d = self.data()?;
            d.review
                .as_ref()
                .filter(|r| r.id == options.review_id)
                .cloned()
                .ok_or("Import review changed")?
        };
        // A run's import reads the files the run recorded in its working folder.
        let working = match review.from_run {
            Some(run) => Some(
                self.data()?
                    .working
                    .get(&run)
                    .cloned()
                    .ok_or("This run's output is no longer known; run it again")?,
            ),
            None => None,
        };
        imports::validate(self, &review, working.as_ref(), &options)?;
        let id = self.id();
        let job = Job {
            id,
            kind: "import".into(),
            label: format!("Import {} source(s)", review.sources.len()),
            state: "queued".into(),
            phase: "Queued; sources unchanged".into(),
            root_id: Some(options.root_id),
            origin: review.from_run.and_then(|run| {
                self.data()
                    .ok()?
                    .jobs
                    .iter()
                    .find(|j| j.id == run)?
                    .origin
                    .clone()
            }),
            ..Default::default()
        };
        let mut record = ImportRecord {
            job: job.clone(),
            review,
            options,
            working,
        };
        {
            let mut d = self.data()?;
            if d.queue.len() >= 32 || d.jobs.len() >= 100 {
                return Err("Activity queue is full; remove finished entries".into());
            }
            d.jobs.push(job);
            d.cancel.insert(id, Arc::new(AtomicBool::new(false)));
            d.review = None;
            if let Some(run) = record.review.from_run {
                if let Some(job) = d.jobs.iter_mut().find(|j| j.id == run) {
                    job.state = "importing".into();
                    job.phase = "Import review submitted; preserving command/import chain".into();
                }
            }
        }
        if let Err(error) = self.journal(&mut record) {
            let mut d = self.data()?;
            d.jobs.retain(|j| j.id != id);
            d.cancel.remove(&id);
            if d.review.is_none() {
                d.review = Some(record.review.clone());
            }
            return Err(error);
        }
        let mut d = self.data()?;
        if let Some(run) = record.review.from_run {
            // Once its output is imported, a rerun would import those tracks a second time.
            d.retries.remove(&run);
            if let Some(job) = d.jobs.iter_mut().find(|j| j.id == run) {
                job.retryable = false;
            }
            d.queue.push_front(Task::Import(Box::new(record)));
        } else {
            d.queue.push_back(Task::Import(Box::new(record)));
        }
        d.revision += 1;
        self.wake.notify_all();
        Ok(id)
    }
    pub fn retry(&self, id: u64) -> Result<Review> {
        let raw: String = self
            .lib
            .connect()?
            .query_row(
                "SELECT json FROM import_jobs WHERE id=?",
                [i64::try_from(id).map_err(err)?],
                |r| r.get(0),
            )
            .map_err(err)?;
        let r: ImportRecord = serde_json::from_str(&raw).map_err(err)?;
        if !["failed", "cancelled", "interrupted"].contains(&r.job.state.as_str())
            || !r.job.published.is_empty()
        {
            return Err("This job has published output or is active; inspect its recovery paths before another import".into());
        }
        if let Some(run) = r.review.from_run {
            // A run's import reads the files the run recorded, so the review comes back with that
            // list instead of whole folders: the working folder holds other things too.
            let working = r
                .working
                .filter(|w| {
                    r.review
                        .sources
                        .iter()
                        .all(|s| fs::within(&s.path, &w.folder))
                })
                .ok_or("This run's files are no longer known; import them from its working folder by hand")?;
            let mut d = self.data()?;
            if d.review.is_some() {
                return Err("Finish or dismiss the current import review first".into());
            }
            if d.chain.is_some() && d.chain != Some(run) {
                return Err("Finish the active program/import chain first".into());
            }
            let review = Review {
                id: self.id(),
                sources: r.review.sources,
                from_run: Some(run),
                working_folder: Some(working.folder.clone()),
            };
            d.working.insert(run, working);
            d.review = Some(review.clone());
            d.review_error = None;
            d.revision += 1;
            return Ok(review);
        }
        self.sources(
            r.review.sources.into_iter().map(|s| s.path).collect(),
            r.review.from_run,
        )
    }
    pub fn cancel(&self, id: u64) -> Result<()> {
        let d = self.data()?;
        d.cancel
            .get(&id)
            .ok_or("Job is not active")?
            .store(true, Ordering::Relaxed);
        self.wake.notify_all();
        Ok(())
    }
    pub fn remove(&self, id: u64) -> Result<()> {
        let mut d = self.data()?;
        let j = d.jobs.iter().find(|j| j.id == id).ok_or("Unknown job")?;
        if [
            "queued",
            "running",
            "awaitingReview",
            "importing",
            "removing",
        ]
        .contains(&j.state.as_str())
        {
            return Err("Active/importing entries cannot be removed".into());
        }
        d.jobs.retain(|j| j.id != id);
        d.logs.remove(&id);
        d.outputs.remove(&id);
        d.working.remove(&id);
        d.cancel.remove(&id);
        d.retries.remove(&id);
        d.revision += 1;
        self.lib
            .connect()?
            .execute(
                "DELETE FROM import_jobs WHERE id=?",
                [i64::try_from(id).map_err(err)?],
            )
            .map_err(err)?;
        Ok(())
    }
    pub fn log(&self, id: u64) -> Result<String> {
        Ok(self.data()?.logs.get(&id).cloned().unwrap_or_default())
    }
    pub fn clear_finished(&self) -> Result<usize> {
        // Clearing history never grants authority to delete published or recovery files.
        let mut d = self.data()?;
        let ids: Vec<_> = d
            .jobs
            .iter()
            .filter(|j| {
                ![
                    "queued",
                    "running",
                    "awaitingReview",
                    "importing",
                    "removing",
                ]
                .contains(&j.state.as_str())
            })
            .map(|j| j.id)
            .collect();
        let mut db = self.lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        for id in &ids {
            tx.execute("DELETE FROM import_jobs WHERE id=?", [*id as i64])
                .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        d.jobs.retain(|j| !ids.contains(&j.id));
        for id in &ids {
            d.logs.remove(id);
            d.outputs.remove(id);
            d.working.remove(id);
            d.cancel.remove(id);
            d.retries.remove(id);
        }
        d.revision += 1;
        Ok(ids.len())
    }
    fn worker(self: Arc<Self>) {
        loop {
            let task = {
                let Ok(mut d) = self.data() else { return };
                loop {
                    if self.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let allowed = d.queue.front().is_some_and(|task| {
                        d.chain.is_none()
                            || matches!(task,Task::Import(r) if r.review.from_run==d.chain)
                    });
                    if allowed {
                        break d.queue.pop_front();
                    }
                    let Ok((next, _)) = self
                        .wake
                        .wait_timeout(d, std::time::Duration::from_millis(250))
                    else {
                        return;
                    };
                    d = next;
                }
            };
            if let Some(task) = task {
                match task {
                    Task::Import(mut r) => {
                        let cancel = self
                            .data()
                            .ok()
                            .and_then(|d| d.cancel.get(&r.job.id).cloned())
                            .unwrap_or_default();
                        self.update(r.job.id, |j| {
                            j.state = "running".into();
                            j.phase = "Validating and staging".into();
                        });
                        let result = imports::execute(&self, &mut r, &cancel);
                        let imported = result.is_ok();
                        self.update(r.job.id, |j| match result {
                            Ok(()) => {
                                j.state = "complete".into();
                                j.phase = "Verified import complete".into();
                            }
                            Err(e) => {
                                j.state = if cancel.load(Ordering::Relaxed) {
                                    "cancelled"
                                } else {
                                    "failed"
                                }
                                .into();
                                j.error = Some(e.to_string());
                                j.phase = "Sources and recovery output retained".into();
                            }
                        });
                        if let Err(error) = self.journal(&mut r) {
                            self.update(r.job.id,|j|j.warnings.push(format!("Import outcome could not be checkpointed; inspect recovery paths on restart: {error}")));
                        }
                        if let Some(run) = r.review.from_run {
                            if let Ok(mut d) = self.data() {
                                d.chain = None;
                                if let Some(j) = d.jobs.iter_mut().find(|j| j.id == run) {
                                    j.state = "complete".into();
                                    j.phase=if imported{"Command/import chain complete"}else{"Import did not finish; the run's files stay in its working folder"}.into();
                                }
                            }
                            self.wake.notify_all();
                        }
                    }
                    Task::Run {
                        job,
                        program,
                        url,
                        cwd,
                        clear,
                    } => self.run_program(job, *program, url, cwd, clear),
                }
            }
        }
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(d) = self.data() {
            for cancel in d.cancel.values() {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        self.wake.notify_all();
    }
    pub fn dropped(&self, paths: Vec<PathBuf>) {
        if let Err(error) = self.sources(paths, None) {
            if let Ok(mut d) = self.data() {
                d.review_error = Some(error.to_string());
                d.revision += 1;
            }
        }
    }
}
