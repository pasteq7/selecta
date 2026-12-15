//! Background audio analysis for mood-based mixes. One excerpt per track is decoded in-process
//! (Symphonia, read-only, paced to a low duty cycle, no child process or temp file) and reduced
//! to a few raw features: tempo,
//! loudness, dynamics, onset density, spectral flux, brightness, bass share and flatness.
//! Rows are keyed on size and mtime plus `VERSION`, so changed files and a better algorithm
//! are re-analysed; everything else is done once. Scores relative to the library come later.
use super::*;
use crate::spectrum::{decode_native, fft, RATE};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::f32::consts::TAU;

/// Bump when `analyze` changes so every track is analysed again.
/// 2: in-process decoding (slightly different resampling than v1's mpv decode).
pub const VERSION: i64 = 2;
/// Seconds decoded per track.
const EXCERPT: u32 = 60;
/// Analysis slows down while music plays and for this long after it stops.
const QUIET_SECS: u64 = 20;
/// Sleep per unit of decoding work (20% duty), and while music plays (10% duty).
const PACE: u32 = 4;
const PACE_PLAYING: u32 = 9;
const N: usize = 1024;
const HOP: usize = 480;
const FPS: f32 = RATE as f32 / HOP as f32;
const FLUX_BANDS: usize = 24;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static LISTENING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq)]
pub struct Features {
    pub tempo: f32,
    pub tempo_confidence: f32,
    /// Gated mean level, dBFS.
    pub loudness: f32,
    /// Spread of 1-second levels (95th − 10th percentile), dB.
    pub dynamics: f32,
    /// Onsets per second.
    pub density: f32,
    /// Mean onset strength.
    pub flux: f32,
    /// Spectral centroid, Hz.
    pub brightness: f32,
    /// Share of power below 150 Hz.
    pub bass: f32,
    /// Spectral flatness 100 Hz–8 kHz (0 tonal … 1 noise).
    pub flatness: f32,
}

pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS track_features(track_id INTEGER PRIMARY KEY,file_key TEXT NOT NULL,version INTEGER NOT NULL,analyzed_at INTEGER NOT NULL,error TEXT,tempo REAL,tempo_confidence REAL,loudness REAL,dynamics REAL,density REAL,flux REAL,brightness REAL,bass REAL,flatness REAL);")
        .map_err(err)
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * p).round() as usize]
}

/// Features of mono PCM at `RATE`; None when shorter than 5 s or silent.
pub fn analyze(samples: &[f32]) -> Option<Features> {
    if samples.len() < RATE as usize * 5 {
        return None;
    }
    // Levels in 1-second blocks.
    let mut blocks: Vec<f32> = samples
        .chunks(RATE as usize)
        .filter(|c| c.len() * 2 >= RATE as usize)
        .map(|c| c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32)
        .filter(|p| *p > 1e-6) // −60 dBFS gate
        .collect();
    if blocks.len() < 3 {
        return None;
    }
    let loudness = 10. * (blocks.iter().sum::<f32>() / blocks.len() as f32).log10();
    for b in &mut blocks {
        *b = 10. * b.log10();
    }
    blocks.sort_by(|a, b| a.total_cmp(b));
    let dynamics = percentile(&blocks, 0.95) - percentile(&blocks, 0.10);

    let window: Vec<f32> = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
        .collect();
    let twiddle: Vec<(f32, f32)> = (0..N / 2)
        .map(|k| {
            let a = -TAU * k as f32 / N as f32;
            (a.cos(), a.sin())
        })
        .collect();
    let bin_hz = RATE as f32 / N as f32;
    let bin = |hz: f32| ((hz / bin_hz).round() as usize).clamp(1, N / 2);
    let (bass_hi, flat_lo, flat_hi) = (bin(150.), bin(100.), bin(8000.));
    let edges: Vec<usize> = {
        let mut e: Vec<usize> = (0..=FLUX_BANDS)
            .map(|b| bin(60. * (10000f32 / 60.).powf(b as f32 / FLUX_BANDS as f32)))
            .collect();
        for b in 1..=FLUX_BANDS {
            e[b] = e[b].max(e[b - 1] + 1);
        }
        e
    };
    let (mut re, mut im) = (vec![0f32; N], vec![0f32; N]);
    let mut power = vec![0f32; N / 2];
    let mut prev = [0f32; FLUX_BANDS];
    let mut onset = Vec::with_capacity(samples.len() / HOP);
    let (mut total, mut low, mut weighted_hz, mut flat_sum, mut flat_weight) =
        (0f64, 0f64, 0f64, 0f64, 0f64);
    for (f, start) in (0..samples.len().saturating_sub(N))
        .step_by(HOP)
        .enumerate()
    {
        for i in 0..N {
            re[i] = samples[start + i] * window[i];
            im[i] = 0.;
        }
        fft(&mut re, &mut im, &twiddle);
        for k in 0..N / 2 {
            power[k] = re[k] * re[k] + im[k] * im[k];
        }
        let frame: f32 = power[1..].iter().sum();
        if frame > 1e-4 {
            total += frame as f64;
            low += power[1..bass_hi].iter().sum::<f32>() as f64;
            weighted_hz += power[1..]
                .iter()
                .enumerate()
                .map(|(k, p)| (k + 1) as f32 * bin_hz * p)
                .sum::<f32>() as f64;
            let band = &power[flat_lo..flat_hi];
            let geo = band.iter().map(|p| (p + 1e-12).ln()).sum::<f32>() / band.len() as f32;
            let arith = band.iter().sum::<f32>() / band.len() as f32 + 1e-12;
            flat_sum += (geo.exp() / arith) as f64 * frame as f64;
            flat_weight += frame as f64;
        }
        let mut rise = 0.;
        for b in 0..FLUX_BANDS {
            let level = (1. + 100. * power[edges[b]..edges[b + 1]].iter().sum::<f32>()).ln();
            if f > 0 {
                rise += (level - prev[b]).max(0.);
            }
            prev[b] = level;
        }
        onset.push(rise / FLUX_BANDS as f32);
    }
    if total <= 0. || onset.len() < FPS as usize * 4 {
        return None;
    }
    let flux = onset.iter().sum::<f32>() / onset.len() as f32;
    // Onset envelope minus its local mean (±0.5 s), so sustained loudness doesn't count.
    let reach = (FPS / 2.) as usize;
    let mut prefix = vec![0f32; onset.len() + 1];
    for (i, o) in onset.iter().enumerate() {
        prefix[i + 1] = prefix[i] + o;
    }
    let novelty: Vec<f32> = (0..onset.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(reach), (i + reach + 1).min(onset.len()));
            (onset[i] - (prefix[b] - prefix[a]) / (b - a) as f32).max(0.)
        })
        .collect();
    let spread = (novelty.iter().map(|n| n * n).sum::<f32>() / novelty.len() as f32).sqrt();
    let mut peaks = 0;
    let mut last = usize::MAX;
    for i in 1..novelty.len() - 1 {
        // The absolute floor keeps steady material from counting noise-level wiggles.
        if novelty[i] > (spread * 1.5).max(0.05)
            && novelty[i] >= novelty[i - 1]
            && novelty[i] > novelty[i + 1]
            && (last == usize::MAX || i - last >= 3)
        {
            peaks += 1;
            last = i;
        }
    }
    let density = peaks as f32 / (onset.len() as f32 / FPS);
    // Light smoothing so beats that fall between frames still line up at their true lag.
    let smooth: Vec<f32> = (0..novelty.len())
        .map(|i| {
            let at = |j: isize| novelty.get(j as usize).copied().unwrap_or(0.);
            let i = i as isize;
            (at(i - 2) + 2. * at(i - 1) + 3. * at(i) + 2. * at(i + 1) + at(i + 2)) / 9.
        })
        .collect();
    let (tempo, tempo_confidence) = tempo(&smooth);
    Some(Features {
        tempo,
        tempo_confidence,
        loudness,
        dynamics,
        density,
        flux,
        brightness: (weighted_hz / total) as f32,
        bass: (low / total) as f32,
        flatness: (flat_sum / flat_weight.max(1e-12)) as f32,
    })
}

/// Autocorrelation of the novelty curve over 60–200 BPM, preferring ~120 BPM to tame
/// half/double errors. Confidence is the chosen lag's correlation relative to lag 0.
fn tempo(novelty: &[f32]) -> (f32, f32) {
    let ac = |lag: usize| -> f32 {
        if lag >= novelty.len() {
            return 0.;
        }
        novelty[..novelty.len() - lag]
            .iter()
            .zip(&novelty[lag..])
            .map(|(a, b)| a * b)
            .sum::<f32>()
            / (novelty.len() - lag) as f32
    };
    let zero = ac(0);
    if zero <= 0. {
        return (0., 0.);
    }
    let (lo, hi) = (
        (60. * FPS / 200.) as usize,
        (60. * FPS / 60.).ceil() as usize,
    );
    let score = |lag: usize| ac(lag) + 0.5 * ac(lag * 2);
    let mut best = (lo, f32::MIN);
    for lag in lo..=hi {
        let bpm = 60. * FPS / lag as f32;
        let prior = (-0.5 * ((bpm / 120.).log2() / 0.9).powi(2)).exp();
        let s = score(lag) * prior;
        if s > best.1 {
            best = (lag, s);
        }
    }
    let lag = best.0;
    // Parabolic refinement between neighbouring lags.
    let (a, b, c) = (ac(lag - 1), ac(lag), ac(lag + 1));
    let shift = if a - 2. * b + c < 0. {
        (0.5 * (a - c) / (a - 2. * b + c)).clamp(-0.5, 0.5)
    } else {
        0.
    };
    (60. * FPS / (lag as f32 + shift), (b / zero).clamp(0., 1.))
}

struct Pending {
    id: i64,
    root: String,
    relative: String,
    duration: f64,
    key: String,
    identity: String,
    /// Where the track starts inside its file (CUE sheets); 0 otherwise.
    offset: f64,
}

const FILE_KEY: &str =
    "t.size||':'||t.mtime||CASE WHEN t.cue_index>0 THEN ':'||t.cue_start ELSE '' END";
const STALE: &str = "(f.track_id IS NULL OR f.version<?1 OR f.file_key<>(t.size||':'||t.mtime||CASE WHEN t.cue_index>0 THEN ':'||t.cue_start ELSE '' END))";

fn next(db: &Connection, after: i64) -> Result<Option<Pending>> {
    db.query_row(
        &format!("SELECT t.id,r.path,t.relative,t.duration,{FILE_KEY},t.file_identity,CASE WHEN t.cue_index>0 THEN t.cue_start ELSE 0 END FROM library_tracks t JOIN roots r ON r.id=t.root_id LEFT JOIN track_features f ON f.track_id=t.id WHERE t.removed=0 AND t.id>?2 AND {STALE} ORDER BY t.id LIMIT 1"),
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
            })
        },
    )
    .optional()
    .map_err(err)
}

/// Analyses the next stale track after `after`. Returns its id (also when it was skipped
/// because its file is offline or replaced), or None when nothing is left past `after`.
/// `pace` is passed to the decoder (sleep per unit of work; 0 = full speed).
pub fn step(lib: &Library, after: i64, pace: u32) -> Result<Option<i64>> {
    let Some(p) = next(&*lib.connect()?, after)? else {
        return Ok(None);
    };
    // Offline or replaced files are left for a later pass; nothing is recorded.
    let Ok(file) = safe_fs::for_playback(Path::new(&p.root), &p.relative) else {
        return Ok(Some(p.id));
    };
    if !p.identity.is_empty() && reliability::identity(&file._file)? != p.identity {
        return Ok(Some(p.id));
    }
    let excerpt = EXCERPT as f64;
    let start = if p.duration > 150. {
        p.duration * 0.2
    } else if p.duration > excerpt {
        (p.duration - excerpt) / 2.
    } else {
        0.
    };
    let start = start + p.offset;
    let extension = Path::new(&p.relative)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    let result = file
        ._file
        .try_clone()
        .map_err(err)
        .and_then(|f| {
            Ok(decode_native(
                f,
                extension.as_deref(),
                start,
                EXCERPT as f64,
                pace,
            )?)
        })
        .and_then(|s| analyze(&s).ok_or_else(|| "Too short or silent".into()));
    drop(file);
    let now = now().parse::<i64>().unwrap_or(0);
    crate::sqlite::retry_busy(|| {
        let db = lib.connect()?;
        match &result {
            Ok(f) => db.execute(
                "INSERT OR REPLACE INTO track_features VALUES(?1,?2,?3,?4,NULL,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![p.id, p.key, VERSION, now, f.tempo, f.tempo_confidence, f.loudness, f.dynamics, f.density, f.flux, f.brightness, f.bass, f.flatness],
            ),
            Err(e) => db.execute(
                "INSERT OR REPLACE INTO track_features(track_id,file_key,version,analyzed_at,error) VALUES(?1,?2,?3,?4,?5)",
                params![p.id, p.key, VERSION, now, e.message()],
            ),
        }
        .map_err(err)
    })?;
    Ok(Some(p.id))
}

/// True while the worker is analysing (not waiting, paused or done).
pub fn working() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}
pub fn paused(db: &Connection) -> bool {
    db.query_row(
        "SELECT value FROM library_meta WHERE key='analysis_paused'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|v| v != 0)
}
pub fn set_paused(lib: &Library, paused: bool) -> Result<()> {
    lib.connect()?
        .execute(
            "INSERT INTO library_meta VALUES('analysis_paused',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [paused as i64],
        )
        .map(|_| ())
        .map_err(err)
}

pub fn status(lib: &Library) -> Result<Value> {
    let db = lib.connect()?;
    let (total, stale, failed): (i64, i64, i64) = db
        .query_row(
            &format!("SELECT count(*),coalesce(sum({STALE}),0),coalesce(sum(NOT {STALE} AND f.error IS NOT NULL),0) FROM library_tracks t LEFT JOIN track_features f ON f.track_id=t.id WHERE t.removed=0"),
            [VERSION],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    Ok(json!({
        "total": total,
        "analyzed": total - stale - failed,
        "failed": failed,
        "pending": stale,
        "paused": paused(&db),
        "loudness": super::loudness::status(&db)?,
        "popularity": super::popularity::status(&db)?,
        "active": ACTIVE.load(Ordering::Relaxed),
        "listening": LISTENING.load(Ordering::Relaxed),
    }))
}

/// Background worker: runs at half pace with longer gaps while music plays (or just after),
/// waits out scans and library jobs, honours pause, and sleeps when done. Its thread runs in Windows background
/// mode (lowest CPU, I/O and memory priority) and decodes in short, spaced-out slices.
pub fn start(lib: &Arc<Library>, stop: Arc<AtomicBool>) {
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
        // Let startup (window, scan resume, path sync) settle first.
        wait(20);
        let (mut after, mut progressed) = (0i64, false);
        while !stop.load(Ordering::Relaxed) {
            let Some(lib) = weak.upgrade() else { break };
            let listening = now().parse::<u64>().unwrap_or(0)
                < crate::session::Session::audible_at() + QUIET_SECS;
            LISTENING.store(listening, Ordering::Relaxed);
            let blocked = lib.busy.load(Ordering::Relaxed)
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
                    // Spread the work out so it never runs as a sustained load.
                    wait(if listening { 4 } else { 1 });
                }
                Ok(None) => {
                    ACTIVE.store(false, Ordering::Relaxed);
                    if let Ok(db) = lib.connect() {
                        let _ = db.execute(
                            "DELETE FROM track_features WHERE track_id NOT IN (SELECT id FROM library_tracks)",
                            [],
                        );
                    }
                    drop(lib);
                    // A pass that found work starts over at once (offline tracks were skipped);
                    // otherwise check for new or changed files now and then.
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
    fn clicks(bpm: f32, seconds: f32, level: f32) -> Vec<f32> {
        let period = (RATE as f32 * 60. / bpm) as usize;
        let mut seed = 1u32;
        (0..(RATE as f32 * seconds) as usize)
            .map(|n| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5;
                let t = n % period;
                let hit = if t < 600 {
                    (-(t as f32) / 120.).exp()
                } else {
                    0.
                };
                level * (hit * noise * 2. + 0.02 * (n as f32 / RATE as f32 * 220. * TAU).sin())
            })
            .collect()
    }
    fn tone(hz: f32, seconds: f32, level: f32) -> Vec<f32> {
        (0..(RATE as f32 * seconds) as usize)
            .map(|n| level * (n as f32 / RATE as f32 * hz * TAU).sin())
            .collect()
    }
    #[test]
    fn click_tracks_find_their_tempo_and_density() {
        for bpm in [90f32, 120., 140.] {
            let f = analyze(&clicks(bpm, 30., 0.8)).unwrap();
            assert!((f.tempo - bpm).abs() < 4., "{bpm} BPM read as {}", f.tempo);
            assert!(
                f.tempo_confidence > 0.3,
                "{bpm}: confidence {}",
                f.tempo_confidence
            );
            assert!(
                (f.density - bpm / 60.).abs() < 0.5,
                "{bpm}: density {}",
                f.density
            );
        }
    }
    #[test]
    fn tones_and_noise_differ_in_character() {
        let low = analyze(&tone(80., 20., 0.5)).unwrap();
        let high = analyze(&tone(4000., 20., 0.5)).unwrap();
        let quiet = analyze(&tone(80., 20., 0.05)).unwrap();
        let busy = analyze(&clicks(120., 20., 0.8)).unwrap();
        assert!(low.bass > 0.9 && high.bass < 0.05);
        assert!(low.brightness < 200. && high.brightness > 3000.);
        assert!((low.loudness - quiet.loudness - 20.).abs() < 1.);
        assert!(low.dynamics < 1.);
        assert!(busy.flatness > low.flatness && busy.flux > low.flux);
        assert!(low.density < 0.5);
        assert!(analyze(&tone(440., 3., 0.5)).is_none());
        assert!(analyze(&vec![0.; RATE as usize * 20]).is_none());
    }
    #[test]
    fn stereo_files_decode_in_process_with_seek_and_resampling() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/decode-{}-{}",
            std::process::id(),
            now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("stereo.wav");
        let mut w = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 2,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        // 40 s of 120 BPM clicks generated at RATE, written at 44.1 kHz by sample-and-hold.
        let source = clicks(120., 40., 0.8);
        for n in 0..44100 * 40 {
            let v =
                (source[(n as u64 * RATE as u64 / 44100) as usize].clamp(-1., 1.) * 30000.) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let samples =
            decode_native(std::fs::File::open(&wav).unwrap(), Some("wav"), 10., 20., 0).unwrap();
        assert!(
            (samples.len() as i64 - 20 * RATE as i64).abs() < 100,
            "{}",
            samples.len()
        );
        let f = analyze(&samples).unwrap();
        assert!((f.tempo - 120.).abs() < 4., "tempo {}", f.tempo);
        // Past the end: only what is left.
        let tail =
            decode_native(std::fs::File::open(&wav).unwrap(), Some("wav"), 35., 20., 0).unwrap();
        assert!(
            (tail.len() as i64 - 5 * RATE as i64).abs() < 2000,
            "{}",
            tail.len()
        );
        std::fs::write(dir.join("junk.bin"), b"not audio").unwrap();
        assert!(decode_native(
            std::fs::File::open(dir.join("junk.bin")).unwrap(),
            None,
            0.,
            10.,
            0
        )
        .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn worker_steps_record_features_errors_and_skip_missing_files() {
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/features-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&profile).unwrap();
        let music = profile.join("generated").join("music");
        std::fs::create_dir_all(&music).unwrap();
        let music = std::fs::canonicalize(&music).unwrap();
        let mut w = hound::WavWriter::create(
            music.join("beat.wav"),
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for s in clicks(120., 20., 0.8) {
            w.write_sample((s.clamp(-1., 1.) * 32000.) as i16).unwrap();
        }
        w.finalize().unwrap();
        std::fs::write(music.join("broken.wav"), b"not audio at all").unwrap();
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
        for (id, name) in [(1, "beat.wav"), (2, "broken.wav"), (3, "gone.wav")] {
            db.execute(
                "INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(?1,1,1,?2,?2,'',1,'1','1',?2,'a','b','a','g','wav','ok','k','','','','','','',1)",
                params![id, name],
            )
            .unwrap();
        }
        assert_eq!(status(&lib).unwrap()["pending"], 3);
        assert_eq!(step(&lib, 0, 0).unwrap(), Some(1));
        assert_eq!(step(&lib, 1, 0).unwrap(), Some(2));
        assert_eq!(step(&lib, 2, 0).unwrap(), Some(3));
        assert_eq!(step(&lib, 3, 0).unwrap(), None);
        let tempo: f64 = db
            .query_row(
                "SELECT tempo FROM track_features WHERE track_id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!((tempo - 120.).abs() < 4., "tempo {tempo}");
        let s = status(&lib).unwrap();
        assert_eq!(
            (
                s["analyzed"].as_i64(),
                s["failed"].as_i64(),
                s["pending"].as_i64()
            ),
            (Some(1), Some(1), Some(1))
        );
        // A changed file is analysed again.
        db.execute("UPDATE library_tracks SET size=2 WHERE id=1", [])
            .unwrap();
        assert_eq!(status(&lib).unwrap()["pending"], 2);
        set_paused(&lib, true).unwrap();
        assert_eq!(status(&lib).unwrap()["paused"], true);
        drop(db);
        let _ = std::fs::remove_dir_all(profile);
    }
}
