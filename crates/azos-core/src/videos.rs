//! The Videos app: what it opens, and where each video was left.

use std::path::{Path, PathBuf};

use crate::files::Entry;

/// What Windows plays, some of them only with an extension of its store.
pub fn is_video(entry: &Entry) -> bool {
    const KINDS: [&str; 12] = [
        "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "3gp", "ts", "m2ts",
    ];
    !entry.folder && entry.extension().is_some_and(|e| KINDS.contains(&e.as_str()))
}

/// Its size in this room, in its shape.
pub fn fitted(video: (u32, u32), room: (f32, f32)) -> (f32, f32) {
    let (w, h) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let scale = (room.0 / w).min(room.1 / h).max(0.0);
    (w * scale, h * scale)
}

/// Where the videos were left, in milliseconds, the last one first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Left(pub Vec<(PathBuf, u64)>);

/// How many are kept.
const MOST: usize = 200;
/// A start that was only looked at, and the names at the end, are not worth coming back to.
const START: u64 = 10_000;

impl Left {
    pub fn of(&self, path: &Path) -> Option<u64> {
        self.0.iter().find(|(p, _)| p == path).map(|(_, at)| *at)
    }

    pub fn leave(&mut self, path: &Path, at: u64, length: u64) {
        self.0.retain(|(p, _)| p != path);
        if at > START && at < length - length / 20 {
            self.0.insert(0, (path.into(), at));
            self.0.truncate(MOST);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_keeps_its_shape() {
        assert_eq!(fitted((1920, 1080), (960.0, 900.0)), (960.0, 540.0));
        assert_eq!(fitted((100, 200), (400.0, 400.0)), (200.0, 400.0));
    }

    #[test]
    fn comes_back_where_it_was_left() {
        let (film, short) = (Path::new("film.mp4"), Path::new("short.mp4"));
        let mut left = Left::default();
        left.leave(film, 60_000, 600_000);
        left.leave(short, 3_000, 60_000);
        assert_eq!(left.of(film), Some(60_000));
        assert_eq!(left.of(short), None);
        left.leave(film, 90_000, 600_000);
        assert_eq!(left.0.len(), 1);
        // Seen to its end: from the start again.
        left.leave(film, 590_000, 600_000);
        assert_eq!(left.of(film), None);
        // Its length is not known yet.
        left.leave(film, 20_000, 0);
        assert_eq!(left.of(film), None);
    }
}
