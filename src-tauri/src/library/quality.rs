//! Signal checks that ride on the loudness pass (one full decode per track): a DR score in
//! the style of the TT Dynamic Range Meter, the long-term spectrum's upper cutoff, and whether
//! a file above 16-bit only ever uses 16-bit values. From these the scan flags lossless files
//! that look transcoded from a lossy source, upsampled to a hi-res rate or padded to more
//! bits. They are review hints, never proof; music files are never written.
use crate::spectrum::fft;

/// Flag bits stored in `track_loudness.suspect`.
pub const LOSSY_SOURCE: u8 = 1;
pub const UPSAMPLED: u8 = 2;
pub const PADDED: u8 = 4;

const BLOCK_SECS: usize = 3;
const FFT: usize = 4096;
/// Spectrum windows are taken about every quarter second; lossy cutoffs don't move.
const HOP_SECS: f64 = 0.25;

/// Everything one decode learns, per stream format (a mid-stream change starts over).
pub struct Analyzer {
    rate: u32,
    channels: usize,
    // DR: per channel, completed 3 s blocks (rms, peak) and the running block.
    block: usize,
    filled: usize,
    sums: Vec<f64>,
    peaks: Vec<f32>,
    blocks: Vec<Vec<(f64, f32)>>,
    // Spectrum: mono windows, summed power per bin.
    window: Vec<f32>,
    skip: usize,
    hop: usize,
    power: Vec<f64>,
    windows: usize,
    twiddle: Vec<(f32, f32)>,
    hann: Vec<f32>,
    // Bit depth: any non-zero sample off the 16-bit grid.
    nonzero: bool,
    fine: bool,
}

/// What the analysis found, before any verdict.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Findings {
    pub dr: Option<f64>,
    /// Highest frequency with content clearly above the noise floor, in Hz.
    pub cutoff: Option<f64>,
    /// The content ends in a cliff (≥ 30 dB within about 1 kHz), as lossy encoders leave.
    pub sharp: bool,
    /// Every non-zero sample sits on the 16-bit grid.
    pub on16: bool,
    pub rate: u32,
}

impl Analyzer {
    pub fn new(rate: u32, channels: usize) -> Self {
        let channels = channels.max(1);
        let hop = ((f64::from(rate) * HOP_SECS) as usize).max(FFT);
        Self {
            rate,
            channels,
            block: (rate as usize * BLOCK_SECS).max(1),
            filled: 0,
            sums: vec![0.; channels],
            peaks: vec![0.; channels],
            blocks: vec![vec![]; channels],
            window: Vec::with_capacity(FFT),
            skip: 0,
            hop,
            power: vec![0.; FFT / 2 + 1],
            windows: 0,
            twiddle: (0..FFT / 2)
                .map(|k| {
                    let a = -std::f32::consts::TAU * k as f32 / FFT as f32;
                    (a.cos(), a.sin())
                })
                .collect(),
            hann: (0..FFT)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
                .collect(),
            nonzero: false,
            fine: false,
        }
    }
    pub fn push(&mut self, frames: &[f32]) {
        for frame in frames.chunks_exact(self.channels) {
            let mut mono = 0f32;
            for (c, &x) in frame.iter().enumerate() {
                self.sums[c] += f64::from(x) * f64::from(x);
                self.peaks[c] = self.peaks[c].max(x.abs());
                mono += x;
                if x != 0. {
                    self.nonzero = true;
                    // Exact for decoded integer PCM: 24/32-bit values fit an f32 mantissa.
                    if !self.fine && (x * 32768.).fract() != 0. {
                        self.fine = true;
                    }
                }
            }
            self.filled += 1;
            if self.filled == self.block {
                self.close_block();
            }
            if self.skip > 0 {
                self.skip -= 1;
            } else {
                self.window.push(mono / self.channels as f32);
                if self.window.len() == FFT {
                    self.transform();
                    self.skip = self.hop - FFT;
                }
            }
        }
    }
    fn close_block(&mut self) {
        let n = self.filled.max(1) as f64;
        for c in 0..self.channels {
            // DR meter convention: RMS scaled by √2 so a full-scale sine reads 0 dB.
            let rms = (2. * self.sums[c] / n).sqrt();
            self.blocks[c].push((rms, self.peaks[c]));
            self.sums[c] = 0.;
            self.peaks[c] = 0.;
        }
        self.filled = 0;
    }
    fn transform(&mut self) {
        let mut re: Vec<f32> = self
            .window
            .iter()
            .zip(&self.hann)
            .map(|(x, w)| x * w)
            .collect();
        let mut im = vec![0f32; FFT];
        fft(&mut re, &mut im, &self.twiddle);
        for (k, p) in self.power.iter_mut().enumerate() {
            *p += f64::from(re[k] * re[k] + im[k] * im[k]);
        }
        self.windows += 1;
        self.window.clear();
    }
    pub fn finish(mut self) -> Findings {
        // A last partial block counts when it holds at least a second.
        if self.filled >= self.rate as usize {
            self.close_block();
        }
        let dr = self.dr();
        let (cutoff, sharp) = self.cutoff();
        Findings {
            dr,
            cutoff,
            sharp,
            on16: self.nonzero && !self.fine,
            rate: self.rate,
        }
    }
    /// Per channel: 20·log10(second-highest block peak / RMS of the loudest 20 % of blocks);
    /// the track's DR is the mean over channels.
    fn dr(&self) -> Option<f64> {
        let mut values = vec![];
        for blocks in &self.blocks {
            if blocks.is_empty() {
                continue;
            }
            let mut rms: Vec<f64> = blocks.iter().map(|b| b.0).collect();
            rms.sort_by(|a, b| b.total_cmp(a));
            let top = (blocks.len() / 5).max(1);
            let loud = (rms[..top].iter().map(|r| r * r).sum::<f64>() / top as f64).sqrt();
            let mut peaks: Vec<f32> = blocks.iter().map(|b| b.1).collect();
            peaks.sort_by(|a, b| b.total_cmp(a));
            let peak = f64::from(*peaks.get(1).unwrap_or(&peaks[0]));
            if loud > 1e-9 && peak > 0. {
                values.push(20. * (peak / loud).log10());
            }
        }
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
    }
    /// The averaged spectrum in ~250 Hz bands above 1 kHz: the noise floor is the quietest
    /// band, the cutoff the top edge of the highest band more than 10 dB above it. Needs
    /// ≥ 30 dB between the 1–4 kHz level and the floor, otherwise there is no verdict.
    fn cutoff(&self) -> (Option<f64>, bool) {
        if self.windows < 4 {
            return (None, false);
        }
        let bin = f64::from(self.rate) / FFT as f64;
        let width = ((250. / bin).ceil() as usize).max(1);
        let first = (1000. / bin) as usize;
        let mut levels = vec![];
        let mut start = first;
        while start + width <= self.power.len() {
            let mean = self.power[start..start + width].iter().sum::<f64>() / width as f64;
            levels.push((10. * (mean + 1e-30).log10(), (start + width) as f64 * bin));
            start += width;
        }
        if levels.len() < 8 {
            return (None, false);
        }
        let floor = levels.iter().map(|l| l.0).fold(f64::INFINITY, f64::min);
        let speech: Vec<f64> = levels
            .iter()
            .filter(|l| l.1 <= 4000.)
            .map(|l| l.0)
            .collect();
        let reference = speech.iter().sum::<f64>() / speech.len().max(1) as f64;
        if reference - floor < 30. {
            return (None, false);
        }
        let Some(cut) = levels.iter().rposition(|l| l.0 > floor + 10.) else {
            return (None, false);
        };
        let back = (1000. / (width as f64 * bin)).round() as usize;
        let sharp = cut >= back && levels[cut - back].0 - floor >= 30.;
        (Some(levels[cut].1), sharp)
    }
}

/// Flags for one track from its findings and file properties. Lossy files get none: their
/// cutoff is expected. Thresholds leave room for real CD masters (content to ~21 kHz).
pub fn verdict(f: &Findings, lossless: bool, bit_depth: u32) -> u8 {
    if !lossless {
        return 0;
    }
    let mut flags = 0;
    let nyquist = f64::from(f.rate) / 2.;
    if let Some(cut) = f.cutoff {
        if f.sharp && cut <= 20_500. && cut < nyquist - 1000. {
            flags |= LOSSY_SOURCE;
        }
        if f.rate > 48_000 && cut <= 24_500. {
            flags |= UPSAMPLED;
        }
    }
    if bit_depth > 16 && f.on16 {
        flags |= PADDED;
    }
    flags
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Deterministic white-ish noise, low-passed by summing sines up to `top` Hz, plus a tone.
    pub fn program(rate: u32, seconds: f64, top: f64, amplitude: f32) -> Vec<f32> {
        let n = (f64::from(rate) * seconds) as usize;
        let mut seed = 0x2545_f491_u32;
        let partials: Vec<(f64, f64)> = (0..120)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let f = 1000. + (top - 1000.) * f64::from(i) / 119.;
                (f, f64::from(seed % 6283) / 1000.)
            })
            .collect();
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                let mut x = 0.5 * (std::f64::consts::TAU * 440. * t).sin();
                for (f, phase) in &partials {
                    x += 0.02 * (std::f64::consts::TAU * f * t + phase).sin();
                }
                (x * f64::from(amplitude) / 2.5) as f32
            })
            .collect()
    }
    fn analyze(rate: u32, samples: &[f32]) -> Findings {
        let mut a = Analyzer::new(rate, 1);
        a.push(samples);
        a.finish()
    }
    /// 16-bit with TPDF dither, so the floor is white noise as on a real CD.
    pub fn quantize16(s: &[f32]) -> Vec<f32> {
        let mut seed = 0x9e37_79b9_u32;
        let mut uniform = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f32::from((seed >> 16) as u16) / 65536.
        };
        s.iter()
            .map(|x| (x * 32768. + uniform() - uniform()).round() / 32768.)
            .collect()
    }

    #[test]
    fn dr_of_a_steady_sine_is_zero_and_grows_with_peaks() {
        let rate = 44_100;
        let sine: Vec<f32> = (0..rate * 12)
            .map(|i| (i as f32 / rate as f32 * 1000. * std::f32::consts::TAU).sin() * 0.5)
            .collect();
        assert!(analyze(rate, &sine).dr.unwrap().abs() < 0.1);
        // Short loud clicks over a quiet sine in two blocks: peak/RMS ratio rises.
        let mut clicks = sine.iter().map(|x| x * 0.1).collect::<Vec<_>>();
        clicks[rate as usize] = 1.0;
        clicks[rate as usize * 4] = 1.0;
        let dr = analyze(rate, &clicks).dr.unwrap();
        assert!((dr - 20. * (1f64 / 0.05).log10()).abs() < 0.5, "dr {dr}");
        assert_eq!(analyze(rate, &vec![0.; rate as usize * 4]).dr, None);
    }

    #[test]
    fn cutoff_separates_full_band_lossy_and_upsampled_programs() {
        // Full-band CD audio (content to 21.5 kHz) is not flagged.
        let full = analyze(44_100, &quantize16(&program(44_100, 6., 21_500., 0.8)));
        assert!(full.cutoff.unwrap() > 21_000., "{full:?}");
        assert_eq!(verdict(&full, true, 16), 0);
        // A 16 kHz brick wall, as from an MP3, is flagged in a lossless container only.
        let lossy = analyze(44_100, &quantize16(&program(44_100, 6., 16_000., 0.8)));
        let cut = lossy.cutoff.unwrap();
        assert!(
            (15_800. ..=16_600.).contains(&cut) && lossy.sharp,
            "{lossy:?}"
        );
        assert_eq!(verdict(&lossy, true, 16), LOSSY_SOURCE);
        assert_eq!(verdict(&lossy, false, 0), 0);
        // 96 kHz with nothing above 22 kHz, held on the 16-bit grid in a 24-bit file.
        let up = analyze(96_000, &quantize16(&program(96_000, 6., 21_000., 0.8)));
        assert!(up.cutoff.unwrap() < 24_500., "{up:?}");
        assert_eq!(verdict(&up, true, 24), UPSAMPLED | PADDED);
        // Real 96 kHz content up to 40 kHz with 24-bit detail.
        let real = analyze(96_000, &program(96_000, 6., 40_000., 0.8));
        assert!(real.cutoff.unwrap() > 39_000., "{real:?}");
        assert!(!real.on16);
        assert_eq!(verdict(&real, true, 24), 0);
        // Silence gives no verdict at all.
        let quiet = analyze(44_100, &vec![0.; 44_100 * 4]);
        assert_eq!((quiet.cutoff, quiet.on16), (None, false));
        assert_eq!(verdict(&quiet, true, 24), 0);
    }
}
