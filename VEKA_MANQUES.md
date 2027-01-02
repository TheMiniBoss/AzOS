# What Veka is missing for AzOS

Noted on December 29, 2026 on Veka 0.126.13 (commit `e70d460`), by reading the code. Nothing was tried on a Windows PC.
The examples are wishes, not an existing API. Tick an item once it is done in Veka.

## Blocking for the first version

### [ ] 1. A shell window
- **What is missing**: in `WindowDesc`, the level of the window (always in front, normal, at the very back), "does not take the focus on click" and "absent from the taskbar and Alt+Tab". Today, `veka-platform-windows` always makes an ordinary app window.
- **Why**: the bar and the Dock stay in front. A click on them must not take the keyboard away from the app in use. The desktop stays behind everything.
- **Example**: `WindowDesc::new("Dock").chrome(Chrome::transparent()).level(WindowLevel::TopMost).activates(false).in_task_switcher(false)`
- **Urgency**: blocking.

### [ ] 2. Place, show and hide a window from code
- **What is missing**: a public action to move, resize, hide and show again a window that is already open. `PlatformWindow::set_frame` exists, but an app has no access to it (`WindowAction` only offers minimize, maximize, close, fullscreen and activate). The position is also absent from `VekaWindowDesc` in C.
- **Why**: follow a change of resolution, hide the Dock automatically, reopen the launcher without making its window again.
- **Example**: `set_window_frame("dock", Rect::new(x, y, w, h)); hide_window("launcher"); show_window("launcher");`
- **Urgency**: blocking.

### [ ] 18. `run_on_main_thread` stops for good after a dialog or a moved window, on Windows
- **What is missing**: the waker of `veka-platform-windows` uses `PostThreadMessageW`. Windows drops such a message when a
  modal loop runs: a file dialog, a window that is moved or resized, a menu. `run_on_main_thread` only wakes the main thread
  for the first work of its queue, so once that message is lost the queue never empties and nobody wakes it again, until
  something else happens to. Read in the code of 0.127.10 (`win.rs`, `main_thread.rs`), and seen twice on the machine of the CI
  after the "Save As" dialog of Notes: the clock of the bar stood still and what was typed afterwards was not kept.
- **Why**: everything that AzOS reads on another thread comes back this way: the clock, the sound, the windows of the Dock, the
  files. One lost message freezes all of it until a restart.
- **Example**: post the wake to a hidden window (`PostMessageW` to a message-only window whose procedure pushes
  `PlatformEvent::Wake`), which modal loops do deliver. The messages of `notify.rs` and `access.rs` have the same flaw.
- **Urgency**: blocking, the most urgent of this list. AzOS can only keep what it does not need that queue for (Notes now keeps
  each change at once).

## Blocking for a later step

### [ ] 3. Screens
- **What is missing**: the list of screens (frame, free area, scale, main screen), an event when it changes, and a window position relative to a screen. Positions are in points from the main screen, which is ambiguous when screens do not have the same scale.
- **Why**: one bar and one wallpaper per screen.
- **Example**: `for s in screens() { … WindowDesc::new("Bar").screen(s.id).position(Point::ZERO) }` and `.on_screens_change(|screens| …)`
- **Urgency**: blocking for several screens, not for a single one.

### [ ] 4. Show a live image from Windows
- **What is missing**: in `App`, an image tied to a Direct3D texture that changes at each frame. This only exists in host mode (`Host::add_texture`, `veka_texture_from_native`). With `App`, RGBA pixels have to be copied.
- **Why**: window previews in the Dock, Alt+Tab and the overview.
- **Example**: `let preview = LiveImage::from_d3d11_shared(handle, w, h); Image(preview.image()); preview.changed();`
- **Urgency**: blocking for the window overview.

### [ ] 5. The native handle of a window
- **What is missing**: getting the `HWND` of a window opened by `App`.
- **Why**: AzOS must leave its own windows out of its captures and tie them to the system functions that ask for an `HWND`.
- **Example**: `window_handle("dock") -> Option<RawWindowHandle>`
- **Urgency**: blocking for previews and desktop glass.

## Not blocking

### [ ] 6. Glass that sees the desktop
- **What is missing**: a material (glass, Abstract Waves) that bends what is behind the window. The documentation of `SystemBackdrop` says so: a Veka glass only reads what Veka draws. Acrylic and Mica exist, but without the waves.
- **Why**: your style on the Dock and the bar, over the wallpaper and the other apps.
- **Example**: `Dock().material(.abstractWaves(source: .behindWindow))`, built on items 4 and 5.
- **Urgency**: not blocking (Acrylic in the meantime).

### [ ] 7. Menus that leave the window
- **What is missing**: `Menu`, `context_menu` and `popover` stay inside their window (0.126.11 scrolls them when space runs out).
- **Why**: a bar a few dozen points high opens much taller menus.
- **Example**: `.context_menu(items).menu_placement(MenuPlacement::OwnWindow)`
- **Urgency**: not blocking (a taller transparent window works: Veka already lets clicks through its empty parts).

### [ ] 8. Change a state from another thread, in Rust
- **What is missing**: `Refresher` only evaluates `.vk` views again. A view written in Rust has no equivalent.
- **Why**: open windows, sound, network and battery change outside the interface thread.
- **Example**: `let send = state.sender(); std::thread::spawn(move || send.set(value));`
- **Urgency**: not blocking if the AzOS interface is in `.vk`.

### [ ] 9. Drag and drop: move, not only copy
- **What is missing**: the "move" or "link" effect with other apps: a drop received or sent can only be "copy".
- **Why**: the desktop and the file manager.
- **Example**: `.on_drop_with(|items, point| DropEffect::Move)`
- **Urgency**: not blocking before the file manager.

### [ ] 10. Fullscreen on Windows
- **What is missing**: `WindowAction::ToggleFullscreen` does nothing on Windows (marked "not yet" in the code).
- **Why**: fullscreen launcher, viewer, lock screen.
- **Example**: `WindowAction::ToggleFullscreen.perform()`
- **Urgency**: not blocking (item 2 is enough to cover the screen).

### [ ] 11. A `Canvas` in a button
- **What is missing**: a `Canvas` inside a `Button` takes the click, and the button does nothing. Text, images and symbols let it through. Seen before 0.127.9, which fixes it.
- **Why**: a button whose picture is drawn, such as the mark of AzOS in the Dock.
- **Example**: `ButtonWith(Canvas(|cx, size| …).frame(44, 44), action)` runs `action`.
- **Urgency**: not blocking (`.allows_hit_testing(false)` on the canvas).

### [ ] 12. Open a window for a value
- **What is missing**: `window_group` declares one window under one fixed name. The same window cannot open several times, each with its own value, as SwiftUI's `WindowGroup(for:)` and `openWindow(value:)` do. Seen in 0.127.9.
- **Why**: one bar and one Dock on each screen, without knowing at launch how many screens there will be. AzOS declares them for 8 screens; the ones after that stay without a bar.
- **Example**: `.window_group_for("bar", desc, |screen: &String| bar(screen))`, then `open_window_for("bar", &screen.id)`
- **Urgency**: not blocking (only from a ninth screen).

### [ ] 13. A window smaller than a title bar on Windows
- **What is missing**: a window without a title bar is never less than 39 pixels high (and 136 wide, by the same rule, not measured), whatever `.size`, `.min_size` and `set_window_frame` ask: Windows keeps this size for the style `WS_OVERLAPPEDWINDOW`, that Veka gives to all its windows. A `WS_POPUP` has no such limit. Seen in 0.127.10: a bar of 32 points is 39 pixels high on a screen at 100%.
- **Why**: the bar of AzOS covered the top of the maximized windows, and so would its buttons on the other apps.
- **Example**: `Window::new("bar").chrome(Chrome::transparent()).size(Size::new(46.0, 30.0))` makes a window of 46 by 30 pixels at 100%.
- **Urgency**: not blocking (the content takes its own size in the corner, and the rest of the window is clear).

### [ ] 14. A double click and a drag on a row of a `List` or a `Table`
- **What is missing**: a row whose content has `.draggable`, a tap gesture or a `.content_shape` no longer takes its
  click, so it is never chosen; and a gesture around the list does not see the clicks that its rows take.
- **Why**: the Files app, where a double click opens a file and a row is dragged to a folder. Its list view does without
  for now: it opens with Enter or the menu. The view as pictures has both.
- **Example**: `Table(files, key, columns).selection(chosen).on_primary_action(|keys| open(keys)).row_draggable(|keys| Payload::files(…))`
- **Urgency**: blocking for the list view of the Files app.

### [ ] 15. Turn an image
- **What is missing**: `.rotation_effect` on an `Image` does not turn its pixels: the picture stays upright, stretched into
  the box around the turned view. The painter keeps only that box for `DrawCommand::Image`. Seen in 0.127.10.
- **Why**: a "Turn" button in the Photos app, for a picture that was saved on its side.
- **Example**: `Image(picture).resizable().frame(w, h).rotation_effect(90.0)`
- **Urgency**: blocking for that button only, which AzOS does not have for now.

### [ ] 16. Show what the app selects in a text
- **What is missing**: when the app sets `.text_selection` of a `TextEditor`, the text does not scroll to it, unless the
  field takes the focus at that moment. And what is selected is not drawn while another field has the focus. Seen in
  0.127.10.
- **Why**: looking for words in the Notes app. The keyboard stays in the search field, and each Enter must show the next
  place in the text. With the focus given to the text instead, the second Enter writes a line over the words found.
- **Example**: `TextEditor(text).text_selection(found)` scrolls to `found` when the app changes it, and draws it in gray
  without the focus.
- **Urgency**: blocking for Find and Replace in Notes, which AzOS does not have for now.

### [ ] 17. Choose a folder
- **What is missing**: `.file_importer` only opens files. `choose_folder_dialog` exists in `veka-platform-windows`, and no view
  can ask for it. Seen in 0.127.10.
- **Why**: songs or pictures kept elsewhere than in the Music and Pictures folders, for the Music and Photos apps.
- **Example**: `.file_importer(shown, vec![ContentType::folder()], false, |folders| …)`, as SwiftUI does with `.folder`.
- **Urgency**: not blocking (a file opened from Files brings the others of its folder).
