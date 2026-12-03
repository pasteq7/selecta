//! Windows media controls (SMTC): the volume/media flyout, the lock screen, keyboard media keys
//! and headset buttons. Button presses go to the hotkeys worker, which runs the same playback
//! actions as the taskbar buttons; that worker also pushes play state and the current track here.
//! Only metadata, the track's position and length, and a cached cover thumbnail are shared;
//! never file paths. Seeking from the flyout's timeline goes to the same worker.
use crate::{hotkeys, library::artwork};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use windows::{
    core::{factory, HSTRING},
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs as Moved,
        SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
        SystemMediaTransportControlsTimelineProperties as Timeline,
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference},
    Win32::{
        Foundation::HWND,
        System::{Com::CoIncrementMTAUsage, WinRT::ISystemMediaTransportControlsInterop},
    },
};

/// What the media controls show for the current item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub art_key: Option<String>,
}

struct State {
    controls: SystemMediaTransportControls,
    status: Option<MediaPlaybackStatus>,
    media: Option<Option<Media>>,
    timeline: Option<Pushed>,
}

/// The timeline last sent to Windows, which moves it along on its own while playing.
#[derive(Clone, Copy, Debug)]
struct Pushed {
    position: f64,
    duration: f64,
    playing: bool,
    at: Instant,
}

/// Re-send the timeline only when it drifts this far from where Windows thinks it is
/// (a seek, a stall), or on a new track or play state; Windows asks for sparse updates.
const DRIFT_SECS: f64 = 1.5;
static STATE: Mutex<Option<State>> = Mutex::new(None);
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Registers the main window with Windows media controls. Must run on the main thread.
pub fn install(window: &tauri::WebviewWindow, service: Arc<hotkeys::Service>) {
    let Ok(hwnd) = window.hwnd() else { return };
    // Updates come from the hotkeys worker, which never initialises COM; keep an implicit
    // process MTA alive so its WinRT calls (agile objects, in-memory streams) always work.
    if unsafe { CoIncrementMTAUsage() }.is_err() {
        return;
    }
    if let Ok(controls) = controls(HWND(hwnd.0 as _), service) {
        if let Ok(mut state) = STATE.lock() {
            *state = Some(State {
                controls,
                status: None,
                media: None,
                timeline: None,
            });
        }
    }
}

fn controls(
    hwnd: HWND,
    service: Arc<hotkeys::Service>,
) -> windows::core::Result<SystemMediaTransportControls> {
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    let seeker = service.clone();
    controls.ButtonPressed(
        &TypedEventHandler::<SystemMediaTransportControls, Pressed>::new(move |_, args| {
            if let Some(action) = action(args.ok()?.Button()?, PLAYING.load(Ordering::Relaxed)) {
                service.trigger(action);
            }
            Ok(())
        }),
    )?;
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        Moved,
    >::new(move |_, args| {
        let seconds = seconds(args.ok()?.RequestedPlaybackPosition()?);
        if seconds.is_finite() && seconds >= 0. {
            seeker.seek(seconds);
        }
        Ok(())
    }))?;
    Ok(controls)
}

fn seconds(span: TimeSpan) -> f64 {
    span.Duration as f64 / 1e7
}
fn span(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds.max(0.) * 1e7).round() as i64,
    }
}

/// Whether the timeline must be sent again: a new track length or play state, or the real
/// position drifting from what Windows extrapolates from the last push.
fn due(last: Option<&Pushed>, position: f64, duration: f64, playing: bool, now: Instant) -> bool {
    let Some(last) = last else { return true };
    if last.duration != duration || last.playing != playing {
        return true;
    }
    let expected = if playing {
        last.position + now.duration_since(last.at).as_secs_f64()
    } else {
        last.position
    };
    (position - expected.min(duration)).abs() > DRIFT_SECS
}

/// Hotkeys action index for a button (0 = Play/Pause toggle, 1 = Next, 2 = Previous,
/// 3 = Stop). Play while playing and Pause while paused do nothing rather than toggle.
fn action(button: Button, playing: bool) -> Option<usize> {
    match button {
        Button::Play if !playing => Some(0),
        Button::Pause if playing => Some(0),
        Button::Next => Some(1),
        Button::Previous => Some(2),
        Button::Stop => Some(3),
        _ => None,
    }
}

/// Pushes play state, the current item and its timeline (position, length in seconds);
/// unchanged values are skipped. Any thread.
pub fn update(playing: bool, media: Option<Media>, timeline: Option<(f64, f64)>, art_dir: &Path) {
    PLAYING.store(playing, Ordering::Relaxed);
    let Ok(mut guard) = STATE.lock() else { return };
    let Some(state) = guard.as_mut() else { return };
    // Record before applying so a failing call is not retried on every poll.
    if state.media.as_ref() != Some(&media) {
        state.media = Some(media.clone());
        let _ = show(&state.controls, media.as_ref(), art_dir);
    }
    let status = match (&media, playing) {
        (None, _) => MediaPlaybackStatus::Stopped,
        (Some(_), true) => MediaPlaybackStatus::Playing,
        (Some(_), false) => MediaPlaybackStatus::Paused,
    };
    if state.status != Some(status) {
        state.status = Some(status);
        let _ = state.controls.SetPlaybackStatus(status);
    }
    let (position, duration) = timeline.unwrap_or((0., 0.));
    let now = Instant::now();
    if due(state.timeline.as_ref(), position, duration, playing, now) {
        state.timeline = Some(Pushed {
            position,
            duration,
            playing,
            at: now,
        });
        let _ = push_timeline(&state.controls, position, duration);
    }
}

/// An all-zero timeline hides the seek bar (previews, unknown lengths).
fn push_timeline(
    controls: &SystemMediaTransportControls,
    position: f64,
    duration: f64,
) -> windows::core::Result<()> {
    let t = Timeline::new()?;
    t.SetStartTime(span(0.))?;
    t.SetEndTime(span(duration))?;
    t.SetMinSeekTime(span(0.))?;
    t.SetMaxSeekTime(span(duration))?;
    t.SetPosition(span(position.min(duration)))?;
    controls.UpdateTimelineProperties(&t)
}

fn show(
    controls: &SystemMediaTransportControls,
    media: Option<&Media>,
    art_dir: &Path,
) -> windows::core::Result<()> {
    let updater = controls.DisplayUpdater()?;
    updater.ClearAll()?;
    if let Some(m) = media {
        updater.SetType(MediaPlaybackType::Music)?;
        let music = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(&m.title))?;
        music.SetArtist(&HSTRING::from(&m.artist))?;
        music.SetAlbumTitle(&HSTRING::from(&m.album))?;
        music.SetAlbumArtist(&HSTRING::from(&m.album_artist))?;
        let cover = m.art_key.as_deref().and_then(|key| {
            [384, 192, 768]
                .into_iter()
                .find_map(|size| artwork::variant(art_dir, key, size).ok().flatten())
        });
        if let Some(bytes) = cover {
            // A missing thumbnail is fine; the text still shows.
            if let Ok(thumbnail) = thumbnail(&bytes) {
                updater.SetThumbnail(&thumbnail)?;
            }
        }
    }
    updater.Update()?;
    controls.SetIsEnabled(media.is_some())
}

fn thumbnail(bytes: &[u8]) -> windows::core::Result<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn media_buttons_map_to_playback_actions() {
        assert_eq!(action(Button::Play, false), Some(0));
        assert_eq!(action(Button::Play, true), None);
        assert_eq!(action(Button::Pause, true), Some(0));
        assert_eq!(action(Button::Pause, false), None);
        assert_eq!(action(Button::Next, true), Some(1));
        assert_eq!(action(Button::Previous, false), Some(2));
        assert_eq!(action(Button::Stop, true), Some(3));
        assert_eq!(action(Button::FastForward, true), None);
    }
    #[test]
    fn timeline_is_resent_only_on_change_or_drift() {
        let at = Instant::now();
        let last = Pushed {
            position: 10.,
            duration: 200.,
            playing: true,
            at,
        };
        let later = at + Duration::from_secs(4);
        assert!(due(None, 0., 0., false, at));
        // Playing on as Windows expects: nothing to send.
        assert!(!due(Some(&last), 14.2, 200., true, later));
        // A seek, a pause, a new track.
        assert!(due(Some(&last), 90., 200., true, later));
        assert!(due(Some(&last), 14., 200., false, later));
        assert!(due(Some(&last), 0., 180., true, later));
        // Paused: Windows holds the position still.
        let paused = Pushed {
            playing: false,
            ..last
        };
        assert!(!due(Some(&paused), 10., 200., false, later));
        assert_eq!(span(1.5).Duration, 15_000_000);
        assert_eq!(seconds(span(42.25)), 42.25);
    }
}
