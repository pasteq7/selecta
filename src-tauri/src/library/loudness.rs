//! Measured loudness for tracks without ReplayGain tags. Each such track is decoded once in
//! full, in-process and paced like mood analysis, and its EBU R128 / ITU-R BS.1770 integrated
//! loudness and true peak (4× oversampled below 96 kHz) are saved. Playback turns them into a
//! ReplayGain 2.0 style gain (reference −18 LUFS plus the user's preamp, optionally limited so
//! the true peak stays at or under full scale) that mpv applies only when the file carries no
//! ReplayGain tags of its own. The same decode (tagged files too)
//! feeds `quality`: a DR score, the spectrum cutoff and lossy/upsampled/padded hints.
//! Music files are never written.
use super::*;
use crate::spectrum::{decode_frames, decode_frames_mpv};
use lofty::{file::TaggedFileExt, tag::ItemKey};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

/// Bump when the measurement changes so every untagged track is measured again.
/// 3: `peak` is the true peak instead of the sample peak.
pub const VERSION: i64 = 3;
/// ReplayGain 2.0 reference level.
pub const REFERENCE_LUFS: f64 = -18.;
const PACE: u32 = 4;
const PACE_PLAYING: u32 = 9;
const QUIET_SECS: u64 = 20;
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS track_loudness(track_id INTEGER PRIMARY KEY,file_key TEXT NOT NULL,version INTEGER NOT NULL,analyzed_at INTEGER NOT NULL,tagged INTEGER NOT NULL DEFAULT 0,lufs REAL,peak REAL,error TEXT);",
    )
    .map_err(err)?;
    // Version 2: DR score, spectrum cutoff (Hz) and `quality` flag bits, for every track.
    for (column, declaration) in [
        ("dr", "REAL"),
        ("cutoff", "REAL"),
        ("suspect", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        let exists = db
            .prepare("PRAGMA table_info(track_loudness)")
            .map_err(err)?
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(err)?
            .filter_map(std::result::Result::ok)
            .any(|c| c == column);
        if !exists {
            db.execute_batch(&format!(
                "ALTER TABLE track_loudness ADD COLUMN {column} {declaration}"
            ))
            .map_err(err)?;
        }
    }
    Ok(())
}

/// One biquad section (direct form I) per channel.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}
impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}
/// The two BS.1770 K-weighting stages (high shelf, then high pass) for any sample rate.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    use std::f64::consts::PI;
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / rate).tan();
    let vh = 10f64.powf(g / 20.);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1. + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2. * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2. * (k * k - 1.) / a0, (1. - k / q + k * k) / a0],
        ..Biquad::default()
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / rate).tan();
    let a0 = 1. + k / q + k * k;
    let pass = Biquad {
        b: [1., -2., 1.],
        a: [2. * (k * k - 1.) / a0, (1. - k / q + k * k) / a0],
        ..Biquad::default()
    };
    [shelf, pass]
}

/// Integrated loudness meter: 400 ms blocks every 100 ms, absolute gate −70 LUFS, relative
/// gate −10 LU. Channels count equally, except 5.1 (LFE left out, surrounds +1.5 dB).
pub struct Meter {
    rate: u32,
    channels: usize,
    filters: Vec<[Biquad; 2]>,
    weights: Vec<f64>,
    step: usize,
    filled: usize,
    sum: f64,
    /// Weighted mean square of each 100 ms step.
    steps: Vec<f64>,
    /// True peak (linear): the larger of the samples and their oversampled interpolation.
    pub peak: f32,
    peaks: TruePeak,
}

/// Inter-sample peak detector in the spirit of ITU-R BS.1770 Annex 2: each channel is
/// interpolated with a 12-tap Hann-windowed sinc per phase, 4× below 96 kHz, 2× below
/// 192 kHz, not at all above.
struct TruePeak {
    phases: Vec<[f32; TAPS]>,
    history: Vec<[f32; TAPS]>,
    at: usize,
}
const TAPS: usize = 12;
impl TruePeak {
    fn new(rate: u32, channels: usize) -> Self {
        let factor = if rate < 96_000 {
            4
        } else if rate < 192_000 {
            2
        } else {
            1
        };
        let phases = (1..factor)
            .map(|p| {
                let d = f64::from(p) / f64::from(factor);
                let mut c = [0f64; TAPS];
                for (j, c) in c.iter_mut().enumerate() {
                    // Distance from tap j to the point between the two middle taps.
                    let a = (TAPS / 2 - 1) as f64 + d - j as f64;
                    let sinc = (std::f64::consts::PI * a).sin() / (std::f64::consts::PI * a);
                    let window = 0.5 + 0.5 * (std::f64::consts::PI * a / (TAPS / 2) as f64).cos();
                    *c = sinc * window;
                }
                let sum: f64 = c.iter().sum();
                c.map(|v| (v / sum) as f32)
            })
            .collect();
        Self {
            phases,
            history: vec![[0.; TAPS]; channels],
            at: 0,
        }
    }
    /// Adds one sample of `channel` (every channel of a frame, then `advance`) and returns
    /// the largest absolute interpolated value in the middle of the window.
    fn push(&mut self, channel: usize, x: f32) -> f32 {
        let h = &mut self.history[channel];
        h[self.at] = x;
        let mut peak = 0f32;
        for phase in &self.phases {
            let mut y = 0f32;
            for (j, c) in phase.iter().enumerate() {
                // Oldest sample first: the ring starts just after the newest one.
                y += c * h[(self.at + 1 + j) % TAPS];
            }
            peak = peak.max(y.abs());
        }
        peak
    }
    fn advance(&mut self) {
        self.at = (self.at + 1) % TAPS;
    }
}
impl Meter {
    pub fn new(rate: u32, channels: usize) -> Self {
        let channels = channels.max(1);
        let weights = if channels == 6 {
            vec![1., 1., 1., 0., 1.41, 1.41]
        } else {
            vec![1.; channels]
        };
        Self {
            rate,
            channels,
            filters: vec![k_weighting(f64::from(rate)); channels],
            weights,
            step: (rate as usize / 10).max(1),
            filled: 0,
            sum: 0.,
            steps: vec![],
            peak: 0.,
            peaks: TruePeak::new(rate, channels),
        }
    }
    pub fn push(&mut self, frames: &[f32]) {
        for frame in frames.chunks_exact(self.channels) {
            let mut energy = 0.;
            for (c, &x) in frame.iter().enumerate() {
                self.peak = self.peak.max(x.abs()).max(self.peaks.push(c, x));
                let [shelf, pass] = &mut self.filters[c];
                let y = pass.run(shelf.run(f64::from(x)));
                energy += self.weights[c] * y * y;
            }
            self.peaks.advance();
            self.sum += energy;
            self.filled += 1;
            if self.filled == self.step {
                self.steps.push(self.sum / self.step as f64);
                (self.sum, self.filled) = (0., 0);
            }
        }
    }
    /// Integrated loudness in LUFS, or None for silence or under 400 ms of audio.
    pub fn integrated(&self) -> Option<f64> {
        let lufs = |z: f64| -0.691 + 10. * z.log10();
        let blocks: Vec<f64> = self
            .steps
            .windows(4)
            .map(|w| w.iter().sum::<f64>() / 4.)
            .filter(|z| *z > 0. && lufs(*z) > -70.)
            .collect();
        if blocks.is_empty() {
            return None;
        }
        let gate = lufs(blocks.iter().sum::<f64>() / blocks.len() as f64) - 10.;
        let kept: Vec<f64> = blocks.into_iter().filter(|z| lufs(*z) > gate).collect();
        (!kept.is_empty()).then(|| lufs(kept.iter().sum::<f64>() / kept.len() as f64))
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
}

/// Gain in dB that brings `lufs` to the reference plus `preamp`; with `clip` prevention it is
/// limited so `peak` (linear true peak) stays ≤ 1.
pub fn gain(lufs: f64, peak: f64, preamp: f64, clip: bool) -> f64 {
    let mut gain = REFERENCE_LUFS - lufs + preamp;
    if clip && peak > 0. {
        gain = gain.min(-20. * peak.log10());
    }
    gain.clamp(-30., 24.)
}

/// Selecta's measurement of one track and its album, turned into a gain by `Gains::gain`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gains {
    pub track_lufs: f64,
    pub track_peak: f64,
    /// Equal to the track's until every untagged track of the album is measured.
    pub album_lufs: f64,
    pub album_peak: f64,
}
impl Gains {
    pub fn gain(&self, album: bool, preamp: f64, clip: bool) -> f64 {
        if album {
            gain(self.album_lufs, self.album_peak, preamp, clip)
        } else {
            gain(self.track_lufs, self.track_peak, preamp, clip)
        }
    }
}

const FILE_KEY: &str =
    "t.size||':'||t.mtime||CASE WHEN t.cue_index>0 THEN ':'||t.cue_start ELSE '' END";
const STALE: &str = "(l.track_id IS NULL OR l.version<?1 OR l.file_key<>(t.size||':'||t.mtime||CASE WHEN t.cue_index>0 THEN ':'||t.cue_start ELSE '' END) OR (l.error='Format not supported for analysis' AND lower(t.format) IN ('opus','ape','wv')))";
/// Formats Symphonia cannot decode, measured through the bundled mpv instead.
const MPV_FORMATS: [&str; 3] = ["opus", "ape", "wv"];
/// The bundled mpv, set when the worker starts.
static MPV: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Track and album loudness and true peak for a track measured by Selecta; None when it has its
/// own ReplayGain tags or has not been measured yet. The album values fall back to the track's
/// until every untagged track of the album is measured.
pub fn gains(db: &Connection, id: i64) -> Result<Option<Gains>> {
    let row: Option<(f64, f64, String)> = db
        .query_row(
            &format!("SELECT l.lufs,l.peak,t.album_key FROM library_tracks t JOIN track_loudness l ON l.track_id=t.id WHERE t.id=?2 AND NOT {STALE} AND l.tagged=0 AND l.lufs IS NOT NULL"),
            params![VERSION, id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(err)?;
    let Some((lufs, peak, album)) = row else {
        return Ok(None);
    };
    let mut q = db
        .prepare("SELECT t.duration,l.lufs,l.peak,l.track_id IS NOT NULL FROM library_tracks t LEFT JOIN track_loudness l ON l.track_id=t.id AND l.version>=?1 WHERE t.removed=0 AND t.album_key=?2")
        .map_err(err)?;
    let rows = q
        .query_map(params![VERSION, album], |r| {
            Ok((
                r.get::<_, f64>(0)?,
                r.get::<_, Option<f64>>(1)?,
                r.get::<_, Option<f64>>(2)?,
                r.get::<_, i64>(3)? != 0,
            ))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let (mut energy, mut seconds, mut album_peak, mut complete) = (0., 0., 0f64, true);
    for (duration, lufs, peak, done) in rows {
        match (lufs, peak) {
            (Some(l), Some(p)) => {
                let d = duration.max(1.);
                energy += d * 10f64.powf(l / 10.);
                seconds += d;
                album_peak = album_peak.max(p);
            }
            // Tagged, unreadable or silent tracks don't hold the album back; unmeasured ones do.
            _ if done => {}
            _ => complete = false,
        }
    }
    let (album_lufs, album_peak) = if complete && seconds > 0. {
        (10. * (energy / seconds).log10(), album_peak)
    } else {
        (lufs, peak)
    };
    Ok(Some(Gains {
        track_lufs: lufs,
        track_peak: peak,
        album_lufs,
        album_peak,
    }))
}

struct Pending {
    id: i64,
    root: String,
    relative: String,
    duration: f64,
    key: String,
    identity: String,
    offset: f64,
    cue: bool,
    lossless: bool,
    bit_depth: u32,
}

fn next(db: &Connection, after: i64) -> Result<Option<Pending>> {
    db.query_row(
        &format!("SELECT t.id,r.path,t.relative,t.duration,{FILE_KEY},t.file_identity,CASE WHEN t.cue_index>0 THEN t.cue_start ELSE 0 END,t.cue_index>0,{LOSSLESS},t.bit_depth FROM library_tracks t JOIN roots r ON r.id=t.root_id LEFT JOIN track_loudness l ON l.track_id=t.id WHERE t.removed=0 AND t.id>?2 AND {STALE} ORDER BY t.id LIMIT 1", LOSSLESS = query::LOSSLESS_SQL),
        params![VERSION, after],
        |r| {
            Ok(Pending {
                id: r.get(0)?,
                root: r.get(1)?,
                relative: r.get(2)?,
                duration: r.get(3)?,
                key: r.get(4)?,
                identity: r.get(5)?,
                offset: r.get(6)?,
                cue: r.get(7)?,
                lossless: r.get(8)?,
                bit_depth: r.get(9)?,
            })
        },
    )
    .optional()
    .map_err(err)
}

/// True when the file carries a ReplayGain track or album gain tag.
fn has_replaygain(file: &std::fs::File) -> bool {
    use std::io::{Seek, SeekFrom};
    let Ok(mut f) = file.try_clone() else {
        return false;
    };
    if f.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let Some(tagged) = lofty::probe::Probe::new(&mut f)
        .guess_file_type()
        .ok()
        .and_then(|p| p.read().ok())
    else {
        return false;
    };
    tagged.tags().iter().any(|t| {
        t.get_string(ItemKey::ReplayGainTrackGain).is_some()
            || t.get_string(ItemKey::ReplayGainAlbumGain).is_some()
    })
}

/// Measures the next stale track after `after`; returns its id (also when skipped because
/// its file is offline or replaced), or None when nothing is left past `after`.
pub fn step(lib: &Library, after: i64, pace: u32) -> Result<Option<i64>> {
    let Some(p) = next(&*lib.connect()?, after)? else {
        return Ok(None);
    };
    let Ok(file) = safe_fs::for_playback(Path::new(&p.root), &p.relative) else {
        return Ok(Some(p.id));
    };
    if !p.identity.is_empty() && reliability::identity(&file._file)? != p.identity {
        return Ok(Some(p.id));
    }
    let tagged = has_replaygain(&file._file);
    let extension = Path::new(&p.relative)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    let seconds = if p.cue { p.duration } else { f64::INFINITY };
    let mut meter: Option<Meter> = None;
    let mut analyzer: Option<quality::Analyzer> = None;
    let decoded = file
        ._file
        .try_clone()
        .and_then(|mut f| {
            // Clones share the cursor, which the tag check left elsewhere.
            use std::io::{Seek, SeekFrom};
            f.seek(SeekFrom::Start(0)).map(|_| f)
        })
        .map_err(err)
        .and_then(|f| {
            let mut sink = |frames: &[f32], channels: usize, rate: u32| {
                if meter
                    .as_ref()
                    .is_none_or(|m| m.channels != channels || m.rate() != rate)
                {
                    // A format change mid-stream is rare; start over rather than mix.
                    meter = Some(Meter::new(rate, channels));
                    analyzer = Some(quality::Analyzer::new(rate, channels));
                }
                meter.as_mut().expect("meter was just set").push(frames);
                analyzer
                    .as_mut()
                    .expect("analyzer was just set")
                    .push(frames);
            };
            match (MPV.get(), extension.as_deref()) {
                (Some(mpv), Some(ext)) if MPV_FORMATS.contains(&ext) => {
                    // mpv pads the stream's end, so read no more than the track's length.
                    let length = if p.duration > 0. { p.duration } else { seconds };
                    decode_frames_mpv(mpv, &file.path, p.offset, length, pace, &mut sink)
                }
                _ => decode_frames(f, extension.as_deref(), p.offset, seconds, pace, &mut sink),
            }
            .map_err(Error::from)
        });
    drop(file);
    let findings = analyzer
        .filter(|_| decoded.is_ok())
        .map(quality::Analyzer::finish);
    let suspect = findings
        .as_ref()
        .map_or(0, |f| quality::verdict(f, p.lossless, p.bit_depth));
    // Tagged files keep mpv's own gain: no loudness and no error recorded for them.
    let loudness: Result<Option<(f64, f64)>> = if tagged {
        Ok(None)
    } else {
        decoded.and_then(|()| {
            let m = meter.ok_or("Could not decode")?;
            m.integrated()
                .map(|l| Some((l, f64::from(m.peak))))
                .ok_or_else(|| "Too short or silent".into())
        })
    };
    let now = now().parse::<i64>().unwrap_or(0);
    crate::sqlite::retry_busy(|| {
        let db = lib.connect()?;
        let (lufs, peak, error) = match &loudness {
            Ok(Some((l, p))) => (Some(*l), Some(*p), None),
            Ok(None) => (None, None, None),
            Err(e) => (None, None, Some(e.message())),
        };
        db.execute(
            "INSERT OR REPLACE INTO track_loudness(track_id,file_key,version,analyzed_at,tagged,lufs,peak,error,dr,cutoff,suspect) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                p.id,
                p.key,
                VERSION,
                now,
                tagged,
                lufs,
                peak,
                error,
                findings.and_then(|f| f.dr),
                findings.and_then(|f| f.cutoff),
                suspect
            ],
        )
        .map(|_| ())
        .map_err(err)
    })?;
    Ok(Some(p.id))
}

/// The loudness and quality pass has its own switch. Until it is set, it follows the mood
/// analysis switch, which used to cover both.
pub fn paused(db: &Connection) -> bool {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='loudness_paused'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .map_or_else(|_| features::paused(db), |v| v != 0)
}
pub fn set_paused(lib: &Library, paused: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT INTO library_meta VALUES('loudness_paused',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [paused as i64],
        )
        .map(|_| ())
        .map_err(err)
}

pub fn status(db: &Connection) -> Result<Value> {
    let (total, stale, tagged, failed): (i64, i64, i64, i64) = db
        .query_row(
            &format!("SELECT count(*),coalesce(sum({STALE}),0),coalesce(sum(NOT {STALE} AND l.tagged=1),0),coalesce(sum(NOT {STALE} AND l.error IS NOT NULL),0) FROM library_tracks t LEFT JOIN track_loudness l ON l.track_id=t.id WHERE t.removed=0"),
            [VERSION],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(err)?;
    Ok(json!({
        "total": total,
        "measured": total - stale - tagged - failed,
        "tagged": tagged,
        "failed": failed,
        "pending": stale,
        "paused": paused(db),
        "active": ACTIVE.load(Ordering::Relaxed),
    }))
}

/// Background worker. Has its own pause switch and waits while mood analysis is working,
/// scans run or library jobs hold the library; otherwise the same pacing rules.
pub fn start(lib: &Arc<Library>, stop: Arc<AtomicBool>, mpv: &Path) {
    let _ = MPV.set(mpv.to_owned());
    let weak = Arc::downgrade(lib);
    std::thread::spawn(move || {
        unsafe {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
            };
            SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
        let wait = |secs: u64| {
            for _ in 0..secs * 4 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        };
        wait(30);
        let (mut after, mut progressed) = (0i64, false);
        while !stop.load(Ordering::Relaxed) {
            let Some(lib) = weak.upgrade() else { break };
            let listening = now().parse::<u64>().unwrap_or(0)
                < crate::session::Session::audible_at() + QUIET_SECS;
            let blocked = features::working()
                || lib.busy.load(Ordering::Relaxed)
                || lib.scanning.load(Ordering::SeqCst) > 0
                || lib.connect().map(|db| paused(&db)).unwrap_or(true);
            if blocked {
                ACTIVE.store(false, Ordering::Relaxed);
                drop(lib);
                wait(3);
                continue;
            }
            ACTIVE.store(true, Ordering::Relaxed);
            let pace = if listening { PACE_PLAYING } else { PACE };
            match step(&lib, after, pace) {
                Ok(Some(id)) => {
                    after = id;
                    progressed = true;
                    drop(lib);
                    wait(if listening { 4 } else { 1 });
                }
                Ok(None) => {
                    ACTIVE.store(false, Ordering::Relaxed);
                    if let Ok(db) = lib.connect() {
                        let _ = db.execute(
                            "DELETE FROM track_loudness WHERE track_id NOT IN (SELECT id FROM library_tracks)",
                            [],
                        );
                    }
                    drop(lib);
                    wait(if after > 0 && progressed { 5 } else { 30 });
                    (after, progressed) = (0, false);
                }
                Err(_) => {
                    ACTIVE.store(false, Ordering::Relaxed);
                    drop(lib);
                    wait(10);
                }
            }
        }
        ACTIVE.store(false, Ordering::Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(rate: u32, channels: usize, seconds: f32, amplitude: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .flat_map(|n| {
                let x = (n as f32 / rate as f32 * 997. * std::f32::consts::TAU).sin() * amplitude;
                std::iter::repeat_n(x, channels)
            })
            .collect()
    }
    #[test]
    fn meter_matches_bs1770_reference_tones() {
        // A 997 Hz sine at 0 dBFS in one channel reads −3.01 LUFS; in both, 0 LUFS.
        for (rate, channels, amplitude, expected) in [
            (48_000, 1, 1.0, -3.01),
            (48_000, 2, 1.0, 0.0),
            (44_100, 2, 0.1, -20.0),
            (96_000, 2, 0.1, -20.0),
        ] {
            let mut m = Meter::new(rate, channels);
            m.push(&sine(rate, channels, 5., amplitude));
            let l = m.integrated().unwrap();
            assert!(
                (l - expected).abs() < 0.1,
                "{rate} Hz {channels} ch: {l} LUFS, expected {expected}"
            );
            assert!((f64::from(m.peak) - f64::from(amplitude)).abs() < 1e-3);
        }
        // Gating: a long silence (below the absolute gate) does not drag the result down.
        let mut m = Meter::new(48_000, 2);
        m.push(&sine(48_000, 2, 3., 0.1));
        m.push(&vec![0.; 48_000 * 2 * 20]);
        // Only the three blocks straddling the end of the tone count, at a slightly lower level.
        assert!((m.integrated().unwrap() + 20.).abs() < 0.3);
        let mut silent = Meter::new(48_000, 2);
        silent.push(&vec![0.; 48_000 * 2 * 2]);
        assert_eq!(silent.integrated(), None);
    }
    #[test]
    fn gain_targets_the_reference_and_never_clips() {
        assert!((gain(-23., 0.1, 0., true) - 5.).abs() < 1e-9);
        assert!((gain(-8., 1., 0., true) + 10.).abs() < 1e-9);
        // A quiet track with a hot peak is only raised as far as the peak allows (−6 dBFS → +6 dB).
        assert!((gain(-30., 0.5, 0., true) - 20. * 2f64.log10()).abs() < 1e-9);
        // The preamp adds on top, still under the peak limit unless clipping is allowed.
        assert!((gain(-23., 0.1, 3., true) - 8.).abs() < 1e-9);
        assert!((gain(-30., 0.5, 0., false) - 12.).abs() < 1e-9);
        assert!(gain(-18., 1.0, 6., true).abs() < 1e-9);
        assert!((gain(-18., 1.0, 6., false) - 6.).abs() < 1e-9);
    }
    #[test]
    fn true_peak_finds_inter_sample_overs() {
        // fs/4 at 45 degrees: every sample is ±0.707 but the wave reaches 1.0 between them.
        for rate in [44_100u32, 48_000] {
            let tone: Vec<f32> = (0..rate)
                .map(|n| {
                    (std::f32::consts::FRAC_PI_2 * n as f32 + std::f32::consts::FRAC_PI_4).sin()
                })
                .collect();
            let mut m = Meter::new(rate, 1);
            m.push(&tone);
            assert!((0.98..1.02).contains(&m.peak), "{rate} Hz: {}", m.peak);
        }
        // An ordinary low tone: the true peak is the sample peak.
        let mut m = Meter::new(48_000, 2);
        m.push(&sine(48_000, 2, 2., 0.5));
        assert!((m.peak - 0.5).abs() < 0.005, "{}", m.peak);
    }
    fn write_tone(path: &Path, amplitude: f32) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for x in sine(44_100, 1, 4., amplitude) {
            w.write_sample((x * 32767.) as i16).unwrap();
        }
        w.finalize().unwrap();
    }
    #[test]
    fn worker_measures_untagged_tracks_and_builds_album_gain() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/loudness-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let music = profile.join("generated").join("music");
        std::fs::create_dir_all(&music).unwrap();
        let music = std::fs::canonicalize(&music).unwrap();
        write_tone(&music.join("quiet.wav"), 0.0316); // about −33 LUFS
        write_tone(&music.join("loud.wav"), 0.5); // about −9 LUFS
        write_tone(&music.join("tagged.wav"), 0.5);
        {
            use lofty::{
                config::WriteOptions,
                tag::{Tag, TagExt, TagType},
            };
            let mut tag = Tag::new(TagType::Id3v2);
            tag.insert_text(ItemKey::ReplayGainTrackGain, "-3.00 dB".into());
            tag.save_to_path(music.join("tagged.wav"), WriteOptions::default())
                .unwrap();
        }
        let db = lib.connect().unwrap();
        db.execute(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,?1,?2,'music','ready')",
            params![music.to_string_lossy(), path_key(&music.to_string_lossy())],
        )
        .unwrap();
        db.execute(
            "INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','music')",
            [],
        )
        .unwrap();
        // A "24/96" file that is really 16-bit audio with nothing above 21 kHz.
        {
            use super::quality::tests::{program, quantize16};
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 96_000,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            };
            let mut w = hound::WavWriter::create(music.join("fake.wav"), spec).unwrap();
            for x in quantize16(&program(96_000, 5., 21_000., 0.8)) {
                w.write_sample((x * 8_388_608.) as i32).unwrap();
            }
            w.finalize().unwrap();
        }
        for (id, name, bits, album) in [
            (1, "quiet.wav", 16, "k"),
            (2, "loud.wav", 16, "k"),
            (3, "tagged.wav", 16, "k"),
            (4, "fake.wav", 24, "f"),
        ] {
            db.execute(
                "INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen,duration,bit_depth,sample_rate) VALUES(?1,1,1,?2,?2,'',1,'1','1',?2,'a','b','a','g','wav','ok',?4,'','','','','','',1,4,?3,44100)",
                params![id, name, bits, album],
            )
            .unwrap();
        }
        assert_eq!(step(&lib, 0, 0).unwrap(), Some(1));
        // Until the whole album is measured, the album gain is the track's own.
        let g = gains(&db, 1).unwrap().unwrap();
        let (track, album) = (g.gain(false, 0., true), g.gain(true, 0., true));
        assert!((track - 15.).abs() < 0.2, "quiet track gain {track}");
        assert_eq!(track, album);
        assert_eq!(step(&lib, 1, 0).unwrap(), Some(2));
        assert_eq!(step(&lib, 2, 0).unwrap(), Some(3));
        assert_eq!(step(&lib, 3, 0).unwrap(), Some(4));
        assert_eq!(step(&lib, 4, 0).unwrap(), None);
        // Every track gets a DR score, tagged ones too; a steady sine reads about 0.
        let analysed = |id: i64| -> (Option<f64>, Option<f64>, u8) {
            db.query_row(
                "SELECT dr,cutoff,suspect FROM track_loudness WHERE track_id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        for id in [1, 2, 3] {
            let (dr, _, suspect) = analysed(id);
            assert!(dr.unwrap().abs() < 0.5, "track {id} dr {dr:?}");
            assert_eq!(suspect, 0);
        }
        let (dr, cutoff, suspect) = analysed(4);
        assert!(dr.is_some() && cutoff.unwrap() < 24_500., "{cutoff:?}");
        assert_eq!(suspect, super::quality::UPSAMPLED | super::quality::PADDED);
        let p = query::predicate(
            &db,
            &query::Filter {
                quality: Some("suspect".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let flagged: Vec<i64> = db
            .prepare(&format!(
                "SELECT t.id FROM library_tracks t WHERE {}",
                p.sql
            ))
            .unwrap()
            .query_map(rusqlite::params_from_iter(&p.values), |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(flagged, [4]);
        let g = gains(&db, 2).unwrap().unwrap();
        let (loud, loud_album) = (g.gain(false, 0., true), g.gain(true, 0., true));
        assert!((loud + 9.).abs() < 0.2, "loud track gain {loud}");
        // Album: energy mean of −33 and −9 LUFS is about −12 LUFS, so about −6 dB for both.
        let quiet_album = gains(&db, 1).unwrap().unwrap().gain(true, 0., true);
        assert!((loud_album + 6.).abs() < 0.2, "album gain {loud_album}");
        assert_eq!(quiet_album, loud_album);
        // A file with its own ReplayGain tags is left to mpv.
        assert_eq!(gains(&db, 3).unwrap(), None);
        let s = status(&db).unwrap();
        assert_eq!(
            (
                s["measured"].as_i64(),
                s["tagged"].as_i64(),
                s["pending"].as_i64()
            ),
            (Some(3), Some(1), Some(0))
        );
        // A changed file is measured again and loses its gain meanwhile.
        db.execute("UPDATE library_tracks SET size=2 WHERE id=1", [])
            .unwrap();
        assert_eq!(gains(&db, 1).unwrap(), None);
        assert_eq!(status(&db).unwrap()["pending"], 1);
        // Its own switch; until set, it follows the old shared mood switch.
        assert_eq!(status(&db).unwrap()["paused"], false);
        features::set_paused(&lib, true).unwrap();
        assert!(paused(&db));
        set_paused(&lib, false).unwrap();
        assert!(!paused(&db) && features::paused(&db));
        set_paused(&lib, true).unwrap();
        assert_eq!(status(&db).unwrap()["paused"], true);
        drop(db);
        drop(lib);
        let _ = std::fs::remove_dir_all(&profile);
    }
}
