//! The Music app: songs, albums, and what plays after what.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::files::{Entry, by_name};
use crate::media::Order;

/// What Windows plays without anything more.
const KINDS: [&str; 10] = [
    "mp3", "m4a", "m4b", "aac", "wma", "wav", "flac", "ogg", "opus", "aiff",
];

pub fn is_song(entry: &Entry) -> bool {
    !entry.folder && entry.extension().is_some_and(|e| KINDS.contains(&e.as_str()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Song {
    pub path: PathBuf,
    pub title: String,
    /// Empty, like what follows, when the file does not say it.
    pub artist: String,
    pub album: String,
    /// The artist of the whole album.
    pub by: String,
    /// 0: not said.
    pub track: u32,
    /// In milliseconds; 0: not said.
    pub length: u64,
}

impl Song {
    /// One that only has the name of its file.
    pub fn of(path: &Path) -> Song {
        Song {
            title: path
                .file_stem()
                .map_or(String::new(), |name| name.to_string_lossy().into_owned()),
            path: path.to_path_buf(),
            ..Song::default()
        }
    }

    /// Whether each word typed is somewhere in it.
    pub fn answers(&self, typed: &str) -> bool {
        let whole = format!("{} {} {} {}", self.title, self.artist, self.album, self.by).to_lowercase();
        typed.to_lowercase().split_whitespace().all(|w| whole.contains(w))
    }

    /// What tells its album from the others: many are called "Greatest Hits".
    fn album_key(&self) -> Option<String> {
        if self.album.is_empty() {
            return None;
        }
        let of = if self.by.is_empty() {
            self.path.parent().unwrap_or(Path::new("")).display().to_string()
        } else {
            self.by.clone()
        };
        Some(format!("{}\n{of}", self.album).to_lowercase())
    }
}

/// `3:07`, or `1:02:03`.
pub fn time(ms: u64) -> String {
    let s = ms / 1000;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Title,
    Artist,
    Album,
    Length,
}

pub fn sort(songs: &mut [Song], by: Sort, reverse: bool) {
    songs.sort_by(|a, b| {
        let album = || by_name(&a.album, &b.album).then(a.track.cmp(&b.track));
        let title = || by_name(&a.title, &b.title);
        // Those that do not say it stay after the others, in both directions.
        let (unsaid, order) = match by {
            Sort::Title => (false.cmp(&false), title().then_with(album)),
            Sort::Artist => (
                a.artist.is_empty().cmp(&b.artist.is_empty()),
                by_name(&a.artist, &b.artist).then_with(album).then_with(title),
            ),
            Sort::Album => (
                a.album.is_empty().cmp(&b.album.is_empty()),
                album().then_with(title),
            ),
            Sort::Length => (
                (a.length == 0).cmp(&(b.length == 0)),
                a.length.cmp(&b.length).then_with(title),
            ),
        };
        unsaid.then(if reverse { order.reverse() } else { order })
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    pub name: String,
    pub artist: String,
    /// In the order of the album.
    pub songs: Vec<Song>,
}

/// By name. The songs without an album are in none.
pub fn albums(songs: &[Song]) -> Vec<Album> {
    let mut found: HashMap<String, Vec<Song>> = HashMap::new();
    for song in songs {
        if let Some(key) = song.album_key() {
            found.entry(key).or_default().push(song.clone());
        }
    }
    let mut albums: Vec<Album> = found
        .into_values()
        .map(|mut songs| {
            songs.sort_by(|a, b| {
                a.track
                    .cmp(&b.track)
                    .then_with(|| by_name(&a.path.to_string_lossy(), &b.path.to_string_lossy()))
            });
            let first = &songs[0];
            let artist = if !first.by.is_empty() {
                first.by.clone()
            } else if songs.iter().all(|s| s.artist == first.artist) {
                first.artist.clone()
            } else {
                "Various artists".into()
            };
            Album {
                name: first.album.clone(),
                artist,
                songs,
            }
        })
        .collect();
    albums.sort_by(|a, b| {
        by_name(&a.name, &b.name)
            .then_with(|| by_name(&a.artist, &b.artist))
            .then_with(|| a.songs[0].path.cmp(&b.songs[0].path))
    });
    albums
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn turned(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// What plays, after what came before and before what comes next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    songs: Vec<Song>,
    /// The places in `songs`, in the order they play.
    order: Vec<usize>,
    at: usize,
}

impl Queue {
    /// From the song `start`. `shuffle` is any number, for another order each time.
    pub fn new(songs: Vec<Song>, start: usize, shuffle: Option<u64>) -> Queue {
        let mut queue = Queue {
            order: (0..songs.len()).collect(),
            at: start.min(songs.len().saturating_sub(1)),
            songs,
        };
        if shuffle.is_some() {
            queue.shuffle(shuffle);
        }
        queue
    }

    pub fn len(&self) -> usize {
        self.songs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    pub fn now(&self) -> Option<&Song> {
        self.songs.get(*self.order.get(self.at)?)
    }

    /// Mixes what plays around the song of now, or puts it back in order.
    pub fn shuffle(&mut self, seed: Option<u64>) {
        let Some(&now) = self.order.get(self.at) else {
            return;
        };
        self.order.sort_unstable();
        let Some(seed) = seed else {
            self.at = now;
            return;
        };
        // All the others come after it.
        self.order.swap(0, now);
        self.at = 0;
        let mut state = seed | 1;
        for last in (2..self.order.len()).rev() {
            // xorshift64*
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let drawn = state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33;
            self.order.swap(last, 1 + drawn as usize % last);
        }
    }

    /// Plays it right after the song of now.
    pub fn insert(&mut self, song: Song) {
        self.songs.push(song);
        let at = (self.at + 1).min(self.order.len());
        self.order.insert(at, self.songs.len() - 1);
    }

    /// What their files say of the songs, read meanwhile.
    pub fn named(&mut self, songs: &[Song]) {
        let read: HashMap<&Path, &Song> = songs.iter().map(|s| (s.path.as_path(), s)).collect();
        for song in &mut self.songs {
            if let Some(read) = read.get(song.path.as_path()).copied() {
                *song = read.clone();
            }
        }
    }

    fn beside(&self, next: bool, repeat: Repeat) -> Option<usize> {
        let last = self.order.len().checked_sub(1)?;
        match (next, repeat) {
            (true, _) if self.at < last => Some(self.at + 1),
            (false, _) if self.at > 0 => Some(self.at - 1),
            (_, Repeat::Off) => None,
            (true, _) => Some(0),
            (false, _) => Some(last),
        }
    }

    pub fn can(&self, next: bool, repeat: Repeat) -> bool {
        self.beside(next, repeat).is_some()
    }

    /// Goes to the next one, or the one before. False when there is none.
    pub fn step(&mut self, next: bool, repeat: Repeat) -> bool {
        let to = self.beside(next, repeat);
        self.at = to.unwrap_or(self.at);
        to.is_some()
    }

    /// The song has ended. False when nothing plays after it.
    pub fn ended(&mut self, repeat: Repeat) -> bool {
        repeat == Repeat::One && !self.is_empty() || self.step(true, repeat)
    }
}

/// What the app asks the player.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Plays this song from its start, and calls it by this number.
    Open(u64, Song),
    /// Plays, or pauses.
    Play(bool),
    /// In milliseconds.
    Seek(u64),
    /// From 0 to 1.
    Volume(f64),
    /// Whether there is a song before, and one after.
    Around(bool, bool),
}

/// What the player tells, with the number of the song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    At {
        at: u64,
        length: u64,
        playing: bool,
    },
    Ended,
    Failed(String),
    /// Nothing to hear any song with: the next one would fail too.
    NoSound,
    /// From the keys of the keyboard, a headset or the bar.
    Order(Order),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, album: &str, by: &str, track: u32) -> Song {
        Song {
            title: title.into(),
            album: album.into(),
            by: by.into(),
            track,
            ..Song::of(Path::new(&format!("{album}/{title}.mp3")))
        }
    }

    fn songs(count: u32) -> Vec<Song> {
        (0..count).map(|i| song(&i.to_string(), "", "", 0)).collect()
    }

    fn played(queue: &mut Queue, repeat: Repeat, most: usize) -> Vec<String> {
        let mut played = vec![queue.now().unwrap().title.clone()];
        while played.len() < most && queue.ended(repeat) {
            played.push(queue.now().unwrap().title.clone());
        }
        played
    }

    #[test]
    fn times() {
        assert_eq!(time(0), "0:00");
        assert_eq!(time(187_999), "3:07");
        assert_eq!(time(3_723_000), "1:02:03");
    }

    #[test]
    fn the_name_of_the_file_is_the_title_until_it_says_better() {
        assert_eq!(Song::of(Path::new("a/01. One.two.mp3")).title, "01. One.two");
    }

    #[test]
    fn a_search_takes_each_word_anywhere() {
        let song = song("Blue Sky", "Summer", "The Band", 1);
        assert!(song.answers("band blue") && song.answers("") && song.answers("SUMMER"));
        assert!(!song.answers("band red"));
    }

    #[test]
    fn two_albums_of_the_same_name_stay_apart() {
        let all = [
            song("b", "Hits", "One", 2),
            song("a", "Hits", "Two", 1),
            song("c", "Hits", "one", 1),
            song("alone", "", "", 0),
        ];
        let albums = albums(&all);
        let seen: Vec<(&str, Vec<&str>)> = albums
            .iter()
            .map(|a| {
                (
                    a.artist.as_str(),
                    a.songs.iter().map(|s| s.title.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(seen, [("one", vec!["c", "b"]), ("Two", vec!["a"])]);
    }

    #[test]
    fn what_is_not_said_sorts_last_both_ways() {
        let mut all = songs(3);
        all[0].artist = "B".into();
        all[2].artist = "A".into();
        for (reverse, order) in [(false, ["2", "0", "1"]), (true, ["0", "2", "1"])] {
            sort(&mut all, Sort::Artist, reverse);
            assert_eq!(all.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), order);
        }
    }

    #[test]
    fn the_queue_goes_to_its_end_and_repeats() {
        let queue = Queue::new(songs(3), 1, None);
        assert_eq!(played(&mut queue.clone(), Repeat::Off, 9), ["1", "2"]);
        assert_eq!(
            played(&mut queue.clone(), Repeat::All, 5),
            ["1", "2", "0", "1", "2"]
        );
        assert_eq!(played(&mut queue.clone(), Repeat::One, 3), ["1", "1", "1"]);
        // The user can still leave a song that repeats.
        let mut one = queue;
        assert!(one.step(true, Repeat::One) && one.step(true, Repeat::One));
        assert_eq!(one.now().unwrap().title, "0");
        assert!(!one.can(false, Repeat::Off) && one.can(false, Repeat::All));
    }

    #[test]
    fn a_mix_plays_each_song_once_and_comes_back_in_order() {
        for seed in 0..50 {
            let mut queue = Queue::new(songs(20), 7, Some(seed));
            let mut heard = played(&mut queue.clone(), Repeat::Off, 99);
            assert_eq!(heard[0], "7");
            heard.sort_by(|a, b| by_name(a, b));
            assert_eq!(heard, (0..20).map(|i| i.to_string()).collect::<Vec<_>>());
            queue.step(true, Repeat::Off);
            let now = queue.now().unwrap().title.clone();
            queue.shuffle(None);
            assert_eq!(queue.now().unwrap().title, now);
            assert_eq!(queue.order, (0..20).collect::<Vec<_>>());
        }
        let mixed = |seed| Queue::new(songs(20), 0, Some(seed)).order;
        assert_ne!(mixed(1), mixed(999));
    }

    #[test]
    fn an_empty_queue_plays_nothing() {
        let mut none = Queue::new(Vec::new(), 3, Some(1));
        assert!(none.now().is_none() && !none.ended(Repeat::One) && !none.ended(Repeat::All));
        none.insert(songs(1).remove(0));
        assert!(none.now().is_some());
    }

    #[test]
    fn one_can_play_next() {
        let mut queue = Queue::new(songs(3), 0, None);
        queue.insert(song("new", "", "", 0));
        assert_eq!(played(&mut queue, Repeat::Off, 9), ["0", "new", "1", "2"]);
    }
}
