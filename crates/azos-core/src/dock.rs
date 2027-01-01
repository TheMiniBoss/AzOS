//! What the Dock shows, and what a click on it does.

use crate::apps::{App, app_of};
use crate::windows::{WindowId, WindowList};

/// An app with open windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The same for as long as the app stays open.
    pub key: String,
    pub name: String,
    /// Its identity in the Start menu, when it is there.
    pub app: Option<String>,
    pub program: Option<String>,
    /// In the order of their opening.
    pub windows: Vec<WindowId>,
    /// The window in use, when it is one of this app.
    pub active: Option<WindowId>,
}

/// The open apps, in the order of their opening.
pub fn items(list: &WindowList, apps: &[App]) -> Vec<Item> {
    let item = |(key, windows): (String, Vec<&crate::windows::Window>)| {
        let first = windows[0];
        let app = app_of(apps, first);
        let program = || {
            let path = first.program.as_deref()?;
            let file = path.rsplit(['\\', '/']).next()?;
            Some(file.strip_suffix(".exe").unwrap_or(file).to_string())
        };
        Item {
            key,
            name: app
                .map(|a| a.name.clone())
                .or_else(program)
                .unwrap_or_else(|| first.title.clone()),
            app: app.map(|a| a.id.clone()),
            program: first.program.clone(),
            active: windows.iter().map(|w| w.id).find(|id| list.active() == Some(*id)),
            windows: windows.iter().map(|w| w.id).collect(),
        }
    };
    list.by_app().into_iter().map(item).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Activate(WindowId),
    Minimize(WindowId),
}

impl Item {
    /// Brings the app in front; then goes from one of its windows to the next; minimizes the only one.
    pub fn click(&self) -> Option<Click> {
        let first = *self.windows.first()?;
        let Some(active) = self.active else {
            return Some(Click::Activate(first));
        };
        if self.windows.len() == 1 {
            return Some(Click::Minimize(active));
        }
        let at = self.windows.iter().position(|w| *w == active)?;
        Some(Click::Activate(self.windows[(at + 1) % self.windows.len()]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::{Snapshot, Window};

    fn window(id: isize, program: &str) -> Window {
        Window {
            id: WindowId(id),
            title: format!("window {id}"),
            process: 1,
            program: Some(program.into()),
            app_id: None,
            minimized: false,
        }
    }

    fn two_apps(active: isize) -> Vec<Item> {
        let mut list = WindowList::default();
        list.update(Snapshot {
            windows: vec![
                window(1, r"C:\notes.exe"),
                window(2, r"C:\veka.exe"),
                window(3, r"C:\notes.exe"),
            ],
            active: Some(WindowId(active)),
        });
        let apps = [App {
            id: "Notes".into(),
            name: "My notes".into(),
            program: Some(r"C:\Notes.exe".into()),
        }];
        items(&list, &apps)
    }

    #[test]
    fn names_the_apps() {
        let items = two_apps(1);
        let names: Vec<_> = items
            .iter()
            .map(|i| (i.name.as_str(), i.app.as_deref()))
            .collect();
        assert_eq!(names, [("My notes", Some("Notes")), ("veka", None)]);
    }

    #[test]
    fn a_click_activates_cycles_or_minimizes() {
        let click = |active, item: usize| two_apps(active)[item].click().unwrap();
        assert_eq!(click(2, 0), Click::Activate(WindowId(1)));
        assert_eq!(click(1, 0), Click::Activate(WindowId(3)));
        assert_eq!(click(3, 0), Click::Activate(WindowId(1)));
        assert_eq!(click(2, 1), Click::Minimize(WindowId(2)));
    }
}
