//! What is behind the windows of AzOS, for their glass: the wallpaper, or the screen as it is now.

use std::time::SystemTime;

use azos_core::apps::Icon;
use azos_core::edge::Area;
use azos_core::wallpaper::{Fit, place};
use windows::Win32::Foundation::{COLORREF, E_FAIL, GENERIC_READ, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CAPTUREBLT, GetDC, HALFTONE, ReleaseDC, SRCCOPY, SetStretchBltMode, StretchBlt,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper, IDesktopWallpaper,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetShellWindow, GetSystemMetrics, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};
use windows::core::{BOOL, Error, HSTRING, PWSTR, Result};

use crate::canvas::Canvas;
use crate::com::Com;

/// Enough under a blur, whatever the screen.
const WIDTH: f64 = 1280.0;

/// What Windows shows on a screen. Equal as long as the picture stays the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    /// Empty: only the color.
    path: String,
    /// The same path can receive another picture.
    modified: Option<SystemTime>,
    fit: Fit,
    /// For a picture across all the screens: where they begin from this one, and their size together.
    across: Option<(i32, i32, u32, u32)>,
    color: [u8; 3],
}

impl Wallpaper {
    /// `area` is the one of the screen.
    pub fn now(area: Area) -> Result<Wallpaper> {
        let _com = Com::new();
        // SAFETY: COM calls on this thread; the texts given are freed by `text`.
        unsafe {
            let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let mut path = String::new();
            for i in 0..desktop.GetMonitorDevicePathCount()? {
                let screen = HSTRING::from(text(desktop.GetMonitorDevicePathAt(i)?));
                // A screen that is unplugged has no place.
                let place = desktop.GetMonitorRECT(&screen);
                if !place.is_ok_and(|p| (p.left, p.top) == (area.left, area.top)) {
                    continue;
                }
                path = desktop.GetWallpaper(&screen).map(|p| text(p)).unwrap_or_default();
            }
            let COLORREF(color) = desktop.GetBackgroundColor()?;
            let position = desktop.GetPosition()?;
            let across = (position == DWPOS_SPAN).then(|| {
                let [x, y, w, h] = [
                    SM_XVIRTUALSCREEN,
                    SM_YVIRTUALSCREEN,
                    SM_CXVIRTUALSCREEN,
                    SM_CYVIRTUALSCREEN,
                ]
                .map(|m| GetSystemMetrics(m));
                (x - area.left, y - area.top, w as u32, h as u32)
            });
            Ok(Wallpaper {
                modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                path,
                fit: match position {
                    DWPOS_CENTER => Fit::Center,
                    DWPOS_TILE => Fit::Tile,
                    DWPOS_STRETCH => Fit::Stretch,
                    DWPOS_FIT => Fit::Whole,
                    _ => Fit::Fill,
                },
                across,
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
            let (left, top, across, down) = self.across.unwrap_or((0, 0, screen.0, screen.1));
            let (x, y, w, h) = place(self.fit, (w, h), (across, down));
            let (x, y) = (x + left, y + top);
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

/// Whether a program other than Windows draws the wallpaper of this screen, such as Wallpaper Engine. Its window is
/// among the ones of the desktop, under the icons.
pub fn is_live(area: Area) -> bool {
    struct Search {
        area: Area,
        windows: u32,
        found: bool,
    }
    unsafe extern "system" fn desktop(window: HWND, search: LPARAM) -> BOOL {
        let mut class = [0u16; 16];
        // SAFETY: accept any window.
        unsafe {
            let length = GetClassNameW(window, &mut class).max(0) as usize;
            if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..length]).as_str()) {
                let _ = EnumChildWindows(Some(window), Some(inside), search);
            }
        }
        true.into()
    }
    unsafe extern "system" fn inside(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: the structure below, which outlives the search; the functions accept any window.
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            let (mut process, mut place) = (0, RECT::default());
            GetWindowThreadProcessId(window, Some(&mut process));
            search.found |= process != search.windows
                && IsWindowVisible(window).as_bool()
                && GetWindowRect(window, &mut place).is_ok()
                && place.left <= search.area.left
                && place.top <= search.area.top
                && place.right >= search.area.right
                && place.bottom >= search.area.bottom;
            (!search.found).into()
        }
    }
    let mut search = Search {
        area,
        windows: 0,
        found: false,
    };
    // SAFETY: the callbacks only use `search` during the calls.
    unsafe {
        let shell = GetShellWindow();
        if shell.is_invalid() {
            return false;
        }
        GetWindowThreadProcessId(shell, Some(&mut search.windows));
        let _ = EnumWindows(Some(desktop), LPARAM(&raw mut search as isize));
    }
    search.found
}

/// The part `area` of the screen as it is now.
pub fn whole(area: Area) -> Result<Icon> {
    smaller(area, 1)
}

/// The same, at half its size.
pub fn screen(area: Area) -> Result<Icon> {
    smaller(area, 2)
}

/// Only the colors of this part of the screen: nothing in it can be read.
pub fn colors(area: Area) -> Result<Icon> {
    smaller(area, 48)
}

fn smaller(area: Area, times: i32) -> Result<Icon> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let (across, down) = ((w / times).max(1), (h / times).max(1));
    let small = Canvas::new(across, down)?;
    // SAFETY: the canvas lives until the end, and the screen is given back.
    let copied = unsafe {
        let from = GetDC(None);
        SetStretchBltMode(small.dc, HALFTONE);
        let copied = StretchBlt(
            small.dc,
            0,
            0,
            across,
            down,
            Some(from),
            area.left,
            area.top,
            w,
            h,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, from);
        copied
    };
    if copied.as_bool() {
        Ok(small.picture())
    } else {
        Err(Error::new(E_FAIL, "the screen cannot be read"))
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
        let area = Area {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let picture = Wallpaper::now(area).unwrap().picture((1920, 1080)).unwrap();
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
        let mut wallpaper = Wallpaper {
            path: path.to_string_lossy().into_owned(),
            modified: None,
            fit: Fit::Center,
            across: None,
            color: [10, 20, 30],
        };
        let picture = wallpaper.picture((4, 1)).unwrap();
        let seen = |p: Icon| -> Vec<_> { p.rgba.chunks_exact(4).map(|p| p[..3].to_vec()).collect() };
        assert_eq!(
            seen(picture),
            [[10, 20, 30], [0, 0, 0], [255, 255, 255], [10, 20, 30]]
        );
        // The right half of two screens of one pixel.
        wallpaper.across = Some((-1, 0, 2, 1));
        assert_eq!(seen(wallpaper.picture((1, 1)).unwrap()), [[255, 255, 255]]);
        std::fs::remove_file(path).unwrap();
    }
}
