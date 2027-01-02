//! The installed apps: list them, start them, read their icons.

use std::ffi::c_void;

use azos_core::apps::{App, Icon, tidy};
use windows::Win32::Foundation::{E_FAIL, PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW,
    HBITMAP, ReleaseDC,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
    KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SHCreateItemFromParsingName, SHELLEXECUTEINFOW,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, PWSTR, Result};

use crate::com::Com;

/// `PKEY_Link_TargetParsingPath`: the program a line of the Start menu opens.
const TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
    pid: 2,
};

/// The apps of the Start menu, Store apps included, by name.
pub fn installed() -> Result<Vec<App>> {
    let _com = Com::new();
    let mut apps = Vec::new();
    // SAFETY: COM calls on this thread; `next` has room for the one item asked.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut count = 0;
            items.Next(&mut next, Some(&mut count))?;
            let [Some(item)] = next else { break };
            // An app being removed may have lost its name: the others still count.
            if let Ok(app) = describe(&item) {
                apps.push(app);
            }
        }
    }
    Ok(tidy(apps))
}

fn describe(item: &IShellItem) -> Result<App> {
    let program = item
        .cast::<IShellItem2>()
        // SAFETY: a COM call; the text is freed by `take`.
        .and_then(|item| unsafe { item.GetString(&TARGET) })
        .and_then(take)
        .ok()
        .filter(|path| !path.is_empty());
    Ok(App {
        id: name(item, SIGDN_PARENTRELATIVEPARSING)?,
        name: name(item, SIGDN_NORMALDISPLAY)?,
        program,
    })
}

fn name(item: &IShellItem, kind: SIGDN) -> Result<String> {
    // SAFETY: a COM call; the text is freed by `take`.
    take(unsafe { item.GetDisplayName(kind) }?)
}

/// Copies a text the shell allocated for us, and frees it.
pub(crate) fn take(text: PWSTR) -> Result<String> {
    // SAFETY: `text` ends with a zero, belongs to us and is not used after.
    unsafe {
        let copy = text.to_string();
        CoTaskMemFree(Some(text.0 as *const c_void));
        copy.map_err(|e| Error::new(E_FAIL, e.to_string()))
    }
}

fn path_of(id: &str) -> HSTRING {
    HSTRING::from(format!(r"shell:AppsFolder\{id}"))
}

/// Starts an app, as a click in the Start menu.
pub fn launch(id: &str) -> Result<()> {
    let _com = Com::new();
    // Also says when there is no such app: `ShellExecuteExW` would open the folder of the apps instead.
    // SAFETY: COM calls on this thread.
    let _: IShellItem = unsafe { SHCreateItemFromParsingName(&path_of(id), None) }?;
    let path = path_of(id);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(path.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` gives its own size, and `path` outlives the call.
    unsafe { ShellExecuteExW(&mut info) }
}

/// The icon of an app, `size` pixels wide and high.
pub fn app_icon(id: &str, size: u32) -> Result<Icon> {
    icon(&path_of(id), size, SIIGBF_ICONONLY)
}

/// The icon of a program that is not in the Start menu, by its path.
pub fn program_icon(path: &str, size: u32) -> Result<Icon> {
    icon(&HSTRING::from(path), size, SIIGBF_ICONONLY)
}

/// What a file looks like: its picture if it has one, or else its icon. No more than `size` pixels wide and high.
pub fn file_picture(path: &str, size: u32) -> Result<Icon> {
    icon(&HSTRING::from(path), size, SIIGBF_RESIZETOFIT)
}

fn icon(path: &HSTRING, size: u32, how: SIIGBF) -> Result<Icon> {
    /// A bitmap, deleted when dropped.
    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            // SAFETY: ours, and not used after.
            let _ = unsafe { DeleteObject(self.0.into()) };
        }
    }

    let _com = Com::new();
    let side = size.clamp(1, 1024) as i32;
    // SAFETY: COM calls on this thread; the bitmap given belongs to us.
    let bitmap = unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(path, None)?;
        Bitmap(factory.GetImage(SIZE { cx: side, cy: side }, how)?)
    };
    let failed = || Error::new(E_FAIL, "the icon cannot be read");
    let mut shape = BITMAP::default();
    // SAFETY: `shape` is a local of the size given.
    let read = unsafe {
        GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut shape).cast()),
        )
    };
    if read == 0 || shape.bmWidth <= 0 || shape.bmHeight <= 0 {
        return Err(failed());
    }
    let (width, height) = (shape.bmWidth, shape.bmHeight);
    let mut info = BITMAPINFO {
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
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: `pixels` holds `height` rows of `width` pixels of 4 bytes, as `info` says.
    let rows = unsafe {
        let screen = GetDC(None);
        let rows = GetDIBits(
            screen,
            bitmap.0,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        rows
    };
    if rows != height {
        return Err(failed());
    }
    Ok(Icon::from_premultiplied_bgra(width as u32, height as u32, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_apps_and_reads_an_icon() {
        let apps = installed().expect("the Start menu can be read");
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|a| !a.id.is_empty() && !a.name.is_empty()));
        assert!(apps.iter().any(|a| a.program.is_some()), "{apps:#?}");
        let icon = app_icon(&apps[0].id, 48).expect("an app has an icon");
        assert_eq!((icon.width, icon.height), (48, 48));
    }

    #[test]
    fn reads_the_icon_of_a_program() {
        let explorer = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap());
        let icon = program_icon(&explorer, 32).expect("a program has an icon");
        assert_eq!(icon.rgba.len(), 32 * 32 * 4);
        assert!(icon.rgba.chunks_exact(4).any(|p| p[3] == 255));
    }

    #[test]
    fn an_unknown_app_is_an_error() {
        assert!(launch("AzOS.NoSuchApp").is_err());
        assert!(app_icon("AzOS.NoSuchApp", 32).is_err());
    }
}
