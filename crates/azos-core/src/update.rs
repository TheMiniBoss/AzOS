//! The updates of AzOS: what a release holds, and how its programs take the place of the old ones.
//!
//! In the folder of the programs, `update` holds `new`, a release that is ready, then `before`, the programs it replaced.
//! Windows renames a program that runs, but does not write over it: each one moves away first.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// The programs of a release. Nothing else is ever downloaded or replaced.
pub const PROGRAMS: [&str; 3] = ["azos.exe", "azos-probe.exe", "azos-rescue.exe"];
/// Lists the programs of a release.
pub const LIST: &str = "azos-update.txt";
/// The code with which AzOS asks its rescue program for the update.
pub const EXIT: i32 = 0x75;

/// The number of this build; `None` for one that GitHub Actions did not make, which looks for no update.
pub fn build() -> Option<u32> {
    option_env!("AZOS_BUILD")?.parse().ok()
}

/// What `azos-update.txt` says: `build 12`, then the SHA-256 sum and the name of each program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub build: u32,
    /// In the order of [`PROGRAMS`].
    pub sums: [String; PROGRAMS.len()],
}

impl Release {
    /// `None` unless every program has its sum.
    pub fn parse(list: &str) -> Option<Release> {
        let mut lines = list.lines();
        let build = lines.next()?.strip_prefix("build ")?.trim().parse().ok()?;
        let sums: Vec<(&str, &str)> = lines.filter_map(|l| l.trim().split_once("  ")).collect();
        let sum = |program: &str| {
            let (sum, _) = sums.iter().find(|(_, name)| *name == program)?;
            (sum.len() == 64).then(|| sum.to_lowercase())
        };
        Some(Release {
            build,
            sums: [sum(PROGRAMS[0])?, sum(PROGRAMS[1])?, sum(PROGRAMS[2])?],
        })
    }
}

/// The folder of the programs.
#[derive(Debug, Clone)]
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(programs: impl Into<PathBuf>) -> Folder {
        Folder(programs.into())
    }

    fn update(&self) -> PathBuf {
        self.0.join("update")
    }

    /// Where a release is downloaded.
    pub fn new_programs(&self) -> PathBuf {
        self.update().join("new")
    }

    /// Written last: without it, the download did not finish.
    fn mark(&self) -> PathBuf {
        self.new_programs().join("build")
    }

    fn refused(&self) -> PathBuf {
        self.update().join("refused")
    }

    /// Whether `build` can take the place of `current`: newer, and not one that failed here.
    pub fn wants(&self, build: u32, current: u32) -> bool {
        build > current && Some(build) != number(&self.refused())
    }

    /// An empty place for a download.
    pub fn clear(&self) -> io::Result<PathBuf> {
        let new = self.new_programs();
        remove(&new)?;
        fs::create_dir_all(&new)?;
        Ok(new)
    }

    /// Every program is there, and its sum is right.
    pub fn finish(&self, build: u32) -> io::Result<()> {
        fs::write(self.mark(), build.to_string())
    }

    /// The release that waits for the next start of AzOS.
    pub fn ready(&self, current: u32) -> Option<u32> {
        number(&self.mark()).filter(|build| self.wants(*build, current))
    }

    /// Puts the release that is ready in place. AzOS must not be running; its rescue program can be.
    /// On an error, the programs are the old ones.
    pub fn install(&self, current: u32) -> io::Result<Option<Installed>> {
        let Some(build) = self.ready(current) else {
            return Ok(None);
        };
        // The rescue program may still run from there, after another update: a new folder each time.
        let old = self.update().join(format!("before-{build}"));
        for entry in fs::read_dir(self.update())?.flatten() {
            if entry.file_name().to_string_lossy().starts_with("before-") {
                let _ = remove(&entry.path());
            }
        }
        fs::create_dir_all(&old)?;
        let installed = Installed {
            folder: self.clone(),
            old,
            build,
        };
        for program in PROGRAMS {
            if let Err(e) = installed.replace(program) {
                installed.put_back()?;
                return Err(e);
            }
        }
        let _ = remove(&self.new_programs());
        Ok(Some(installed))
    }
}

/// An update in place, which can still be undone.
#[derive(Debug)]
pub struct Installed {
    folder: Folder,
    old: PathBuf,
    pub build: u32,
}

impl Installed {
    fn replace(&self, program: &str) -> io::Result<()> {
        let place = self.folder.0.join(program);
        if place.exists() {
            fs::rename(&place, self.old.join(program))?;
        }
        fs::rename(self.folder.new_programs().join(program), place)
    }

    /// The old programs again. AzOS will not try this release any more.
    pub fn undo(self) -> io::Result<()> {
        fs::write(self.folder.refused(), self.build.to_string())?;
        self.put_back()
    }

    /// Every program that can be, even after an error.
    fn put_back(&self) -> io::Result<()> {
        let mut result = Ok(());
        for program in PROGRAMS {
            let old = self.old.join(program);
            if old.exists() {
                // Over the new one, which does not run.
                result = result.and(fs::rename(old, self.folder.0.join(program)));
            }
        }
        result
    }
}

fn number(file: &Path) -> Option<u32> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programs of build 1, and build 2 ready.
    fn folder(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("azos-update-{name}-{}", std::process::id()));
        remove(&path).unwrap();
        let folder = Folder::new(&path);
        let new = folder.clear().unwrap();
        for program in PROGRAMS {
            fs::write(path.join(program), "1").unwrap();
            fs::write(new.join(program), "2").unwrap();
        }
        folder.finish(2).unwrap();
        folder
    }

    fn programs(folder: &Folder) -> String {
        PROGRAMS
            .map(|p| fs::read_to_string(folder.0.join(p)).unwrap())
            .concat()
    }

    #[test]
    fn reads_the_list_of_a_release() {
        let sum = "AB".repeat(32);
        let line = |program| format!("{sum}  {program}\r\n");
        let list = format!("build 12\r\n{}", PROGRAMS.map(line).concat());
        let release = Release::parse(&list).unwrap();
        assert_eq!((release.build, &release.sums[2]), (12, &sum.to_lowercase()));
        assert_eq!(Release::parse(&list.replace("azos-rescue", "other")), None);
        assert_eq!(Release::parse("<html>"), None);
    }

    #[test]
    fn installs_once() {
        let folder = folder("once");
        assert_eq!(folder.install(1).unwrap().unwrap().build, 2);
        assert_eq!(programs(&folder), "222");
        assert!(folder.install(1).unwrap().is_none());
    }

    #[test]
    fn a_failed_release_leaves_for_good() {
        let folder = folder("undo");
        folder.install(1).unwrap().unwrap().undo().unwrap();
        assert_eq!(programs(&folder), "111");
        assert!(!folder.wants(2, 1));
        assert!(folder.wants(3, 1));
    }

    #[test]
    fn never_goes_back_to_an_older_build() {
        let folder = folder("older");
        assert!(folder.install(2).unwrap().is_none());
        assert_eq!(programs(&folder), "111");
    }

    #[test]
    fn waits_for_the_end_of_the_download() {
        let folder = folder("unfinished");
        fs::remove_file(folder.mark()).unwrap();
        assert!(folder.install(1).unwrap().is_none());
    }

    #[test]
    fn an_incomplete_release_changes_nothing() {
        let folder = folder("incomplete");
        fs::remove_file(folder.new_programs().join(PROGRAMS[2])).unwrap();
        assert!(folder.install(1).is_err());
        assert_eq!(programs(&folder), "111");
    }
}
