//! The installed apps and their icons.

use crate::windows::Window;

/// The Settings of Windows.
const WINDOWS_SETTINGS: &str =
    "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
const WINDOWS_CALCULATOR: &str = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
const WINDOWS_CLOCK: &str = "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App";
const WINDOWS_PAINT: &str = "Microsoft.Paint_8wekyb3d8bbwe!App";
const WINDOWS_TERMINAL: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
const WINDOWS_PHOTOS: &str = "Microsoft.Windows.Photos_8wekyb3d8bbwe!App";
/// The File Explorer of Windows.
const EXPLORER: &str = "Microsoft.Windows.Explorer";
/// Those of AzOS, which have no line in the Start menu of Windows.
pub const SETTINGS: &str = "AzOS.Settings";
pub const FILES: &str = "AzOS.Files";
pub const TASKS: &str = "AzOS.Tasks";
pub const NOTES: &str = "AzOS.Notes";
pub const MUSIC: &str = "AzOS.Music";
pub const TERMINAL: &str = "AzOS.Terminal";
pub const VIDEOS: &str = "AzOS.Videos";
pub const PAINT: &str = "AzOS.Paint";
pub const CALCULATOR: &str = "AzOS.Calculator";
pub const CLOCK: &str = "AzOS.Clock";
pub const SCREENSHOT: &str = "AzOS.Screenshot";
pub const PHOTOS: &str = "AzOS.Photos";

/// An app of the Start menu: a desktop program or a Store app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// What Windows calls it (`AppUserModelID`): it starts the app and gives its icon.
    pub id: String,
    pub name: String,
    /// The path of its program; Store apps have none.
    pub program: Option<String>,
}

/// The apps to show, by name. The Start menu also holds links to web pages: they are not apps.
pub fn tidy(mut apps: Vec<App>) -> Vec<App> {
    apps.retain(|app| {
        let id = app.id.to_lowercase();
        !app.name.trim().is_empty() && !id.starts_with("http://") && !id.starts_with("https://")
    });
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// Adds the apps of AzOS, which are windows of `program`, and calls those of Windows that they replace by their full
/// name.
pub fn with_ours(mut apps: Vec<App>, program: Option<String>) -> Vec<App> {
    const OURS: [(&str, &str); 12] = [
        (SETTINGS, "Settings"),
        (FILES, "Files"),
        (TASKS, "Tasks"),
        (PHOTOS, "Photos"),
        (MUSIC, "Music"),
        (VIDEOS, "Videos"),
        (PAINT, "Paint"),
        (TERMINAL, "Terminal"),
        (NOTES, "Notes"),
        (CALCULATOR, "Calculator"),
        (SCREENSHOT, "Screenshot"),
        (CLOCK, "Clock"),
    ];
    for app in &mut apps {
        let replaced = [
            WINDOWS_SETTINGS,
            WINDOWS_PHOTOS,
            WINDOWS_PAINT,
            WINDOWS_TERMINAL,
            WINDOWS_CALCULATOR,
            WINDOWS_CLOCK,
        ]
        .contains(&app.id.as_str());
        if replaced && !app.name.contains("Windows") {
            app.name = format!("Windows {}", app.name);
        }
    }
    apps.extend(OURS.map(|(id, name)| App {
        id: id.into(),
        name: name.into(),
        program: program.clone(),
    }));
    tidy(apps)
}

/// The app a window belongs to: by its identity, or else by its program.
pub fn app_of<'a>(apps: &'a [App], window: &Window) -> Option<&'a App> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let by_id = window
        .app_id
        .as_deref()
        .and_then(|id| apps.iter().find(|app| same(&app.id, id)));
    by_id.or_else(|| {
        let program = window.program.as_deref()?;
        // Each folder of the Start menu opens with it too.
        if program.to_lowercase().ends_with(r"\explorer.exe") {
            return apps.iter().find(|app| app.id == EXPLORER);
        }
        apps.iter()
            .find(|app| app.program.as_deref().is_some_and(|p| same(p, program)))
    })
}

/// The apps whose name holds what is typed, whatever the capitals and accents: first those that start with it,
/// then those with a word that does.
pub fn search<'a>(apps: &'a [App], typed: &str) -> Vec<&'a App> {
    let typed = plain(typed.trim());
    let rank = |app: &App| {
        let name = plain(&app.name);
        if name.starts_with(&typed) {
            Some(0)
        } else if name
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(&typed))
        {
            Some(1)
        } else {
            name.contains(&typed).then_some(2)
        }
    };
    let mut found: Vec<(i32, &App)> = apps.iter().filter_map(|a| Some((rank(a)?, a))).collect();
    // A stable sort: by name within a rank.
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, app)| app).collect()
}

fn plain(text: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        c => c,
    };
    text.to_lowercase().chars().map(letter).collect()
}

/// A picture: RGBA, 8 bits, alpha not premultiplied, rows from the top. What Veka's `Image::from_rgba` takes.
#[derive(Clone, PartialEq, Eq)]
pub struct Icon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Icon({}×{})", self.width, self.height)
    }
}

impl Icon {
    /// From the pixels of a Windows bitmap: BGRA, premultiplied by alpha.
    pub fn from_premultiplied_bgra(width: u32, height: u32, mut pixels: Vec<u8>) -> Icon {
        // Old icons leave the alpha empty: they are opaque, not invisible.
        let opaque = pixels.chunks_exact(4).all(|p| p[3] == 0);
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            match p[3] {
                _ if opaque => p[3] = 255,
                0 => p[..3].fill(0),
                alpha => {
                    for c in &mut p[..3] {
                        let straight = (u32::from(*c) * 255 + u32::from(alpha) / 2) / u32::from(alpha);
                        *c = straight.min(255) as u8;
                    }
                }
            }
        }
        Icon {
            width,
            height,
            rgba: pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::WindowId;

    fn app(id: &str, name: &str, program: Option<&str>) -> App {
        App {
            id: id.into(),
            name: name.into(),
            program: program.map(Into::into),
        }
    }

    fn window(app_id: Option<&str>, program: Option<&str>) -> Window {
        Window {
            id: WindowId(1),
            title: "window".into(),
            process: 1,
            program: program.map(Into::into),
            app_id: app_id.map(Into::into),
            minimized: false,
        }
    }

    #[test]
    fn sorts_apps_and_leaves_web_links_out() {
        let apps = tidy(vec![
            app("b", "veka", None),
            app("https://example.com/help", "Help", None),
            app("a", "Chrome", None),
            app("a", "Chrome", None),
            app("c", " ", None),
        ]);
        assert_eq!(
            apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["Chrome", "veka"]
        );
    }

    #[test]
    fn puts_its_own_settings_first() {
        let apps = with_ours(
            vec![
                app(WINDOWS_SETTINGS, "Settings", None),
                app(WINDOWS_PHOTOS, "Photos", None),
            ],
            Some("azos.exe".into()),
        );
        let found: Vec<_> = search(&apps, "settings")
            .iter()
            .map(|a| a.name.as_str())
            .collect();
        assert_eq!(found, ["Settings", "Windows Settings"]);
        assert!(apps.iter().any(|a| a.name == "Windows Photos"));
        let files = app_of(&apps, &window(Some(FILES), Some("AzOS.exe")));
        assert_eq!(files.map(|a| a.id.as_str()), Some(FILES));
    }

    #[test]
    fn searches_by_the_start_of_words_first() {
        let apps = tidy(
            ["Codec", "Éditeur", "Visual Studio Code", "Xcode", "Paint"]
                .map(|n| app(n, n, None))
                .into(),
        );
        let found = |typed| {
            search(&apps, typed)
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(found("code"), ["Codec", "Visual Studio Code", "Xcode"]);
        assert_eq!(found(" edi"), ["Éditeur"]);
        assert_eq!(found("").len(), 5);
    }

    #[test]
    fn finds_the_app_of_a_window() {
        let apps = [
            app("Chrome", "Google Chrome", Some(r"C:\Chrome\chrome.exe")),
            app("Store!App", "Calculator", None),
            app("C:\\Kit", "A folder", Some(r"C:\Windows\explorer.exe")),
            app(EXPLORER, "File Explorer", None),
        ];
        let name = |w: Window| app_of(&apps, &w).map(|a| a.name.as_str());
        assert_eq!(
            name(window(Some("store!app"), Some(r"C:\host.exe"))),
            Some("Calculator")
        );
        assert_eq!(
            name(window(None, Some(r"c:\chrome\CHROME.exe"))),
            Some("Google Chrome")
        );
        // A profile of Chrome gives an identity of its own.
        assert_eq!(
            name(window(Some("Chrome.Profile1"), Some(r"C:\Chrome\chrome.exe"))),
            Some("Google Chrome")
        );
        assert_eq!(
            name(window(None, Some(r"C:\Windows\explorer.exe"))),
            Some("File Explorer")
        );
        assert_eq!(name(window(None, Some(r"C:\other.exe"))), None);
        assert_eq!(name(window(None, None)), None);
    }

    #[test]
    fn converts_the_pixels_of_windows() {
        // Half transparent red, then nothing.
        let icon = Icon::from_premultiplied_bgra(2, 1, vec![0, 0, 128, 128, 9, 9, 9, 0]);
        assert_eq!(icon.rgba, [255, 0, 0, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn an_icon_without_alpha_is_opaque() {
        let icon = Icon::from_premultiplied_bgra(1, 1, vec![1, 2, 3, 0]);
        assert_eq!(icon.rgba, [3, 2, 1, 255]);
    }
}
