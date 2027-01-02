//! Puts the pictures of a video in textures that a window can show, without a copy by the processor.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC,
    D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread, ID3D11Query,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_UNSUPPORTED, DXGI_SHARED_RESOURCE_READ, IDXGIAdapter, IDXGIFactory4,
    IDXGIResource1, IDXGISurface,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{Interface, PCWSTR, Result};

/// Filled in turn: the one on screen is never written.
const TEXTURES: usize = 3;

/// What shows them. Called on threads of Windows.
pub trait Screen: Send + 'static {
    /// For a video of this size: `NT` handles of shared textures, closed after the call.
    fn sized(&mut self, textures: &[u64], size: (u32, u32));
    /// This texture holds the picture of now.
    fn drew(&mut self, texture: usize);
    fn failed(&mut self, why: String);
}

/// The way from a player to a screen.
#[derive(Clone)]
pub struct Frames(Arc<Mutex<Inner>>);

struct Inner {
    /// The graphics card of the window.
    card: Option<u64>,
    screen: Box<dyn Screen>,
    gpu: Option<Gpu>,
    size: (u32, u32),
    next: usize,
    failed: bool,
}

struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    done: ID3D11Query,
    surfaces: Vec<IDirect3DSurface>,
}

// SAFETY: a device and its surfaces go from thread to thread; its context is protected in `new`, and used under the lock of `Frames`.
unsafe impl Send for Gpu {}

impl Frames {
    /// `card`: the LUID of the graphics card of the window, its high part in the high bits.
    pub fn new(card: Option<u64>, screen: impl Screen) -> Frames {
        Frames(Arc::new(Mutex::new(Inner {
            card,
            screen: Box::new(screen),
            gpu: None,
            size: (0, 0),
            next: 0,
            failed: false,
        })))
    }

    /// From now on, the pictures of `player` come here.
    pub fn take(&self, player: &MediaPlayer) -> Result<()> {
        player.SetIsVideoFrameServerEnabled(true)?;
        let inner = self.0.clone();
        player.VideoFrameAvailable(&TypedEventHandler::new(
            move |player: windows::core::Ref<MediaPlayer>, _| {
                let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
                if let Err(e) = inner.draw(player.ok()?)
                    && !inner.failed
                {
                    // Once: the next ones fail too.
                    inner.failed = true;
                    inner
                        .screen
                        .failed(format!("{} (0x{:08X})", e.message(), e.code().0));
                }
                Ok(())
            },
        ))?;
        Ok(())
    }
}

impl Frames {
    /// Another video comes: the screen gets textures of its own for it.
    pub fn renew(&self) {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (inner.size, inner.failed) = ((0, 0), false);
    }
}

impl Inner {
    fn draw(&mut self, player: &MediaPlayer) -> Result<()> {
        let session = player.PlaybackSession()?;
        let size = (session.NaturalVideoWidth()?, session.NaturalVideoHeight()?);
        if size.0 == 0 || size.1 == 0 {
            return Ok(());
        }
        if self.gpu.is_none() {
            self.gpu = Some(Gpu::new(self.card)?);
        }
        let Some(gpu) = &mut self.gpu else { return Ok(()) };
        if self.size != size {
            let mut handles = Vec::new();
            gpu.surfaces.clear();
            for _ in 0..TEXTURES {
                let (surface, handle) = gpu.surface(size)?;
                gpu.surfaces.push(surface);
                handles.push(handle);
            }
            self.screen.sized(&handles, size);
            for handle in handles {
                // SAFETY: made by `surface`, closed once.
                let _ = unsafe { CloseHandle(HANDLE(handle as usize as *mut _)) };
            }
            self.size = size;
        }
        player.CopyFrameToVideoSurface(&gpu.surfaces[self.next])?;
        gpu.finish();
        self.screen.drew(self.next);
        self.next = (self.next + 1) % TEXTURES;
        Ok(())
    }
}

impl Gpu {
    fn new(card: Option<u64>) -> Result<Gpu> {
        // SAFETY: no pointer; the card may be gone.
        let card = card.and_then(|card| unsafe {
            CreateDXGIFactory1::<IDXGIFactory4>()
                .ok()?
                .EnumAdapterByLuid::<IDXGIAdapter>(LUID {
                    LowPart: card as u32,
                    HighPart: (card >> 32) as i32,
                })
                .ok()
        });
        let made = match &card {
            Some(card) => Gpu::on(Some(card), D3D_DRIVER_TYPE_UNKNOWN),
            None => Gpu::on(None, D3D_DRIVER_TYPE_HARDWARE),
        };
        made.or_else(|_| Gpu::on(None, D3D_DRIVER_TYPE_WARP))
    }

    fn on(card: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE) -> Result<Gpu> {
        let (mut device, mut context, mut done) = (None, None, None);
        // SAFETY: pointers to locals.
        unsafe {
            D3D11CreateDevice(
                card,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or(DXGI_ERROR_UNSUPPORTED)?;
            let context: ID3D11DeviceContext = context.ok_or(DXGI_ERROR_UNSUPPORTED)?;
            // The player draws with it from its own threads.
            let _ = context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let query = D3D11_QUERY_DESC {
                Query: D3D11_QUERY_EVENT,
                MiscFlags: 0,
            };
            device.CreateQuery(&query, Some(&mut done))?;
            Ok(Gpu {
                device,
                context,
                done: done.ok_or(DXGI_ERROR_UNSUPPORTED)?,
                surfaces: Vec::new(),
            })
        }
    }

    /// A texture that the player fills, and its handle for the window.
    fn surface(&self, size: (u32, u32)) -> Result<(IDirect3DSurface, u64)> {
        let about = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        let mut texture = None;
        // SAFETY: pointers to locals; the surface keeps the texture.
        unsafe {
            self.device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.ok_or(DXGI_ERROR_UNSUPPORTED)?;
            let surface = CreateDirect3D11SurfaceFromDXGISurface(&texture.cast::<IDXGISurface>()?)?.cast()?;
            let handle = texture.cast::<IDXGIResource1>()?.CreateSharedHandle(
                None,
                DXGI_SHARED_RESOURCE_READ.0,
                PCWSTR::null(),
            )?;
            Ok((surface, handle.0 as usize as u64))
        }
    }

    /// Waits until the picture is whole.
    fn finish(&self) {
        // SAFETY: objects of this device; a pointer to a local.
        unsafe {
            self.context.End(&self.done);
            self.context.Flush();
            let mut done = 0i32;
            // "Not yet" leaves it at 0, and a lost card answers an error.
            while self
                .context
                .GetData(&self.done, Some((&raw mut done).cast()), 4, 0)
                .is_ok()
                && done == 0
            {
                std::thread::sleep(Duration::from_micros(500));
            }
        }
    }
}
