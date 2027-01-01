//! What the Dock shows, and what a click on it does.

use crate::apps::{App, app_of};
use crate::windows::{WindowId, WindowList};

/// A pinned app, or an app with open windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The same for as long as the app stays in the Dock.
    pub key: String,
    pub name: String,
    /// Its identity in the Start menu, when it is there.
    pub app: Option<String>,
    pub program: Option<String>,
    /// In the order of their opening.
    pub windows: Vec<WindowId>,
    /// The window in use, when it is one of this app.
    pub active: Option<WindowId>,
    pub pinned: bool,
}

/// The pinned apps in the order of `pins`, then the other open ones in the order of their opening. A pinned app
/// that is no longer installed is not shown.
pub fn items(list: &WindowList, apps: &[App], pins: &[String]) -> Vec<Item> {
    let mut open = open(list, apps);
    let mut items: Vec<Item> = Vec::new();
    for app in pins.iter().filter_map(|pin| apps.iter().find(|a| a.id == *pin)) {
        let at = open.iter().position(|i| i.app.as_ref() == Some(&app.id));
        let item = at.map(|at| open.remove(at)).unwrap_or_else(|| Item {
            key: app.id.clone(),
            name: app.name.clone(),
            app: Some(app.id.clone()),
            program: app.program.clone(),
            windows: Vec::new(),
            active: None,
            pinned: true,
        });
        items.push(Item {
            key: app.id.clone(),
            pinned: true,
            ..item
        });
    }
    items.extend(open);
    items
}

/// What the Dock holds until the user pins something: the files, the browser, the store and the settings.
pub fn first_pins(apps: &[App]) -> Vec<String> {
    const IDS: [&str; 4] = [
        "Microsoft.Windows.Explorer",
        "MSEdge",
        "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
        crate::apps::SETTINGS,
    ];
    let there = IDS.iter().filter(|id| apps.iter().any(|a| a.id == **id));
    there.map(|id| (*id).to_string()).collect()
}

fn open(list: &WindowList, apps: &[App]) -> Vec<Item> {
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
            pinned: false,
        }
    };
    list.by_app().into_iter().map(item).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    Launch(String),
    Activate(WindowId),
    Minimize(WindowId),
}

impl Item {
    /// Starts a pinned app that is closed; brings an open one in front; then goes from one of its windows to the next; minimizes the only one.
    pub fn click(&self) -> Option<Click> {
        let Some(&first) = self.windows.first() else {
            return self.app.clone().map(Click::Launch);
        };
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
        items(&list, &apps, &[])
    }

    #[test]
    fn pinned_apps_come_first_even_closed() {
        let app = |id: &str, program: &str| App {
            id: id.into(),
            name: id.into(),
            program: Some(program.into()),
        };
        let apps = [app("Files", r"C:\files.exe"), app("Veka", r"C:\veka.exe")];
        let mut list = WindowList::default();
        list.update(Snapshot {
            windows: vec![window(1, r"C:\notes.exe"), window(2, r"C:\veka.exe")],
            active: None,
        });
        let items = items(&list, &apps, &["Veka".into(), "Gone".into(), "Files".into()]);
        let seen: Vec<_> = items
            .iter()
            .map(|i| (i.name.as_str(), i.windows.len(), i.pinned))
            .collect();
        assert_eq!(seen, [("Veka", 1, true), ("Files", 0, true), ("notes", 1, false)]);
        assert_eq!(items[1].click(), Some(Click::Launch("Files".into())));
        assert_eq!(first_pins(&apps), [""; 0]);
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
