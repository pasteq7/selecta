//! Output control: a fixed output sample rate, and Direct output, which keeps Selecta's own
//! processing (software volume, ReplayGain, EQ, fades, forced rate) out of the signal.
//! The saved volume, gain, EQ and fade choices are kept and come back when Direct is turned off.
use super::*;

/// Sample rates offered for a fixed output rate (0 = each track's own rate).
pub const OUTPUT_RATES: [u32; 9] = [
    0, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000,
];

/// Output buffer sizes offered, in milliseconds.
pub const AUDIO_BUFFERS_MS: [u32; 5] = [200, 500, 1000, 1500, 2000];

/// Time per step of a volume glide.
const GLIDE_STEP_MS: u64 = 3;

impl Session {
    /// Volume the engine should play at right now.
    pub(super) fn level(&self) -> f64 {
        if self.settings.muted {
            0.
        } else if self.settings.direct {
            100.
        } else {
            self.settings.volume
        }
    }
    /// One step of a skip's fade-in (started by `load`): the volume follows the share of
    /// `FADE_IN_MS` gone by, up to the live level, so a volume change on the way is kept.
    pub(super) fn skip_fade_step(&mut self) {
        let Some(began) = self.skip_fade_in else {
            return;
        };
        let share = (began.elapsed().as_secs_f64() * 1000. / FADE_IN_MS as f64).min(1.);
        let target = self.level();
        let Some(e) = self.engine.as_mut() else {
            self.skip_fade_in = None;
            return;
        };
        // A failed step ends the fade at full level; the tick reports a broken engine.
        if share >= 1. || e.volume(target * share).is_err() {
            self.skip_fade_in = None;
            let _ = e.volume(target);
        }
    }
    /// Moves the engine to `level()` after a volume or mute change. A jump in one go clicks,
    /// so audible changes glide in steps of at most ~1.5% over a few milliseconds. While a
    /// track fade is running the tick applies the new level (scaled by the fade) instead.
    pub(super) fn glide_to_level(&mut self) -> Result<()> {
        // A volume change during a skip's fade-in glides from where the fade has got to.
        self.skip_fade_in = None;
        if self.fading {
            return Ok(());
        }
        let to = self.level();
        let Some(e) = self.engine.as_mut() else {
            return Ok(());
        };
        let from = e.applied_volume().unwrap_or(to);
        let delta = (to - from).abs();
        if delta <= 1.5 || !e.audible() {
            return Ok(e.volume(to)?);
        }
        let steps = (delta / 1.5).ceil().clamp(2., 16.) as u64;
        Ok(e.ramp_steps(from, to, steps * GLIDE_STEP_MS, steps)?)
    }
    /// ReplayGain mode handed to mpv.
    pub(super) fn gain_mode(&self) -> &'static str {
        if self.settings.direct {
            "no"
        } else {
            self.settings.gain.mpv()
        }
    }
    /// EQ settings handed to mpv: bypassed (curve kept) under Direct output.
    pub(super) fn eq_settings(
        &self,
        settings: &crate::equalizer::Settings,
    ) -> crate::equalizer::Settings {
        let mut settings = settings.clone();
        if self.settings.direct {
            settings.enabled = false;
        }
        settings
    }
    /// Measured-loudness gain for `file` under the current ReplayGain mode (None when off,
    /// under Direct output, or when the file has tags or is not measured).
    pub(super) fn measured_gain(&self, file: Option<&library::PlaybackFile>) -> Option<f64> {
        let gains = file?.gains?;
        let (preamp, clip) = (self.settings.gain_preamp, self.settings.gain_clip);
        match (self.settings.direct, &self.settings.gain) {
            (true, _) | (_, Gain::Off) => None,
            (_, Gain::Track) => Some(gains.gain(false, preamp, clip)),
            (_, Gain::Album) => Some(gains.gain(true, preamp, clip)),
        }
    }
    /// bs2b profile handed to mpv (None when off or under Direct output).
    pub(super) fn crossfeed_profile(&self) -> Option<&'static str> {
        match (self.settings.direct, self.settings.crossfeed) {
            (true, _) | (_, Crossfeed::Off) => None,
            (_, Crossfeed::Default) => Some("default"),
            (_, Crossfeed::Cmoy) => Some("cmoy"),
            (_, Crossfeed::Jmeier) => Some("jmeier"),
        }
    }
    /// Output rate handed to mpv (0 = no conversion asked for).
    pub(super) fn rate_target(&self) -> u32 {
        if self.settings.direct {
            0
        } else {
            self.settings.output_rate
        }
    }
    /// Short skip/seek dips; off under Direct output.
    pub(super) fn dips(&self) -> bool {
        !self.settings.direct
    }
    /// The Fade between tracks setting is in effect.
    pub(super) fn fades_between_tracks(&self) -> bool {
        self.settings.fade_secs > 0 && !self.settings.gapless && !self.settings.direct
    }
    /// Re-sends volume, ReplayGain, EQ and output rate after Direct or the rate changed.
    pub(super) fn apply_output(&mut self) -> Result<()> {
        let level = self.level();
        let gain = if self.preview.is_some() {
            "no"
        } else {
            self.gain_mode()
        };
        let eq = self.eq_settings(&self.equalizer.settings);
        let rate = self.rate_target();
        let crossfeed = self.crossfeed_profile();
        let measured = if self.preview.is_some() {
            None
        } else {
            self.measured_gain(self.file.as_ref())
        };
        self.fading = false;
        self.skip_fade_in = None;
        // The queued next entry carries the old gain; it is handed over again near the end.
        self.disarm();
        let Some(e) = self.engine.as_mut() else {
            return Ok(());
        };
        e.volume(level)?;
        e.replay_gain(gain, self.settings.gain_preamp, self.settings.gain_clip)?;
        e.equalizer(&eq)?;
        e.fallback_gain(measured)?;
        e.crossfeed(crossfeed)?;
        e.output_rate(rate)?;
        Ok(e.audio_buffer(self.settings.audio_buffer_ms)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_output_overrides_processing_but_keeps_choices() {
        let mut s = Session::new(PathBuf::from("unused-generated-test-player"));
        s.settings.volume = 40.;
        s.settings.gain = Gain::Album;
        s.settings.fade_secs = 4;
        s.settings.gapless = false;
        s.settings.output_rate = 96_000;
        s.equalizer.settings.enabled = true;
        assert_eq!(s.level(), 40.);
        assert_eq!(s.gain_mode(), "album");
        assert_eq!(s.rate_target(), 96_000);
        assert!(s.fades_between_tracks() && s.dips());
        assert!(s.eq_settings(&s.equalizer.settings).enabled);
        assert_eq!(s.crossfeed_profile(), None);
        s.settings.crossfeed = Crossfeed::Cmoy;
        assert_eq!(s.crossfeed_profile(), Some("cmoy"));

        s.settings.direct = true;
        assert_eq!(s.crossfeed_profile(), None);
        assert_eq!(s.level(), 100.);
        assert_eq!(s.gain_mode(), "no");
        assert_eq!(s.rate_target(), 0);
        assert!(!s.fades_between_tracks() && !s.dips());
        assert!(!s.eq_settings(&s.equalizer.settings).enabled);
        assert!(s.equalizer.settings.enabled, "the saved EQ choice is kept");
        s.settings.muted = true;
        assert_eq!(s.level(), 0., "mute still silences");

        // Sessions saved before these settings existed still load, with both off.
        let mut old = serde_json::to_value(&s.settings).unwrap();
        let map = old.as_object_mut().unwrap();
        map.remove("outputRate");
        map.remove("direct");
        map.remove("audioBufferMs");
        let old: Saved = serde_json::from_value(old).unwrap();
        assert_eq!((old.output_rate, old.direct, old.volume), (0, false, 40.));
        assert_eq!(old.audio_buffer_ms, 500);
    }
}
