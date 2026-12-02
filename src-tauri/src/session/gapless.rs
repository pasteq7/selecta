//! Gapless joins: handing the next track to mpv shortly before the current one ends.
use super::*;

impl Session {
    /// Takes back the track queued in mpv, so the current one ends the normal way.
    /// Call before anything that may change which track comes next.
    pub(super) fn disarm(&mut self) {
        if self.armed.take().is_some_and(|a| a.next.is_some()) {
            if let Some(e) = self.engine.as_mut() {
                let _ = e.queue_next(None);
            }
        }
    }
    /// Near the end of the current track, hands the following one to mpv so it starts without
    /// a gap. Same sample rate only: a rate change reopens the output and the EQ anyway.
    pub(super) fn arm(
        &mut self,
        lib: &library::Library,
        position: f64,
        duration: f64,
    ) -> Result<()> {
        if !self.settings.gapless || self.preview.is_some() || self.file.is_none() {
            self.disarm();
            return Ok(());
        }
        if duration <= 0. || duration - position > GAPLESS_ARM_SECS {
            return Ok(());
        }
        let key = (
            self.selection,
            self.index,
            self.settings.repeat,
            self.settings.liked_only,
        );
        if self.armed.as_ref().is_some_and(|a| a.key == key) {
            return Ok(());
        }
        let next = (|| -> Result<Option<(usize, library::PlaybackFile, query::Track)>> {
            let index = if self.settings.repeat == Repeat::One {
                Some(self.index)
            } else {
                self.target(&self.allowed(lib)?, 1)
            };
            let Some(index) = index else {
                return Ok(None);
            };
            let id = self.ids[index];
            let file = query::playback_file(lib, id)?;
            let rate = file.sample_rate();
            if rate.is_none() || rate != self.file.as_ref().and_then(|f| f.sample_rate()) {
                return Ok(None);
            }
            // Crossfeed is stereo-only, so a channel change has to go through a normal load.
            if self.crossfeed_profile().is_some()
                && file.channels() != self.file.as_ref().and_then(|f| f.channels())
            {
                return Ok(None);
            }
            Ok(Some((index, file, query::track(lib, id)?)))
        })()
        .unwrap_or(None);
        let gain = next
            .as_ref()
            .and_then(|(_, f, _)| self.measured_gain(Some(f)));
        let Some(e) = self.engine.as_mut() else {
            return Ok(());
        };
        e.queue_next(
            next.as_ref()
                .map(|(_, file, _)| (file.path.as_path(), file.cue, gain)),
        )?;
        self.armed = Some(Armed { key, next });
        Ok(())
    }
    /// Follows mpv onto the queued track once it has started.
    pub(super) fn follow_gapless(&mut self, lib: &library::Library) -> Result<()> {
        if !self.armed.as_ref().is_some_and(|a| a.next.is_some()) {
            return Ok(());
        }
        let Some(e) = self.engine.as_mut() else {
            return Ok(());
        };
        match e.playlist_pos()? {
            1 => {
                let (index, file, track) = self
                    .armed
                    .take()
                    .and_then(|a| a.next)
                    .ok_or("Engine unavailable")?;
                self.end_listen(false);
                self.settings.position = 0.;
                // Queue edits disarm first, so the index still holds this track; stay safe if not.
                self.index = if self.ids.get(index) == Some(&track.id) {
                    index
                } else {
                    self.ids
                        .iter()
                        .position(|id| *id == track.id)
                        .unwrap_or(self.index)
                };
                self.file = Some(file);
                self.current = Some(track);
            }
            -1 => {
                // The queued file could not be opened and mpv went idle: advance the normal way,
                // which reports the track and skips it.
                self.armed = None;
                self.end_listen(false);
                self.advance(lib, 1, true)?;
            }
            _ => {}
        }
        Ok(())
    }
}
