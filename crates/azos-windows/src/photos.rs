//! Reads the pictures, with the decoders of Windows.

use std::path::Path;

use azos_core::apps::Icon;
use azos_core::photos::{MOST, orientation, within};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal, WICBitmapTransformOptions,
    WICBitmapTransformRotate0, WICBitmapTransformRotate90, WICBitmapTransformRotate180,
    WICBitmapTransformRotate270, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Result, w};

use crate::com::Com;

/// A picture the right way up, and its own size in pixels, which may be larger.
pub fn read(path: &Path) -> Result<(Icon, (u32, u32))> {
    let _com = Com::multithreaded();
    // SAFETY: COM is started on this thread, and `rgba` has the size given.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let path = HSTRING::from(path);
        let file =
            factory.CreateDecoderFromFilename(&path, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = file.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let (turn, mirror) = orientation(tag(&frame));
        let (small, across) = (within((w, h), MOST), turn % 2 == 1);

        let scaled = factory.CreateBitmapScaler()?;
        scaled.Initialize(&frame, small.0, small.1, WICBitmapInterpolationModeFant)?;
        let plain = factory.CreateFormatConverter()?;
        plain.Initialize(
            &scaled,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let swap = |(w, h): (u32, u32)| if across { (h, w) } else { (w, h) };
        let (width, height) = swap(small);
        let mut rgba = vec![0; width as usize * height as usize * 4];
        if (turn, mirror) == (0, false) {
            plain.CopyPixels(std::ptr::null(), width * 4, &mut rgba)?;
        } else {
            // It reads across the lines, which a decoder does very slowly: from the memory, then.
            let held = factory.CreateBitmapFromSource(&plain, WICBitmapCacheOnLoad)?;
            let turned = factory.CreateBitmapFlipRotator()?;
            let quarters = [
                WICBitmapTransformRotate0,
                WICBitmapTransformRotate90,
                WICBitmapTransformRotate180,
                WICBitmapTransformRotate270,
            ];
            // Windows turns first, then mirrors.
            let flip = if mirror {
                WICBitmapTransformFlipHorizontal.0
            } else {
                0
            };
            turned.Initialize(
                &held,
                WICBitmapTransformOptions(quarters[usize::from(turn)].0 | flip),
            )?;
            turned.CopyPixels(std::ptr::null(), width * 4, &mut rgba)?;
        }
        Ok((Icon { width, height, rgba }, swap((w, h))))
    }
}

/// How the camera was held. Many pictures do not say.
fn tag(frame: &IWICBitmapFrameDecode) -> u16 {
    let mut value = PROPVARIANT::default();
    // SAFETY: COM calls on this thread, and a local that frees itself.
    let read = unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|reader| reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut value))
    };
    read.ok()
        .and_then(|()| u16::try_from(&value).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two gray pixels side by side, in a TIFF with this orientation.
    fn tiff(tag: u16) -> Vec<u8> {
        let mut file = b"II\x2a\x00\x0a\x00\x00\x00\x0a\xc8".to_vec();
        let entries: [(u16, u16); 10] = [
            (256, 2),
            (257, 1),
            (258, 8),
            (259, 1),
            (262, 1),
            (273, 8),
            (274, tag),
            (277, 1),
            (278, 1),
            (279, 2),
        ];
        file.extend((entries.len() as u16).to_le_bytes());
        for (name, value) in entries {
            file.extend(name.to_le_bytes());
            // One short number.
            file.extend([3, 0, 1, 0, 0, 0]);
            file.extend(u32::from(value).to_le_bytes());
        }
        file.extend([0; 4]);
        file
    }

    #[test]
    fn reads_a_picture_the_right_way_up() {
        let path = std::env::temp_dir().join(format!("azos photo {}.tif", std::process::id()));
        let read_as = |tag| {
            std::fs::write(&path, tiff(tag)).unwrap();
            let (picture, size) = read(&path).expect("Windows reads a TIFF");
            assert_eq!((picture.width, picture.height), size);
            (size, [picture.rgba[0], picture.rgba[4]])
        };
        assert_eq!(read_as(1), ((2, 1), [10, 200]));
        assert_eq!(read_as(2), ((2, 1), [200, 10]));
        assert_eq!(read_as(6), ((1, 2), [10, 200]));
        assert_eq!(read_as(8), ((1, 2), [200, 10]));
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path).is_err());
    }
}
