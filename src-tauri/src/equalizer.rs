//! Bounded playback-only EQ; no renderer filter expressions or native paths.
use crate::library::{Library, Result};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub const FREQUENCIES: [f64; 10] = [
    31.25, 62.5, 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
];
pub const Q: f64 = 1.4;
/// Most filters a parametric curve may hold (AutoEQ profiles use about ten).
pub const MAX_FILTERS: usize = 16;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Ten fixed peaking bands.
    #[default]
    Graphic,
    /// Free filters: type, frequency, gain and Q each.
    Parametric,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Peak,
    LowShelf,
    HighShelf,
}
impl Kind {
    /// FFmpeg filter name.
    fn filter(self) -> &'static str {
        match self {
            Self::Peak => "equalizer",
            Self::LowShelf => "lowshelf",
            Self::HighShelf => "highshelf",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Filter {
    pub kind: Kind,
    pub frequency: f64,
    pub gain: f64,
    pub q: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub bands: [f64; 10],
    pub preamp: f64,
    pub auto_headroom: bool,
    #[serde(default)]
    pub mode: Mode,
    /// Parametric filters; kept while the graphic bands are in use.
    #[serde(default)]
    pub filters: Vec<Filter>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            bands: [0.; 10],
            preamp: 0.,
            auto_headroom: true,
            mode: Mode::Graphic,
            filters: vec![],
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        if self
            .bands
            .iter()
            .any(|v| !v.is_finite() || !(-12. ..=12.).contains(v))
            || !self.preamp.is_finite()
            || !(-24. ..=12.).contains(&self.preamp)
        {
            return Err("EQ bands must be −12 to +12 dB; preamp −24 to +12 dB".into());
        }
        if self.filters.len() > MAX_FILTERS {
            return Err(format!("Use up to {MAX_FILTERS} parametric filters").into());
        }
        if self.filters.iter().any(|f| {
            !f.frequency.is_finite()
                || !(20. ..=20000.).contains(&f.frequency)
                || !f.gain.is_finite()
                || !(-20. ..=20.).contains(&f.gain)
                || !f.q.is_finite()
                || !(0.1..=10.).contains(&f.q)
        }) {
            return Err("Parametric filters need 20 Hz–20 kHz, −20 to +20 dB and Q 0.1–10".into());
        }
        Ok(())
    }
    /// The filters in use, as (kind, frequency, gain, Q); those at or above Nyquist are left out.
    fn active(&self, rate: f64) -> Vec<Filter> {
        match self.mode {
            Mode::Graphic => FREQUENCIES
                .iter()
                .zip(self.bands)
                .map(|(f, g)| Filter {
                    kind: Kind::Peak,
                    frequency: *f,
                    gain: g,
                    q: Q,
                })
                .collect(),
            Mode::Parametric => self.filters.clone(),
        }
        .into_iter()
        .filter(|f| f.frequency < rate / 2.)
        .collect()
    }
    pub fn response(&self, frequency: f64, rate: f64) -> f64 {
        self.active(rate)
            .iter()
            .map(|f| magnitude(f, frequency, rate))
            .sum()
    }
    /// True when `other` can be reached by changing filter values in place (same filters,
    /// in the same order), without rebuilding the filter graph.
    pub fn same_layout(&self, other: &Self, rate: f64) -> bool {
        let kinds = |s: &Self| s.active(rate).iter().map(|f| f.kind).collect::<Vec<_>>();
        self.mode == other.mode
            && (self.mode == Mode::Graphic
                || (self.filters.len() == other.filters.len() && kinds(self) == kinds(other)))
    }
    /// `af-command` updates (target, command, value) that turn `self` into `other`; only
    /// meaningful when `same_layout` holds.
    pub fn commands(&self, other: &Self, rate: f64) -> Vec<(String, &'static str, String)> {
        let mut out = vec![];
        for (i, (old, new)) in self.active(rate).iter().zip(other.active(rate)).enumerate() {
            let target = self.label(i, new.kind);
            if old.gain != new.gain {
                out.push((target.clone(), "gain", new.gain.to_string()));
            }
            if old.frequency != new.frequency {
                out.push((target.clone(), "frequency", new.frequency.to_string()));
            }
            if old.q != new.q {
                out.push((target, "width", new.q.to_string()));
            }
        }
        out
    }
    fn label(&self, i: usize, kind: Kind) -> String {
        match self.mode {
            Mode::Graphic => format!("{}@band{i}", kind.filter()),
            Mode::Parametric => format!("{}@p{i}", kind.filter()),
        }
    }
    pub fn peak(&self, rate: f64) -> f64 {
        // Dense logarithmic sweep includes the entire passband and every center.
        (0..=2048)
            .map(|i| 5. * (rate * 0.499 / 5.).powf(i as f64 / 2048.))
            .chain(self.active(rate).iter().map(|f| f.frequency))
            .filter(|f| *f < rate / 2.)
            .map(|f| self.response(f, rate))
            .fold(0., f64::max)
    }
    pub fn effective_preamp(&self, rate: f64) -> f64 {
        if self.auto_headroom {
            let peak = self.peak(rate);
            self.preamp.min(if peak > 0.001 { -peak - 1. } else { 0. })
        } else {
            self.preamp
        }
    }
    pub fn graph(&self, rate: f64) -> String {
        let mut filters = vec![format!(
            "volume@preamp=volume={:.6}dB:precision=double",
            self.effective_preamp(rate)
        )];
        for (i, f) in self.active(rate).iter().enumerate() {
            filters.push(format!(
                "{}=f={}:t=q:w={}:g={:.6}:precision=f64",
                self.label(i, f.kind),
                f.frequency,
                f.q,
                f.gain
            ));
        }
        filters.join(",")
    }
}
// RBJ cookbook responses as FFmpeg implements them (Q width, double-precision biquads).
fn magnitude(f: &Filter, frequency: f64, rate: f64) -> f64 {
    let a = 10_f64.powf(f.gain / 40.);
    let w = TAU * f.frequency / rate;
    let (cos, alpha) = (w.cos(), w.sin() / (2. * f.q));
    let s = 2. * a.sqrt() * alpha;
    let (b, d) = match f.kind {
        Kind::Peak => (
            [1. + alpha * a, -2. * cos, 1. - alpha * a],
            [1. + alpha / a, -2. * cos, 1. - alpha / a],
        ),
        Kind::LowShelf => (
            [
                a * ((a + 1.) - (a - 1.) * cos + s),
                2. * a * ((a - 1.) - (a + 1.) * cos),
                a * ((a + 1.) - (a - 1.) * cos - s),
            ],
            [
                (a + 1.) + (a - 1.) * cos + s,
                -2. * ((a - 1.) + (a + 1.) * cos),
                (a + 1.) + (a - 1.) * cos - s,
            ],
        ),
        Kind::HighShelf => (
            [
                a * ((a + 1.) + (a - 1.) * cos + s),
                -2. * a * ((a - 1.) + (a + 1.) * cos),
                a * ((a + 1.) + (a - 1.) * cos - s),
            ],
            [
                (a + 1.) - (a - 1.) * cos + s,
                2. * ((a - 1.) - (a + 1.) * cos),
                (a + 1.) - (a - 1.) * cos - s,
            ],
        ),
    };
    let w = TAU * frequency / rate;
    let power = |c: [f64; 3]| {
        (c[0] + c[1] * w.cos() + c[2] * (2. * w).cos()).powi(2)
            + (c[1] * w.sin() + c[2] * (2. * w).sin()).powi(2)
    };
    10. * (power(b) / power(d)).max(1e-30).log10()
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub settings: Settings,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub settings: Settings,
    pub presets: Vec<Preset>,
}
impl State {
    pub fn validate(&self) -> Result<()> {
        self.settings.validate()?;
        if self.presets.len() > 12 {
            return Err("Save up to 12 personal EQ presets".into());
        }
        let mut names = std::collections::HashSet::new();
        for preset in &self.presets {
            validate_name(&preset.name)?;
            preset.settings.validate()?;
            if !names.insert(preset.name.to_lowercase()) {
                return Err("EQ preset names must be unique".into());
            }
        }
        Ok(())
    }
    pub fn load(lib: &Library) -> Result<Self> {
        let db = database(lib)?;
        let raw: Option<String> = db
            .query_row("SELECT json FROM equalizer_settings WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        let state: Self = raw
            .map(|raw| serde_json::from_str(&raw))
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        state.validate()?;
        Ok(state)
    }
    pub fn save(&self, lib: &Library) -> Result<()> {
        self.validate()?;
        database(lib)?.execute("INSERT INTO equalizer_settings VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
            [serde_json::to_string(self).map_err(|e| e.to_string())?]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn view(&self, rate: f64) -> View {
        let preamp = self.settings.effective_preamp(rate);
        View {
            settings: self.settings.clone(),
            presets: self.presets.clone(),
            sample_rate: rate,
            source_active: false,
            effective_preamp: preamp,
            peak_db: self.settings.peak(rate),
            response: (0..=160)
                .map(|i| {
                    let f = 20. * 1000_f64.powf(i as f64 / 160.);
                    [
                        f,
                        if f < rate / 2. {
                            self.settings.response(f, rate) + preamp
                        } else {
                            0.
                        },
                    ]
                })
                .collect(),
        }
    }
}
/// Reads an Equalizer APO / AutoEQ "ParametricEQ.txt" curve: an optional `Preamp: -6.2 dB`
/// line and `Filter N: ON PK|LSC|HSC Fc <Hz> Hz Gain <dB> dB Q <q>` lines. Disabled filters
/// are skipped; any other filter type is refused rather than guessed.
pub fn parse_text(text: &str, base: &Settings) -> Result<Settings> {
    if text.len() > 64 * 1024 {
        return Err("EQ text is too long".into());
    }
    let number = |words: &[&str], key: &str| -> Option<f64> {
        let at = words.iter().position(|w| w.eq_ignore_ascii_case(key))?;
        words.get(at + 1)?.parse().ok()
    };
    let mut preamp = None;
    let mut filters = vec![];
    for line in text.lines().map(str::trim) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = words.first() else { continue };
        if first.eq_ignore_ascii_case("preamp:") {
            preamp = Some(
                words
                    .get(1)
                    .and_then(|v| v.parse::<f64>().ok())
                    .ok_or("Unreadable preamp line")?,
            );
        } else if first.eq_ignore_ascii_case("filter")
            || first.to_ascii_lowercase().starts_with("filter")
        {
            let on = words
                .iter()
                .position(|w| w.eq_ignore_ascii_case("on") || w.eq_ignore_ascii_case("off"));
            let Some(on) = on else { continue };
            if words[on].eq_ignore_ascii_case("off") {
                continue;
            }
            let kind = match words.get(on + 1).map(|w| w.to_ascii_uppercase()).as_deref() {
                Some("PK" | "PEQ") => Kind::Peak,
                Some("LSC" | "LS") => Kind::LowShelf,
                Some("HSC" | "HS") => Kind::HighShelf,
                Some(other) => {
                    return Err(format!(
                        "Filter type {other} is not supported (use PK, LSC or HSC)"
                    )
                    .into())
                }
                None => return Err("Unreadable filter line".into()),
            };
            let (Some(frequency), Some(gain)) = (number(&words, "fc"), number(&words, "gain"))
            else {
                return Err(format!("Unreadable filter line: {line}").into());
            };
            // Equalizer APO shelves without a Q default to a 0.707 (12 dB/oct) slope.
            let q = number(&words, "q").unwrap_or(std::f64::consts::FRAC_1_SQRT_2);
            filters.push(Filter {
                kind,
                frequency,
                gain,
                q,
            });
        }
    }
    if filters.is_empty() {
        return Err(
            "No parametric filters found. Paste an Equalizer APO or AutoEQ ParametricEQ.txt".into(),
        );
    }
    let settings = Settings {
        mode: Mode::Parametric,
        filters,
        preamp: preamp.unwrap_or(base.preamp).clamp(-24., 12.),
        ..base.clone()
    };
    settings.validate()?;
    Ok(settings)
}
pub fn validate_name(name: &str) -> Result<()> {
    if name.trim() != name
        || name.is_empty()
        || name.chars().count() > 40
        || name.chars().any(char::is_control)
    {
        return Err("Use a preset name of 1–40 visible characters".into());
    }
    Ok(())
}
fn database(lib: &Library) -> Result<rusqlite::Connection> {
    let path = lib.profile.join("preferences.sqlite3");
    crate::profile::reject_reparse(&path)?;
    let db = crate::sqlite::open(&path)?;
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS equalizer_settings(id INTEGER PRIMARY KEY CHECK(id=1), json TEXT NOT NULL);")
        .map_err(|e| e.to_string())?;
    Ok(db)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub settings: Settings,
    pub presets: Vec<Preset>,
    pub sample_rate: f64,
    pub source_active: bool,
    pub effective_preamp: f64,
    pub peak_db: f64,
    pub response: Vec<[f64; 2]>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Status,
    Apply {
        settings: Settings,
    },
    /// Replaces the curve with a pasted Equalizer APO / AutoEQ parametric text.
    ImportText {
        text: String,
    },
    SavePreset {
        name: String,
    },
    DeletePreset {
        name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headroom_uses_combined_response_and_rejects_invalid_values() {
        let mut s = Settings {
            enabled: true,
            bands: [6.; 10],
            ..Settings::default()
        };
        assert!(
            s.peak(48000.) > 6.5,
            "Overlapping bands exceed individual slider gains"
        );
        assert!(s.peak(48000.) + s.effective_preamp(48000.) <= -0.999);
        s.bands[0] = f64::NAN;
        assert!(s.validate().is_err());
        s.bands[0] = 13.;
        assert!(s.validate().is_err());
        assert!(serde_json::from_value::<Settings>(
            serde_json::json!({"enabled":true,"bands":[0,0],"preamp":0,"autoHeadroom":true})
        )
        .is_err());
    }
    #[test]
    fn parametric_curves_validate_and_build_their_graph() {
        let mut s = Settings {
            enabled: true,
            mode: Mode::Parametric,
            filters: vec![
                Filter {
                    kind: Kind::LowShelf,
                    frequency: 105.,
                    gain: 5.5,
                    q: 0.71,
                },
                Filter {
                    kind: Kind::Peak,
                    frequency: 3000.,
                    gain: -4.,
                    q: 2.,
                },
                Filter {
                    kind: Kind::HighShelf,
                    frequency: 10000.,
                    gain: 2.,
                    q: 0.7,
                },
            ],
            ..Settings::default()
        };
        assert!(s.validate().is_ok());
        let g = s.graph(48000.);
        assert!(g.contains("lowshelf@p0=f=105:t=q:w=0.71:g=5.5"), "{g}");
        assert!(g.contains("equalizer@p1=f=3000:t=q:w=2:g=-4"), "{g}");
        assert!(g.contains("highshelf@p2=f=10000"), "{g}");
        // Peaks sit at their gain; shelves reach theirs well past the corner.
        assert!((s.response(3000., 48000.) + 4.).abs() < 0.3);
        assert!((s.response(25., 48000.) - 5.5).abs() < 0.3);
        assert!((s.response(19000., 48000.) - 2.).abs() < 0.3);
        // Moving a value is an in-place command; changing a type rebuilds the graph.
        let mut moved = s.clone();
        moved.filters[1].frequency = 2500.;
        assert!(s.same_layout(&moved, 48000.));
        assert_eq!(
            s.commands(&moved, 48000.),
            vec![("equalizer@p1".to_owned(), "frequency", "2500".to_owned())]
        );
        moved.filters[1].kind = Kind::HighShelf;
        assert!(!s.same_layout(&moved, 48000.));
        s.filters[0].q = 0.;
        assert!(s.validate().is_err());
        s.filters = vec![s.filters[1]; MAX_FILTERS + 1];
        assert!(s.validate().is_err());
        // Old saved settings without the new fields still load as graphic.
        let old: Settings = serde_json::from_value(
            serde_json::json!({"enabled":true,"bands":[0,0,0,0,0,0,0,0,0,0],"preamp":0,"autoHeadroom":true}),
        )
        .unwrap();
        assert_eq!((old.mode, old.filters.len()), (Mode::Graphic, 0));
    }
    #[test]
    fn autoeq_text_imports_as_a_parametric_curve() {
        let text = "Preamp: -6.4 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\nFilter 2: ON PK Fc 2600 Hz Gain -3.1 dB Q 1.85\nFilter 3: OFF PK Fc 400 Hz Gain 9 dB Q 1\nFilter 4: ON HSC Fc 10000 Hz Gain -2.0 dB\n";
        let s = parse_text(text, &Settings::default()).unwrap();
        assert_eq!(s.mode, Mode::Parametric);
        assert_eq!(s.preamp, -6.4);
        assert_eq!(s.filters.len(), 3, "the OFF filter is skipped");
        assert_eq!(
            s.filters[0],
            Filter {
                kind: Kind::LowShelf,
                frequency: 105.,
                gain: 5.5,
                q: 0.7
            }
        );
        assert_eq!(s.filters[2].kind, Kind::HighShelf);
        assert!((s.filters[2].q - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12);
        assert!(parse_text("Filter 1: ON BP Fc 100 Hz Gain 1 dB Q 1", &s).is_err());
        assert!(parse_text("hello", &s).is_err());
        assert!(parse_text("Filter 1: ON PK Fc 100 Hz Gain 40 dB Q 1", &s).is_err());
    }
    #[test]
    fn response_center_and_low_rate_filter_bounds() {
        let mut s = Settings::default();
        s.bands[5] = 6.;
        assert!((s.response(1000., 48000.) - 6.).abs() < 1e-8);
        let graph = s.graph(8000.);
        assert!(
            !graph.contains("f=4000:") && !graph.contains("f=8000:") && !graph.contains("f=16000:")
        );
        assert!(s.peak(8000.).is_finite());
        assert!(validate_name("bad\nname").is_err());
    }
}
