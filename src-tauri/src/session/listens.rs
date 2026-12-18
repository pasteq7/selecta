//! Play-history bookkeeping: when a listen starts, counts and is saved.
use super::*;

impl Session {
    /// Ends the current listen; `skipped` marks a Next press before the track counted.
    pub fn end_listen(&mut self, skipped: bool) {
        if let Some(row) = self.listen.take().and_then(|a| a.finish(skipped)) {
            if self.pending_listens.len() < 1000 {
                self.pending_listens.push(row);
            }
        }
    }
    /// Writes finished listens; on a busy database they stay pending for a later checkpoint.
    pub(super) fn flush_listens(&mut self, lib: &library::Library, timeout: Option<Duration>) {
        if self.pending_listens.is_empty() {
            return;
        }
        let written = lib.connect().and_then(|mut db| {
            if let Some(timeout) = timeout {
                db.busy_timeout(timeout).map_err(|e| e.to_string())?;
            }
            if library::listens::paused(&db) {
                return Ok(());
            }
            library::listens::record(&mut db, &self.pending_listens).map_err(library::err)
        });
        if written.is_ok() {
            self.pending_listens.clear();
        }
    }
    /// Follows the playing library track and adds the time actually heard: muted time, or
    /// time at volume 0, is not heard, so a queue left muted makes no plays or scrobbles.
    pub(super) fn observe_listen(&mut self, position: f64, playing: bool) {
        if self.preview.is_some() {
            return;
        }
        let audible = self.level() > 0.;
        let Some(id) = self.current.as_ref().map(|t| t.id) else {
            return;
        };
        if self.listen.as_ref().is_some_and(|l| l.track_id != id) {
            self.end_listen(false);
        }
        let current = &self.current;
        let listen = self.listen.get_or_insert_with(|| {
            library::listens::Active::start(current.as_ref().expect("current track"))
        });
        listen.observe(position, playing, audible);
        if playing && audible {
            if let Some(track) = current {
                library::scrobble::playing(track, listen.started_at);
            }
        }
    }
}
