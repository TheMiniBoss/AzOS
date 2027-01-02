//! What the apps play, as Windows knows it: read it, follow it, ask for the next one.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use azos_core::apps::Icon;
use azos_core::media::{Can, Media, Order};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{Error, Result};

use crate::com::Com;

const EVERY: Duration = Duration::from_secs(2);
/// The side of a cover, in pixels.
const COVER: u32 = 128;
/// No cover is as heavy.
const HEAVY: u64 = 16 << 20;

/// What plays now, or played last. `None`: no app plays anything.
pub fn read() -> Result<Option<Media>> {
    let _com = Com::multithreaded();
    Ok(Manager::RequestAsync()?
        .join()?
        .GetCurrentSession()
        .ok()
        .and_then(|session| media(&session).ok()))
}

/// Waits for the answer of the app.
pub fn ask(order: Order) -> Result<()> {
    let _com = Com::multithreaded();
    let session = Manager::RequestAsync()?.join()?.GetCurrentSession()?;
    match order {
        Order::Previous => session.TrySkipPreviousAsync()?,
        Order::Toggle => session.TryTogglePlayPauseAsync()?,
        Order::Next => session.TrySkipNextAsync()?,
    }
    .join()?;
    Ok(())
}

fn media(session: &Session) -> Result<Media> {
    let about = session.TryGetMediaPropertiesAsync()?.join()?;
    let state = session.GetPlaybackInfo()?;
    let controls = state.Controls()?;
    Ok(Media {
        title: about.Title()?.to_string(),
        artist: about.Artist().unwrap_or_default().to_string(),
        cover: about.Thumbnail().and_then(|picture| cover(&picture)).ok(),
        playing: playing(session)?,
        can: Can {
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
        },
    })
}

fn playing(session: &Session) -> Result<bool> {
    Ok(session.GetPlaybackInfo()?.PlaybackStatus()? == Playback::Playing)
}

/// The middle of the picture, small.
fn cover(picture: &IRandomAccessStreamReference) -> Result<Icon> {
    let stream = picture.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > HEAVY {
        return Err(Error::new(E_ABORT, "no cover"));
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let read = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; read as usize];
    reader.ReadBytes(&mut bytes)?;
    // SAFETY: COM is started by the callers; `bytes` outlives the decoder, and `rgba` has the size given.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(&bytes)?;
        let file =
            factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = file.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let least = w.min(h).max(1);
        let small = |v: u32| (u64::from(v) * u64::from(COVER) / u64::from(least)).max(1) as u32;
        let (w, h) = (small(w), small(h));
        let scaled = factory.CreateBitmapScaler()?;
        scaled.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let plain = factory.CreateFormatConverter()?;
        plain.Initialize(
            &scaled,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let middle = WICRect {
            X: ((w - COVER) / 2) as i32,
            Y: ((h - COVER) / 2) as i32,
            Width: COVER as i32,
            Height: COVER as i32,
        };
        let mut rgba = vec![0; (COVER * COVER * 4) as usize];
        plain.CopyPixels(&middle, COVER * 4, &mut rgba)?;
        Ok(Icon {
            width: COVER,
            height: COVER,
            rgba,
        })
    }
}

enum Wake {
    Changed,
    /// Another app plays.
    Other,
}

/// Follows what plays from a thread of its own, as long as AzOS runs: an app that does not answer holds this thread
/// only. `on_change` is called there, at once, then at each change.
pub fn follow(mut on_change: impl FnMut(Option<Media>) + Send + 'static) {
    std::thread::spawn(move || {
        let _com = Com::multithreaded();
        if let Err(e) = watch(&mut on_change) {
            eprintln!("AzOS: no answer from the media: {e}");
        }
    });
}

fn watch(on_change: &mut impl FnMut(Option<Media>)) -> Result<()> {
    let (wake, wakes) = mpsc::channel();
    let manager = Manager::RequestAsync()?.join()?;
    let other = wake.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = other.send(Wake::Other);
        Ok(())
    }))?;
    let mut followed = Followed::new(&manager, &wake);
    let mut last = None;
    loop {
        let now = followed.as_ref().and_then(|f| media(&f.session).ok());
        if last.as_ref() != Some(&now) {
            on_change(now.clone());
            last = Some(now);
        }
        let first = loop {
            match wakes.recv_timeout(EVERY) {
                Ok(wake) => break wake,
                // Some apps change a moment after they say so, and say it once.
                Err(RecvTimeoutError::Timeout) => {
                    let playing = followed.as_ref().and_then(|f| playing(&f.session).ok());
                    let told = last.as_ref().and_then(Option::as_ref).map(|m: &Media| m.playing);
                    if playing != told {
                        break Wake::Other;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        };
        // A new title sends many at once: one read answers them all.
        if std::iter::once(first)
            .chain(wakes.try_iter())
            .any(|w| matches!(w, Wake::Other))
        {
            followed = Followed::new(&manager, &wake);
        }
    }
}

/// An app that plays, and what undoes the calls it sends.
struct Followed {
    session: Session,
    about: i64,
    state: i64,
}

impl Followed {
    fn new(manager: &Manager, wake: &mpsc::Sender<Wake>) -> Option<Followed> {
        let session = manager.GetCurrentSession().ok()?;
        let (about, state) = (wake.clone(), wake.clone());
        let about = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = about.send(Wake::Changed);
            Ok(())
        }));
        let state = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = state.send(Wake::Changed);
            Ok(())
        }));
        Some(Followed {
            about: about.ok()?,
            state: state.ok()?,
            session,
        })
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.about);
        let _ = self.session.RemovePlaybackInfoChanged(self.state);
    }
}
