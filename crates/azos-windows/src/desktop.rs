//! The desktop of Windows.

use std::path::PathBuf;
use std::process::Command;

use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;

/// Whether Explorer (or another shell) shows its desktop.
pub fn is_shown() -> bool {
    // SAFETY: no argument.
    !unsafe { GetShellWindow() }.is_invalid()
}

/// Opens Explorer if there is no desktop. Does nothing otherwise: it would only open a folder.
pub fn restore() -> std::io::Result<()> {
    if is_shown() {
        return Ok(());
    }
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    Command::new(windows.join("explorer.exe")).spawn().map(drop)
}
