//! The open windows: which ones a dock shows, what changed, and how they group by app.

/// A window of Windows (its `HWND`). Windows may give the number of a closed window to a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub isize);

/// What decides whether a window belongs in a dock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowTraits {
    pub visible: bool,
    /// Hidden by Windows itself: a suspended Store app, a window of another virtual desktop.
    pub cloaked: bool,
    /// It belongs to another window (a dialog).
    pub owned: bool,
    /// `WS_EX_TOOLWINDOW`: a floating palette.
    pub tool: bool,
    /// `WS_EX_NOACTIVATE`: it never takes the keyboard (an on-screen keyboard, an overlay).
    pub no_activate: bool,
    /// `WS_EX_APPWINDOW`: the app asks for a place in the taskbar, whatever the rest says.
    pub app_window: bool,
}

impl WindowTraits {
    /// The rule of the taskbar.
    pub fn in_dock(self) -> bool {
        self.visible && !self.cloaked && (self.app_window || !(self.owned || self.tool || self.no_activate))
    }
}

/// A window that a dock shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub title: String,
    pub process: u32,
    /// The path of its program; `None` when Windows does not say.
    pub program: Option<String>,
    /// The identity the app gives to group its windows (`AppUserModelID`). Store apps always have one.
    pub app_id: Option<String>,
    pub minimized: bool,
}

impl Window {
    /// Windows of the same app have the same key: its identity, or else its program.
    pub fn app_key(&self) -> String {
        match (&self.app_id, &self.program) {
            (Some(id), _) => id.to_lowercase(),
            (None, Some(program)) => program.to_lowercase(),
            (None, None) => format!("process:{}", self.process),
        }
    }
}

/// The windows at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub windows: Vec<Window>,
    /// The window the user works in, when a dock shows it.
    pub active: Option<WindowId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowChange {
    Opened(Window),
    /// Its title, its identity or its minimized state changed.
    Changed(Window),
    Closed(WindowId),
    Activated(Option<WindowId>),
}

/// The windows in the order they opened: a dock must not reorder itself when the user changes window.
#[derive(Debug, Clone, Default)]
pub struct WindowList {
    windows: Vec<Window>,
    active: Option<WindowId>,
}

impl WindowList {
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    pub fn active(&self) -> Option<WindowId> {
        self.active
    }

    /// Takes what Windows says now, and tells what changed since the last time.
    pub fn update(&mut self, now: Snapshot) -> Vec<WindowChange> {
        let mut changes = Vec::new();
        self.windows.retain(|old| {
            // The same number in another process is a new window.
            let kept = now
                .windows
                .iter()
                .any(|w| w.id == old.id && w.process == old.process);
            if !kept {
                changes.push(WindowChange::Closed(old.id));
            }
            kept
        });
        for window in now.windows {
            match self.windows.iter_mut().find(|old| old.id == window.id) {
                Some(old) if *old == window => {}
                Some(old) => {
                    *old = window.clone();
                    changes.push(WindowChange::Changed(window));
                }
                None => {
                    self.windows.push(window.clone());
                    changes.push(WindowChange::Opened(window));
                }
            }
        }
        if self.active != now.active {
            self.active = now.active;
            changes.push(WindowChange::Activated(now.active));
        }
        changes
    }

    /// The windows by app, in the order the apps opened.
    pub fn by_app(&self) -> Vec<(String, Vec<&Window>)> {
        let mut apps: Vec<(String, Vec<&Window>)> = Vec::new();
        for window in &self.windows {
            let key = window.app_key();
            match apps.iter_mut().find(|(k, _)| *k == key) {
                Some((_, windows)) => windows.push(window),
                None => apps.push((key, vec![window])),
            }
        }
        apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: isize, program: &str) -> Window {
        Window {
            id: WindowId(id),
            title: format!("window {id}"),
            process: id as u32,
            program: Some(program.into()),
            app_id: None,
            minimized: false,
        }
    }

    fn snapshot(windows: &[Window], active: Option<isize>) -> Snapshot {
        Snapshot {
            windows: windows.to_vec(),
            active: active.map(WindowId),
        }
    }

    const PLAIN: WindowTraits = WindowTraits {
        visible: true,
        cloaked: false,
        owned: false,
        tool: false,
        no_activate: false,
        app_window: false,
    };

    #[test]
    fn a_dock_shows_app_windows_only() {
        assert!(PLAIN.in_dock());
        for hidden in [
            WindowTraits {
                visible: false,
                ..PLAIN
            },
            WindowTraits {
                cloaked: true,
                ..PLAIN
            },
            WindowTraits { owned: true, ..PLAIN },
            WindowTraits { tool: true, ..PLAIN },
            WindowTraits {
                no_activate: true,
                ..PLAIN
            },
        ] {
            assert!(!hidden.in_dock(), "{hidden:?}");
        }
    }

    #[test]
    fn a_window_can_ask_for_its_place() {
        let asks = WindowTraits {
            owned: true,
            app_window: true,
            ..PLAIN
        };
        assert!(asks.in_dock());
        assert!(
            !WindowTraits {
                cloaked: true,
                ..asks
            }
            .in_dock()
        );
        assert!(
            !WindowTraits {
                visible: false,
                ..asks
            }
            .in_dock()
        );
    }

    #[test]
    fn tells_what_changed() {
        let (a, b) = (window(1, "a.exe"), window(2, "b.exe"));
        let mut list = WindowList::default();
        assert_eq!(
            list.update(snapshot(&[a.clone(), b.clone()], Some(1))),
            [
                WindowChange::Opened(a.clone()),
                WindowChange::Opened(b.clone()),
                WindowChange::Activated(Some(WindowId(1))),
            ]
        );
        assert_eq!(list.update(snapshot(&[a.clone(), b.clone()], Some(1))), []);

        let renamed = Window {
            title: "other".into(),
            ..a
        };
        assert_eq!(
            list.update(snapshot(std::slice::from_ref(&renamed), None)),
            [
                WindowChange::Closed(WindowId(2)),
                WindowChange::Changed(renamed),
                WindowChange::Activated(None),
            ]
        );
    }

    #[test]
    fn keeps_the_order_of_opening() {
        let (a, b, c) = (window(1, "a.exe"), window(2, "b.exe"), window(3, "c.exe"));
        let mut list = WindowList::default();
        list.update(snapshot(&[a.clone(), b.clone()], None));
        // Windows lists the front window first.
        list.update(snapshot(&[c, b, a], None));
        assert_eq!(
            list.windows().iter().map(|w| w.id.0).collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }

    #[test]
    fn a_reused_number_is_a_new_window() {
        let old = window(1, "a.exe");
        let new = Window {
            process: 99,
            ..window(1, "b.exe")
        };
        let mut list = WindowList::default();
        list.update(snapshot(&[old], None));
        assert_eq!(
            list.update(snapshot(std::slice::from_ref(&new), None)),
            [WindowChange::Closed(WindowId(1)), WindowChange::Opened(new)]
        );
    }

    #[test]
    fn groups_by_app() {
        let store = |id| Window {
            app_id: Some("Store.App!Main".into()),
            ..window(id, "host.exe")
        };
        let mut list = WindowList::default();
        list.update(snapshot(
            &[
                window(1, r"C:\A.exe"),
                store(2),
                window(3, r"c:\a.EXE"),
                store(4),
                window(5, "host.exe"),
            ],
            None,
        ));
        let groups: Vec<Vec<isize>> = list
            .by_app()
            .iter()
            .map(|(_, w)| w.iter().map(|w| w.id.0).collect())
            .collect();
        assert_eq!(groups, [vec![1, 3], vec![2, 4], vec![5]]);
    }
}
