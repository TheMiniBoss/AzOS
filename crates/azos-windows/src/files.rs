//! Folders and files. What changes them goes through the shell, as in the Explorer: it shows the progress, asks what
//! to do when a name is taken, asks for an administrator when one is needed, and keeps what it can undo.

use std::ffi::c_void;
use std::fs::Metadata;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use azos_core::files::{Entry, Job, Moment};
use windows::Win32::Foundation::{E_FAIL, FILETIME, GlobalFree, HANDLE, HGLOBAL, HWND, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_MOVE};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::{
    DROPFILES, DragQueryFileW, FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_RENAMEONCOLLISION,
    FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FOLDERID_Desktop, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos, FileOperation,
    HDROP, IFileOperation, IShellItem, KF_FLAG_DEFAULT, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO,
    SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetKnownFolderPath, SHOpenWithDialog, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Error, GUID, HSTRING, PCWSTR, Result, w};

use crate::apps::take;
use crate::com::Com;

/// What a folder holds, without what Windows keeps for itself. In no order.
pub fn read(folder: &Path) -> std::io::Result<Vec<Entry>> {
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        // One that leaves meanwhile does not hide the others.
        let Ok(entry) = entry else { continue };
        let Ok(facts) = entry.metadata() else { continue };
        let attributes = facts.file_attributes();
        if attributes & (HIDDEN | SYSTEM) == HIDDEN | SYSTEM {
            continue;
        }
        // Also true for a link to a folder.
        let is_folder = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        entries.push(Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
            folder: is_folder,
            size: (!is_folder).then(|| facts.file_size()),
            changed: changed(&facts),
            hidden: attributes & HIDDEN != 0,
        });
    }
    Ok(entries)
}

fn changed(facts: &Metadata) -> Option<Moment> {
    let time = facts.last_write_time();
    let time = FILETIME {
        dwLowDateTime: time as u32,
        dwHighDateTime: (time >> 32) as u32,
    };
    let (mut world, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: locals that outlive the calls.
    unsafe {
        FileTimeToSystemTime(&time, &mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut here).ok()?;
    }
    Some(Moment {
        year: here.wYear,
        month: here.wMonth,
        day: here.wDay,
        hour: here.wHour,
        minute: here.wMinute,
    })
}

/// The folders of the user, wherever they moved them: home, desktop, documents, downloads, pictures, music, videos.
pub fn places() -> [Option<PathBuf>; 7] {
    let path = |id: &GUID| {
        // SAFETY: the text is ours, and freed by `take`.
        let path = take(unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?).ok()?;
        Some(PathBuf::from(path))
    };
    [
        &FOLDERID_Profile,
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Downloads,
        &FOLDERID_Pictures,
        &FOLDERID_Music,
        &FOLDERID_Videos,
    ]
    .map(path)
}

/// Opens a file with its app, as a double click in the Explorer.
pub fn open(path: &Path) -> Result<()> {
    let _com = Com::new();
    let folder = path.parent().map(HSTRING::from).unwrap_or_default();
    let path = HSTRING::from(path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        lpFile: PCWSTR(path.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` gives its own size, and the texts outlive the call.
    unsafe { ShellExecuteExW(&mut info) }
}

/// Asks which app opens a file, and opens it.
pub fn open_with(path: &Path) -> Result<()> {
    let _com = Com::new();
    let path = HSTRING::from(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(path.as_ptr()),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
        ..Default::default()
    };
    // SAFETY: `info` and its text outlive the call.
    unsafe { SHOpenWithDialog(None, &info) }
}

/// Shows a file in the Explorer of Windows.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    // A path holds no quote. The Explorer wants them around the path alone.
    let what = format!("/select,\"{}\"", path.display());
    std::process::Command::new("explorer.exe").raw_arg(what).spawn()?;
    Ok(())
}

/// Takes the time of the job, with the windows that Windows shows for it over `owner`. `false` when the user stopped it.
pub fn apply(job: &Job, owner: Option<isize>) -> Result<bool> {
    let _com = Com::new();
    let item = |path: &Path| -> Result<IShellItem> {
        // SAFETY: a COM call on this thread.
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
    };
    // SAFETY: COM calls on this thread; the texts outlive the calls.
    unsafe {
        let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let mut flags: FILEOPERATION_FLAGS = FOF_ALLOWUNDO | FOFX_ADDUNDORECORD;
        if let Some(owner) = owner {
            work.SetOwnerWindow(HWND(owner as *mut c_void))?;
        }
        match job {
            Job::Copy(files, to) => {
                // A copy beside the first takes another name without a question.
                if files.iter().all(|f| f.parent() == Some(to)) {
                    flags |= FOF_RENAMEONCOLLISION;
                }
                let folder = item(to)?;
                for file in files {
                    work.CopyItem(&item(file)?, &folder, None, None)?;
                }
            }
            Job::Move(files, to) => {
                let folder = item(to)?;
                for file in files {
                    work.MoveItem(&item(file)?, &folder, None, None)?;
                }
            }
            Job::Recycle(files) => {
                flags |= FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING;
                for file in files {
                    work.DeleteItem(&item(file)?, None)?;
                }
            }
            Job::Rename(file, name) => work.RenameItem(&item(file)?, &HSTRING::from(name), None)?,
            Job::NewFolder(within, name) => {
                let kind = FILE_ATTRIBUTE_DIRECTORY.0;
                work.NewItem(&item(within)?, kind, &HSTRING::from(name), None, None)?;
            }
        }
        work.SetOperationFlags(flags)?;
        let done = work.PerformOperations();
        let stopped = work.GetAnyOperationsAborted()?.as_bool();
        match done {
            _ if stopped => Ok(false),
            done => done.map(|()| true),
        }
    }
}

// The clipboard, shared with the Explorer

/// The clipboard, closed when dropped.
struct Clipboard;

impl Clipboard {
    fn open(owner: Option<isize>) -> Result<Self> {
        let owner = owner.map(|o| HWND(o as *mut c_void));
        let mut tries = 0;
        loop {
            // SAFETY: accepts any window; closed on drop.
            match unsafe { OpenClipboard(owner) } {
                Ok(()) => return Ok(Clipboard),
                // Another app has it for a moment.
                Err(_) if tries < 5 => tries += 1,
                Err(e) => return Err(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn set(&self, format: u32, bytes: &[u8]) -> Result<()> {
        // SAFETY: the memory has room for `bytes`; it is unlocked before Windows takes it, and ours again if it does not.
        unsafe {
            let memory: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let at = GlobalLock(memory);
            if at.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(format, Some(HANDLE(memory.0))).inspect_err(|_| {
                let _ = GlobalFree(Some(memory));
            })?;
        }
        Ok(())
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: opened by `open`.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Whether a paste moves the files or copies them.
fn effect_format() -> u32 {
    // SAFETY: a constant text.
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// Puts files on the clipboard for a window of ours: a paste copies them, or moves them when they are cut.
pub fn copy(files: &[PathBuf], cut: bool, owner: isize) -> Result<()> {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: true.into(),
        ..Default::default()
    };
    // SAFETY: a plain structure, read as its bytes.
    let header =
        unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>()) };
    let mut bytes = header.to_vec();
    // Each path ends with a zero, the list with another one.
    let paths = files
        .iter()
        .flat_map(|f| f.as_os_str().encode_wide().chain([0]))
        .chain([0]);
    bytes.extend(paths.flat_map(u16::to_ne_bytes));
    let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
    let clipboard = Clipboard::open(Some(owner))?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard() }?;
    clipboard.set(u32::from(CF_HDROP.0), &bytes)?;
    clipboard.set(effect_format(), &effect.0.to_ne_bytes())
}

/// Puts a picture on the clipboard for a window of ours, as a bitmap and as a PNG.
pub(crate) fn copy_picture(bitmap: &[u8], png: &[u8], owner: isize) -> Result<()> {
    let clipboard = Clipboard::open(Some(owner))?;
    // SAFETY: the clipboard is open, and the name is a constant text.
    let format = unsafe {
        EmptyClipboard()?;
        RegisterClipboardFormatW(w!("PNG"))
    };
    clipboard.set(u32::from(CF_DIB.0), bitmap)?;
    clipboard.set(format, png)
}

/// The files on the clipboard, and whether they are cut.
pub fn copied() -> Option<(Vec<PathBuf>, bool)> {
    let _clipboard = Clipboard::open(None).ok()?;
    // SAFETY: the clipboard is open, and keeps what it gives until it closes.
    unsafe {
        let drop = HDROP(GetClipboardData(u32::from(CF_HDROP.0)).ok()?.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let file = |i: u32| {
            let mut path = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let length = DragQueryFileW(drop, i, Some(&mut path)) as usize;
            PathBuf::from(std::ffi::OsString::from_wide(&path[..length]))
        };
        let files: Vec<_> = (0..count).map(file).collect();
        let cut = GetClipboardData(effect_format()).is_ok_and(|data| {
            let memory = HGLOBAL(data.0);
            let at = GlobalLock(memory).cast::<u32>();
            let moves =
                !at.is_null() && GlobalSize(memory) >= 4 && at.read_unaligned() & DROPEFFECT_MOVE.0 != 0;
            let _ = GlobalUnlock(memory);
            moves
        });
        (!files.is_empty()).then_some((files, cut))
    }
}

/// After cut files moved: they are no longer where the clipboard says.
pub fn forget(owner: isize) -> Result<()> {
    let _clipboard = Clipboard::open(Some(owner))?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard() }
}

/// What Windows says of an error, for the user.
pub fn why(error: &std::io::Error) -> String {
    let text = error
        .raw_os_error()
        .map(|code| Error::from_hresult(windows::core::HRESULT::from_win32(code as u32)));
    text.unwrap_or_else(|| Error::new(E_FAIL, error.to_string()))
        .message()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("azos-files-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("inside")).unwrap();
            std::fs::write(path.join("a.txt"), "hello").unwrap();
            Folder(path)
        }

        fn names(&self, within: &str) -> Vec<String> {
            let mut names: Vec<_> = read(&self.0.join(within))
                .unwrap()
                .into_iter()
                .map(|e| e.name)
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_a_folder() {
        let folder = Folder::new("read");
        let entries = read(&folder.0).unwrap();
        let file = entries.iter().find(|e| e.name == "a.txt").unwrap();
        assert_eq!((file.folder, file.size, file.hidden), (false, Some(5), false));
        assert!(file.changed.unwrap().year >= 2026);
        assert!(
            entries
                .iter()
                .any(|e| e.name == "inside" && e.folder && e.size.is_none())
        );
        let missing = read(&folder.0.join("missing")).unwrap_err();
        assert!(!why(&missing).is_empty());
    }

    #[test]
    fn does_every_job() {
        let folder = Folder::new("jobs");
        let (at, file) = (folder.0.clone(), folder.0.join("a.txt"));
        let run = |job: Job| assert!(apply(&job, None).expect("Windows does it"), "{job:?}");
        run(Job::NewFolder(at.clone(), "new".into()));
        run(Job::Copy(vec![file.clone()], at.join("inside")));
        run(Job::Rename(file, "b.txt".into()));
        run(Job::Move(vec![at.join("b.txt")], at.join("new")));
        assert_eq!(folder.names(""), ["inside", "new"]);
        assert_eq!(folder.names("new"), ["b.txt"]);
        // A copy beside the first takes another name.
        run(Job::Copy(vec![at.join("new").join("b.txt")], at.join("new")));
        assert_eq!(folder.names("new").len(), 2);
        run(Job::Recycle(vec![at.join("new")]));
        assert_eq!(folder.names(""), ["inside"]);
        assert_eq!(folder.names("inside"), ["a.txt"]);
    }

    #[test]
    fn the_clipboard_gives_back_the_files() {
        let _com = Com::new();
        let none = WINDOW_EX_STYLE::default();
        // SAFETY: a window without a procedure of ours, destroyed below on this thread.
        let window = unsafe {
            CreateWindowExW(
                none,
                w!("STATIC"),
                None,
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .unwrap();
        let files = [
            PathBuf::from(r"C:\Windows\notepad.exe"),
            PathBuf::from(r"C:\été 1.txt"),
        ];
        for cut in [true, false] {
            copy(&files, cut, window.0 as isize).unwrap();
            assert_eq!(copied(), Some((files.to_vec(), cut)));
        }
        forget(window.0 as isize).unwrap();
        assert_eq!(copied(), None);
        // SAFETY: ours, made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn finds_the_folders_of_the_user() {
        assert!(places()[0].as_ref().is_some_and(|home| home.is_dir()));
    }
}
