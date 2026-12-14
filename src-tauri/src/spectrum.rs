//! Frequency-band analysis of the current track for Theater's visualizer.
//! The file is decoded in-process to mono PCM (Symphonia, read-only); formats Symphonia can't read
//! (Opus, APE, WavPack) fall back to a headless copy of the bundled mpv. Rust then turns the PCM
//! into log-spaced band levels per frame. The UI looks frames up by playback position,
//! so the picture lines up with what is heard and the live audio chain is never touched.
use std::{
    f32::consts::TAU,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

pub(crate) const RATE: u32 = 24000;
pub const FPS: u32 = 30;
pub const BANDS: usize = 48;
const FFT: usize = 2048;
const LOW_HZ: f32 = 40.;
const HIGH_HZ: f32 = 11000.;
/// Range shown, in dB below the track's loudest bands.
const RANGE_DB: f32 = 48.;
/// Long mixes are analysed up to this point; later frames are simply absent.
const MAX_SECONDS: u32 = 20 * 60;

/// (file, segment bits, frames) of the last analysed track. A CUE image holds many tracks, so the
/// slice is part of the key.
type Cached = (PathBuf, [u64; 2], Vec<u8>);
static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
type Segment = Option<(f64, f64)>;
fn segment_key(segment: Segment) -> [u64; 2] {
    segment.map_or([0, 0], |(a, b)| [a.to_bits(), b.to_bits()])
}
/// Start and length (whole seconds, capped) of what to analyse.
fn window(segment: Segment) -> (f64, u32) {
    match segment {
        Some((start, length)) => (start, (length.ceil() as u32).clamp(1, MAX_SECONDS)),
        None => (0., MAX_SECONDS),
    }
}

/// Bump when the analysis or encoding changes, so saved results are recomputed.
const CACHE_VERSION: u32 = 1;

/// Name of a track's saved result: changes with the path, size, modified time, analysis version
/// and band layout, so an edited or replaced file is analysed again.
fn cache_name(file: &Path, segment: Segment) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(file).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (file, meta.len(), modified, CACHE_VERSION, BANDS, FPS, RATE).hash(&mut hasher);
    if segment.is_some() {
        segment_key(segment).hash(&mut hasher);
    }
    Some(format!("{:016x}.bin", hasher.finish()))
}

fn read_saved(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let path = dir.join(name);
    let frames = std::fs::read(&path).ok()?;
    if frames.is_empty() || frames.len() % BANDS != 0 {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    // Mark it as recently used for the pruning below.
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&path) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Some(frames)
}

fn save(dir: &Path, name: &str, frames: &[u8]) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let temp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    if std::fs::write(&temp, frames).is_err() || std::fs::rename(&temp, dir.join(name)).is_err() {
        let _ = std::fs::remove_file(&temp);
        return;
    }
    prune_keeping(dir, Some(name));
}

/// Keeps saved results (one file per track in the profile's `spectrum` folder) within their share
/// of the cache limit; the least recently used go first.
pub fn prune(dir: &Path) {
    prune_keeping(dir, None);
}

fn prune_keeping(dir: &Path, keep: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| {
                (
                    m.modified().unwrap_or(std::time::UNIX_EPOCH),
                    m.len(),
                    e.path(),
                )
            })
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if total <= crate::storage::budget(crate::storage::Cache::Spectrum) {
            break;
        }
        if path
            .file_name()
            .is_some_and(|n| Some(n) != keep.map(std::ffi::OsStr::new))
            && std::fs::remove_file(&path).is_ok()
        {
            total = total.saturating_sub(len);
        }
    }
}

static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Analyses `file` on a background thread and saves the result, so the track is ready when it
/// starts. Gentle (paced decoding, one at a time), in-process formats only, and silent on failure.
pub fn warm(file: PathBuf, segment: Segment, cache_dir: PathBuf) {
    use std::sync::atomic::Ordering::SeqCst;
    let Some(name) = cache_name(&file, segment) else {
        return;
    };
    if cache_dir.join(&name).is_file() || WARMING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase());
        if let Ok(samples) = std::fs::File::open(&file)
            .map_err(|e| e.to_string())
            .and_then(|f| {
                let (start, length) = window(segment);
                decode_native(f, extension.as_deref(), start, length as f64, 4)
            })
        {
            let frames = encode(&analyze(&samples));
            if !frames.is_empty() {
                save(&cache_dir, &name, &frames);
            }
        }
        WARMING.store(false, SeqCst);
    });
}

/// Header (`b"CS"`, bands, fps, track id as i64 LE) followed by one byte per band per frame.
/// Analysed tracks are kept in `cache_dir`, so a track is only ever decoded once (until it changes).
pub fn for_track(
    binary: &Path,
    file: &Path,
    segment: Segment,
    id: i64,
    cache_dir: &Path,
) -> Result<Vec<u8>, String> {
    let key = segment_key(segment);
    let (start, length) = window(segment);
    let cached = CACHE.lock().ok().and_then(|c| {
        c.as_ref()
            .filter(|(p, k, _)| p == file && *k == key)
            .map(|(_, _, f)| f.clone())
    });
    let name = cache_name(file, segment);
    let frames = match cached.or_else(|| name.as_deref().and_then(|n| read_saved(cache_dir, n))) {
        Some(frames) => frames,
        None => {
            let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase());
            let samples = match std::fs::File::open(file)
                .map_err(|e| e.to_string())
                .and_then(|f| decode_native(f, extension.as_deref(), start, length as f64, 0))
            {
                Ok(samples) => samples,
                Err(_) => decode_mpv(binary, file, start, length)?,
            };
            let frames = encode(&analyze(&samples));
            if !frames.is_empty() {
                if let Some(n) = &name {
                    save(cache_dir, n, &frames);
                }
            }
            frames
        }
    };
    if let Ok(mut c) = CACHE.lock() {
        if c.as_ref().is_none_or(|(p, k, _)| p != file || *k != key) {
            *c = Some((file.to_owned(), key, frames.clone()));
        }
    }
    let mut out = Vec::with_capacity(12 + frames.len());
    out.extend_from_slice(b"CS");
    out.push(BANDS as u8);
    out.push(FPS as u8);
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&frames);
    Ok(out)
}

/// Decodes up to `seconds` of mono audio from `start` seconds in, resampled to `RATE` as it goes
/// (so long mixes never sit in memory at the source rate). In-process, no temp files.
/// `pace` > 0 (background mood analysis) works in ~15 ms slices, each followed by `pace` times
/// as much sleep, so it never shows up as a CPU burst; Theater passes 0 (full speed).
pub(crate) fn decode_native(
    file: std::fs::File,
    extension: Option<&str>,
    start: f64,
    seconds: f64,
    pace: u32,
) -> Result<Vec<f32>, String> {
    let mut resampler: Option<Resampler> = None;
    let mut mono: Vec<f32> = Vec::new();
    decode_frames(
        file,
        extension,
        start,
        seconds,
        pace,
        |frames, channels, rate| {
            mono.clear();
            mono.extend(
                frames
                    .chunks(channels)
                    .map(|f| f.iter().sum::<f32>() / channels as f32),
            );
            resampler
                .get_or_insert_with(|| Resampler::new(rate, RATE))
                .push(&mono);
        },
    )?;
    Ok(resampler.map(Resampler::finish).unwrap_or_default())
}

/// Decodes `seconds` (may be infinite) from `start` in-process and hands each block of
/// interleaved frames to `sink` with its channel count and sample rate. `pace` sleeps that
/// many times the work done after every ~15 ms of decoding (0 = full speed).
pub(crate) fn decode_frames(
    file: std::fs::File,
    extension: Option<&str>,
    start: f64,
    seconds: f64,
    pace: u32,
    mut sink: impl FnMut(&[f32], usize, u32),
) -> Result<(), String> {
    use symphonia::core::{
        audio::SampleBuffer,
        codecs::{DecoderOptions, CODEC_TYPE_NULL},
        errors::Error as Fault,
        formats::{FormatOptions, SeekMode, SeekTo},
        io::MediaSourceStream,
        meta::MetadataOptions,
        probe::Hint,
        units::Time,
    };
    let unsupported = || "Format not supported for analysis".to_owned();
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = extension {
        hint.with_extension(e);
    }
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| unsupported())?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(unsupported)?;
    let (id, rate) = (
        track.id,
        track.codec_params.sample_rate.ok_or_else(unsupported)?,
    );
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| unsupported())?;
    if start > 0.
        && format
            .seek(
                SeekMode::Coarse,
                SeekTo::Time {
                    time: Time::from(start),
                    track_id: Some(id),
                },
            )
            .is_ok()
    {
        decoder.reset();
    }
    let want = if seconds.is_finite() {
        (seconds * rate as f64) as usize
    } else {
        usize::MAX
    };
    let mut taken = 0usize;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    let mut busy = Duration::ZERO;
    while taken < want {
        let began = Instant::now();
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => break, // end of stream or unreadable rest
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Fault::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        if buffer
            .as_ref()
            .is_none_or(|b| b.capacity() < decoded.capacity() * channels)
        {
            buffer = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
        }
        let b = buffer.as_mut().expect("buffer was just set");
        b.copy_interleaved_ref(decoded);
        let frames = (b.samples().len() / channels).min(want - taken);
        if frames > 0 {
            sink(
                &b.samples()[..frames * channels],
                channels,
                spec.rate.max(1),
            );
        }
        taken += frames;
        if pace > 0 {
            busy += began.elapsed();
            if busy >= Duration::from_millis(15) {
                std::thread::sleep(busy * pace);
                busy = Duration::ZERO;
            }
        }
    }
    if taken == 0 {
        return Err("Could not decode".into());
    }
    Ok(())
}

/// `decode_frames` through the bundled mpv, for formats Symphonia cannot read (Opus, APE,
/// WavPack): mpv's encoder streams 32-bit float WAV to a pipe (no temp file), read in blocks and
/// handed to `sink` at the source rate and channel count. At most `seconds` are read (mpv pads
/// the end of the stream with silence). mpv runs at idle priority with no window; `pace` sleeps
/// after reads the way `decode_frames` does, and the full pipe then holds mpv back too.
pub(crate) fn decode_frames_mpv(
    binary: &Path,
    file: &Path,
    start: f64,
    seconds: f64,
    pace: u32,
    mut sink: impl FnMut(&[f32], usize, u32),
) -> Result<(), String> {
    use std::io::Read;
    let failed = || "Could not decode with mpv".to_owned();
    let mut command = Command::new(binary);
    command.args([
        "--no-config",
        "--load-scripts=no",
        "--media-controls=no",
        "--no-terminal",
        "--input-terminal=no",
        "--video=no",
        "--ytdl=no",
        "--access-references=no",
        "--demuxer-lavf-o=protocol_whitelist=file",
        "--replaygain=no",
        "--o=-",
        "--of=wav",
        "--oac=pcm_f32le",
        &format!("--start={start:.3}"),
    ]);
    if seconds.is_finite() {
        command.arg(format!("--length={seconds:.3}"));
    }
    let mut child = command
        .arg("--")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS
        .creation_flags(0x08000000 | 0x40)
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = (|| {
        let mut out = child.stdout.take().ok_or_else(failed)?;
        let (channels, rate) = wav_header(&mut out).ok_or_else(failed)?;
        let want = if seconds.is_finite() {
            (seconds * f64::from(rate)) as usize
        } else {
            usize::MAX
        };
        let frame = 4 * channels;
        let mut block = vec![0u8; 16 * 1024 * frame];
        let (mut filled, mut taken) = (0usize, 0usize);
        let mut samples: Vec<f32> = Vec::new();
        let mut busy = Duration::ZERO;
        while taken < want {
            let began = Instant::now();
            let n = out.read(&mut block[filled..]).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            filled += n;
            let whole = filled / frame;
            let frames = whole.min(want - taken);
            if frames > 0 {
                samples.clear();
                samples.extend(
                    block[..frames * frame]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b)),
                );
                sink(&samples, channels, rate);
                taken += frames;
            }
            block.copy_within(whole * frame..filled, 0);
            filled -= whole * frame;
            if pace > 0 {
                busy += began.elapsed();
                if busy >= Duration::from_millis(15) {
                    std::thread::sleep(busy * pace);
                    busy = Duration::ZERO;
                }
            }
        }
        if taken == 0 {
            return Err(failed());
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// Reads a streamed WAV header up to the start of its data: (channels, sample rate) of 32-bit
/// float audio, plain or WAVE_FORMAT_EXTENSIBLE. None for anything else.
fn wav_header(input: &mut impl std::io::Read) -> Option<(usize, u32)> {
    let mut riff = [0u8; 12];
    input.read_exact(&mut riff).ok()?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return None;
    }
    let mut format = None;
    for _ in 0..16 {
        let mut head = [0u8; 8];
        input.read_exact(&mut head).ok()?;
        let size = u32::from_le_bytes(head[4..].try_into().ok()?);
        if &head[..4] == b"data" {
            return format;
        }
        if size > 1 << 16 {
            return None;
        }
        let mut body = vec![0u8; size as usize + (size as usize & 1)];
        input.read_exact(&mut body).ok()?;
        if &head[..4] == b"fmt " && body.len() >= 16 {
            let tag = u16::from_le_bytes([body[0], body[1]]);
            let channels = usize::from(u16::from_le_bytes([body[2], body[3]]));
            let rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            // 3 = IEEE float; 0xFFFE = extensible, whose sub-format starts with the same tag.
            let float = tag == 3
                || (tag == 0xFFFE
                    && body.len() >= 26
                    && u16::from_le_bytes([body[24], body[25]]) == 3);
            format = (float && bits == 32 && (1..=32).contains(&channels) && rate > 0)
                .then_some((channels, rate));
        }
    }
    None
}

/// Streaming box-filter resampler: crude, but plenty for band levels, onsets and loudness.
struct Resampler {
    ratio: f64,
    width: usize,
    /// Source position of the next output sample, relative to `pending`.
    next: f64,
    pending: Vec<f32>,
    out: Vec<f32>,
}
impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        let ratio = from as f64 / to as f64;
        Self {
            ratio,
            width: (ratio.round() as usize).max(1),
            next: 0.,
            pending: Vec::new(),
            out: Vec::new(),
        }
    }
    fn push(&mut self, samples: &[f32]) {
        self.pending.extend_from_slice(samples);
        while (self.next as usize) + self.width <= self.pending.len() {
            let a = self.next as usize;
            self.out
                .push(self.pending[a..a + self.width].iter().sum::<f32>() / self.width as f32);
            self.next += self.ratio;
        }
        let consumed = (self.next as usize).min(self.pending.len());
        self.pending.drain(..consumed);
        self.next -= consumed as f64;
    }
    fn finish(mut self) -> Vec<f32> {
        while (self.next as usize) < self.pending.len() {
            let a = self.next as usize;
            let b = (a + self.width).min(self.pending.len());
            self.out
                .push(self.pending[a..b].iter().sum::<f32>() / (b - a) as f32);
            self.next += self.ratio;
        }
        self.out
    }
}

/// Fallback for formats Symphonia can't read: mono PCM at `RATE` of `length` seconds from
/// `start` seconds in, decoded by a headless mpv into a temp file (read-only).
fn decode_mpv(binary: &Path, file: &Path, start: f64, length: u32) -> Result<Vec<f32>, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let out = std::env::temp_dir().join(format!(
        "selecta-spectrum-{}-{stamp}.pcm",
        std::process::id()
    ));
    let result = (|| {
        let mut child = Command::new(binary)
            .args([
                "--no-config",
                "--load-scripts=no",
                "--media-controls=no",
                "--no-terminal",
                "--input-terminal=no",
                "--video=no",
                "--ytdl=no",
                "--access-references=no",
                "--demuxer-lavf-o=protocol_whitelist=file",
                "--replaygain=no",
                "--ao=pcm",
                "--ao-pcm-waveheader=no",
                "--audio-format=s16",
                "--audio-channels=mono",
                &format!("--audio-samplerate={RATE}"),
                &format!("--start={start:.3}"),
                &format!("--length={length}"),
            ])
            .arg(format!("--ao-pcm-file={}", out.display()))
            .arg("--")
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if Instant::now() > until {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Spectrum analysis timed out".to_string());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if !status.success() {
            return Err("Spectrum analysis could not decode the track".to_string());
        }
        std::fs::read(&out).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&out);
    Ok(result?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c) as f32 / 32768.)
        .collect())
}

pub(crate) fn fft(re: &mut [f32], im: &mut [f32], twiddle: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = twiddle[k * step];
                let (a, b) = (start + k, start + k + len / 2);
                let xr = re[b] * wr - im[b] * wi;
                let xi = re[b] * wi + im[b] * wr;
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// FFT bin boundaries of each band: log-spaced, at least one bin wide.
fn edges() -> Vec<usize> {
    let bin_hz = RATE as f32 / FFT as f32;
    let mut edges: Vec<usize> = (0..=BANDS)
        .map(|b| {
            let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(b as f32 / BANDS as f32);
            (hz / bin_hz).round() as usize
        })
        .collect();
    for b in 1..=BANDS {
        edges[b] = edges[b].max(edges[b - 1] + 1);
    }
    edges
}
/// Band levels in dB per frame, tilted +3 dB/octave so a typical mix reads level across the range.
fn analyze(samples: &[f32]) -> Vec<[f32; BANDS]> {
    let hop = (RATE / FPS) as usize;
    let window: Vec<f32> = (0..FFT)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / FFT as f32).cos())
        .collect();
    let twiddle: Vec<(f32, f32)> = (0..FFT / 2)
        .map(|k| {
            let a = -TAU * k as f32 / FFT as f32;
            (a.cos(), a.sin())
        })
        .collect();
    let bin_hz = RATE as f32 / FFT as f32;
    let edges = edges();
    let tilt: Vec<f32> = (0..BANDS)
        .map(|b| {
            let center = (edges[b] + edges[b + 1]) as f32 / 2. * bin_hz;
            3. * (center / 1000.).log2()
        })
        .collect();
    let frames = samples.len().div_ceil(hop);
    let (mut re, mut im) = (vec![0f32; FFT], vec![0f32; FFT]);
    (0..frames)
        .map(|f| {
            let start = (f * hop) as isize - (FFT / 2) as isize;
            for i in 0..FFT {
                let s = start + i as isize;
                re[i] = if s >= 0 && (s as usize) < samples.len() {
                    samples[s as usize] * window[i]
                } else {
                    0.
                };
                im[i] = 0.;
            }
            fft(&mut re, &mut im, &twiddle);
            let mut out = [0f32; BANDS];
            for b in 0..BANDS {
                let (lo, hi) = (edges[b], edges[b + 1].min(FFT / 2));
                let power: f32 =
                    (lo..hi).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>() / (hi - lo) as f32;
                out[b] = 10. * (power + 1e-9).log10() + tilt[b];
            }
            out
        })
        .collect()
}

/// Scales each track to its own loudest bands so quiet and loud masters both fill the view.
fn encode(frames: &[[f32; BANDS]]) -> Vec<u8> {
    let mut all: Vec<f32> = frames.iter().flatten().copied().collect();
    if all.is_empty() {
        return vec![];
    }
    let at = ((all.len() as f32 * 0.995) as usize).min(all.len() - 1);
    let ceiling = *all.select_nth_unstable_by(at, |a, b| a.total_cmp(b)).1;
    let floor = ceiling - RANGE_DB;
    frames
        .iter()
        .flatten()
        .map(|db| (((db - floor) / RANGE_DB).clamp(0., 1.) * 255.).round() as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn band_of(hz: f32) -> usize {
        let bin = (hz / (RATE as f32 / FFT as f32)).round() as usize;
        let e = edges();
        (0..BANDS).find(|b| bin < e[b + 1]).unwrap()
    }
    fn loudest(frame: &[u8]) -> usize {
        (0..BANDS).max_by_key(|b| frame[*b]).unwrap()
    }
    #[test]
    fn tones_land_in_their_bands() {
        for hz in [80f32, 1000., 6000.] {
            let samples: Vec<f32> = (0..RATE * 2)
                .map(|n| (n as f32 / RATE as f32 * hz * TAU).sin() * 0.5)
                .collect();
            let frames = encode(&analyze(&samples));
            let mid = &frames[(FPS as usize) * BANDS..][..BANDS];
            let peak = loudest(mid);
            assert!(
                peak.abs_diff(band_of(hz)) <= 1,
                "{hz} Hz peaked in band {peak}, expected {}",
                band_of(hz)
            );
            assert!(mid[peak] > 240 && mid[(peak + BANDS / 2) % BANDS] < 60);
        }
    }
    #[test]
    fn streaming_resampler_matches_expected_lengths() {
        for (from, to) in [(44100u32, RATE), (48000, RATE), (22050, RATE), (RATE, RATE)] {
            let mut r = Resampler::new(from, to);
            let tone: Vec<f32> = (0..from * 3).map(|n| (n as f32 * 0.01).sin()).collect();
            for chunk in tone.chunks(1153) {
                r.push(chunk);
            }
            let out = r.finish();
            assert!(
                out.len().abs_diff(to as usize * 3) <= 2,
                "{from}: {}",
                out.len()
            );
        }
    }
    #[test]
    fn warm_saves_a_track_that_is_then_served_from_disk() {
        let dir =
            std::env::temp_dir().join(format!("selecta-spectrum-warm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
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
        for n in 0..44100 * 2 {
            w.write_sample(((n as f32 / 44100. * 440. * TAU).sin() * 12000.) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        let cache = dir.join("cache");
        warm(wav.clone(), None, cache.clone());
        let name = cache_name(&wav, None).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !cache.join(&name).is_file() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let saved = read_saved(&cache, &name).expect("warm saved the track");
        assert!((saved.len() / BANDS).abs_diff(2 * FPS as usize) <= 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn bundled_mpv_fallback_decodes_a_generated_track() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-spectrum-mpv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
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
        for n in 0..44100 * 2 {
            w.write_sample(((n as f32 / 44100. * 1000. * TAU).sin() * 12000.) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        let pcm = decode_mpv(&binary, &wav, 0., 10).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(pcm.len().abs_diff(2 * RATE as usize) <= RATE as usize / 10);
    }
    #[test]
    fn bundled_mpv_streams_frames_at_the_source_format() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir = std::env::temp_dir().join(format!("selecta-mpv-frames-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        let mut w = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for n in 0..48000 * 3 {
            let v = ((n as f32 / 48000. * 440. * TAU).sin() * 16000.) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(0i16).unwrap();
        }
        w.finalize().unwrap();
        let (mut frames, mut format, mut peak) = (0usize, None, 0f32);
        decode_frames_mpv(&binary, &wav, 0., 2.5, 0, |s, channels, rate| {
            format = Some((channels, rate));
            frames += s.len() / channels;
            for f in s.chunks(channels) {
                peak = peak.max(f[0].abs());
                assert_eq!(f[1], 0., "channels stay apart");
            }
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(format, Some((2, 48000)));
        assert_eq!(frames, 120_000, "stops at the asked length");
        assert!((peak - 16000. / 32768.).abs() < 0.01, "{peak}");

        // Opus and WavPack, which Symphonia cannot read, come back through the same path.
        let dir = std::env::temp_dir().join(format!("selecta-mpv-codecs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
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
        for n in 0..44100 * 2 {
            w.write_sample(((n as f32 / 44100. * 440. * TAU).sin() * 16000.) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        for (ext, codec, container, rate) in [
            ("opus", "libopus", "ogg", 48000),
            ("wv", "wavpack", "wv", 44100),
        ] {
            let encoded = dir.join(format!("tone.{ext}"));
            let status = Command::new(&binary)
                .args(["--no-config", "--no-terminal", "--video=no"])
                .arg(format!("--o={}", encoded.display()))
                .args([format!("--of={container}"), format!("--oac={codec}")])
                .arg(&wav)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "{ext} encode");
            let (mut frames, mut format) = (0usize, None);
            decode_frames_mpv(&binary, &encoded, 0., 1.5, 0, |s, channels, rate| {
                format = Some((channels, rate));
                frames += s.len() / channels;
            })
            .unwrap();
            assert_eq!(format, Some((1, rate)), "{ext}");
            assert_eq!(frames, (1.5 * rate as f64) as usize, "{ext}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn bundled_mpv_decodes_a_generated_track() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
        let dir =
            std::env::temp_dir().join(format!("selecta-spectrum-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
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
        for n in 0..44100 * 3 {
            let v = ((n as f32 / 44100. * 1000. * TAU).sin() * 12000.) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let cache = dir.join("cache");
        let out = for_track(&binary, &wav, None, 42, &cache).unwrap();
        // A second request is served from disk, even after the in-memory copy is gone.
        *CACHE.lock().unwrap() = None;
        let saved = std::fs::read_dir(&cache).unwrap().count();
        assert_eq!(saved, 1);
        assert_eq!(for_track(&binary, &wav, None, 42, &cache).unwrap(), out);
        // One second cut out of the middle is analysed on its own, and cached apart from the whole.
        let slice = for_track(&binary, &wav, Some((1., 1.)), 43, &cache).unwrap();
        assert!(((slice.len() - 12) / BANDS).abs_diff(FPS as usize) <= 2);
        assert_ne!(slice[12..], out[12..]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(&out[..4], &[b'C', b'S', BANDS as u8, FPS as u8]);
        assert_eq!(i64::from_le_bytes(out[4..12].try_into().unwrap()), 42);
        let frames = &out[12..];
        assert!((frames.len() / BANDS).abs_diff(3 * FPS as usize) <= 2);
        assert!(loudest(&frames[FPS as usize * BANDS..][..BANDS]).abs_diff(band_of(1000.)) <= 1);
    }
}
