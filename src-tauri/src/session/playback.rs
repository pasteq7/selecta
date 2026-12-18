//! Loading tracks, moving through the queue and editing it.
use super::*;

impl Session {
    pub(super) fn close_engine(&mut self) -> Result<()> {
        self.armed = None;
        self.skip_fade_in = None;
        if let Some(mut e) = self.engine.take() {
            e.shutdown()?;
        }
        self.file = None;
        Ok(())
    }
    pub fn stop(&mut self) -> Result<()> {
        if self.preview.is_none() {
            self.end_listen(false);
        }
        self.close_engine()?;
        self.preview = None;
        self.settings.position = 0.;
        Ok(())
    }
    pub(super) fn load(
        &mut self,
        lib: &library::Library,
        id: i64,
        playing: bool,
        position: f64,
    ) -> Result<()> {
        let target = self.level();
        let dips = self.dips();
        // Short fade out/in when switching away from a track that is still
        // sounding (skips, picks); natural end-of-track advances stay untouched.
        let mut faded = false;
        self.disarm();
        // A fade-in still running from the last skip ends here: this one fades out from where it got to.
        self.skip_fade_in = None;
        // The next file is found and opened while the playing track fades out: on a cold disk
        // that takes about as long as the fade, which is mostly waiting.
        let engine = &mut self.engine;
        let read = std::thread::scope(|scope| {
            let reading = scope.spawn(|| -> Result<_> {
                Ok((query::playback_file(lib, id)?, query::track(lib, id)?))
            });
            if let Some(e) = engine.as_mut() {
                if dips && target > 0. && e.audible() {
                    // Start from the live volume: a track-end fade may already have lowered it.
                    let from = e.applied_volume().unwrap_or(target).min(target);
                    faded = e.ramp(from, 0., FADE_OUT_MS).is_ok();
                }
            }
            reading.join()
        });
        let (file, current) = read.map_err(|_| "Track could not be read")??;
        let gain = self.gain_mode();
        let (preamp, clip) = (self.settings.gain_preamp, self.settings.gain_clip);
        let eq = self.eq_settings(&self.equalizer.settings);
        let rate = self.rate_target();
        let buffer = self.settings.audio_buffer_ms;
        let measured = self.measured_gain(Some(&file));
        let crossfeed = self.crossfeed_profile();
        if let Some(e) = self.engine.as_mut() {
            // A skip during playback keeps the output running (silent) while the next file
            // opens: pausing stops the WASAPI stream for the whole load, and Bluetooth
            // headsets then stutter for seconds while the link restarts.
            if !(faded && playing) {
                e.pause(true)?;
            }
            e.load_with_rate(&file.path, file.cue, file.sample_rate(), measured)?;
        } else {
            let mut e = player::Player::start(&self.binary, &file.path)?;
            if file.cue.is_some() || measured.is_some() {
                e.load_with_rate(&file.path, file.cue, file.sample_rate(), measured)?;
            }
            self.engine = Some(e);
        }
        // A natural advance with fading on starts silent; the tick brings it up in fine steps.
        if self.fade_in {
            self.fading = true;
        }
        let e = self.engine.as_mut().ok_or("Engine unavailable")?;
        // A skip stays silent until its fade-in below.
        e.volume(if self.fade_in || (faded && playing) {
            0.
        } else {
            target
        })?;
        e.replay_gain(gain, preamp, clip)?;
        e.equalizer(&eq)?;
        e.output_rate(rate)?;
        e.audio_buffer(buffer)?;
        e.crossfeed(crossfeed)?;
        if self.settings.device != "auto" || self.settings.exclusive {
            if let Err(error) = e.device(&self.settings.device, self.settings.exclusive) {
                self.settings.device = "auto".into();
                self.settings.exclusive = false;
                e.device("auto", false)?;
                self.report(format!(
                    "Saved output is unavailable; using default shared audio: {error}"
                ));
            }
        }
        let e = self.engine.as_mut().ok_or("Engine unavailable")?;
        if position > 0. {
            let duration = e.duration().unwrap_or(0.);
            if position < duration {
                e.seek(position)?;
            }
        }
        if faded && playing {
            e.volume(0.)?;
            e.pause(false)?;
            // The pump brings the volume up (`skip_fade_step`), so the skip answers as soon as
            // the new track plays instead of after its fade-in.
            self.skip_fade_in = Some(Instant::now());
        } else {
            e.pause(!playing)?;
        }
        self.file = Some(file);
        self.current = Some(current);
        Ok(())
    }
    pub(super) fn load_current(&mut self, lib: &library::Library, playing: bool) -> Result<()> {
        let mut skipped = 0;
        while let Some(id) = self.ids.get(self.index).copied() {
            match self.load(lib, id, playing, self.settings.position) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.report(format!("Track {id}: {e}"));
                    self.close_engine()?;
                    self.settings.position = 0.;
                    skipped += 1;
                    if skipped >= 100 || self.index + 1 >= self.ids.len() {
                        self.current = None;
                        return Err(
                            "No playable track found; repair files and press Play to retry".into(),
                        );
                    }
                    self.index += 1;
                }
            }
        }
        Err("The queue is empty".into())
    }
    pub fn play(
        &mut self,
        lib: &library::Library,
        r: &query::Request,
        shuffle: bool,
        start: Option<i64>,
    ) -> Result<Snapshot> {
        let ids = query::resolve(lib, r)?;
        if let (Some(id), false, Some(query::GroupFilter::Album { key })) =
            (start, shuffle, &r.filter.group)
        {
            if ids.contains(&id) && self.pick_from_album(lib, key, id)? {
                return self.play_picked(lib);
            }
        }
        // A playlist is a deliberate pick, so it plays whole: Liked only is turned off.
        if r.filter.playlist_id.is_some() {
            self.settings.liked_only = false;
        }
        self.play_ids(lib, ids, shuffle, start)
    }
    /// Makes `id` the queue's current track when it is picked from the album already playing and
    /// other music is still to come, so a shuffle or playlist goes on after it, or when the queue
    /// is that album shuffled. False leaves the queue alone: the pick then plays its album as a
    /// new queue.
    pub(super) fn pick_from_album(
        &mut self,
        lib: &library::Library,
        key: &str,
        id: i64,
    ) -> Result<bool> {
        let Some(&playing) = self.ids.get(self.index) else {
            return Ok(false);
        };
        if !query::track(lib, playing).is_ok_and(|t| t.album_key == key) {
            return Ok(false);
        }
        // The whole album in its own order, whatever the view filters or sorts by.
        let album = query::resolve(
            lib,
            &query::Request {
                filter: query::Filter {
                    group: Some(query::GroupFilter::Album { key: key.into() }),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        let allowed = self.allowed(lib)?;
        let to_come = if self.settings.repeat == Repeat::All {
            0
        } else {
            self.index + 1
        };
        let goes_on = self.ids[to_come..]
            .iter()
            .any(|n| !album.contains(n) && allowed.as_ref().is_none_or(|liked| liked.contains(n)));
        // A shuffled queue of just this album keeps its order too: replaying the album would
        // reshuffle it on every pick.
        if !goes_on && !(self.settings.shuffled && self.ids.iter().all(|n| album.contains(n))) {
            return Ok(false);
        }
        if id == playing {
            return Ok(true);
        }
        // The copy still to come, if any, else one already played.
        let at = (self.index + 1..self.ids.len())
            .chain((0..self.index).rev())
            .find(|&at| self.ids[at] == id);
        match at {
            // Playing through the album in order: go to the track there, as in the album itself.
            Some(at)
                if !self.settings.shuffled && {
                    let between = &self.ids[at.min(self.index)..=at.max(self.index)];
                    album.windows(between.len()).any(|run| run == between)
                } =>
            {
                self.index = at;
            }
            // Otherwise it moves up to play now, so it is not heard twice.
            Some(at) => self.move_up(at),
            None => {
                if self.ids.len() >= 100000 {
                    return Ok(false);
                }
                let natural = &mut self.settings.natural;
                let after = natural.iter().position(|n| *n == playing);
                natural.insert(after.map_or(natural.len(), |at| at + 1), id);
                self.index += 1;
                self.ids.insert(self.index, id);
            }
        }
        Ok(true)
    }
    /// With Shuffle on, a pick from the list already playing (the same tracks, in any order)
    /// plays now inside that shuffle, instead of shuffling the list again on every pick.
    pub(super) fn pick_from_shuffle(&mut self, ids: &[i64], id: i64) -> bool {
        if !self.settings.shuffled || ids.len() != self.ids.len() || !ids.contains(&id) {
            return false;
        }
        let Some(&playing) = self.ids.get(self.index) else {
            return false;
        };
        let (mut queued, mut picked) = (self.ids.clone(), ids.to_vec());
        queued.sort_unstable();
        picked.sort_unstable();
        if queued != picked {
            return false;
        }
        if id != playing {
            // The copy still to come, if any, else one already played.
            let Some(at) = (self.index + 1..self.ids.len())
                .chain((0..self.index).rev())
                .find(|&at| self.ids[at] == id)
            else {
                return false;
            };
            self.move_up(at);
        }
        true
    }
    /// Moves the track at `at` to play now, right after the one playing.
    fn move_up(&mut self, at: usize) {
        let id = self.ids.remove(at);
        if at > self.index {
            self.index += 1;
        }
        self.ids.insert(self.index, id);
    }
    /// Plays the queue's current track after a pick kept the queue.
    fn play_picked(&mut self, lib: &library::Library) -> Result<Snapshot> {
        if self.preview.is_none() {
            self.end_listen(false);
        }
        self.preview = None;
        self.settings.position = 0.;
        self.selection += 1;
        self.errors.clear();
        let result = self.load_current(lib, true);
        self.persist(lib)?;
        result?;
        let mut snapshot = self.snapshot()?;
        snapshot.queue_kept = true;
        Ok(snapshot)
    }
    /// Plays a Recent list from `start`, newest first: each played track once, by its latest
    /// play, or the liked tracks by when they were liked.
    pub fn play_recent(
        &mut self,
        lib: &library::Library,
        list: library::listens::RecentList,
        start: Option<i64>,
    ) -> Result<Snapshot> {
        let ids = library::listens::recent_ids(lib, list)?;
        // The list is a deliberate pick, so it plays whole, as a playlist does.
        self.settings.liked_only = false;
        self.play_ids(lib, ids, false, start)
    }
    /// Plays a mood mix in its built order: shuffle and Liked only are turned off, since the
    /// built list is the point.
    pub fn play_mix(
        &mut self,
        lib: &library::Library,
        ids: Vec<i64>,
        start: Option<i64>,
    ) -> Result<Snapshot> {
        if ids.len() > library::smart::MAX_LIMIT as usize {
            return Err("Mix is too long".into());
        }
        self.settings.shuffled = false;
        self.settings.liked_only = false;
        self.play_ids(lib, ids, false, start)
    }
    /// Plays exactly `ids` (in order unless shuffled).
    pub fn play_ids(
        &mut self,
        lib: &library::Library,
        mut ids: Vec<i64>,
        shuffle: bool,
        start: Option<i64>,
    ) -> Result<Snapshot> {
        if ids.is_empty() {
            return Err(library::Error::not_found("No matching tracks to play"));
        }
        if ids.len() > 100000 {
            return Err("Queue is limited to 100,000 tracks".into());
        }
        if start.is_some_and(|id| !ids.contains(&id)) {
            return Err("Selected track no longer matches".into());
        }
        if let Some(id) = start.filter(|_| !shuffle) {
            if self.pick_from_shuffle(&ids, id) {
                return self.play_picked(lib);
            }
        }
        let liked = if self.settings.liked_only {
            Some(liked_ids(lib)?)
        } else {
            None
        };
        // A track the user picked plays even when unliked; liked-only resumes from the next skip.
        if start.is_none()
            && liked
                .as_ref()
                .is_some_and(|set| !ids.iter().any(|id| set.contains(id)))
        {
            return Err("No liked tracks here; turn off Liked only to play everything".into());
        }
        // Keep the running engine: load() swaps the file in place (as skips do), which avoids
        // quitting and respawning mpv on every play. A failed load still closes it.
        if self.preview.is_none() {
            self.end_listen(false);
        }
        self.preview = None;
        self.settings.position = 0.;
        self.settings.natural = ids.clone();
        self.settings.manual.clear();
        self.settings.shuffled |= shuffle;
        if self.settings.shuffled {
            ids.shuffle(&mut rand::rng());
            // The picked track leads, so every other one is still to come; left in its random
            // place, those before it would look played and never be reached.
            if let Some(at) = start.and_then(|id| ids.iter().position(|n| *n == id)) {
                ids.swap(0, at);
            }
        }
        self.index = start
            .and_then(|id| ids.iter().position(|n| *n == id))
            .or_else(|| {
                liked
                    .as_ref()
                    .and_then(|set| ids.iter().position(|id| set.contains(id)))
            })
            .unwrap_or(0);
        self.playable = liked.as_ref().map_or(ids.len(), |set| {
            ids.iter().filter(|id| set.contains(id)).count()
        });
        self.ids = ids;
        self.selection += 1;
        self.errors.clear();
        let result = self.load_current(lib, true);
        self.persist(lib)?;
        result?;
        self.snapshot()
    }
    pub(super) fn advance(
        &mut self,
        lib: &library::Library,
        direction: i32,
        automatic: bool,
    ) -> Result<()> {
        if self.preview.is_some() {
            return Err("Return to your music before changing the queue".into());
        }
        self.settings.position = 0.;
        if automatic && self.settings.repeat == Repeat::One {
            return self.load_current(lib, true);
        }
        let allowed = self.allowed(lib)?;
        let Some(next) = self.target(&allowed, direction) else {
            if direction < 0 {
                return Err(if allowed.is_some() {
                    "No earlier liked track".into()
                } else {
                    "Already at the first track".into()
                });
            }
            if let Some(e) = self.engine.as_mut() {
                e.pause(true)?;
            }
            return Ok(());
        };
        self.index = next;
        self.load_current(lib, true)
    }
    /// Nearest queue position `direction` steps away that liked-only (`allowed`) lets playback reach.
    pub(super) fn target(
        &self,
        allowed: &Option<std::collections::HashSet<i64>>,
        direction: i32,
    ) -> Option<usize> {
        let mut at = self.index;
        for _ in 0..self.ids.len() {
            let next = self.step(at, direction)?;
            at = next;
            if allowed
                .as_ref()
                .is_none_or(|set| set.contains(&self.ids[next]))
            {
                return Some(next);
            }
        }
        None
    }
    pub(super) fn step(&self, from: usize, direction: i32) -> Option<usize> {
        let wrap = self.settings.repeat == Repeat::All && !self.ids.is_empty();
        if direction < 0 {
            match from {
                0 if wrap => Some(self.ids.len() - 1),
                0 => None,
                _ => Some(from - 1),
            }
        } else if from + 1 < self.ids.len() {
            Some(from + 1)
        } else if wrap {
            Some(0)
        } else {
            None
        }
    }
    /// Tracks liked-only may step onto, or None when the mode is off.
    pub(super) fn allowed(
        &self,
        lib: &library::Library,
    ) -> Result<Option<std::collections::HashSet<i64>>> {
        if !self.settings.liked_only {
            return Ok(None);
        }
        let mut set = liked_ids(lib)?;
        set.extend(self.settings.manual.iter().copied());
        Ok(Some(set))
    }
    pub fn enqueue(&mut self, lib: &library::Library, r: &query::Request) -> Result<Snapshot> {
        let ids = query::resolve(lib, r)?;
        if self.ids.len() + ids.len() > 100000 {
            return Err("Queue is limited to 100,000 tracks".into());
        }
        self.settings.natural.extend(ids.iter());
        self.settings.manual.extend(ids.iter());
        self.ids.extend(ids);
        self.selection += 1;
        self.disarm();
        self.persist(lib)?;
        self.snapshot()
    }
    /// Artwork of the tracks Previous and Next would play (Liked only and Repeat all included), so the player can
    /// load their covers before they are needed and switch cover and title together.
    pub fn neighbour_art(&self, lib: &library::Library) -> Result<[Option<String>; 2]> {
        if self.preview.is_some() || self.ids.is_empty() {
            return Ok([None, None]);
        }
        let allowed = self.allowed(lib)?;
        let art = |direction| {
            self.target(&allowed, direction)
                .and_then(|at| query::track(lib, self.ids[at]).ok())
                .and_then(|track| track.art_key)
        };
        Ok([art(-1), art(1)])
    }
    /// Up to 50 rows of the queue as it will play: Liked only leaves out the tracks it skips,
    /// except the playing one. Without an `offset`, the page holding the playing track; one past
    /// the end gives the last page.
    pub fn queue(&self, lib: &library::Library, offset: Option<usize>) -> Result<QueuePage> {
        const ROWS: usize = 50;
        if offset.is_some_and(|offset| offset > 100000) {
            return Err("Queue offset exceeds bounds".into());
        }
        let allowed = self.allowed(lib)?;
        let shown: Vec<usize> = (0..self.ids.len())
            .filter(|&at| {
                at == self.index
                    || allowed
                        .as_ref()
                        .is_none_or(|set| set.contains(&self.ids[at]))
            })
            .collect();
        let index = shown.iter().position(|&at| at == self.index).unwrap_or(0);
        let last = shown.len().saturating_sub(1) / ROWS * ROWS;
        let offset = offset.unwrap_or(index / ROWS * ROWS).min(last);
        Ok(QueuePage {
            revision: self.selection,
            total: shown.len(),
            index,
            playing: self.index,
            offset,
            rows: shown
                .iter()
                .enumerate()
                .skip(offset)
                .take(ROWS)
                .map(|(number, &position)| QueueRow {
                    position,
                    number,
                    above: number.checked_sub(1).map(|n| shown[n]),
                    below: shown.get(number + 1).copied(),
                    id: self.ids[position],
                    track: query::track(lib, self.ids[position]).ok(),
                })
                .collect(),
        })
    }
    pub fn edit_queue(
        &mut self,
        lib: &library::Library,
        revision: u64,
        action: QueueAction,
    ) -> Result<Snapshot> {
        if revision != self.selection {
            return Err("Queue changed; refresh and try again".into());
        }
        if self.preview.is_some() {
            return Err("Return to your music before editing the queue".into());
        }
        let playing = self
            .engine
            .as_mut()
            .and_then(|e| e.snapshot().ok())
            .is_some_and(|s| !s.paused);
        self.disarm();
        match action {
            QueueAction::ClearUpcoming {} => self.ids.truncate(self.index + 1),
            QueueAction::Jump { position } => {
                if position >= self.ids.len() {
                    return Err("Invalid queue position".into());
                }
                self.index = position;
                self.settings.position = 0.;
                self.load_current(lib, true)?;
            }
            QueueAction::Move { from, to } => {
                if from >= self.ids.len() || to >= self.ids.len() {
                    return Err("Invalid queue position".into());
                }
                let id = self.ids.remove(from);
                self.ids.insert(to, id);
                if self.index == from {
                    self.index = to;
                } else if from < self.index && to >= self.index {
                    self.index -= 1;
                } else if from > self.index && to <= self.index {
                    self.index += 1;
                }
            }
            QueueAction::Remove { position } => {
                if position >= self.ids.len() {
                    return Err("Invalid queue position".into());
                }
                self.ids.remove(position);
                if self.ids.is_empty() {
                    self.stop()?;
                    self.current = None;
                    self.index = 0;
                } else if position == self.index {
                    self.index = self.index.min(self.ids.len() - 1);
                    self.settings.position = 0.;
                    self.load_current(lib, playing)?;
                } else if position < self.index {
                    self.index -= 1;
                }
            }
        }
        let mut remaining = std::collections::HashMap::<i64, usize>::new();
        for id in &self.ids {
            *remaining.entry(*id).or_default() += 1;
        }
        self.settings.manual.retain(|id| remaining.contains_key(id));
        self.settings.natural.retain(|id| {
            if let Some(n) = remaining.get_mut(id) {
                if *n > 0 {
                    *n -= 1;
                    return true;
                }
            }
            false
        });
        self.selection += 1;
        self.persist(lib)?;
        self.snapshot()
    }
}
