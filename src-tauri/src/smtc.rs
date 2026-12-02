//! Windows media controls (SMTC): the volume/media flyout, the lock screen, keyboard media keys
//! and headset buttons. Button presses go to the hotkeys worker, which runs the same playback
//! actions as the taskbar buttons; that worker also pushes play state and the current track here.
//! Only metadata and a cached cover thumbnail are shared; never file paths.
use crate::{hotkeys, library::artwork};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use windows::{
    core::{factory, HSTRING},
    Foundation::TypedEventHandler,
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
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
}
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
    controls.ButtonPressed(
        &TypedEventHandler::<SystemMediaTransportControls, Pressed>::new(move |_, args| {
            if let Some(action) = action(args.ok()?.Button()?, PLAYING.load(Ordering::Relaxed)) {
                service.trigger(action);
            }
            Ok(())
        }),
    )?;
    Ok(controls)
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

/// Pushes play state and the current item; unchanged values are skipped. Any thread.
pub fn update(playing: bool, media: Option<Media>, art_dir: &Path) {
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
}
