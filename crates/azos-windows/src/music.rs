//! Plays the songs and the videos, and reads what their files say of them.

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use azos_core::media::Order;
use azos_core::music::{Ask, Song, Told};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{
    MediaPlaybackState, MediaPlayer, MediaPlayerAudioCategory, MediaPlayerError, MediaPlayerFailedEventArgs,
};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::FileProperties::{ThumbnailMode, ThumbnailOptions, ThumbnailType};
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::MediaFoundation::{
    MF_E_AUDIO_PLAYBACK_DEVICE_INVALIDATED, MF_E_AUDIO_SERVICE_NOT_RUNNING, MF_E_CANNOT_CREATE_SINK,
    MF_E_NO_AUDIO_PLAYBACK_DEVICE,
};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_Media_Duration, PKEY_Music_AlbumArtist, PKEY_Music_AlbumTitle, PKEY_Music_Artist,
    PKEY_Music_TrackNumber, PKEY_Title,
};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_BESTEFFORT, IPropertyStore, SHGetPropertyStoreFromParsingName,
};
use windows::core::{BSTR, HRESULT, HSTRING, Ref, Result};

use crate::com::Com;
use crate::video::Frames;

/// How often the place in the song is told.
const TELL: Duration = Duration::from_millis(250);

/// What its file says of a song, or at least its name.
pub fn song(path: &Path) -> Song {
    let mut song = Song::of(path);
    let _com = Com::new();
    // SAFETY: a path that outlives the call.
    let store = unsafe {
        SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(&HSTRING::from(path), None, GPS_BESTEFFORT)
    };
    let Ok(store) = store else {
        return song;
    };
    // SAFETY: a constant key; the value is ours.
    let value = |key: &PROPERTYKEY| unsafe { store.GetValue(key) }.ok();
    let text = |key| {
        let text = value(key).and_then(|v| BSTR::try_from(&v).ok());
        text.map_or(String::new(), |t| t.to_string().trim().to_string())
    };
    let number = |key| value(key).and_then(|v| u64::try_from(&v).ok()).unwrap_or(0);
    let title = text(&PKEY_Title);
    if !title.is_empty() {
        song.title = title;
    }
    song.artist = text(&PKEY_Music_Artist);
    song.album = text(&PKEY_Music_AlbumTitle);
    song.by = text(&PKEY_Music_AlbumArtist);
    song.track = number(&PKEY_Music_TrackNumber) as u32;
    song.length = number(&PKEY_Media_Duration) / 10_000;
    song
}

enum Wake {
    Ask(Ask),
    /// Nobody asks anything any more.
    Gone,
    Changed,
    Ended,
    Failed(Told),
    Order(Order),
}

/// Plays what it is asked, on a thread of its own, until the sender goes. `tell` is called there, with the number of the
/// song.
pub fn player(tell: impl Fn(u64, Told) + Send + 'static) -> Sender<Ask> {
    start(None, tell)
}

/// The same with the pictures of a video, which go to `frames`.
pub fn video_player(frames: Frames, tell: impl Fn(u64, Told) + Send + 'static) -> Sender<Ask> {
    start(Some(frames), tell)
}

fn start(frames: Option<Frames>, tell: impl Fn(u64, Told) + Send + 'static) -> Sender<Ask> {
    let (ask, asked) = mpsc::channel();
    let (wake, wakes) = mpsc::channel();
    let asks = wake.clone();
    std::thread::spawn(move || {
        for ask in asked {
            if asks.send(Wake::Ask(ask)).is_err() {
                break;
            }
        }
        let _ = asks.send(Wake::Gone);
    });
    std::thread::spawn(move || {
        let _com = Com::multithreaded();
        let (mut number, mut volume, mut waiting) = (0, 1.0, None);
        // A computer without the media of Windows, or whose loudspeaker left: the next song tries again.
        while let Err(e) = play(
            &wake,
            &wakes,
            frames.as_ref(),
            &mut number,
            &mut volume,
            waiting.take(),
            &tell,
        ) {
            tell(number, Told::Failed(e.message()));
            waiting = loop {
                match wakes.recv() {
                    Ok(Wake::Ask(Ask::Volume(to))) => volume = to,
                    Ok(Wake::Ask(Ask::Open(to, song))) => {
                        number = to;
                        break Some(Wake::Ask(Ask::Open(to, song)));
                    }
                    Ok(Wake::Gone) | Err(_) => return,
                    Ok(_) => {}
                }
            };
        }
    });
    ask
}

fn play(
    wake: &Sender<Wake>,
    wakes: &mpsc::Receiver<Wake>,
    frames: Option<&Frames>,
    number: &mut u64,
    volume: &mut f64,
    mut waiting: Option<Wake>,
    tell: &impl Fn(u64, Told),
) -> Result<()> {
    let player = MediaPlayer::new()?;
    player.SetVolume(*volume)?;
    match frames {
        Some(frames) => {
            player.SetAudioCategory(MediaPlayerAudioCategory::Movie)?;
            frames.take(&player)?;
        }
        None => player.SetAudioCategory(MediaPlayerAudioCategory::Media)?,
    }
    // The keys and the bar go through us: only the app knows what comes next.
    player.CommandManager()?.SetIsEnabled(false)?;
    let keys = player.SystemMediaTransportControls()?;
    let session = player.PlaybackSession()?;
    listen(wake, &player, &keys)?;
    loop {
        let state = session.PlaybackState()?;
        let moves = !matches!(state, MediaPlaybackState::None | MediaPlaybackState::Paused);
        let next = match waiting.take() {
            Some(next) => Ok(next),
            None if moves => wakes.recv_timeout(TELL),
            None => wakes.recv().map_err(RecvTimeoutError::from),
        };
        match next {
            Ok(Wake::Gone) | Err(RecvTimeoutError::Disconnected) => {
                stay_lit(false);
                return player.Close();
            }
            Err(RecvTimeoutError::Timeout) | Ok(Wake::Changed) => {}
            Ok(Wake::Ended) => tell(*number, Told::Ended),
            Ok(Wake::Failed(how)) => tell(*number, how),
            Ok(Wake::Order(order)) => tell(*number, Told::Order(order)),
            Ok(Wake::Ask(Ask::Open(to, song))) => {
                *number = to;
                if let Some(frames) = frames {
                    frames.renew();
                }
                if let Err(e) = open(&player, &keys, &song, frames.is_some()) {
                    tell(to, Told::Failed(e.message()));
                }
            }
            Ok(Wake::Ask(Ask::Play(true))) => player.Play()?,
            Ok(Wake::Ask(Ask::Play(false))) => player.Pause()?,
            Ok(Wake::Ask(Ask::Seek(mut to))) => {
                // A drag asks for many places: the last one counts.
                while let Ok(next) = wakes.try_recv() {
                    match next {
                        Wake::Ask(Ask::Seek(later)) => to = later,
                        Wake::Changed => {}
                        other => {
                            waiting = Some(other);
                            break;
                        }
                    }
                }
                session.SetPosition(TimeSpan {
                    Duration: to as i64 * 10_000,
                })?;
            }
            Ok(Wake::Ask(Ask::Volume(to))) => {
                *volume = to.clamp(0.0, 1.0);
                player.SetVolume(*volume)?;
            }
            Ok(Wake::Ask(Ask::Around(before, after))) => {
                keys.SetIsPreviousEnabled(before)?;
                keys.SetIsNextEnabled(after)?;
            }
        }
        let state = session.PlaybackState()?;
        let playing = !matches!(state, MediaPlaybackState::None | MediaPlaybackState::Paused);
        keys.SetPlaybackStatus(if playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })?;
        if frames.is_some() {
            stay_lit(playing);
        }
        let ms = |time: Result<TimeSpan>| time.map_or(0, |t| (t.Duration / 10_000).max(0) as u64);
        tell(
            *number,
            Told::At {
                at: ms(session.Position()),
                length: ms(session.NaturalDuration()),
                playing,
            },
        );
    }
}

/// The screen does not go dark while a video plays. It holds for this thread.
fn stay_lit(on: bool) {
    let how = if on {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: flags only.
    unsafe { SetThreadExecutionState(how) };
}

fn listen(wake: &Sender<Wake>, player: &MediaPlayer, keys: &SystemMediaTransportControls) -> Result<()> {
    let (changed, ended, failed, pressed) = (wake.clone(), wake.clone(), wake.clone(), wake.clone());
    player
        .PlaybackSession()?
        .PlaybackStateChanged(&TypedEventHandler::new(move |_, _| {
            let _ = changed.send(Wake::Changed);
            Ok(())
        }))?;
    player.MediaEnded(&TypedEventHandler::new(move |_, _| {
        let _ = ended.send(Wake::Ended);
        Ok(())
    }))?;
    player.MediaFailed(&TypedEventHandler::new(
        move |_, how: Ref<MediaPlayerFailedEventArgs>| {
            let how = how.ok()?;
            let _ = failed.send(Wake::Failed(failure(how.Error()?, how.ExtendedErrorCode()?)));
            Ok(())
        },
    ))?;
    keys.SetIsEnabled(true)?;
    keys.SetIsPlayEnabled(true)?;
    keys.SetIsPauseEnabled(true)?;
    keys.ButtonPressed(&TypedEventHandler::new(
        move |_, which: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let wake = match which.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Wake::Ask(Ask::Play(true)),
                SystemMediaTransportControlsButton::Pause => Wake::Ask(Ask::Play(false)),
                SystemMediaTransportControlsButton::Next => Wake::Order(Order::Next),
                SystemMediaTransportControlsButton::Previous => Wake::Order(Order::Previous),
                _ => return Ok(()),
            };
            let _ = pressed.send(wake);
            Ok(())
        },
    ))?;
    Ok(())
}

fn failure(kind: MediaPlayerError, code: HRESULT) -> Told {
    if [
        // What a song gets on a computer without a loudspeaker.
        MF_E_CANNOT_CREATE_SINK,
        MF_E_NO_AUDIO_PLAYBACK_DEVICE,
        MF_E_AUDIO_PLAYBACK_DEVICE_INVALIDATED,
        MF_E_AUDIO_SERVICE_NOT_RUNNING,
    ]
    .contains(&code)
    {
        return Told::NoSound;
    }
    let why = match kind {
        MediaPlayerError::SourceNotSupported | MediaPlayerError::DecodingError => {
            "Windows cannot play this file.".into()
        }
        _ => code.message(),
    };
    // The code, for whoever looks it up.
    Told::Failed(format!("{why} (0x{:08X})", code.0))
}

fn open(player: &MediaPlayer, keys: &SystemMediaTransportControls, song: &Song, video: bool) -> Result<()> {
    player.Pause()?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(song.path.as_path()))?.join()?;
    player.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
    player.Play()?;
    let about = keys.DisplayUpdater()?;
    about.ClearAll()?;
    if video {
        about.SetType(MediaPlaybackType::Video)?;
        about.VideoProperties()?.SetTitle(&HSTRING::from(&song.title))?;
        return about.Update();
    }
    about.SetType(MediaPlaybackType::Music)?;
    let words = about.MusicProperties()?;
    words.SetTitle(&HSTRING::from(&song.title))?;
    words.SetArtist(&HSTRING::from(&song.artist))?;
    words.SetAlbumTitle(&HSTRING::from(&song.album))?;
    // The cover in the file, when it has one.
    let cover = file
        .GetThumbnailAsync(ThumbnailMode::MusicView, 300, ThumbnailOptions::UseCurrentScale)
        .and_then(|asked| asked.join())
        .ok()
        .filter(|cover| cover.Type().is_ok_and(|kind| kind == ThumbnailType::Image));
    if let Some(cover) = cover {
        about.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&cover)?)?;
    }
    about.Update()
}
