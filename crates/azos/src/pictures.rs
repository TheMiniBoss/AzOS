//! What the files look like: read one at a time on a thread, and kept for the apps that show them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{OnceLock, mpsc};
use std::thread;

use azos_core::files::Entry;
use veka::prelude::*;
use veka::ui::run_on_main_thread;

use crate::desktop::image;
use crate::system;

type Kept = HashMap<String, ImageData>;

thread_local! {
    static KEPT: RefCell<Option<Shared<Kept>>> = const { RefCell::new(None) };
    /// Those already asked for.
    static ASKED: RefCell<HashSet<String>> = RefCell::default();
}

fn kept() -> Shared<Kept> {
    KEPT.with_borrow_mut(|k| k.get_or_insert_with(|| Shared::new(Kept::new())).clone())
}

/// What the picture of an entry is kept under: its path when it has its own, or else its kind.
fn key(entry: &Entry) -> String {
    if entry.has_own_picture() {
        entry.path.display().to_string()
    } else if entry.folder {
        "./".into()
    } else {
        format!(".{}", entry.extension().unwrap_or_default())
    }
}

/// Forgets those of the files themselves: they may be many, and they change. Those of the kinds serve everywhere.
pub fn forget() {
    ASKED.with_borrow_mut(|a| a.retain(|of| of.starts_with('.')));
    kept().update(|k| k.retain(|of, _| of.starts_with('.')));
}

/// Asks for it once. Only what is on screen comes here.
fn ask(of: &str, entry: &Entry) {
    static ASK: OnceLock<mpsc::Sender<(String, PathBuf)>> = OnceLock::new();
    if !ASKED.with_borrow_mut(|a| a.insert(of.into())) {
        return;
    }
    let ask = ASK.get_or_init(|| {
        let (ask, asked) = mpsc::channel::<(String, PathBuf)>();
        thread::spawn(move || {
            for (of, path) in asked {
                let Some(picture) = system::file_picture(&path) else {
                    continue;
                };
                run_on_main_thread(move || {
                    // The user may have left its folder.
                    if ASKED.with_borrow(|a| a.contains(&of))
                        && let Some(picture) = image(picture)
                    {
                        kept().update(|k| k.insert(of, picture));
                    }
                });
            }
        });
        ask
    });
    let _ = ask.send((of.into(), entry.path.clone()));
}

/// The picture of a file, or a symbol until it is there.
pub fn view(entry: &Entry, side: f32) -> Element {
    let of = key(entry);
    match kept().with(|k| k.get(&of).cloned()) {
        Some(picture) => Image(picture).resizable().scaled_to_fit().frame(side, side),
        None => {
            ask(&of, entry);
            SystemImage(if entry.folder { "folder" } else { "doc" })
                .font(Font::System {
                    size: side * 0.7,
                    weight: Weight::Regular,
                })
                .frame(side, side)
        }
    }
    .opacity(if entry.hidden { 0.5 } else { 1.0 })
    .accessibility_hidden(true)
}
