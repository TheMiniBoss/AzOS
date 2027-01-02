//! A picture of the screen: taken, kept in a file, and given to the other apps.

use std::path::Path;

use azos_core::apps::Icon;
use azos_core::edge::Area;
use windows::Win32::Foundation::{GENERIC_WRITE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, IWICImagingFactory,
    WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsIconic};
use windows::core::{BOOL, HSTRING, Result};

use crate::com::Com;
use crate::{behind, files, windows as open};

/// This screen as it is now, and the windows on it, the front one first, in pixels from its corner.
pub fn screen(area: Area) -> Result<(Icon, Vec<Area>)> {
    Ok((behind::whole(area)?, frames(area)))
}

/// Dialogs and menus too, but neither the bar and the Dock nor the desktop.
fn frames(screen: Area) -> Vec<Area> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        let traits = open::traits(hwnd);
        let mut frame = RECT::default();
        // SAFETY: accept any window; `frame` is a local of the size given, and `list` the vector below, which
        // outlives the call.
        unsafe {
            if traits.visible
                && !traits.cloaked
                && !traits.tool
                && !traits.no_activate
                && !IsIconic(hwnd).as_bool()
                // Without the shadow, which `GetWindowRect` counts.
                && DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&raw mut frame).cast(),
                    size_of::<RECT>() as u32,
                )
                .is_ok()
            {
                (*(list.0 as *mut Vec<RECT>)).push(frame);
            }
        }
        true.into()
    }
    let mut all: Vec<RECT> = Vec::new();
    // SAFETY: `collect` only uses the vector during the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as isize)) };
    all.into_iter()
        .map(|r| Area {
            left: r.left - screen.left,
            top: r.top - screen.top,
            right: r.right - screen.left,
            bottom: r.bottom - screen.top,
        })
        .collect()
}

/// Writes a PNG.
pub fn save(picture: &Icon, path: &Path) -> Result<()> {
    let _com = Com::multithreaded();
    let pixels: Vec<u8> = picture
        .rgba
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    // SAFETY: COM is started on this thread, and `pixels` has the size given.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = factory.CreateStream()?;
        file.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&file, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("a frame when there is no error");
        frame.Initialize(None)?;
        frame.SetSize(picture.width, picture.height)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        frame.WritePixels(picture.height, picture.width * 3, &pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// Puts a picture on the clipboard, for a window of ours, with the PNG of it that `save` wrote.
pub fn copy(picture: &Icon, png: &[u8], owner: isize) -> Result<()> {
    files::copy_picture(&bitmap(picture), png, owner)
}

/// The bitmap that every app reads: a header, then the lines from the bottom.
fn bitmap(picture: &Icon) -> Vec<u8> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: picture.width as i32,
        biHeight: picture.height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: picture.rgba.len() as u32,
        ..Default::default()
    };
    // SAFETY: a plain structure without holes, read as its bytes.
    let header = unsafe {
        std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<BITMAPINFOHEADER>())
    };
    let mut bytes = Vec::with_capacity(header.len() + picture.rgba.len());
    bytes.extend(header);
    for line in picture.rgba.chunks_exact(picture.width.max(1) as usize * 4).rev() {
        bytes.extend(line.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_it_is_given() {
        let picture = Icon {
            width: 1,
            height: 2,
            rgba: vec![10, 20, 30, 255, 40, 50, 60, 255],
        };
        assert_eq!(
            bitmap(&picture)[size_of::<BITMAPINFOHEADER>()..],
            [60, 50, 40, 255, 30, 20, 10, 255]
        );
        let path = std::env::temp_dir().join(format!("azos shot {}.png", std::process::id()));
        save(&picture, &path).unwrap();
        let (read, size) = crate::photos::read(&path).unwrap();
        assert_eq!((read.rgba, size), (picture.rgba, (1, 2)));
        std::fs::remove_file(path).unwrap();
    }
}
