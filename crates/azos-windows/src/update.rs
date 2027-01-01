//! Downloads the updates of AzOS.
//!
//! Through the `curl` of Windows: it follows the certificates and the proxy of the system, and adds no TLS library here.

use std::io::{Error, Result};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use azos_core::update::{Folder, LIST, PROGRAMS, Release};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Where the releases are. The code of AzOS is private, its programs are not.
const RELEASES: &str = "https://github.com/TheMiniBoss/AzOS-Releases/releases";
/// Another place, to try an update: `file:///C:/releases`.
const VARIABLE: &str = "AZOS_RELEASES";

pub fn releases() -> String {
    std::env::var(VARIABLE).unwrap_or_else(|_| RELEASES.into())
}

/// The folder of the program that runs.
pub fn folder() -> Result<Folder> {
    let program = std::env::current_exe()?;
    Ok(Folder::new(program.parent().unwrap_or(Path::new(""))))
}

/// Downloads the last release unless it is there already. Gives its number when it is ready to install.
pub fn prepare(folder: &Folder, releases: &str, current: u32) -> Result<Option<u32>> {
    let list = std::env::temp_dir().join(format!("azos-update-{}.txt", std::process::id()));
    let read = fetch(&format!("{releases}/latest/download/{LIST}"), &list)
        .and_then(|()| std::fs::read_to_string(&list));
    let _ = std::fs::remove_file(&list);
    let release = Release::parse(&read?).ok_or_else(|| Error::other("the list of the release is wrong"))?;
    let ready = folder.ready(current);
    if ready.is_some_and(|ready| ready >= release.build) || !folder.wants(release.build, current) {
        return Ok(ready);
    }
    let new = folder.clear()?;
    for (program, wanted) in PROGRAMS.iter().zip(&release.sums) {
        let file = new.join(program);
        // By its number: a release that comes out meanwhile does not mix with this one.
        let url = format!("{releases}/download/build-{}/{program}", release.build);
        fetch(&url, &file)?;
        if sum(&file)? != *wanted {
            return Err(Error::other(format!("{program} is not the one of the release")));
        }
    }
    folder.finish(release.build)?;
    Ok(Some(release.build))
}

fn fetch(url: &str, file: &Path) -> Result<()> {
    // By its full path: no other `curl` takes its place.
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let answer = Command::new(windows.join(r"System32\curl.exe"))
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", "=https,file", "--proto-redir", "=https"])
        .args([
            "--connect-timeout",
            "20",
            "--speed-limit",
            "1",
            "--speed-time",
            "60",
        ])
        .arg("--output")
        .arg(file)
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()?;
    if answer.status.success() {
        Ok(())
    } else {
        Err(Error::other(
            String::from_utf8_lossy(&answer.stderr).trim().to_string(),
        ))
    }
}

/// The SHA-256 sum of a file.
fn sum(file: &Path) -> Result<String> {
    let bytes = std::fs::read(file)?;
    let mut sum = [0; 32];
    // SAFETY: a constant handle, which Windows never closes, and slices of this function.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &bytes, &mut sum) }.ok()?;
    Ok(sum.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sum of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn prepares_a_release_only_when_it_is_whole() {
        let path = std::env::temp_dir().join(format!("azos-prepare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let (latest, seven) = (path.join("latest/download"), path.join("download/build-7"));
        for folder in [&latest, &seven] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let lines = PROGRAMS.map(|p| format!("{ABC}  {p}\n")).concat();
        std::fs::write(latest.join(LIST), format!("build 7\n{lines}")).unwrap();
        for program in PROGRAMS {
            std::fs::write(seven.join(program), "abc").unwrap();
        }
        let releases = format!("file:///{}", path.display().to_string().replace('\\', "/"));
        let folder = Folder::new(path.join("AzOS"));

        assert_eq!(prepare(&folder, &releases, 7).unwrap(), None);

        std::fs::write(seven.join(PROGRAMS[1]), "abd").unwrap();
        assert!(prepare(&folder, &releases, 6).is_err());
        assert_eq!(folder.ready(6), None);

        std::fs::write(seven.join(PROGRAMS[1]), "abc").unwrap();
        assert_eq!(prepare(&folder, &releases, 6).unwrap(), Some(7));
        // No second download.
        std::fs::remove_dir_all(&seven).unwrap();
        assert_eq!(prepare(&folder, &releases, 6).unwrap(), Some(7));
        std::fs::remove_dir_all(&path).unwrap();
    }
}
