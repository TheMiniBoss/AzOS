//! What an app plays: music, a video, a podcast.

use crate::apps::Icon;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    pub title: String,
    /// Empty when the app does not say it.
    pub artist: String,
    /// A square picture.
    pub cover: Option<Icon>,
    pub playing: bool,
    /// What the app lets us ask.
    pub can: Can,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Can {
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Previous,
    /// Plays or pauses.
    Toggle,
    Next,
}
