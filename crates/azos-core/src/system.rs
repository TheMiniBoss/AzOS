//! The version of Windows.

use std::fmt;

/// The first build of Windows 11.
const WINDOWS_11: u32 = 22000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WindowsVersion {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
}

impl WindowsVersion {
    /// AzOS runs on Windows 11 and later.
    pub fn is_supported(self) -> bool {
        self.major >= 10 && self.build >= WINDOWS_11
    }
}

impl fmt::Display for WindowsVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Windows 11 still calls itself 10.0: only its build tells it apart.
        let name = if self.is_supported() { 11 } else { self.major };
        write!(f, "Windows {name} (build {})", self.build)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(build: u32) -> WindowsVersion {
        WindowsVersion {
            major: 10,
            minor: 0,
            build,
        }
    }

    #[test]
    fn windows_10_is_not_supported() {
        assert!(!build(19045).is_supported());
        assert_eq!(build(19045).to_string(), "Windows 10 (build 19045)");
    }

    #[test]
    fn windows_11_is_told_by_its_build() {
        assert!(build(22000).is_supported());
        assert_eq!(build(26200).to_string(), "Windows 11 (build 26200)");
    }
}
