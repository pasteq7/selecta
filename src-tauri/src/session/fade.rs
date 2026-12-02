//! Fade between tracks while gapless is off: the end of a track fades out and the next fades in.
use super::*;

impl Session {
    /// Scales the live volume by how close the track is to its end (and, after a natural
    /// advance, to its start). Restores the full volume as soon as no fade applies.
    pub(super) fn track_fade(&mut self, position: f64, duration: f64) -> Result<()> {
        let secs = f64::from(self.settings.fade_secs);
        let active = self.fades_between_tracks() && self.preview.is_none();
        let mut factor = 1_f64;
        if active && !self.settings.muted {
            if duration > 0. {
                factor = factor.min(((duration - position) / secs).clamp(0., 1.));
            }
            if self.fade_in {
                factor = factor.min((position / secs).clamp(0., 1.));
            }
        }
        if !active || position >= secs {
            self.fade_in = false;
        }
        let target = self.level();
        let Some(e) = self.engine.as_mut() else {
            return Ok(());
        };
        if factor < 1. {
            self.fading = true;
            e.volume(target * factor)?;
        } else if self.fading {
            self.fading = false;
            e.volume(target)?;
        }
        Ok(())
    }
}
