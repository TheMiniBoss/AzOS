//! What is behind the windows of AzOS, for their glass: the wallpaper, or the screen as it is now.

use std::time::SystemTime;

use azos_core::apps::Icon;
use azos_core::edge::Area;
use azos_core::wallpaper::{Fit, place};
use windows::Win32::Foundation::{COLORREF, E_FAIL, GENERIC_READ, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, GetDC, HALFTONE, ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode,
    StretchBlt,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    DWPOS_CENTER, DWPOS_FIT, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper, IDesktopWallpaper,
};
use windows::core::{Error, HSTRING, PWSTR, Result};

use crate::com::Com;

/// Enough under a blur, whatever the screen.
const WIDTH: f64 = 1280.0;

/// What Windows shows on the main screen. Equal as long as the picture stays the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    /// Empty: only the color.
    path: String,
    /// The same path can receive another picture.
    modified: Option<SystemTime>,
    fit: Fit,
    color: [u8; 3],
}

impl Wallpaper {
    pub fn now() -> Result<Wallpaper> {
        let _com = Com::new();
        // SAFETY: COM calls on this thread; the texts given are freed by `text`.
        unsafe {
            let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let mut path = String::new();
            for i in 0..desktop.GetMonitorDevicePathCount()? {
                let screen = HSTRING::from(text(desktop.GetMonitorDevicePathAt(i)?));
                // A screen that is unplugged has no place.
                let Ok(RECT { left: 0, top: 0, .. }) = desktop.GetMonitorRECT(&screen) else {
                    continue;
                };
                path = desktop.GetWallpaper(&screen).map(|p| text(p)).unwrap_or_default();
            }
            let COLORREF(color) = desktop.GetBackgroundColor()?;
            Ok(Wallpaper {
                modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                path,
                fit: match desktop.GetPosition()? {
                    DWPOS_CENTER => Fit::Center,
                    DWPOS_TILE => Fit::Tile,
                    DWPOS_STRETCH => Fit::Stretch,
                    DWPOS_FIT => Fit::Whole,
                    // Across several screens, it is not followed: the main one is filled.
                    _ => Fit::Fill,
                },
                color: [color as u8, (color >> 8) as u8, (color >> 16) as u8],
            })
        }
    }

    /// The whole screen, `screen` pixels large, as the wallpaper covers it. Smaller than the screen.
    pub fn picture(&self, screen: (u32, u32)) -> Result<Icon> {
        let scale = (WIDTH / f64::from(screen.0.max(1))).min(1.0);
        let small = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        let (width, height) = (small(screen.0), small(screen.1));
        let [r, g, b] = self.color;
        let mut rgba = [r, g, b, 255].repeat(width as usize * height as usize);
        if !self.path.is_empty() {
            let (picture, (x, y)) = self.read(screen, small, scale)?;
            let (w, h) = (i64::from(picture.width), i64::from(picture.height));
            let tiled = self.fit == Fit::Tile;
            for to in 0..i64::from(height) {
                for across in 0..i64::from(width) {
                    let (mut px, mut py) = (across - x, to - y);
                    if tiled {
                        (px, py) = (px.rem_euclid(w), py.rem_euclid(h));
                    }
                    if (0..w).contains(&px) && (0..h).contains(&py) {
                        let from = (py * w + px) as usize * 4;
                        let at = (to * i64::from(width) + across) as usize * 4;
                        // A picture with holes shows the color behind it.
                        let alpha = u32::from(picture.rgba[from + 3]);
                        for c in 0..3 {
                            let (over, under) = (u32::from(picture.rgba[from + c]), u32::from(rgba[at + c]));
                            rgba[at + c] = ((over * alpha + under * (255 - alpha)) / 255) as u8;
                        }
                    }
                }
            }
        }
        Ok(Icon { width, height, rgba })
    }

    /// The picture at the size it has on the small screen, and where it goes there.
    fn read(&self, screen: (u32, u32), small: impl Fn(u32) -> u32, scale: f64) -> Result<(Icon, (i64, i64))> {
        let _com = Com::new();
        // SAFETY: COM calls on this thread; `rgba` has the size given.
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let file = factory.CreateDecoderFromFilename(
                &HSTRING::from(&self.path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = file.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let (x, y, w, h) = place(self.fit, (w, h), screen);
            let (width, height) = (small(w), small(h));
            let scaled = factory.CreateBitmapScaler()?;
            scaled.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
            let plain = factory.CreateFormatConverter()?;
            plain.Initialize(
                &scaled,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let mut rgba = vec![0; width as usize * height as usize * 4];
            plain.CopyPixels(std::ptr::null(), width * 4, &mut rgba)?;
            let at = |v: i32| (f64::from(v) * scale).round() as i64;
            let picture = Icon { width, height, rgba };
            Ok((picture, (at(x), at(y))))
        }
    }
}

/// The part `area` of the screen as it is now, at half its size.
pub fn screen(area: Area) -> Result<Icon> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let (width, height) = ((w / 2).max(1), (h / 2).max(1));
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: rows from the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: what is made here is freed here, and the pixels are read before, over the size `info` gives.
    unsafe {
        let mut pixels = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
        let from = GetDC(None);
        let to = CreateCompatibleDC(Some(from));
        let before = SelectObject(to, bitmap.into());
        SetStretchBltMode(to, HALFTONE);
        let copied = StretchBlt(
            to,
            0,
            0,
            width,
            height,
            Some(from),
            area.left,
            area.top,
            w,
            h,
            SRCCOPY | CAPTUREBLT,
        );
        let _ = GdiFlush();
        let length = width as usize * height as usize * 4;
        let mut rgba = if pixels.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(pixels.cast::<u8>(), length).to_vec()
        };
        SelectObject(to, before);
        let _ = DeleteDC(to);
        ReleaseDC(None, from);
        let _ = DeleteObject(bitmap.into());
        if !copied.as_bool() || rgba.is_empty() {
            return Err(Error::new(E_FAIL, "the screen cannot be read"));
        }
        for p in rgba.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        Ok(Icon {
            width: width as u32,
            height: height as u32,
            rgba,
        })
    }
}

/// # Safety
/// A text that COM has just given: it is freed here.
unsafe fn text(given: PWSTR) -> String {
    // SAFETY: as above.
    unsafe {
        let text = given.to_string().unwrap_or_default();
        CoTaskMemFree(Some(given.0.cast()));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_wallpaper_at_the_size_of_the_screen() {
        let picture = Wallpaper::now().unwrap().picture((1920, 1080)).unwrap();
        assert_eq!((picture.width, picture.height), (1280, 720));
        assert_eq!(picture.rgba.len(), 1280 * 720 * 4);
        assert!(picture.rgba.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn lays_a_picture_over_the_color() {
        // A black and white bitmap of 2 by 1, 24 bits.
        let mut file = b"BM".to_vec();
        for v in [62u32, 0, 54, 40, 2, 1, 1 | (24 << 16), 0, 8, 0, 0, 0, 0] {
            file.extend(v.to_le_bytes());
        }
        file.extend([0, 0, 0, 255, 255, 255, 0, 0]);
        let path = std::env::temp_dir().join(format!("azos-{}.bmp", std::process::id()));
        std::fs::write(&path, file).unwrap();
        let wallpaper = Wallpaper {
            path: path.to_string_lossy().into_owned(),
            modified: None,
            fit: Fit::Center,
            color: [10, 20, 30],
        };
        let picture = wallpaper.picture((4, 1)).unwrap();
        std::fs::remove_file(path).unwrap();
        let seen: Vec<_> = picture.rgba.chunks_exact(4).map(|p| p[..3].to_vec()).collect();
        assert_eq!(seen, [[10, 20, 30], [0, 0, 0], [255, 255, 255], [10, 20, 30]]);
    }
}
