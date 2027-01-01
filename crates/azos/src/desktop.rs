//! What the views show, and what they can ask for.

use std::collections::HashMap;

use azos_core::apps::{App, Icon};
use azos_core::clock::Clock;
use azos_core::dock::{self, Item};
use azos_core::status::Status;
use azos_core::windows::WindowList;
use veka::prelude::*;

#[derive(Default)]
pub struct Desktop {
    pub windows: WindowList,
    pub apps: Vec<App>,
    /// By the identity of an app, or the path of a program.
    icons: HashMap<String, ImageData>,
    pub status: Option<Status>,
    pub clock: Clock,
    pub launcher: bool,
}

impl Desktop {
    pub fn dock(&self) -> Vec<Item> {
        dock::items(&self.windows, &self.apps)
    }

    pub fn add_icon(&mut self, of: String, icon: Icon) {
        if let Ok(image) = ImageData::from_rgba(icon.width, icon.height, icon.rgba) {
            self.icons.insert(of, image);
        }
    }

    pub fn icon(&self, app: Option<&str>, program: Option<&str>) -> Option<ImageData> {
        [app, program]
            .into_iter()
            .flatten()
            .find_map(|of| self.icons.get(of))
            .cloned()
    }
}

/// Opens or closes the launcher.
pub fn show_launcher(desktop: &Shared<Desktop>, open: bool) {
    desktop.update(|d| d.launcher = open);
    if open {
        show_window("launcher");
    } else {
        hide_window("launcher");
    }
}
