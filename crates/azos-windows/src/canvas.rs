//! A picture in memory where Windows draws.

use azos_core::apps::Icon;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::core::{Error, Result};

pub(crate) struct Canvas {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *const u8,
    width: i32,
    height: i32,
}

impl Canvas {
    /// Black, at least one pixel large.
    pub(crate) fn new(width: i32, height: i32) -> Result<Canvas> {
        let (width, height) = (width.max(1), height.max(1));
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
        let mut pixels = std::ptr::null_mut();
        // SAFETY: `info` and `pixels` are locals; what is made here is freed in `drop`.
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if pixels.is_null() || dc.is_invalid() {
                let _ = DeleteObject(bitmap.into());
                return Err(Error::new(E_FAIL, "no memory for a picture"));
            }
            Ok(Canvas {
                dc,
                bitmap,
                before: SelectObject(dc, bitmap.into()),
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }

    /// What was drawn, without transparency.
    pub(crate) fn picture(&self) -> Icon {
        // SAFETY: the bitmap has this size, four bytes a pixel, and lives as long as `self`.
        let mut rgba = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.pixels, self.width as usize * self.height as usize * 4).to_vec()
        };
        for p in rgba.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        Icon {
            width: self.width as u32,
            height: self.height as u32,
            rgba,
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: made in `new`, freed once.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
