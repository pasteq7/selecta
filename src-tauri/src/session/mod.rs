//! Rust-owned queue, paused restore and single-engine preview arbitration.
use crate::{
    library::{self, query, Result},
    player,
};
use rand::seq::SliceRandom;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
/// Track-change fade lengths (manual changes only).
const FADE_OUT_MS: u64 = 120;
const FADE_IN_MS: u64 = 160;
// Short and coarse on purpose: quick repeated seeks must stay responsive.
const SEEK_FADE_MS: u64 = 24;
const SEEK_FADE_STEPS: u64 = 4;
/// Tick interval while Fade between tracks is changing the volume.
const FADE_TICK_MS: u64 = 20;
/// Step of a skip's fade-in: `FADE_IN_MS` in 16 steps, as fine as the blocking ramp it replaces.
const SKIP_FADE_STEP_MS: u64 = FADE_IN_MS / 16;
/// How close to the end the next track is handed to mpv for a gapless join.
const GAPLESS_ARM_SECS: f64 = 20.;
#[cfg(test)]
mod checkpoint_tests;
mod fade;
mod gapless;
mod listens;
mod output;
pub use output::{AUDIO_BUFFERS_MS, OUTPUT_RATES};
mod playback;
mod transport;
#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    One,
    All,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gain {
    #[default]
    Off,
    Track,
    Album,
}
impl Gain {
    fn mpv(&self) -> &'static str {
        match self {
            Self::Off => "no",
            Self::Track => "track",
            Self::Album => "album",
        }
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Saved {
    version: u8,
    ids: Vec<i64>,
    natural: Vec<i64>,
    index: usize,
    position: f64,
    volume: f64,
    #[serde(default)]
    muted: bool,
    shuffled: bool,
    repeat: Repeat,
    gain: Gain,
    resume: bool,
    follow: bool,
    device: String,
    exclusive: bool,
    /// Playback mode: automatic and Next/Previous steps skip unliked tracks.
    #[serde(default)]
    liked_only: bool,
    /// Tracks the user queued by hand; liked-only never skips them.
    #[serde(default)]
    manual: Vec<i64>,
    /// Queue the next track in mpv ahead of time so tracks join without a pause.
    #[serde(default = "enabled")]
    gapless: bool,
    /// Seconds to fade out the end and fade in the start of tracks while gapless is off (0 = off).
    #[serde(default)]
    fade_secs: u8,
    /// Output sample rate asked of mpv in Hz (0 = keep each track's own rate).
    #[serde(default)]
    output_rate: u32,
    /// Output buffer in ms; larger rides out Bluetooth/driver hiccups at the cost of latency.
    #[serde(default = "default_buffer")]
    audio_buffer_ms: u32,
    /// Direct output: volume fixed at 100% and no EQ, ReplayGain, fades or forced rate.
    #[serde(default)]
    direct: bool,
    /// Headphone crossfeed for stereo sources.
    #[serde(default)]
    crossfeed: Crossfeed,
    /// ReplayGain preamp in dB (−15 to +15), for tags and Selecta's measurement alike.
    #[serde(default)]
    gain_preamp: f64,
    /// Lower the ReplayGain so the (true) peak never goes over full scale.
    #[serde(default = "enabled")]
    gain_clip: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Crossfeed {
    #[default]
    Off,
    /// bs2b default: 700 Hz, 4.5 dB.
    Default,
    /// Chu Moy: 700 Hz, 6 dB.
    Cmoy,
    /// Jan Meier: 650 Hz, 9.5 dB.
    Jmeier,
}
fn enabled() -> bool {
    true
}
fn default_buffer() -> u32 {
    500
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            version: 1,
            ids: vec![],
            natural: vec![],
            index: 0,
            position: 0.,
            volume: 35.,
            muted: false,
            shuffled: false,
            repeat: Repeat::Off,
            gain: Gain::Off,
            resume: true,
            follow: true,
            device: "auto".into(),
            exclusive: false,
            liked_only: false,
            manual: vec![],
            gapless: true,
            fade_secs: 0,
            output_rate: 0,
            audio_buffer_ms: 500,
            crossfeed: Crossfeed::Off,
            gain_preamp: 0.,
            gain_clip: true,
            direct: false,
        }
    }
}
/// The following track as handed to mpv: queue revision, index, repeat and liked-only it was
/// chosen under, and the entry itself (None when it plays the normal way).
struct Armed {
    key: (u64, usize, Repeat, bool),
    next: Option<(usize, library::PlaybackFile, query::Track)>,
}
struct Preview {
    position: f64,
    was_playing: bool,
    label: String,
}
static AUDIBLE_AT: AtomicU64 = AtomicU64::new(0);
pub struct Session {
    binary: PathBuf,
    engine: Option<player::Player>,
    file: Option<library::PlaybackFile>,
    pub ids: Vec<i64>,
    pub index: usize,
    current: Option<query::Track>,
    settings: Saved,
    equalizer: crate::equalizer::State,
    errors: Vec<String>,
    selection: u64,
    preview: Option<Preview>,
    last_save: Instant,
    save_enabled: bool,
    /// Listening-history entry for the current library track (never previews).
    listen: Option<library::listens::Active>,
    /// Finished listens waiting for a free database writer.
    pending_listens: Vec<library::listens::Listen>,
    armed: Option<Armed>,
    /// The next track began by itself and fades in (set on natural advance only).
    fade_in: bool,
    /// The tick has lowered the volume for a fade and must restore it afterwards.
    fading: bool,
    /// A fade is changing the volume while audio plays: the pump ticks every `FADE_TICK_MS`.
    quick_tick: bool,
    /// A skip's fade-in, run by the pump after the command has answered: when it began.
    skip_fade_in: Option<Instant>,
    /// Snapshots taken so far (`Snapshot::order`).
    snapshots: u64,
    /// Tracks Liked only lets playback reach, as of the last play (the whole queue when off).
    playable: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Rises with every snapshot, in the order the player changed (each is taken under its lock): a status update
    /// that reaches the page after a newer reply is older, and the page ignores it.
    pub order: u64,
    pub player: player::Snapshot,
    pub current: Option<query::Track>,
    pub selection_count: usize,
    pub playable_count: usize,
    pub selection_index: usize,
    pub selection_id: u64,
    pub shuffled: bool,
    pub liked_only: bool,
    pub repeat: Repeat,
    pub volume: f64,
    pub muted: bool,
    pub gain: Gain,
    pub gain_preamp: f64,
    pub gain_clip: bool,
    pub resume: bool,
    pub follow: bool,
    pub gapless: bool,
    pub fade_secs: u8,
    pub output_rate: u32,
    pub audio_buffer_ms: u32,
    pub crossfeed: Crossfeed,
    pub direct: bool,
    pub preview: bool,
    pub preview_ended: bool,
    pub preview_label: Option<String>,
    pub errors: Vec<String>,
    pub device: String,
    pub exclusive: bool,
    pub equalizer_enabled: bool,
    /// Answer to a play only: the picked track joined the queue instead of replacing it.
    pub queue_kept: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuePage {
    pub revision: u64,
    /// Tracks in the list shown: with Liked only on, just those playback can reach.
    pub total: usize,
    /// Place of the playing track in the list shown.
    pub index: usize,
    /// Queue position of the playing track when the page was read.
    pub playing: usize,
    pub offset: usize,
    pub rows: Vec<QueueRow>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueRow {
    /// Place in the whole queue, as queue edits take it.
    pub position: usize,
    /// Place in the list shown, which leaves out tracks Liked only skips.
    pub number: usize,
    /// Queue positions of the rows shown before and after this one, for moving it past them.
    pub above: Option<usize>,
    pub below: Option<usize>,
    pub id: i64,
    pub track: Option<query::Track>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum QueueAction {
    Remove { position: usize },
    Move { from: usize, to: usize },
    Jump { position: usize },
    ClearUpcoming {},
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Play {},
    Pause {},
    Stop {},
    Next {},
    Previous {},
    Seek { seconds: f64 },
    Volume { value: f64 },
    Mute {},
    Shuffle { enabled: bool },
    LikedOnly { enabled: bool },
    Repeat { mode: Repeat },
    Gain { mode: Gain },
    GainOptions { preamp: f64, clip: bool },
    Resume { enabled: bool },
    Follow { enabled: bool },
    Gapless { enabled: bool },
    Fade { seconds: u8 },
    Crossfeed { profile: Crossfeed },
    OutputRate { rate: u32 },
    AudioBuffer { ms: u32 },
    Direct { enabled: bool },
    Device { name: String, exclusive: bool },
    Preview { id: i64 },
    Return {},
}
fn liked_ids(lib: &library::Library) -> Result<std::collections::HashSet<i64>> {
    let db = lib.connect()?;
    let mut query = db
        .prepare("SELECT id FROM library_tracks WHERE removed=0 AND favorite=1")
        .map_err(|e| e.to_string())?;
    let ids = query
        .query_map([], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<std::result::Result<_, _>>()
        .map_err(library::err);
    ids
}
impl Session {
    pub fn catalog_preview(
        &mut self,
        lib: &library::Library,
        path: PathBuf,
        label: String,
    ) -> Result<Snapshot> {
        crate::profile::reject_reparse(&path)?;
        let cache =
            std::fs::canonicalize(lib.profile.join("previews")).map_err(|e| e.to_string())?;
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        if path.parent() != Some(cache.as_path()) {
            return Err("Preview outside verified cache".into());
        }
        let snapshot = self.snapshot()?;
        let (position, was_playing) = self
            .preview
            .as_ref()
            .map(|p| (p.position, p.was_playing))
            .unwrap_or((
                snapshot.player.position,
                snapshot.player.running && !snapshot.player.paused,
            ));
        // Like a track skip: dip the sounding audio and keep the output running while the
        // next clip opens; a hard pause restarts the audio stream and cuts/stutters.
        let level = self.level();
        let mut faded = false;
        if let Some(e) = self.engine.as_mut() {
            if self.settings.direct || level <= 0. || !e.audible() {
                e.pause(true)?;
            } else {
                let from = e.applied_volume().unwrap_or(level).min(level);
                faded = e.ramp(from, 0., FADE_OUT_MS).is_ok();
                if !faded {
                    e.pause(true)?;
                }
            }
        }
        self.disarm();
        let result = (|| {
            if let Some(e) = self.engine.as_mut() {
                // Clips are almost always at the running rate; keeping the EQ filter avoids a
                // chain restart, and `equalizer` below still rebuilds it if the rate differs.
                let rate = e.equalizer_rate();
                e.load_with_rate(&path, None, Some(rate), None)?;
            } else {
                self.engine = Some(player::Player::start(&self.binary, &path)?);
            }
            let eq = self.eq_settings(&self.equalizer.settings);
            let e = self.engine.as_mut().ok_or("Engine unavailable")?;
            e.volume(if faded { 0. } else { level })?;
            e.replay_gain("no", 0., true)?;
            e.equalizer(&eq)?;
            e.pause(false)?;
            if faded {
                e.ramp(0., level, FADE_IN_MS)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.preview = None;
            self.close_engine()?;
            self.settings.position = position;
            if !self.ids.is_empty() {
                let _ = self.load_current(lib, was_playing);
            }
            return Err(error);
        }
        self.settings.position = position;
        self.preview = Some(Preview {
            position,
            was_playing,
            label,
        });
        self.snapshot()
    }
    #[cfg(test)]
    pub fn kill_engine_for_test(&mut self) {
        self.engine.as_mut().unwrap().kill_for_test().unwrap();
    }
    #[cfg(test)]
    pub fn tick_for_test(&mut self, lib: &library::Library) -> Result<()> {
        self.tick(lib)
    }
    #[cfg(test)]
    pub fn property_for_test(&mut self, key: &str) -> Value {
        self.engine.as_mut().unwrap().get(key).unwrap()
    }
    pub fn enqueue_track(&mut self, lib: &library::Library, id: i64) -> Result<Snapshot> {
        query::track(lib, id)?;
        if self.ids.len() >= 100000 {
            return Err("Queue is limited to 100,000 tracks".into());
        }
        self.ids.push(id);
        self.settings.natural.push(id);
        self.settings.manual.push(id);
        self.selection += 1;
        self.disarm();
        self.persist(lib)?;
        self.snapshot()
    }
    pub fn new(binary: PathBuf) -> Self {
        Self {
            binary,
            engine: None,
            file: None,
            ids: vec![],
            index: 0,
            current: None,
            settings: Saved::default(),
            equalizer: crate::equalizer::State::default(),
            errors: vec![],
            selection: 0,
            preview: None,
            last_save: Instant::now(),
            save_enabled: true,
            listen: None,
            pending_listens: vec![],
            armed: None,
            fade_in: false,
            fading: false,
            quick_tick: false,
            skip_fade_in: None,
            snapshots: 0,
            playable: 0,
        }
    }
    /// Player binary, file and id of the current library track, for spectrum analysis. None during previews.
    pub fn spectrum_source(&self) -> Option<(PathBuf, PathBuf, Option<player::Segment>, i64)> {
        if self.preview.is_some() {
            return None;
        }
        Some((
            self.binary.clone(),
            self.file.as_ref()?.path.clone(),
            self.file.as_ref()?.cue,
            self.current.as_ref()?.id,
        ))
    }
    /// File of the track that plays after the current one (repeat and liked-only aware), so its
    /// spectrum can be prepared ahead of time. None for repeat-one, the end of the queue and previews.
    pub fn spectrum_next(
        &self,
        lib: &library::Library,
    ) -> Option<(PathBuf, Option<player::Segment>)> {
        if self.preview.is_some() || self.settings.repeat == Repeat::One {
            return None;
        }
        let index = self.target(&self.allowed(lib).ok()?, 1)?;
        let file = query::playback_file(lib, *self.ids.get(index)?).ok()?;
        Some((file.path.clone(), file.cue))
    }
    pub fn restore(&mut self, lib: &library::Library) -> Result<()> {
        self.equalizer = crate::equalizer::State::load(lib)?;
        let raw: Option<String> = lib
            .connect()?
            .query_row("SELECT json FROM playback_state WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(raw) = raw {
            let s: Saved = serde_json::from_str(&raw)
                .map_err(|e| format!("Saved playback state is invalid: {e}"))?;
            if s.version != 1
                || s.ids.len() > 100000
                || s.natural.len() > 100000
                || s.manual.len() > 100000
                || s.ids.iter().any(|id| *id <= 0)
                || !s.position.is_finite()
                || s.position < 0.
                || !s.volume.is_finite()
                || !(0.0..=100.0).contains(&s.volume)
                || s.device.len() > 1024
            {
                return Err("Invalid saved playback bounds".into());
            }
            self.settings = s;
            if self.settings.resume {
                self.ids = self.settings.ids.clone();
                self.index = self.settings.index.min(self.ids.len().saturating_sub(1));
                self.current = self
                    .ids
                    .get(self.index)
                    .and_then(|id| query::track(lib, *id).ok());
            } else {
                self.settings.position = 0.;
            }
        }
        Ok(())
    }
    pub fn persist(&mut self, lib: &library::Library) -> Result<()> {
        self.persist_with_timeout(lib, None).map(|_| ())
    }
    fn persist_with_timeout(
        &mut self,
        lib: &library::Library,
        timeout: Option<Duration>,
    ) -> Result<bool> {
        if !self.save_enabled {
            self.last_save = Instant::now();
            return Ok(true);
        }
        if self.preview.is_none() {
            if let Some(e) = self.engine.as_mut() {
                if let Ok(s) = e.snapshot() {
                    self.settings.position = s.position;
                }
            }
        }
        self.flush_listens(lib, timeout);
        let mut saved = self.settings.clone();
        saved.ids = self.ids.clone();
        saved.index = self.index;
        let db = lib.connect()?;
        if let Some(timeout) = timeout {
            db.busy_timeout(timeout).map_err(|e| e.to_string())?;
        }
        let result = db.execute("INSERT INTO playback_state VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET json=excluded.json",[serde_json::to_string(&saved).map_err(|e|e.to_string())?]);
        match result {
            Err(rusqlite::Error::SqliteFailure(ref error, _))
                if timeout.is_some()
                    && matches!(
                        error.code,
                        rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                    ) =>
            {
                return Ok(false)
            }
            other => {
                other.map_err(|e| e.to_string())?;
            }
        }
        self.last_save = Instant::now();
        Ok(true)
    }
    pub(crate) fn report(&mut self, e: String) {
        if self.errors.len() == 10 {
            self.errors.remove(0);
        }
        self.errors.push(e);
    }
    pub fn devices(&mut self) -> Result<Value> {
        self.engine
            .as_mut()
            .ok_or("Load a track to enumerate audio devices")?
            .get("audio-device-list")
            .map_err(Into::into)
    }
    pub fn refresh_current_metadata(&mut self, lib: &library::Library) {
        if let Some(id) = self.current.as_ref().map(|track| track.id) {
            self.refresh_metadata(lib, id);
        }
    }
    pub fn refresh_metadata(&mut self, lib: &library::Library, id: i64) {
        if self.current.as_ref().is_some_and(|t| t.id == id) {
            self.current = query::track(lib, id).ok();
        }
    }
    /// True while mpv is running unpaused; a single property read, cheap to poll.
    pub fn playing(&mut self) -> bool {
        self.engine
            .as_mut()
            .is_some_and(|e| e.get("pause").is_ok_and(|v| v.as_bool() == Some(false)))
    }
    /// What Windows media controls show: a preview's label, or the current library track.
    pub fn media(&self) -> Option<crate::smtc::Media> {
        if let Some(p) = &self.preview {
            return Some(crate::smtc::Media {
                title: p.label.clone(),
                ..Default::default()
            });
        }
        self.current.as_ref().map(|t| crate::smtc::Media {
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            album_artist: t.album_artist.clone(),
            art_key: t.art_key.clone(),
        })
    }
    /// Position and length of the current library track in seconds, from the last pump tick
    /// (no engine round trip). None during a preview or when the length is unknown.
    pub fn timeline(&self) -> Option<(f64, f64)> {
        if self.preview.is_some() {
            return None;
        }
        let duration = self.current.as_ref()?.duration;
        (duration > 0.).then(|| (self.settings.position.clamp(0., duration), duration))
    }
    pub fn snapshot(&mut self) -> Result<Snapshot> {
        let mut p = if let Some(e) = self.engine.as_mut() {
            e.snapshot()?
        } else {
            player::Snapshot::default()
        };
        if !p.running {
            p.paused = true;
            p.position = self.settings.position;
            p.duration = self.current.as_ref().map_or(0., |t| t.duration);
        }
        self.snapshots += 1;
        Ok(Snapshot {
            order: self.snapshots,
            player: p,
            current: self.current.clone(),
            selection_count: self.ids.len(),
            playable_count: self.playable.min(self.ids.len()),
            selection_index: self.index,
            selection_id: self.selection,
            shuffled: self.settings.shuffled,
            liked_only: self.settings.liked_only,
            repeat: self.settings.repeat,
            volume: self.settings.volume,
            muted: self.settings.muted,
            gain: self.settings.gain.clone(),
            gain_preamp: self.settings.gain_preamp,
            gain_clip: self.settings.gain_clip,
            resume: self.settings.resume,
            follow: self.settings.follow,
            gapless: self.settings.gapless,
            fade_secs: self.settings.fade_secs,
            output_rate: self.settings.output_rate,
            audio_buffer_ms: self.settings.audio_buffer_ms,
            crossfeed: self.settings.crossfeed,
            direct: self.settings.direct,
            preview: self.preview.is_some(),
            preview_ended: self.preview.is_some()
                && self.engine.as_mut().is_some_and(|e| {
                    e.get("eof-reached")
                        .is_ok_and(|v| v.as_bool() == Some(true))
                }),
            preview_label: self.preview.as_ref().map(|p| p.label.clone()),
            errors: self.errors.clone(),
            device: self.settings.device.clone(),
            exclusive: self.settings.exclusive,
            equalizer_enabled: self.equalizer.settings.enabled,
            queue_kept: false,
        })
    }
    fn tick(&mut self, lib: &library::Library) -> Result<()> {
        self.follow_gapless(lib)?;
        if let Some(e) = self.engine.as_mut() {
            let s = e.snapshot()?;
            if s.running && !s.paused {
                AUDIBLE_AT.store(
                    crate::library::now().parse().unwrap_or(0),
                    Ordering::Relaxed,
                );
            }
            if self.preview.is_none() {
                self.settings.position = s.position;
                self.observe_listen(s.position, s.running && !s.paused);
            }
            // mpv has no eof-reached while it opens a file. During a gapless join that window
            // is normal, so wait for the next tick instead of treating it as a failure (which
            // closed the engine and left playback stopped at the track boundary). If mpv went
            // idle instead (the next file failed to open), reload the current track: a broken
            // file is then reported and skipped, a transient failure simply plays.
            let eof = self
                .engine
                .as_mut()
                .ok_or("Engine unavailable")?
                .get("eof-reached")
                .ok()
                .and_then(|v| v.as_bool());
            match eof {
                None => {
                    let idle = self
                        .engine
                        .as_mut()
                        .ok_or("Engine unavailable")?
                        .playlist_pos()?
                        == -1;
                    if idle && !s.paused {
                        if self.preview.is_some() {
                            // The pump's recovery returns from a broken preview to the music.
                            return Err("Preview could not be played".into());
                        }
                        self.end_listen(false);
                        self.settings.position = 0.;
                        self.load_current(lib, true)?;
                    }
                }
                Some(_) if s.output == "null" || (!s.paused && s.output == "Not opened yet") => {
                    self.settings.device = "auto".into();
                    self.settings.exclusive = false;
                    return Err(
                        "Audio output is unavailable; default shared output selected for retry"
                            .into(),
                    );
                }
                Some(true) if !s.paused => {
                    if self.preview.is_some() {
                        self.engine
                            .as_mut()
                            .ok_or("Engine unavailable")?
                            .pause(true)?;
                    } else {
                        self.end_listen(false);
                        self.fade_in = self.fades_between_tracks();
                        self.advance(lib, 1, true)?;
                    }
                }
                Some(_) => {
                    self.arm(lib, s.position, s.duration)?;
                    self.track_fade(s.position, s.duration)?;
                }
            }
            self.quick_tick = self.fading && !s.paused;
        } else {
            self.quick_tick = false;
        }
        if self.last_save.elapsed() > Duration::from_secs(3) {
            // A checkpoint is bookkeeping, not an audio operation. Do not wait
            // behind library edits while holding the player mutex, or stop mpv
            // because SQLite is busy/unavailable. Retry on a later tick.
            if let Err(error) = self.persist_with_timeout(lib, Some(Duration::ZERO)) {
                let warning = format!("Playback checkpoint could not be saved; music continues and saving will retry: {error}");
                if self.errors.last() != Some(&warning) {
                    self.report(warning);
                }
            }
            self.last_save = Instant::now();
        }
        Ok(())
    }
    /// Seconds since the Unix epoch when audio was last heard playing (0 = never this run).
    /// Background work (mood analysis) stays idle while this is recent.
    pub fn audible_at() -> u64 {
        AUDIBLE_AT.load(Ordering::Relaxed)
    }
    pub fn pump(session: Arc<Mutex<Self>>, lib: Arc<library::Library>, stop: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let mut wait = 200;
                if let Ok(mut s) = session.lock() {
                    // A skip's fade-in steps on its own: the full tick waits until it is done.
                    if s.skip_fade_in.is_some() {
                        s.skip_fade_step();
                        wait = SKIP_FADE_STEP_MS;
                    } else if let Err(e) = s.tick(&lib) {
                        s.report(format!("Playback interrupted: {e}. Press Play to recover."));
                        if let Some(preview) = s.preview.take() {
                            s.settings.position = preview.position;
                            s.current = s
                                .ids
                                .get(s.index)
                                .and_then(|id| query::track(&lib, *id).ok());
                        }
                        let _ = s.close_engine();
                        let _ = s.persist(&lib);
                    }
                    // While a track fade runs, tick often so the volume moves in small steps:
                    // 200 ms steps are big enough to click, worst at the start of a fade-in.
                    if s.quick_tick {
                        wait = FADE_TICK_MS;
                    }
                }
                std::thread::sleep(Duration::from_millis(wait));
            }
        });
    }
}
