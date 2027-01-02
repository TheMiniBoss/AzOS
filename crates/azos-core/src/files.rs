//! What a folder holds, and where the user goes in the folders.

use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};

/// A moment on the clock of the user. In the order of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: u16,
    /// From 1 to 12.
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = MONTHS[usize::from(self.month.clamp(1, 12) - 1)];
        let Moment { year, day, .. } = self;
        write!(f, "{day} {month} {year}, {:02}:{:02}", self.hour, self.minute)
    }
}

/// A file or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    /// `None` for a folder.
    pub size: Option<u64>,
    pub changed: Option<Moment>,
    pub hidden: bool,
}

impl Entry {
    /// What follows the last dot, in lower case: `png`.
    pub fn extension(&self) -> Option<String> {
        let (before, after) = self.name.rsplit_once('.')?;
        (!self.folder && !before.is_empty() && !after.is_empty()).then(|| after.to_lowercase())
    }

    pub fn kind(&self) -> String {
        if self.folder {
            return "Folder".into();
        }
        let Some(extension) = self.extension() else {
            return "File".into();
        };
        let name = match extension.as_str() {
            "exe" => "App",
            "lnk" | "url" => "Shortcut",
            "txt" | "md" | "log" => "Text",
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" => "Picture",
            "mp4" | "mkv" | "mov" | "avi" | "webm" => "Video",
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "Music",
            "zip" | "7z" | "rar" | "gz" | "tar" => "Archive",
            "pdf" => "PDF",
            _ => return format!("{} file", extension.to_uppercase()),
        };
        name.into()
    }

    /// Whether its picture is its own, not the one of all the files of its kind.
    pub fn has_own_picture(&self) -> bool {
        const OWN: [&str; 25] = [
            "exe", "lnk", "url", "ico", "cur", "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "mp4",
            "mkv", "mov", "avi", "webm", "wmv", "m4v", "msi", "scr", "mp3", "m4a", "flac", "wma",
        ];
        self.extension().is_some_and(|e| OWN.contains(&e.as_str()))
    }
}

/// What can be done to files. Nothing here deletes for good: Windows asks first when the bin cannot take one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Recycle(Vec<PathBuf>),
    Rename(PathBuf, String),
    /// Of this name, in this folder.
    NewFolder(PathBuf, String),
}

/// By name as people count: `Photo 2` is before `Photo 10`. Capitals do not matter.
pub fn by_name(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    let number = |text: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        let mut digits = String::new();
        while let Some(c) = text.next_if(char::is_ascii_digit) {
            digits.push(c);
        }
        digits.trim_start_matches('0').to_string()
    };
    loop {
        let order = match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (x, y) = (number(&mut left), number(&mut right));
                x.len().cmp(&y.len()).then_with(|| x.cmp(&y))
            }
            (Some(x), Some(y)) => {
                left.next();
                right.next();
                x.to_lowercase().cmp(y.to_lowercase())
            }
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// The folders, then the files, each by name.
pub fn in_order(a: &Entry, b: &Entry) -> Ordering {
    b.folder.cmp(&a.folder).then_with(|| by_name(&a.name, &b.name))
}

/// Why Windows would refuse this name, if it would.
pub fn refusal(name: &str) -> Option<&'static str> {
    const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_lowercase();
    let port = |p: &str| {
        let number = stem.strip_prefix(p).unwrap_or_default();
        number.len() == 1 && matches!(number.as_bytes()[0], b'1'..=b'9')
    };
    if name.trim().is_empty() {
        Some("A name is needed.")
    } else if name.contains(|c: char| r#"<>:"/\|?*"#.contains(c) || c.is_control()) {
        Some(r#"A name cannot hold < > : " / \ | ? *"#)
    } else if name.ends_with([' ', '.']) {
        Some("A name cannot end with a space or a dot.")
    } else if RESERVED.contains(&stem.as_str()) || port("com") || port("lpt") {
        Some("Windows keeps this name for itself.")
    } else {
        None
    }
}

/// `New folder`, or the first `New folder (2)` that is free.
pub fn free_name(wanted: &str, taken: &[Entry]) -> String {
    let free = |name: &String| !taken.iter().any(|e| e.name.to_lowercase() == name.to_lowercase());
    let numbered = (2..).map(|n| format!("{wanted} ({n})"));
    std::iter::once(wanted.to_string())
        .chain(numbered)
        .find(free)
        .expect("there is always a next number")
}

/// Where the user is, was, and can go back to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Way {
    before: Vec<PathBuf>,
    now: Option<PathBuf>,
    after: Vec<PathBuf>,
}

impl Way {
    pub fn now(&self) -> Option<&Path> {
        self.now.as_deref()
    }

    /// Whether this changes the folder.
    pub fn go(&mut self, to: PathBuf) -> bool {
        if self.now.as_ref() == Some(&to) {
            return false;
        }
        self.before.extend(self.now.replace(to));
        self.after.clear();
        true
    }

    pub fn can_go_back(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.after.is_empty()
    }

    pub fn back(&mut self) {
        if let Some(to) = self.before.pop() {
            self.after.extend(self.now.replace(to));
        }
    }

    pub fn forward(&mut self) {
        if let Some(to) = self.after.pop() {
            self.before.extend(self.now.replace(to));
        }
    }
}

/// The folders that lead to this one, from the drive, with their names.
pub fn steps(path: &Path) -> Vec<(String, PathBuf)> {
    let mut steps: Vec<_> = path
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| (name_of(p), p.to_path_buf()))
        .collect();
    steps.reverse();
    steps
}

/// The name of a folder; a drive has only its path: `C:`.
pub fn name_of(path: &Path) -> String {
    let whole = || {
        let path = path.display().to_string();
        let short = path.trim_end_matches('\\');
        if short.is_empty() { path } else { short.into() }
    };
    path.file_name()
        .map_or_else(whole, |n| n.to_string_lossy().into_owned())
}

/// Whether a folder can take these: not one of them, nor a folder inside one of them, nor the one they are in.
pub fn can_take(folder: &Path, files: &[PathBuf]) -> bool {
    !files.is_empty()
        && files.iter().all(|f| !folder.starts_with(f))
        && files.iter().any(|f| f.parent() != Some(folder))
}

/// A drop moves the files within a drive, and copies them to another one.
pub fn same_drive(a: &Path, b: &Path) -> bool {
    a.components().next() == b.components().next()
}

/// As in the Explorer, a file that holds something takes at least 1 KB.
pub fn size(bytes: u64) -> String {
    crate::settings::bytes(if bytes == 0 { 0 } else { bytes.max(1024) })
}

/// `12 items`, or what is chosen with its size.
pub fn summary(all: usize, chosen: &[&Entry]) -> String {
    let count = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
    if chosen.is_empty() {
        return count(all);
    }
    let total: u64 = chosen.iter().filter_map(|e| e.size).sum();
    let words = if chosen.iter().all(|e| e.folder) {
        String::new()
    } else {
        format!(", {}", size(total))
    };
    format!("{} selected{words}", count(chosen.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, folder: bool) -> Entry {
        Entry {
            name: name.into(),
            path: Path::new("/all").join(name),
            folder,
            size: (!folder).then_some(1),
            changed: None,
            hidden: false,
        }
    }

    #[test]
    fn sorts_as_people_count() {
        let mut names = ["b", "Photo 10", "photo 2", "A", "Photo 02", "Photo"];
        names.sort_by(|a, b| by_name(a, b));
        assert_eq!(names, ["A", "b", "Photo", "Photo 02", "photo 2", "Photo 10"]);
        let mut all = [entry("a", false), entry("z", true)];
        all.sort_by(in_order);
        assert!(all[0].folder);
    }

    #[test]
    fn tells_the_kind_from_the_name() {
        assert_eq!(entry("Cat.PNG", false).kind(), "Picture");
        assert_eq!(entry("game.vk", false).kind(), "VK file");
        assert_eq!(entry(".gitignore", false).kind(), "File");
        assert_eq!(entry("v1.2", true).kind(), "Folder");
        assert!(entry("a.exe", false).has_own_picture());
        assert!(!entry("a.txt", false).has_own_picture());
    }

    #[test]
    fn refuses_the_names_that_windows_refuses() {
        for bad in [
            "", "  ", "a/b", "a:b", "what?", "dot.", "space ", "con", "NUL.txt", "com1",
        ] {
            assert!(refusal(bad).is_some(), "{bad:?}");
        }
        for good in ["a", "con man", "com", "com10", ".config", "été 2026.txt"] {
            assert_eq!(refusal(good), None, "{good:?}");
        }
    }

    #[test]
    fn finds_a_free_name() {
        let taken = [entry("new folder", true), entry("New folder (2)", true)];
        assert_eq!(free_name("New folder", &taken), "New folder (3)");
        assert_eq!(free_name("New folder", &[]), "New folder");
    }

    #[test]
    fn goes_back_and_forward() {
        let mut way = Way::default();
        assert!(way.go("/a".into()));
        assert!(!way.can_go_back());
        assert!(way.go("/b".into()) && !way.go("/b".into()));
        way.back();
        assert_eq!(way.now(), Some(Path::new("/a")));
        way.forward();
        assert_eq!(way.now(), Some(Path::new("/b")));
        way.back();
        way.go("/c".into());
        assert!(!way.can_go_forward() && way.can_go_back());
    }

    #[test]
    fn names_the_steps_of_a_path() {
        let names: Vec<_> = steps(Path::new("/home/me")).into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["/", "home", "me"]);
    }

    #[test]
    fn a_folder_does_not_take_itself() {
        let can = |folder: &str, files: &[&str]| {
            let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            can_take(Path::new(folder), &files)
        };
        assert!(can("/a", &["/b/c"]));
        assert!(!can("/a", &["/a"]) && !can("/a/b", &["/a"]));
        assert!(!can("/a", &["/a/c"]) && !can("/a", &[]));
        // Another folder whose name starts the same.
        assert!(can("/ab", &["/a"]));
    }

    #[test]
    fn sums_up_what_is_chosen() {
        let (file, folder) = (entry("a", false), entry("b", true));
        assert_eq!(summary(1, &[]), "1 item");
        assert_eq!(summary(9, &[&folder]), "1 item selected");
        assert_eq!(summary(9, &[&file, &folder]), "2 items selected, 1 KB");
    }

    #[test]
    fn writes_a_moment() {
        let moment = Moment {
            year: 2027,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
        };
        assert_eq!(moment.to_string(), "2 Jan 2027, 03:04");
    }
}
