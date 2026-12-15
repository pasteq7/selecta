//! Transport commands (play, pause, seek, volume, ...) and equalizer actions.
use super::*;

impl Session {
    pub fn transport(&mut self, lib: &library::Library, action: Action) -> Result<Snapshot> {
        // Volume and mute are already audible; saving them must never wait behind another
        // SQLite writer (that froze the slider and then failed with "database is locked").
        let quick_save = matches!(action, Action::Volume { .. } | Action::Mute {});
        match action {
            Action::Play {} => {
                if let Some(e) = self.engine.as_mut() {
                    e.pause(false)?;
                } else {
                    self.load_current(lib, true)?;
                }
            }
            Action::Pause {} => {
                if let Some(e) = self.engine.as_mut() {
                    e.pause(true)?;
                }
            }
            Action::Stop {} => {
                if let Some(p) = self.preview.take() {
                    self.settings.position = p.position;
                    if self.ids.is_empty() {
                        self.close_engine()?;
                        self.current = None;
                    } else {
                        self.load_current(lib, false)?;
                    }
                } else {
                    self.stop()?;
                }
            }
            Action::Next {} => {
                if self.preview.is_none() {
                    self.end_listen(true);
                }
                self.fade_in = false;
                self.advance(lib, 1, false)?
            }
            Action::Previous {} => {
                self.fade_in = false;
                self.advance(lib, -1, false)?
            }
            Action::Seek { seconds } => {
                let target = self.level();
                let dips = self.dips();
                // A seek right after a skip ends its fade-in: the dip starts from where it got to.
                self.skip_fade_in = None;
                let e = self.engine.as_mut().ok_or("Nothing is playing")?;
                let from = e.applied_volume().unwrap_or(target).min(target);
                // Brief dip around the jump so the waveform isn't cut mid-cycle.
                let faded = dips
                    && target > 0.
                    && e.audible()
                    && e.ramp_steps(from, 0., SEEK_FADE_MS, SEEK_FADE_STEPS)
                        .is_ok();
                let result = e.seek(seconds);
                if faded {
                    e.ramp_steps(0., target, SEEK_FADE_MS, SEEK_FADE_STEPS)?;
                }
                result?;
                if self.preview.is_none() {
                    self.settings.position = seconds;
                }
            }
            Action::Volume { value } => {
                if !value.is_finite() || !(0.0..=100.).contains(&value) {
                    return Err("Volume must be 0–100".into());
                }
                if self.settings.direct {
                    return Err(
                        "Direct output keeps the volume at 100%; use your DAC or amplifier".into(),
                    );
                }
                self.settings.volume = value;
                self.settings.muted = false;
                self.glide_to_level()?;
            }
            Action::Mute {} => {
                self.settings.muted = !self.settings.muted;
                self.glide_to_level()?;
            }
            Action::LikedOnly { enabled } => {
                if enabled && !self.ids.is_empty() {
                    let liked = liked_ids(lib)?;
                    if !self.ids.iter().any(|id| liked.contains(id)) {
                        return Err("No liked tracks in this queue".into());
                    }
                }
                if enabled != self.settings.liked_only {
                    self.settings.liked_only = enabled;
                    // The queue list shows other tracks now, so open ones must reload.
                    self.selection += 1;
                }
                self.disarm();
            }
            Action::Repeat { mode } => {
                self.settings.repeat = mode;
                self.disarm();
            }
            Action::Gapless { enabled } => {
                self.settings.gapless = enabled;
                self.disarm();
            }
            Action::Fade { seconds } => {
                if seconds > 12 {
                    return Err("Fade must be 0–12 seconds".into());
                }
                self.settings.fade_secs = seconds;
            }
            Action::Crossfeed { profile } => {
                self.settings.crossfeed = profile;
                self.apply_output()?;
            }
            Action::OutputRate { rate } => {
                if !OUTPUT_RATES.contains(&rate) {
                    return Err("Unsupported output sample rate".into());
                }
                self.settings.output_rate = rate;
                self.apply_output()?;
            }
            Action::AudioBuffer { ms } => {
                if !AUDIO_BUFFERS_MS.contains(&ms) {
                    return Err("Unsupported audio buffer size".into());
                }
                self.settings.audio_buffer_ms = ms;
                if let Some(e) = self.engine.as_mut() {
                    e.audio_buffer(ms)?;
                }
            }
            Action::Direct { enabled } => {
                self.settings.direct = enabled;
                if enabled {
                    self.fade_in = false;
                }
                self.apply_output()?;
            }
            Action::Gain { mode } => {
                self.settings.gain = mode;
                self.apply_output()?;
            }
            Action::GainOptions { preamp, clip } => {
                if !(-15. ..=15.).contains(&preamp) {
                    return Err("ReplayGain preamp must be −15 to +15 dB".into());
                }
                self.settings.gain_preamp = (preamp * 10.).round() / 10.;
                self.settings.gain_clip = clip;
                self.apply_output()?;
            }
            Action::Resume { enabled } => self.settings.resume = enabled,
            Action::Follow { enabled } => self.settings.follow = enabled,
            Action::Shuffle { enabled } => {
                if enabled != self.settings.shuffled {
                    let upcoming = self.index.saturating_add(1).min(self.ids.len());
                    if enabled {
                        self.ids[upcoming..].shuffle(&mut rand::rng());
                    } else {
                        let mut ranks = std::collections::HashMap::new();
                        for (position, id) in self.settings.natural.iter().enumerate() {
                            ranks.entry(*id).or_insert(position);
                        }
                        // Continue in natural order from the playing track; tracks that come
                        // before it wrap to the end instead of playing next.
                        let n = self.settings.natural.len();
                        let current = self
                            .ids
                            .get(self.index)
                            .and_then(|id| ranks.get(id))
                            .copied();
                        self.ids[upcoming..].sort_by_key(|id| match (ranks.get(id), current) {
                            (Some(&r), Some(c)) => (r + n - c - 1) % n,
                            (Some(&r), None) => r,
                            (None, _) => usize::MAX,
                        });
                    }
                    self.settings.shuffled = enabled;
                    self.selection += 1;
                    self.disarm();
                }
            }
            Action::Device { name, exclusive } => {
                // Keep playing across the switch if music was playing before it.
                let was_playing = self.preview.is_none()
                    && self
                        .engine
                        .as_mut()
                        .and_then(|e| e.snapshot().ok())
                        .is_some_and(|s| s.running && !s.paused);
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.device(&name, exclusive) {
                        let _ = engine.pause(true);
                        return Err(error.into());
                    }
                } else if name != "auto" || exclusive {
                    return Err("Load a track first, or reset to default shared output".into());
                }
                let old_index = self.index;
                self.settings.device = name;
                self.settings.exclusive = exclusive;
                // Reopening audio after a failed exclusive/device change can leave mpv idle.
                // Reload the validated local source so retry never stays silently stuck.
                if self.preview.is_none() {
                    let position = self.settings.position;
                    self.close_engine()?;
                    self.settings.position = position;
                    if !self.ids.is_empty() {
                        let id = self.ids[old_index];
                        if let Err(error) = self.load(lib, id, was_playing, position) {
                            self.index = old_index;
                            self.settings.position = position;
                            self.settings.device = "auto".into();
                            self.settings.exclusive = false;
                            self.close_engine()?;
                            self.load(lib, id, false, position)?;
                            self.report(format!("Requested output failed; restored default shared output, paused: {error}"));
                        }
                    }
                }
            }
            Action::Preview { id } => {
                if self.preview.is_some() {
                    return Err("Return to your music before starting another preview".into());
                }
                query::track(lib, id)?;
                let s = self.snapshot()?;
                let prior = self.current.clone();
                self.settings.position = s.player.position;
                if let Some(e) = self.engine.as_mut() {
                    e.pause(true)?;
                }
                if let Err(e) = self.load(lib, id, true, 0.) {
                    self.close_engine()?;
                    self.current = prior;
                    return Err(e);
                }
                self.preview = Some(Preview {
                    position: self.settings.position,
                    was_playing: s.player.running && !s.player.paused,
                    label: "Local preview".into(),
                });
            }
            Action::Return {} => {
                if let Some(p) = self.preview.take() {
                    self.settings.position = p.position;
                    if self.ids.is_empty() {
                        self.close_engine()?;
                        self.current = None;
                    } else {
                        self.load_current(lib, p.was_playing)?;
                    }
                }
            }
        }
        if quick_save {
            // Busy: `last_save` stays old, so the next playback tick retries without waiting.
            if let Err(error) = self.persist_with_timeout(lib, Some(Duration::ZERO)) {
                self.report(format!(
                    "Volume will be saved on the next checkpoint: {error}"
                ));
            }
        } else {
            self.persist(lib)?;
        }
        self.snapshot()
    }
    pub fn equalizer_action(
        &mut self,
        lib: &library::Library,
        action: crate::equalizer::Action,
    ) -> Result<crate::equalizer::View> {
        use crate::equalizer::{Action, Preset};
        let mut next = self.equalizer.clone();
        let mut changed = true;
        match action {
            Action::Status => changed = false,
            Action::Apply { settings } => {
                settings.validate()?;
                next.settings = settings;
            }
            Action::ImportText { text } => {
                next.settings = crate::equalizer::parse_text(&text, &next.settings)?;
                next.settings.enabled = true;
            }
            Action::SavePreset { name } => {
                crate::equalizer::validate_name(&name)?;
                if next
                    .presets
                    .iter()
                    .any(|p| p.name.to_lowercase() == name.to_lowercase())
                {
                    return Err(
                        "A preset with that name already exists; choose another name".into(),
                    );
                }
                next.presets.push(Preset {
                    name,
                    settings: next.settings.clone(),
                });
            }
            Action::DeletePreset { name } => {
                crate::equalizer::validate_name(&name)?;
                next.presets.retain(|p| p.name != name);
            }
        }
        next.validate()?;
        if changed {
            let (applied, previous) = (
                self.eq_settings(&next.settings),
                self.eq_settings(&self.equalizer.settings),
            );
            if let Some(engine) = self.engine.as_mut() {
                if let Err(error) = engine.equalizer(&applied) {
                    if let Err(rollback) = engine.reset_equalizer(&previous) {
                        let _ = engine.pause(true);
                        return Err(format!("EQ change failed: {error}. Recovery failed; playback paused: {rollback}").into());
                    }
                    return Err(
                        format!("EQ change failed; previous sound restored: {error}").into(),
                    );
                }
            }
            if self.save_enabled {
                if let Err(error) = next.save(lib) {
                    if let Some(engine) = self.engine.as_mut() {
                        if let Err(rollback) = engine.reset_equalizer(&previous) {
                            let _ = engine.pause(true);
                            return Err(format!("EQ save failed: {error}. Recovery failed; playback paused: {rollback}").into());
                        }
                    }
                    return Err(format!("EQ settings could not be saved: {error}").into());
                }
            }
            self.equalizer = next;
        }
        let rate = self.engine.as_mut().map_or(48000., |e| e.equalizer_rate());
        let mut view = self.equalizer.view(rate);
        view.source_active = self.engine.is_some();
        Ok(view)
    }
}
