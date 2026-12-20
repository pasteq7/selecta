//! One Rust-owned mpv process; private inherited duplex IPC, no renderer paths/commands.
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::*,
    System::{JobObjects::*, Pipes::*},
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn media_path_key(path: &str) -> String {
    let slashes = path.replace('\\', "/");
    if let Some(unc) = slashes.strip_prefix("//?/UNC/") {
        format!("//{unc}").to_lowercase()
    } else {
        slashes
            .strip_prefix("//?/")
            .unwrap_or(&slashes)
            .to_lowercase()
    }
}
struct Job(HANDLE);
unsafe impl Send for Job {}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Player {
    child: Child,
    pipe: File,
    pending: Vec<u8>,
    seq: u64,
    loaded: u64,
    equalizer: Option<(crate::equalizer::Settings, f64)>,
    /// Part of the loaded file being played. mpv keeps counting from the start of the file, so
    /// positions and the duration are translated here and the session only sees track time.
    segment: Option<Segment>,
    /// Segment of the entry queued after this one (outer `Some` = something is queued).
    next_segment: Option<Option<Segment>>,
    // Last values sent to mpv. Re-sending an unchanged output or filter property can restart the
    // WASAPI stream, which glitches system audio, so unchanged values are skipped.
    applied_volume: Option<f64>,
    applied_gain: Option<String>,
    applied_device: Option<(String, bool)>,
    applied_rate: Option<u32>,
    /// Output buffer in milliseconds (mpv starts with 500).
    applied_buffer: u32,
    /// bs2b profile in the filter chain (only while the source is stereo).
    applied_crossfeed: Option<&'static str>,
    _job: Job,
}
/// (start, length) in seconds of the part of a file a CUE track plays.
pub type Segment = (f64, f64);

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub running: bool,
    pub pid: Option<u32>,
    pub paused: bool,
    pub position: f64,
    pub duration: f64,
    pub output: String,
    pub audio_params: Value,
    pub source_params: Value,
    /// mpv's decoder description for the playing file (e.g. "FLAC (Free Lossless Audio Codec)").
    pub codec: String,
    pub device: String,
    pub exclusive_requested: bool,
}

/// Runs mpv once in the background soon after launch, so the first Play does not pay for
/// loading and virus-scanning the large binary (seconds on a cold start); later starts reuse
/// the cached file and scan verdict. Failures are ignored: Play still starts mpv itself.
pub fn prewarm(binary: &Path) {
    let binary = binary.to_owned();
    let _ = std::thread::Builder::new()
        .name("mpv-prewarm".into())
        .spawn(move || {
            // Let the window and first library page load first.
            std::thread::sleep(Duration::from_secs(2));
            let _ = Command::new(&binary)
                .args(["--no-config", "--version"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
                .creation_flags(0x08000000 | 0x00004000)
                .status();
        });
}

impl Player {
    pub fn start(binary: &Path, wav: &Path) -> Result<Self, String> {
        Self::start_with_output(binary, wav, &[])
    }
    #[cfg(test)]
    pub fn start_pcm(binary: &Path, wav: &Path, output: &Path) -> Result<Self, String> {
        Self::start_with_output(
            binary,
            wav,
            &[
                "--ao=pcm".into(),
                format!("--ao-pcm-file={}", output.display()),
                "--audio-format=s16".into(),
            ],
        )
    }
    fn start_with_output(
        binary: &Path,
        wav: &Path,
        output_args: &[String],
    ) -> Result<Self, String> {
        // Owner-only DACL, reject remote clients, first-instance name; server is never public IPC.
        let name = wide(&format!(
            "\\\\.\\pipe\\selecta-{}-{}",
            std::process::id(),
            SystemTimeSeed::next()
        ));
        let mut sd = std::ptr::null_mut();
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide("D:P(A;;GA;;;OW)").as_ptr(),
                1,
                &mut sd,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 1,
        };
        let server = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                65536,
                65536,
                0,
                &sa,
            )
        };
        unsafe {
            LocalFree(sd);
        }
        if server == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let server = unsafe { File::from_raw_handle(server) };
        let client = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if client == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let pipe = unsafe { File::from_raw_handle(client) };
        // Connecting after CreateFile succeeds synchronously with ERROR_PIPE_CONNECTED.
        let connected = unsafe { ConnectNamedPipe(server.as_raw_handle(), std::ptr::null_mut()) };
        if connected == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let job = Job(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
        if job.0.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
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
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut child = Command::new(binary)
            .args([
                "--no-config",
                "--load-scripts=no",
                "--idle=yes",
                "--keep-open=yes",
                "--keep-open-pause=no",
                "--no-terminal",
                "--input-terminal=no",
                "--input-default-bindings=no",
                "--input-vo-keyboard=no",
                "--video=no",
                "--ao=wasapi",
                "--audio-exclusive=no",
                "--audio-buffer=0.5",
                // Shared mode keeps the output open across tracks (mpv converts each to it);
                // reopening WASAPI on a rate change crackles system audio, notably on
                // Bluetooth. Exclusive mode switches to weak so the device follows the source.
                "--gapless-audio=yes",
                "--prefetch-playlist=yes",
                "--access-references=no",
                "--ytdl=no",
                "--demuxer-lavf-o=protocol_whitelist=file",
                "--volume=35",
                "--pause=yes",
                "--input-ipc-client=fd://0",
                // Selecta registers the window with Windows media controls itself; mpv's own
                // registration would add a second flyout entry that media keys can reach.
                "--media-controls=no",
            ])
            .args(output_args)
            .stdin(Stdio::from(server))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0 {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cannot contain mpv in app-owned Windows job".into());
        }
        let mut result = Self {
            child,
            pipe,
            pending: Vec::new(),
            seq: 0,
            loaded: 0,
            equalizer: None,
            segment: None,
            next_segment: None,
            applied_volume: None,
            applied_rate: None,
            applied_buffer: 500,
            applied_crossfeed: None,
            applied_gain: None,
            applied_device: None,
            _job: job,
        };
        result.load(wav)?;
        Ok(result)
    }
    fn request(&mut self, command: Value) -> Result<Value, String> {
        self.seq += 1;
        let id = self.seq;
        writeln!(self.pipe, "{}", json!({"command":command,"request_id":id}))
            .map_err(|e| e.to_string())?;
        let sent = Instant::now();
        let until = sent + Duration::from_secs(3);
        loop {
            while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                let line: Vec<_> = self.pending.drain(..=end).collect();
                let value: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
                if value["event"] == "file-loaded" {
                    self.loaded += 1;
                }
                if value["request_id"].as_u64() == Some(id) {
                    if value["error"] != "success" {
                        let property =
                            if matches!(command[0].as_str(), Some("get_property" | "set_property"))
                            {
                                command[1].as_str().unwrap_or("")
                            } else {
                                ""
                            };
                        return Err(format!(
                            "mpv {} {property}: {}",
                            command[0].as_str().unwrap_or("request"),
                            value["error"]
                        ));
                    }
                    return Ok(value["data"].clone());
                }
            }
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("mpv exited".into());
            }
            if Instant::now() > until {
                return Err("mpv IPC timed out".into());
            }
            let mut available = 0;
            if unsafe {
                PeekNamedPipe(
                    self.pipe.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if available > 0 {
                let mut buf = [0u8; 4096];
                let max = (available as usize).min(buf.len());
                let read = self.pipe.read(&mut buf[..max]).map_err(|e| e.to_string())?;
                if read == 0 {
                    return Err("mpv IPC closed".into());
                }
                self.pending.extend_from_slice(&buf[..read]);
                if self.pending.len() > 65536 {
                    return Err("mpv IPC response exceeded bound".into());
                }
            } else {
                // mpv usually answers in well under a millisecond, so look again almost at once and
                // back off only for a slow reply (a file opening). A fixed 5 ms wait made every
                // request cost 5 ms: a status read (ten requests) took 50, a fade's steps ran long.
                let waited = sent.elapsed();
                if waited < Duration::from_millis(2) {
                    std::thread::yield_now();
                } else if waited < Duration::from_millis(50) {
                    std::thread::sleep(Duration::from_millis(1));
                } else {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
    pub fn get(&mut self, prop: &str) -> Result<Value, String> {
        self.request(json!(["get_property", prop]))
    }
    pub fn volume(&mut self, volume: f64) -> Result<(), String> {
        if !volume.is_finite() || !(0.0..=100.0).contains(&volume) {
            return Err("Volume must be 0–100".into());
        }
        if self.applied_volume == Some(volume) {
            return Ok(());
        }
        self.request(json!(["set_property", "volume", volume]))?;
        self.applied_volume = Some(volume);
        Ok(())
    }
    /// The volume last sent to mpv, if any.
    pub fn applied_volume(&self) -> Option<f64> {
        self.applied_volume
    }
    /// Steps the live volume from `from` to `to` over about `ms` (blocking), in steps small
    /// enough not to click.
    pub fn ramp(&mut self, from: f64, to: f64, ms: u64) -> Result<(), String> {
        self.ramp_steps(from, to, ms, 16)
    }
    /// Like `ramp` with a chosen step count; fewer steps keep short fades quick.
    /// Steps keep to the clock, so the time each request takes does not lengthen the ramp.
    pub fn ramp_steps(&mut self, from: f64, to: f64, ms: u64, steps: u64) -> Result<(), String> {
        let began = Instant::now();
        for i in 1..=steps {
            let v = (from + (to - from) * i as f64 / steps as f64).clamp(0., 100.);
            self.request(json!(["set_property", "volume", v]))?;
            if i < steps {
                let due = began + Duration::from_millis(ms * i / steps);
                if let Some(left) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(left);
                }
            }
        }
        self.applied_volume = Some(to.clamp(0., 100.));
        Ok(())
    }
    /// True while a loaded track is actually producing sound.
    pub fn audible(&mut self) -> bool {
        self.get("pause").ok().and_then(|v| v.as_bool()) == Some(false)
            && self.get("eof-reached").ok().and_then(|v| v.as_bool()) != Some(true)
    }
    /// ReplayGain mode for tagged files with its preamp (dB) and clipping prevention, which
    /// lowers the gain so the tag's peak stays at full scale. Measured gains come separately
    /// (`fallback_gain`), already including both.
    pub fn replay_gain(&mut self, mode: &str, preamp: f64, clip: bool) -> Result<(), String> {
        if !["no", "track", "album"].contains(&mode) {
            return Err("Unknown ReplayGain mode".into());
        }
        let preamp = if preamp.is_finite() {
            preamp.clamp(-15., 15.)
        } else {
            0.
        };
        let key = format!("{mode}:{preamp:.1}:{clip}");
        if self.applied_gain.as_deref() == Some(key.as_str()) {
            return Ok(());
        }
        self.request(json!(["set_property", "replaygain-preamp", preamp]))?;
        self.request(json!(["set_property", "replaygain-clip", clip]))?;
        self.request(json!(["set_property", "replaygain", mode]))?;
        self.applied_gain = Some(key);
        Ok(())
    }
    /// Fixed output sample rate in Hz, or 0 to keep each track's own rate. mpv converts after
    /// the filters (EQ still runs at the source rate) and reopens the output on a change.
    /// Headphone crossfeed (FFmpeg bs2b) for stereo sources only: on mono or multichannel
    /// audio the filter would remix the channels, so it is left out there.
    pub fn crossfeed(&mut self, profile: Option<&'static str>) -> Result<(), String> {
        if profile.is_some_and(|p| !["default", "cmoy", "jmeier"].contains(&p)) {
            return Err("Unknown crossfeed profile".into());
        }
        // mpv reports audio-params only once the audio chain is up, which can trail
        // file-loaded on a slow machine; wait briefly rather than misread it as non-stereo.
        let until = Instant::now() + Duration::from_secs(2);
        let channels = loop {
            let n = self
                .get("audio-params")
                .ok()
                .and_then(|v| v["channel-count"].as_u64());
            if n.is_some() || Instant::now() > until {
                break n;
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let stereo = channels == Some(2);
        let want = profile.filter(|_| stereo);
        if self.applied_crossfeed == want {
            return Ok(());
        }
        let mut filters = self
            .get("af")?
            .as_array()
            .cloned()
            .ok_or("Cannot inspect audio filters")?;
        filters.retain(|f| f["label"] != "selecta-xfeed");
        if let Some(p) = want {
            filters.push(json!({"name":"lavfi","label":"selecta-xfeed","params":{"graph":format!("bs2b=profile={p}")}}));
        }
        self.request(json!(["set_property", "af", filters]))?;
        self.applied_crossfeed = want;
        Ok(())
    }
    pub fn output_rate(&mut self, rate: u32) -> Result<(), String> {
        if !crate::session::OUTPUT_RATES.contains(&rate) {
            return Err("Unsupported output sample rate".into());
        }
        if self.applied_rate.unwrap_or(0) == rate {
            return Ok(());
        }
        self.request(json!(["set_property", "audio-samplerate", rate]))?;
        self.applied_rate = Some(rate);
        Ok(())
    }
    /// Output buffer size. A larger buffer rides out scheduling hiccups (crackles on
    /// Bluetooth); mpv only reads it when the output opens, so a change reopens the output.
    pub fn audio_buffer(&mut self, ms: u32) -> Result<(), String> {
        if !crate::session::AUDIO_BUFFERS_MS.contains(&ms) {
            return Err("Unsupported audio buffer size".into());
        }
        if self.applied_buffer == ms {
            return Ok(());
        }
        self.request(json!(["set_property", "audio-buffer", ms as f64 / 1000.]))?;
        self.request(json!(["ao-reload"]))?;
        self.applied_buffer = ms;
        Ok(())
    }
    pub fn equalizer_rate(&mut self) -> f64 {
        self.get("audio-params")
            .ok()
            .and_then(|v| v["samplerate"].as_f64())
            .filter(|v| (8000. ..=768000.).contains(v))
            .unwrap_or(48000.)
    }
    pub fn equalizer(&mut self, settings: &crate::equalizer::Settings) -> Result<(), String> {
        settings.validate()?;
        let rate = self.equalizer_rate();
        if self
            .equalizer
            .as_ref()
            .is_some_and(|(old, r)| old == settings && *r == rate)
        {
            return Ok(());
        }
        if !settings.enabled {
            self.remove_equalizer()?;
        } else if self
            .equalizer
            .as_ref()
            .is_some_and(|(old, r)| old.enabled && *r == rate && old.same_layout(settings, rate))
        {
            // Use enough headroom for intermediate curves when switching several bands.
            let old = self.equalizer.as_ref().unwrap().0.clone();
            let mut intermediate = old.clone();
            let mut transition = old
                .effective_preamp(rate)
                .min(settings.effective_preamp(rate));
            if settings.auto_headroom {
                intermediate.auto_headroom = true;
                transition = transition.min(intermediate.effective_preamp(rate));
                for i in 0..10 {
                    if old.bands[i] != settings.bands[i] {
                        intermediate.bands[i] = settings.bands[i];
                        transition = transition.min(intermediate.effective_preamp(rate));
                    }
                }
                for i in 0..settings.filters.len().min(old.filters.len()) {
                    if old.filters[i] != settings.filters[i] {
                        intermediate.filters[i] = settings.filters[i];
                        transition = transition.min(intermediate.effective_preamp(rate));
                    }
                }
            }
            self.request(json!([
                "af-command",
                "selecta-eq",
                "volume",
                format!("{transition:.6}dB"),
                "volume@preamp"
            ]))?;
            for (target, command, value) in old.commands(settings, rate) {
                self.request(json!(["af-command", "selecta-eq", command, value, target]))?;
            }
            self.request(json!([
                "af-command",
                "selecta-eq",
                "volume",
                format!("{:.6}dB", settings.effective_preamp(rate)),
                "volume@preamp"
            ]))?;
        } else {
            let mut filters = self
                .get("af")?
                .as_array()
                .cloned()
                .ok_or("Cannot inspect audio filters")?;
            filters.retain(|f| f["label"] != "selecta-eq");
            filters.push(
                json!({"name":"lavfi","label":"selecta-eq","params":{"graph":settings.graph(rate)}}),
            );
            self.request(json!(["set_property", "af", filters]))?;
        }
        self.equalizer = Some((settings.clone(), rate));
        Ok(())
    }
    fn remove_equalizer(&mut self) -> Result<(), String> {
        let mut filters = self
            .get("af")?
            .as_array()
            .cloned()
            .ok_or("Cannot inspect audio filters")?;
        let old_len = filters.len();
        filters.retain(|f| f["label"] != "selecta-eq");
        if filters.len() != old_len {
            self.request(json!(["set_property", "af", filters]))?;
        }
        self.equalizer = None;
        Ok(())
    }
    pub fn reset_equalizer(&mut self, settings: &crate::equalizer::Settings) -> Result<(), String> {
        self.remove_equalizer()?;
        self.equalizer(settings)
    }
    pub fn device(&mut self, name: &str, exclusive: bool) -> Result<(), String> {
        let devices = self.get("audio-device-list")?;
        if !devices
            .as_array()
            .is_some_and(|d| d.iter().any(|d| d["name"].as_str() == Some(name)))
        {
            return Err("Output device is unavailable; refresh devices".into());
        }
        if self
            .applied_device
            .as_ref()
            .is_some_and(|(n, x)| n == name && *x == exclusive)
        {
            return Ok(());
        }
        let gapless = if exclusive { "weak" } else { "yes" };
        self.request(json!(["set_property", "gapless-audio", gapless]))?;
        self.request(json!(["set_property", "audio-exclusive", exclusive]))?;
        self.request(json!(["set_property", "audio-device", name]))?;
        self.applied_device = Some((name.to_owned(), exclusive));
        Ok(())
    }
    #[cfg(test)]
    pub fn kill_for_test(&mut self) -> Result<(), String> {
        self.child.kill().map_err(|e| e.to_string())
    }
    pub fn pause(&mut self, paused: bool) -> Result<(), String> {
        if !paused && self.get("eof-reached")?.as_bool() == Some(true) {
            self.seek(0.)?;
        }
        self.request(json!(["set_property", "pause", paused]))
            .map(|_| ())
    }
    /// Length of the current track: the CUE segment, or the whole file.
    pub fn duration(&mut self) -> Result<f64, String> {
        match self.segment {
            Some((_, length)) => Ok(length),
            None => self
                .get("duration")?
                .as_f64()
                .ok_or_else(|| "Duration is unavailable".to_owned()),
        }
    }
    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        let duration = self.duration()?;
        if !seconds.is_finite() || seconds < 0. || seconds >= duration {
            return Err("Seek must stay inside the current track".into());
        }
        let start = self.segment.map_or(0., |(start, _)| start);
        self.request(json!(["seek", start + seconds, "absolute+exact"]))
            .map(|_| ())
    }
    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        self.load_with_rate(path, None, None, None)
    }
    /// `loadfile` arguments for `path`; a segment becomes mpv's per-entry `start`/`end` options.
    /// `gain` becomes the entry's `replaygain-fallback`: mpv applies it only when the file has
    /// no ReplayGain tags, and even with ReplayGain off, so callers pass it only when it is on.
    /// It is always set (0 dB when None), so a value changed during one file never carries over.
    fn load_command(path: &Path, mode: &str, segment: Option<Segment>, gain: Option<f64>) -> Value {
        let gain = gain
            .filter(|g| g.is_finite())
            .unwrap_or(0.)
            .clamp(-30., 24.);
        let mut options = format!("replaygain-fallback={gain:.2}");
        if let Some((start, length)) = segment {
            options += &format!(",start={start:.6},end={:.6}", start + length);
        }
        json!(["loadfile", path.to_string_lossy(), mode, -1, options])
    }
    /// Sets the measured-loudness gain for the playing file (None = 0 dB); see `load_command`.
    pub fn fallback_gain(&mut self, gain: Option<f64>) -> Result<(), String> {
        let gain = gain
            .filter(|g| g.is_finite())
            .unwrap_or(0.)
            .clamp(-30., 24.);
        self.request(json!(["set_property", "replaygain-fallback", gain]))
            .map(|_| ())
    }
    /// `source_rate` is the new file's sample rate when known. The EQ graph only
    /// depends on that rate, so an unchanged rate keeps the filter: rebuilding it
    /// restarts the audio chain, which stalls and clicks on WASAPI.
    pub fn load_with_rate(
        &mut self,
        path: &Path,
        segment: Option<Segment>,
        source_rate: Option<f64>,
        gain: Option<f64>,
    ) -> Result<(), String> {
        let keep_eq = matches!((&self.equalizer, source_rate),
            (Some((s, r)), Some(new)) if s.enabled && *r == new);
        if self.equalizer.is_some() && !keep_eq {
            self.remove_equalizer()?;
        }
        let before = self.loaded;
        self.request(Self::load_command(path, "replace", segment, gain))?;
        self.segment = segment;
        self.next_segment = None;
        let until = Instant::now() + Duration::from_secs(8);
        loop {
            let loaded = self
                .get("path")
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned));
            if self.loaded > before
                && loaded
                    .as_deref()
                    .is_some_and(|p| media_path_key(p) == media_path_key(&path.to_string_lossy()))
                && self
                    .get("duration")
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.)
                    > 0.
                && self
                    .get("eof-reached")
                    .ok()
                    .and_then(|v| v.as_bool())
                    .is_some()
            {
                return Ok(());
            }
            if Instant::now() > until {
                return Err("mpv could not load the selected track".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Sets the entry mpv plays straight after the current track (gapless); None leaves only the current one.
    pub fn queue_next(
        &mut self,
        next: Option<(&Path, Option<Segment>, Option<f64>)>,
    ) -> Result<(), String> {
        self.request(json!(["playlist-clear"]))?;
        self.next_segment = None;
        if let Some((path, segment, gain)) = next {
            self.request(Self::load_command(path, "append", segment, gain))?;
            self.next_segment = Some(segment);
        }
        Ok(())
    }
    /// Once mpv has moved on to the queued entry, its segment becomes the current one.
    fn follow_segment(&mut self) {
        if self.next_segment.is_some()
            && self.get("playlist-pos").ok().and_then(|v| v.as_i64()) == Some(1)
        {
            self.segment = self.next_segment.take().flatten();
        }
    }
    /// Playlist index of the playing entry, or -1 once mpv is idle.
    pub fn playlist_pos(&mut self) -> Result<i64, String> {
        if self.get("idle-active")?.as_bool() == Some(true) {
            return Ok(-1);
        }
        Ok(self.get("playlist-pos")?.as_i64().unwrap_or(-1))
    }
    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        self.follow_segment();
        let segment = self.segment;
        Ok(Snapshot {
            running: true,
            pid: Some(self.child.id()),
            paused: self.get("pause")?.as_bool().unwrap_or(true),
            position: {
                let at = self
                    .get("time-pos")
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.);
                match segment {
                    Some((start, length)) => (at - start).clamp(0., length),
                    None => at,
                }
            },
            duration: match segment {
                Some((_, length)) => length,
                None => self
                    .get("duration")
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.),
            },
            output: self
                .get("current-ao")
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "Not opened yet".into()),
            audio_params: self.get("audio-out-params").unwrap_or(Value::Null),
            source_params: self.get("audio-params").unwrap_or(Value::Null),
            codec: self
                .get("audio-codec")
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            device: self
                .get("audio-device")
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            exclusive_requested: self
                .get("audio-exclusive")
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        })
    }
    pub fn shutdown(&mut self) -> Result<bool, String> {
        if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(true);
        }
        let _ = writeln!(self.pipe, "{}", json!({"command":["quit"]}));
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.child.kill().map_err(|e| e.to_string())?;
        self.child.wait().map_err(|e| e.to_string())?;
        Ok(false)
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
struct SystemTimeSeed;
impl SystemTimeSeed {
    fn next() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_mpv_paths_normalize_without_compatibility_folding() {
        assert_eq!(
            media_path_key("\\\\?\\C:\\Music\\夜.wav"),
            media_path_key("C:/Music/夜.wav")
        );
        assert_eq!(
            media_path_key("\\\\?\\UNC\\server\\share\\song.wav"),
            media_path_key("//server/share/song.wav")
        );
        assert_ne!(media_path_key("C:/①.wav"), media_path_key("C:/1.wav"));
    }
}

#[cfg(test)]
mod segment_tests {
    use super::*;
    /// mpv answers a seek before carrying it out, and can report the end of a track before its
    /// last position. On a busy PC a single read can land in between, so wait for the position.
    fn reaches(p: &mut Player, range: std::ops::Range<f64>) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let position = p.snapshot().unwrap().position;
            if range.contains(&position) {
                return;
            }
            assert!(
                Instant::now() < until,
                "position stayed at {position}, not in {range:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// A CUE track plays a slice of its file: the player must report time and length from the
    /// slice's own start, seek inside it, and run off its end.
    #[test]
    fn bundled_mpv_plays_a_segment_with_its_own_clock() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-segment-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("image.wav");
        let mut w = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for n in 0..44100 * 8 {
            w.write_sample(
                ((n as f32 / 44100. * 440. * std::f32::consts::TAU).sin() * 9000.) as i16,
            )
            .unwrap();
        }
        w.finalize().unwrap();
        let mut p = Player::start_pcm(&binary, &wav, &dir.join("out.pcm")).unwrap();
        // The library hands out `\\?\`-prefixed paths; the segment must work with them too.
        let path = std::fs::canonicalize(&wav).unwrap();
        p.load_with_rate(&path, Some((2., 3.)), None, None).unwrap();
        let s = p.snapshot().unwrap();
        assert!((s.duration - 3.).abs() < 1e-9, "duration {}", s.duration);
        assert!(
            s.position < 0.1,
            "starts at the segment start, not {}",
            s.position
        );
        p.seek(1.).unwrap();
        reaches(&mut p, 0.8..1.2);
        assert!(p.seek(3.5).is_err(), "seeking past the segment is refused");
        // Playing to the end of the slice ends the track although the file goes on.
        p.seek(2.5).unwrap();
        p.pause(false).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while p.get("eof-reached").unwrap().as_bool() != Some(true) {
            assert!(Instant::now() < until, "the segment never ended");
            std::thread::sleep(Duration::from_millis(50));
        }
        reaches(&mut p, 2.8..3.0 + 1e-9);
        // Consecutive CUE tracks join: once mpv moves to the queued slice, it becomes the current one.
        p.load_with_rate(&path, Some((0., 2.)), None, None).unwrap();
        p.pause(false).unwrap();
        p.queue_next(Some((&path, Some((2., 2.)), None))).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while p.playlist_pos().unwrap() != 1 {
            assert!(
                Instant::now() < until,
                "mpv never moved to the queued slice"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let s = p.snapshot().unwrap();
        assert_eq!(p.segment, Some((2., 2.)));
        assert!(
            (s.duration - 2.).abs() < 1e-9 && s.position <= 2.,
            "{s:?}",
            s = (s.position, s.duration)
        );
        // A plain load afterwards forgets the segment.
        p.load(&wav).unwrap();
        assert!((p.snapshot().unwrap().duration - 8.).abs() < 0.1);
        drop(p);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// A fixed output rate makes mpv resample before the device; 0 hands the track's own rate on.
    #[test]
    fn bundled_mpv_follows_the_output_rate() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-rate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for n in 0..44100 * 4 {
            w.write_sample(
                ((n as f32 / 44100. * 440. * std::f32::consts::TAU).sin() * 9000.) as i16,
            )
            .unwrap();
        }
        w.finalize().unwrap();
        let mut p = Player::start_pcm(&binary, &wav, &dir.join("out.pcm")).unwrap();
        let out_rate = |p: &mut Player| {
            p.pause(false).unwrap();
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                let rate = p
                    .get("audio-out-params")
                    .ok()
                    .and_then(|v| v["samplerate"].as_u64());
                if let Some(rate) = rate.filter(|r| *r > 0) {
                    p.pause(true).unwrap();
                    return rate;
                }
                assert!(Instant::now() < until, "output never opened");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        assert!(
            p.output_rate(12_345).is_err(),
            "only listed rates are accepted"
        );
        p.output_rate(96_000).unwrap();
        p.load(&wav).unwrap();
        assert_eq!(out_rate(&mut p), 96_000);
        p.output_rate(0).unwrap();
        p.load(&wav).unwrap();
        assert_eq!(out_rate(&mut p), 44_100);
        drop(p);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// The measured gain is set for the file it was given with and reset for the next one.
    /// (`ao=pcm` ignores volume and gain, so the level itself can't be checked here.)
    #[test]
    fn bundled_mpv_takes_the_measured_gain_per_file() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-gain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for n in 0..44100 {
            w.write_sample(
                ((n as f32 / 44100. * 440. * std::f32::consts::TAU).sin() * 16000.) as i16,
            )
            .unwrap();
        }
        w.finalize().unwrap();
        let mut p = Player::start_pcm(&binary, &wav, &dir.join("out.pcm")).unwrap();
        let fallback = |p: &mut Player| p.get("replaygain-fallback").unwrap().as_f64().unwrap();
        p.replay_gain("track", 4.5, false).unwrap();
        // The preamp and clipping prevention reach mpv's options for tagged files.
        assert!((p.get("replaygain-preamp").unwrap().as_f64().unwrap() - 4.5).abs() < 1e-6);
        assert_eq!(p.get("replaygain-clip").unwrap().as_bool(), Some(false));
        p.load_with_rate(&wav, None, None, Some(-7.5)).unwrap();
        assert!((fallback(&mut p) + 7.5).abs() < 1e-6);
        // Changed during the file (ReplayGain mode switched), then the next file starts clean.
        p.fallback_gain(Some(3.)).unwrap();
        assert!((fallback(&mut p) - 3.).abs() < 1e-6);
        p.load(&wav).unwrap();
        assert_eq!(fallback(&mut p), 0.);
        drop(p);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Crossfeed goes into the chain for stereo sources and comes out for mono ones.
    #[test]
    fn bundled_mpv_crossfeeds_only_stereo_sources() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-xfeed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, channels: u16| {
            let path = dir.join(name);
            let spec = hound::WavSpec {
                channels,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut w = hound::WavWriter::create(&path, spec).unwrap();
            for n in 0..44100 * u32::from(channels) {
                w.write_sample(((n % 100) as i16 - 50) * 100).unwrap();
            }
            w.finalize().unwrap();
            path
        };
        let (stereo, mono) = (write("stereo.wav", 2), write("mono.wav", 1));
        let mut p = Player::start_pcm(&binary, &stereo, &dir.join("out.pcm")).unwrap();
        let labels = |p: &mut Player| {
            p.get("af")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|f| f["label"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        assert!(p.crossfeed(Some("loud")).is_err());
        p.load(&stereo).unwrap();
        p.crossfeed(Some("cmoy")).unwrap();
        assert_eq!(labels(&mut p), ["selecta-xfeed"]);
        p.load(&mono).unwrap();
        p.crossfeed(Some("cmoy")).unwrap();
        assert!(labels(&mut p).is_empty(), "mono is never crossfed");
        p.load(&stereo).unwrap();
        p.crossfeed(Some("jmeier")).unwrap();
        assert_eq!(labels(&mut p), ["selecta-xfeed"]);
        p.crossfeed(None).unwrap();
        assert!(labels(&mut p).is_empty());
        // Parametric EQ: value changes go to the live filters (mpv refuses unknown commands
        // or targets), a type change rebuilds the graph.
        use crate::equalizer::{Filter, Kind, Mode, Settings};
        let mut eq = Settings {
            enabled: true,
            mode: Mode::Parametric,
            filters: vec![
                Filter {
                    kind: Kind::LowShelf,
                    frequency: 100.,
                    gain: 4.,
                    q: 0.7,
                },
                Filter {
                    kind: Kind::Peak,
                    frequency: 3000.,
                    gain: -3.,
                    q: 1.5,
                },
            ],
            ..Settings::default()
        };
        p.equalizer(&eq).unwrap();
        // The filter graph only exists while audio runs.
        p.pause(false).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        eq.filters[0].frequency = 140.;
        eq.filters[1].q = 2.5;
        eq.filters[1].gain = -6.;
        p.equalizer(&eq).unwrap();
        eq.filters[1].kind = Kind::HighShelf;
        p.equalizer(&eq).unwrap();
        let graph = p.get("af").unwrap()[0]["params"]["graph"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            graph.contains("highshelf@p1=f=3000:t=q:w=2.5:g=-6"),
            "{graph}"
        );
        drop(p);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// DSF and DFF decode to PCM at one eighth of the DSD rate, at the level they were made at.
    #[test]
    fn bundled_mpv_plays_dsf_and_dff_as_pcm() {
        use crate::library::dsd::fixtures;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-dsd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in [
            ("tone.dsf", fixtures::dsf(1.0, 0.5, None)),
            ("tone.dff", fixtures::dff(1.0, 0.5, None)),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            let out = dir.join(format!("{name}.wav"));
            let result = Command::new(&binary)
                .args([
                    "--no-config",
                    "--load-scripts=no",
                    "--video=no",
                    "--ao=pcm",
                    "--audio-format=s16",
                ])
                .arg(format!("--ao-pcm-file={}", out.display()))
                .arg(&path)
                .creation_flags(0x08000000)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            let reader = hound::WavReader::open(&out).unwrap();
            assert_eq!(reader.spec().sample_rate, 352_800, "{name}");
            let samples: Vec<f64> = reader
                .into_samples::<i16>()
                .step_by(2)
                .map(|s| f64::from(s.unwrap()) / 32768.)
                .collect();
            let middle = &samples[samples.len() / 4..samples.len() * 3 / 4];
            let rms = (middle.iter().map(|x| x * x).sum::<f64>() / middle.len() as f64).sqrt();
            // A 0.5-amplitude sine has an RMS of −9.03 dBFS.
            let db = 20. * rms.log10();
            assert!((db + 9.03).abs() < 0.5, "{name}: {db} dBFS");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
