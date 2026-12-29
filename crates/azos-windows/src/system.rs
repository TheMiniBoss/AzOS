//! The version of Windows.

use azos_core::system::WindowsVersion;
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// The real version: `GetVersionEx` answers an older one to programs without a manifest.
pub fn version() -> windows::core::Result<WindowsVersion> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a local structure that gives its own size.
    unsafe { RtlGetVersion(&mut info) }.ok()?;
    Ok(WindowsVersion {
        major: info.dwMajorVersion,
        minor: info.dwMinorVersion,
        build: info.dwBuildNumber,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_version() {
        let version = super::version().expect("Windows gives its version");
        assert!(version.major >= 10, "{version:?}");
    }
}
