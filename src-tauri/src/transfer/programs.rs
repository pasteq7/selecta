use super::*;
use std::{
    io::Read,
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
};
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Program {
    pub id: u64,
    pub label: String,
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    #[serde(default)]
    pub command_line: String,
    pub working_directory: Option<PathBuf>,
    pub root_id: Option<i64>,
    pub auto_open: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramDraft {
    pub id: Option<u64>,
    pub label: String,
    pub executable_choice: Option<u64>,
    pub arguments: Vec<String>,
    pub directory_choice: Option<u64>,
    pub selected_root: bool,
    pub root_id: Option<i64>,
    pub auto_open: bool,
}
pub fn url(raw: &str) -> Result<String> {
    if raw.len() > 8192
        || raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "\\\"<>`".contains(c))
        || ["%00", "%0a", "%0d"]
            .iter()
            .any(|s| raw.to_lowercase().contains(s))
    {
        return Err("Use a plain HTTP/HTTPS URL without control characters or credentials".into());
    }
    let parsed = tauri::Url::parse(raw).map_err(err)?;
    if !["http", "https"].contains(&parsed.scheme())
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Only HTTP/HTTPS URLs without credentials are accepted".into());
    }
    Ok(raw.to_owned())
}
pub fn arguments(template: &[String], url: &str) -> Vec<String> {
    let mut used = false;
    let mut args = template
        .iter()
        .map(|s| {
            if s.contains("{url}") || s.contains("{amazonUrl}") {
                used = true;
            }
            s.replace("{url}", url).replace("{amazonUrl}", url)
        })
        .collect::<Vec<_>>();
    if !used {
        args.insert(0, url.to_owned());
    }
    args
}
pub(super) fn executable(path: &Path) -> Result<PathBuf> {
    let p = fs::canonical(path)?;
    if !p.is_file() || !p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
        return Err("Choose a Windows .exe program".into());
    }
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "wscript.exe",
        "cscript.exe",
        "mshta.exe",
    ]
    .contains(&name.as_str())
    {
        return Err("Configure the actual executable, not a shell or script host".into());
    }
    Ok(p)
}
struct JobHandle(HANDLE);
unsafe impl Send for JobHandle {}
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
// The child starts suspended, enters the kill-on-close job, then its initial thread resumes.
fn contain(child: &mut std::process::Child) -> Result<JobHandle> {
    let job = JobHandle(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
    if job.0.is_null() {
        return Err(err(std::io::Error::last_os_error()));
    }
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as _,
            std::mem::size_of_val(&limits) as u32,
        )
    } == 0
        || unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0
    {
        return Err(err(std::io::Error::last_os_error()));
    }
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return Err(err(std::io::Error::last_os_error()));
    }
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of_val(&entry) as u32;
    let mut ok = unsafe { Thread32First(snap, &mut entry) };
    let mut resumed = false;
    while ok != 0 {
        if entry.th32OwnerProcessID == child.id() {
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if !thread.is_null() {
                resumed = unsafe { ResumeThread(thread) } != u32::MAX;
                unsafe {
                    CloseHandle(thread);
                }
                break;
            }
        }
        ok = unsafe { Thread32Next(snap, &mut entry) };
    }
    unsafe {
        CloseHandle(snap);
    }
    if !resumed {
        return Err("Could not safely resume contained process".into());
    }
    Ok(job)
}
#[derive(Default)]
pub(super) struct Clean {
    state: u8,
}
impl Clean {
    pub(super) fn text(&mut self, bytes: &[u8]) -> String {
        let mut out = String::new();
        for ch in String::from_utf8_lossy(bytes).chars() {
            match self.state {
                0 => {
                    if ch == '\u{1b}' {
                        self.state = 1;
                    } else if ch == '\n' || ch == '\t' || !ch.is_control() {
                        out.push(ch);
                    }
                }
                1 => {
                    self.state = if ch == '[' {
                        2
                    } else if ch == ']' {
                        3
                    } else {
                        0
                    };
                }
                2 => {
                    if ('@'..='~').contains(&ch) {
                        self.state = 0;
                    }
                }
                3 => {
                    if ch == '\u{7}' {
                        self.state = 0;
                    } else if ch == '\u{1b}' {
                        self.state = 4;
                    }
                }
                _ => self.state = if ch == '\\' { 0 } else { 3 },
            }
        }
        out
    }
}
impl Service {
    pub fn choice(&self, path: PathBuf, kind: &str) -> Result<(u64, String)> {
        let p = if kind == "executable" {
            executable(&path)?
        } else {
            let p = fs::canonical(&path)?;
            if !p.is_dir() || p.parent().is_none() || p.components().count() < 3 {
                return Err("Choose a working folder, not a drive".into());
            }
            p
        };
        let id = self.id();
        let label = library::display_path(&p);
        let mut d = self.data()?;
        if d.choices.len() >= 64 {
            d.choices.clear();
        }
        d.choices.insert(id, p);
        Ok((id, label))
    }
    pub fn save_program(&self, draft: ProgramDraft) -> Result<Program> {
        if draft.label.trim().is_empty()
            || draft.label.len() > 128
            || draft.label.chars().any(char::is_control)
            || draft.arguments.len() > 128
            || draft
                .arguments
                .iter()
                .any(|s| s.len() > 8192 || s.contains('\0'))
        {
            return Err("Program configuration exceeds bounds".into());
        }
        let mut d = self.data()?;
        let old = draft
            .id
            .and_then(|id| d.programs.iter().find(|p| p.id == id))
            .cloned();
        let exe = draft
            .executable_choice
            .and_then(|id| d.choices.get(&id).cloned())
            .or_else(|| old.as_ref().map(|p| p.executable.clone()))
            .ok_or("Choose an executable with the native picker")?;
        let working_directory = if draft.selected_root {
            None
        } else {
            Some(
                draft
                    .directory_choice
                    .and_then(|id| d.choices.get(&id).cloned())
                    .or_else(|| old.as_ref().and_then(|p| p.working_directory.clone()))
                    .ok_or("Choose a custom working folder")?,
            )
        };
        if d.programs.len() >= 32 && old.is_none() {
            return Err("At most 32 programs are supported".into());
        }
        let command_line =
            std::iter::once(super::command_line::quote(&library::display_path(&exe)))
                .chain(
                    draft
                        .arguments
                        .iter()
                        .map(|v| super::command_line::quote(v)),
                )
                .collect::<Vec<_>>()
                .join(" ");
        let program = Program {
            id: old.map_or_else(|| self.id(), |p| p.id),
            label: draft.label.trim().into(),
            executable: executable(&exe)?,
            arguments: draft.arguments,
            command_line,
            working_directory,
            root_id: draft.root_id,
            auto_open: draft.auto_open,
        };
        self.lib.connect()?.execute("INSERT INTO external_programs VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET json=excluded.json",rusqlite::params![program.id as i64,serde_json::to_string(&program).map_err(err)?]).map_err(err)?;
        d.programs.retain(|p| p.id != program.id);
        d.programs.push(program.clone());
        d.revision += 1;
        Ok(program)
    }
    pub fn delete_program(&self, id: u64) -> Result<()> {
        let mut d = self.data()?;
        d.programs.retain(|p| p.id != id);
        self.lib
            .connect()?
            .execute(
                "DELETE FROM external_programs WHERE id=?",
                [i64::try_from(id).map_err(err)?],
            )
            .map_err(err)?;
        d.revision += 1;
        Ok(())
    }
    pub fn enqueue_run(&self, program_id: u64, raw: String, root_id: Option<i64>) -> Result<u64> {
        self.enqueue_context_run(program_id, raw, root_id, None)
    }
    pub fn enqueue_context_run(
        &self,
        program_id: u64,
        raw: String,
        root_id: Option<i64>,
        origin: Option<RunOrigin>,
    ) -> Result<u64> {
        let url = url(&raw)?;
        let program = self
            .data()?
            .programs
            .iter()
            .find(|p| p.id == program_id)
            .cloned()
            .ok_or("Choose a saved program")?;
        executable(&program.executable)?;
        // Discovery's root is an import destination, not an instruction to
        // override a program's explicitly configured working root.
        let working_root = if origin.is_some() {
            program.root_id.or(root_id)
        } else {
            root_id.or(program.root_id)
        };
        let cwd = if let Some(path) = &program.working_directory {
            fs::canonical(path)?
        } else if let Some(id) = working_root {
            self.root(id)?
        } else {
            let roots = self.lib.roots()?;
            if roots.len() != 1 {
                return Err(
                    "Select a working root explicitly; the root choice is ambiguous".into(),
                );
            }
            self.root(roots[0].id)?
        };
        if !cwd.is_dir() {
            return Err("Working directory is unavailable".into());
        }
        if fs::within(&cwd, &self.lib.profile)
            && !fs::within(&cwd, &self.lib.profile.join("generated"))
        {
            return Err("Program working directories cannot expose application data".into());
        }
        let id = self.id();
        let job = Job {
            id,
            kind: "program".into(),
            label: program.label.clone(),
            state: "queued".into(),
            phase: "Queued for direct execution".into(),
            auto_open: program.auto_open,
            root_id,
            url: Some(url.clone()),
            artist: origin.as_ref().map(|o| o.artist.clone()),
            album: origin.as_ref().map(|o| o.release.clone()),
            origin,
            ..Default::default()
        };
        let mut d = self.data()?;
        if d.queue.len() >= 32 || d.jobs.len() >= 100 {
            return Err("Activity queue is full".into());
        }
        d.jobs.push(job);
        d.cancel.insert(id, Arc::new(AtomicBool::new(false)));
        d.queue.push_back(Task::Run {
            job: id,
            program: Box::new(program),
            url,
            cwd,
            clear: None,
        });
        d.revision += 1;
        self.wake.notify_all();
        Ok(id)
    }
    fn append(&self, id: u64, text: &str) {
        if let Ok(mut d) = self.data() {
            let log = d.logs.entry(id).or_default();
            log.push_str(text);
            if log.len() > 32768 {
                let mut at = log.len() - 32768;
                while !log.is_char_boundary(at) {
                    at += 1;
                }
                log.drain(..at);
            }
            d.revision += 1;
        }
    }
    fn reader(
        self: &Arc<Self>,
        id: u64,
        mut pipe: impl Read + Send + 'static,
        prefix: &'static str,
    ) -> std::thread::JoinHandle<()> {
        let s = self.clone();
        std::thread::spawn(move || {
            let mut clean = Clean::default();
            let mut b = [0; 4096];
            loop {
                match pipe.read(&mut b) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = clean.text(&b[..n]);
                        if !text.is_empty() {
                            s.append(id, &format!("{prefix}{text}"));
                        }
                    }
                }
            }
        })
    }
    pub(super) fn run_program(
        self: &Arc<Self>,
        id: u64,
        program: Program,
        url: String,
        cwd: PathBuf,
        clear: Option<Vec<fs::Entry>>,
    ) {
        let cancel = self
            .data()
            .ok()
            .and_then(|d| d.cancel.get(&id).cloned())
            .unwrap_or_default();
        self.update(id, |j| {
            j.state = "running".into();
            j.started_at = Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
            );
            j.phase = "Snapshotting existing output".into();
            j.stage = Some(cwd.clone());
        });
        let result = (|| -> Result<(i32, Vec<Source>, Option<Working>)> {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled before execution".into());
            }
            let cwd = fs::canonical(&cwd)?;
            let _cwd = fs::pin_dirs(&cwd)?;
            if let Some(clear) = clear {
                self.update(id, |j| {
                    j.phase = "Clearing what earlier attempts left".into()
                });
                let (deleted, kept) = fs::clear_created(&cwd, &clear, &cancel)?;
                self.append(
                    id,
                    &format!(
                        "Cleared {deleted} item(s) earlier attempts left in the working folder\n"
                    ),
                );
                if kept > 0 {
                    let note = format!(
                        "Start fresh kept {kept} item(s) that changed or could not be deleted; they stay in {} and are not part of this run",
                        library::display_path(&cwd)
                    );
                    self.append(id, &format!("{note}\n"));
                    self.update(id, |j| j.warnings.push(note));
                }
                // Starting over: what is in the folder now, kept items included, is the new
                // baseline, so only what this attempt writes counts as its output.
                self.update(id, |j| j.phase = "Snapshotting existing output".into());
                let fresh = fs::snapshot(&cwd, &cancel)?;
                if let Some(retry) = self.data()?.retries.get_mut(&id) {
                    retry.baseline = fresh;
                }
                if let Ok(mut watchers) = self.watchers.lock() {
                    watchers.remove(&id);
                }
            }
            // A retry keeps the first attempt's baseline, so files the program
            // started before it was stopped still count as new output.
            let prior = self.data()?.retries.get(&id).cloned();
            let attempt = prior.as_ref().map_or(0, |r| r.attempt);
            let before = match prior {
                Some(r) => r.baseline,
                None => {
                    let before = fs::snapshot(&cwd, &cancel)?;
                    self.data()?.retries.insert(
                        id,
                        RetrySpec {
                            program: program.clone(),
                            url: url.clone(),
                            cwd: cwd.clone(),
                            baseline: before.clone(),
                            attempt: 0,
                            plan: None,
                        },
                    );
                    before
                }
            };
            let exe = executable(&program.executable)?;
            let _parent = fs::pin_dirs(exe.parent().ok_or("Missing executable parent")?)?;
            let _exe = fs::read(&exe)?;
            let mut child = Command::new(&exe)
                .args(arguments(&program.arguments, &url))
                .current_dir(&cwd)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
                .spawn()
                .map_err(err)?;
            let job = match contain(&mut child) {
                Ok(j) => j,
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
            };
            self.update(id, |j| j.phase = format!("Running PID {}", child.id()));
            let stdout = self.reader(id, child.stdout.take().ok_or("Missing stdout")?, "");
            let stderr = self.reader(
                id,
                child.stderr.take().ok_or("Missing stderr")?,
                "[stderr] ",
            );
            let began = Instant::now();
            let exit = loop {
                if cancel.load(Ordering::Relaxed)
                    || self.stop.load(Ordering::Relaxed)
                    || began.elapsed() > Duration::from_secs(86400)
                {
                    unsafe {
                        TerminateJobObject(job.0, 1);
                    }
                    break child.wait().map_err(err)?;
                }
                if let Some(exit) = child.try_wait().map_err(err)? {
                    break exit;
                }
                std::thread::sleep(Duration::from_millis(40));
            };
            drop(job);
            let _ = stdout.join();
            let _ = stderr.join();
            let code = exit.code().unwrap_or(-1);
            self.update(id, |j| j.exit_code = Some(code));
            if cancel.load(Ordering::Relaxed) {
                return Err(
                    "Stopped; process tree terminated, outputs left in working directory".into(),
                );
            }
            // Programs often crash after finishing their work, so a bad exit
            // code does not discard output; it is held for manual review below.
            self.update(id, |j| {
                j.phase = "Detecting only newly created output".into()
            });
            let new = created(&before, fs::snapshot(&cwd, &cancel)?);
            let files = new
                .iter()
                .filter(|e| !e.directory)
                .cloned()
                .collect::<Vec<_>>();
            let music = files.iter().any(|e| {
                let p = Path::new(&e.relative);
                p.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("zip")
                        || library::scan::FORMATS
                            .contains(&ext.to_string_lossy().to_ascii_lowercase().as_str())
                })
            });
            if !music {
                if !exit.success() {
                    return Err(format!("Program exited {code}; no new importable output").into());
                }
                return Ok((code, vec![], None));
            }
            let scratch = self.lib.profile.join("program-output");
            crate::profile::reject_reparse(&scratch)?;
            std::fs::create_dir_all(&scratch).map_err(err)?;
            let scratch = scratch.join(if attempt == 0 {
                id.to_string()
            } else {
                format!("{id}-retry{attempt}")
            });
            std::fs::create_dir(&scratch).map_err(err)?;
            self.update(id, |j| j.stage = Some(scratch.clone()));
            let dest = scratch.join("Program output");
            // Include needed parent directories even when they predate this run; never include old files.
            let mut selected = new;
            if selected.len() > fs::MAX_FILES {
                return Err(
                    "New output exceeds 10,000 import entries; working output retained".into(),
                );
            }
            let mut total = 0u64;
            for entry in selected.iter_mut().filter(|e| !e.directory) {
                total = total
                    .checked_add(entry.bytes)
                    .ok_or("Output size overflow")?;
                if total > fs::MAX_BYTES {
                    return Err("New output exceeds 20 GiB; working output retained".into());
                }
                let path = cwd.join(fs::relative(&entry.relative)?);
                let _parent = fs::pin_dirs(path.parent().ok_or("Missing output parent")?)?;
                entry.sha256 = fs::digest_checked(&mut fs::read(&path)?, Some(&cancel))?;
            }
            // Everything selected so far is new in the working folder; parents added below may predate the run.
            let working = Working {
                folder: cwd.clone(),
                files: selected.iter().filter(|e| !e.directory).cloned().collect(),
                dirs: selected
                    .iter()
                    .filter(|e| e.directory)
                    .map(|e| e.relative.clone())
                    .collect(),
            };
            let mut dir_names = selected
                .iter()
                .filter(|e| e.directory)
                .map(|e| e.relative.clone())
                .collect::<std::collections::HashSet<_>>();
            for file in &files {
                let mut parent = Path::new(&file.relative).parent();
                while let Some(p) = parent {
                    if p.as_os_str().is_empty() {
                        break;
                    }
                    let rel = p.to_string_lossy().replace('\\', "/");
                    dir_names.insert(rel);
                    parent = p.parent();
                }
            }
            for name in dir_names {
                if !selected.iter().any(|e| e.relative == name) {
                    selected.push(fs::Entry {
                        relative: name,
                        directory: true,
                        bytes: 0,
                        sha256: String::new(),
                        identity: String::new(),
                    });
                }
            }
            selected.sort_by(|a, b| a.relative.cmp(&b.relative));
            fs::copy_tree(&cwd, &dest, &selected, &cancel)?;
            let mut sources = vec![];
            let mut non_zip = false;
            for e in &selected {
                if !e.directory {
                    let p = Path::new(&e.relative);
                    if p.extension().is_some_and(|s| s.eq_ignore_ascii_case("zip")) {
                        sources.push(Source {
                            path: dest.join(p),
                            label: p
                                .file_stem()
                                .ok_or("ZIP has no name")?
                                .to_string_lossy()
                                .into_owned(),
                            zip: true,
                        });
                    } else if library::scan::FORMATS.contains(
                        &p.extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .as_str(),
                    ) {
                        non_zip = true;
                    }
                }
            }
            if non_zip
                || files.iter().any(|e| {
                    !Path::new(&e.relative)
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
                })
            {
                sources.clear();
                sources.push(Source {
                    path: dest,
                    label: format!("Program output {id}"),
                    zip: false,
                });
            }
            if sources.len() > 32 {
                return Err(
                    "More than 32 output ZIPs; scratch output retained for manual review".into(),
                );
            }
            Ok((code, sources, Some(working)))
        })();
        match result {
            Ok((code, sources, working)) => {
                let count = sources.len();
                let crashed = code != 0;
                // The first attempt's baseline stays, so a finished run can be retried to
                // fetch what the program missed; importing its output ends that.
                let retryable = self
                    .data()
                    .map(|d| d.retries.contains_key(&id))
                    .unwrap_or(false);
                if let Ok(mut d) = self.data() {
                    if count > 0 {
                        d.chain = Some(id);
                        d.outputs.insert(id, sources);
                        if let Some(working) = working {
                            d.working.insert(id, working);
                        }
                    }
                }
                self.update(id, |j| {
                    j.retryable = retryable;
                    j.output_count = count;
                    j.state = if count > 0 {
                        "awaitingReview"
                    } else {
                        "complete"
                    }
                    .into();
                    j.phase = if count > 0 && crashed {
                        format!(
                            "Program exited {code} (it may have crashed) but left new output; check the log, then Send to Import or dismiss"
                        )
                    } else if count > 0 {
                        "New output held safely; Send to Import or dismiss to continue the queue"
                            .into()
                    } else {
                        "Complete; no new importable output".into()
                    };
                });
                if count > 0 && program.auto_open && !crashed {
                    let _ = self.handoff(id);
                }
            }
            Err(e) => {
                let retryable = self
                    .data()
                    .map(|d| d.retries.contains_key(&id))
                    .unwrap_or(false);
                self.update(id, |j| {
                    j.retryable = retryable;
                    j.state = if cancel.load(Ordering::Relaxed) {
                        "cancelled"
                    } else {
                        "failed"
                    }
                    .into();
                    j.error = Some(e.to_string());
                    j.phase = if retryable {
                        "No import handoff; Retry runs it again in the same folder"
                    } else {
                        "No import handoff"
                    }
                    .into();
                })
            }
        }
    }
    pub fn is_program(&self, id: u64) -> Result<bool> {
        Ok(self
            .data()?
            .jobs
            .iter()
            .any(|j| j.id == id && j.kind == "program"))
    }
    /// Re-queues a finished, stopped or failed program run under the same entry and log. Its
    /// output is collected again from the first attempt's baseline, so files from every attempt
    /// import together; output held for review is dropped in favour of the new attempt's.
    pub fn retry_run(&self, id: u64) -> Result<()> {
        self.requeue(id, false)
    }
    /// Lists what Start fresh would delete: everything the run's attempts added to its working
    /// folder since the first one began. Only what this lists may be deleted when it is confirmed.
    pub fn fresh_plan(&self, id: u64) -> Result<FreshPlan> {
        let (cwd, baseline) = {
            let d = self.data()?;
            stopped_run(&d, id)?;
            let retry = d.retries.get(&id).ok_or("This run cannot start fresh")?;
            (retry.cwd.clone(), retry.baseline.clone())
        };
        let entries = created(&baseline, fs::snapshot(&cwd, &AtomicBool::new(false))?);
        let mut files = entries.iter().filter(|e| !e.directory).collect::<Vec<_>>();
        files.sort_by(|a, b| a.relative.cmp(&b.relative));
        let new_dirs = entries
            .iter()
            .filter(|e| e.directory)
            .map(|e| e.relative.to_lowercase())
            .collect::<std::collections::HashSet<_>>();
        // Show each new folder once, not every file or folder inside it.
        let tops = entries
            .iter()
            .filter(|e| {
                e.relative
                    .rsplit_once('/')
                    .is_none_or(|(parent, _)| !new_dirs.contains(&parent.to_lowercase()))
            })
            .collect::<Vec<_>>();
        let plan = FreshPlan {
            folder: library::display_path(&cwd),
            files: files.len(),
            folders: new_dirs.len(),
            bytes: files.iter().map(|e| e.bytes).sum(),
            paths: tops
                .iter()
                .take(FreshPlan::SHOWN)
                .map(|e| {
                    if e.directory {
                        format!("{}/", e.relative)
                    } else {
                        e.relative.clone()
                    }
                })
                .collect(),
            more: tops.len().saturating_sub(FreshPlan::SHOWN),
        };
        let mut d = self.data()?;
        stopped_run(&d, id)?;
        d.retries
            .get_mut(&id)
            .ok_or("This run cannot start fresh")?
            .plan = Some(entries);
        Ok(plan)
    }
    /// Deletes what `fresh_plan` last listed, as far as it is unchanged, then runs the program
    /// again with a new baseline, so nothing from the earlier attempts is resumed or imported.
    pub fn start_fresh(&self, id: u64) -> Result<()> {
        self.requeue(id, true)
    }
    fn requeue(&self, id: u64, fresh: bool) -> Result<()> {
        let mut d = self.data()?;
        stopped_run(&d, id)?;
        if d.queue.len() >= 32 {
            return Err("Activity queue is full".into());
        }
        let saved = d
            .retries
            .get(&id)
            .ok_or("This run cannot be retried")?
            .program
            .id;
        // A program edited since the run began, say with a fixed command line, applies from now.
        let current = d.programs.iter().find(|p| p.id == saved).cloned();
        let retry = d.retries.get_mut(&id).ok_or("This run cannot be retried")?;
        let plan = retry.plan.take();
        let clear = if fresh {
            Some(plan.ok_or("Review what Start fresh deletes first")?)
        } else {
            None
        };
        let updated = current.as_ref().is_some_and(|p| {
            p.executable != retry.program.executable || p.arguments != retry.program.arguments
        });
        if let Some(program) = current {
            retry.program = program;
        }
        retry.attempt += 1;
        let (attempt, task) = (
            retry.attempt,
            Task::Run {
                job: id,
                program: Box::new(retry.program.clone()),
                url: retry.url.clone(),
                cwd: retry.cwd.clone(),
                clear,
            },
        );
        if d.chain == Some(id) {
            d.chain = None;
        }
        if d.review.as_ref().is_some_and(|r| r.from_run == Some(id)) {
            d.review = None;
        }
        d.outputs.remove(&id);
        d.working.remove(&id);
        d.cancel.insert(id, Arc::new(AtomicBool::new(false)));
        if let Some(j) = d.jobs.iter_mut().find(|j| j.id == id) {
            j.state = "queued".into();
            j.phase = if fresh {
                "Queued to start fresh"
            } else {
                "Queued to retry"
            }
            .into();
            j.error = None;
            j.exit_code = None;
            j.output_count = 0;
            j.retryable = false;
        }
        d.queue.push_back(task);
        d.revision += 1;
        drop(d);
        let heading = if fresh { "Fresh start" } else { "Retry" };
        let note = if updated {
            "Using the program's updated command line\n"
        } else {
            ""
        };
        self.append(id, &format!("\n--- {heading} {attempt} ---\n{note}"));
        self.wake.notify_all();
        Ok(())
    }
    pub fn handoff(&self, id: u64) -> Result<Review> {
        let sources = self
            .data()?
            .outputs
            .get(&id)
            .cloned()
            .ok_or("No successful output for this run")?;
        let mut d = self.data()?;
        if d.chain != Some(id) {
            return Err("This command/import chain is no longer active".into());
        }
        if d.review.is_some() {
            return Err("An import review is already open".into());
        }
        let review = Review {
            id: self.id(),
            sources,
            from_run: Some(id),
            working_folder: d.working.get(&id).map(|w| w.folder.clone()),
        };
        d.review = Some(review.clone());
        d.revision += 1;
        Ok(review)
    }
    pub fn skip_handoff(&self, id: u64) -> Result<()> {
        let mut d = self.data()?;
        if d.chain != Some(id) {
            return Err("No matching handoff".into());
        }
        d.chain = None;
        if d.review.as_ref().is_some_and(|r| r.from_run == Some(id)) {
            d.review = None;
        }
        if let Some(j) = d.jobs.iter_mut().find(|j| j.id == id) {
            j.state = "complete".into();
            j.phase = "Output retained; handoff dismissed".into();
        }
        d.revision += 1;
        self.wake.notify_all();
        Ok(())
    }
}
/// What Start fresh will delete from a run's working folder, for the person to confirm.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreshPlan {
    pub folder: String,
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    /// New folders (ending in `/`) and loose new files, at most `SHOWN` of them.
    pub paths: Vec<String>,
    /// How many more of those there are than `paths` shows.
    pub more: usize,
}
impl FreshPlan {
    const SHOWN: usize = 50;
}
/// Only a program run that is not queued, running or being imported can run again.
fn stopped_run(d: &Data, id: u64) -> Result<()> {
    let job = d.jobs.iter().find(|j| j.id == id).ok_or("Unknown job")?;
    if job.kind != "program"
        || !["failed", "cancelled", "complete", "awaitingReview"].contains(&job.state.as_str())
    {
        return Err("Only a finished, stopped or failed program run can run again".into());
    }
    Ok(())
}
/// What a run added to its working folder since `before` was taken: new paths, leaving out files
/// that are only an older file moved or renamed.
fn created(before: &[fs::Entry], after: Vec<fs::Entry>) -> Vec<fs::Entry> {
    let paths = before
        .iter()
        .map(|e| e.relative.to_lowercase())
        .collect::<std::collections::HashSet<_>>();
    let identities = before
        .iter()
        .filter(|e| !e.directory)
        .map(|e| e.identity.clone())
        .collect::<std::collections::HashSet<_>>();
    after
        .into_iter()
        .filter(|e| {
            !paths.contains(&e.relative.to_lowercase())
                && (e.directory || !identities.contains(&e.identity))
        })
        .collect()
}
