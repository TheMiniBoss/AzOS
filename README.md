# AzOS

A desktop for Windows 11, drawn with [Veka](https://github.com/TheMiniBoss/Veka). Windows keeps the kernel, the drivers
and the apps; AzOS replaces what you see.

Status: a first bar and Dock, with a start panel and quick settings, over the foundation, whose plan is in [`docs/FOUNDATION.md`](docs/FOUNDATION.md).

## Rules

- Veka is used as it is. We do not change it from here, copy it or work around its gaps: we list them in
  [`VEKA_MANQUES.md`](VEKA_MANQUES.md).
- Everything in this repository is in English: code, documents, commands and interface.

## Try AzOS

Each CI run comes with the programs (GitHub, **Actions** tab, `azos` artifact). Start `azos-rescue azos.exe`, which watches
over AzOS, or `azos.exe` alone. The Windows key or Ctrl+Alt+Space opens the start
panel. Win+E, Win+L and the others keep their role, and the power menu gives the key back to Windows. **Quit AzOS** is in its power menu.

It joins two ways of working. From one, a thin bar at the top with the app in use and a floating Dock whose icons grow
under the pointer. From the other, a start panel over the Dock that searches as you type, apps to pin with a right
click, a mark under the open ones, previews of their windows, and quick settings in the corner. All of it lies on the
matter of Veka's popovers, which bends what is behind: the wallpaper under the bar and the Dock, and the screen as it
was when a panel opens. That picture stays in memory until the next one. When another program draws the wallpaper, such as Wallpaper Engine,
Veka captures it live under the bar and the Dock. Windows then leaves both out of the screenshots and of a shared
screen.

The quick settings also hold the style. **Waves** is the one above. **Glass** has clear glass, the mark of AzOS in the bar
and icons that grow as the pointer goes over them. **Strip** has a single strip at the bottom, with the icons in the
middle and the clock in its corner.

Each screen has its own bar and Dock, up to eight, which come and go with it. A panel opens on the screen of the click, or
of the pointer for the Windows key.

Under `azos-rescue`, AzOS takes the place of the Windows taskbar. It comes back when AzOS quits or crashes, and the power
menu shows it at any time, for the icons of the apps in the background. If it ever stays hidden, run `azos-rescue` alone.
Started without `azos-rescue`, AzOS leaves the taskbar where it is. By itself it changes no setting of Windows: only its Settings
app does, when you ask. Its whole look is in [`crates/azos/src/theme.rs`](crates/azos/src/theme.rs).

## A Dock that hides

With **Hide the Dock**, in the Desktop page of Settings, the Dock leaves its place to the windows. It comes back over them when
the pointer stays at the bottom edge of the screen, and when a panel opens there. Off at first.

## All the windows

**Ctrl+Alt+W**, or the stack of sheets in the bar, shows all the open windows at once, live, over the wallpaper. A click
goes to one, its cross closes it, and the arrows with Enter do it from the keyboard. Esc, or a click between them, goes back. A
minimized window shows its icon only. Win+Tab still opens the view of Windows, with its virtual desktops.

## Calendar

A click on the clock opens the month, with the time and the day. The arrows, on screen or on the keyboard, go through the
others. The state of the computer, next to it, opens the quick settings.

Under it are the notifications that Windows keeps, and a dot next to the clock says that some came since. A click goes to
the app, the cross removes one, and **Clear all** the others. Windows gives them only once you allow it: **Allow** opens the
right page of its Settings. They stay on the computer.

## What plays

When an app plays music or a video, the quick settings show its title and its cover, with previous, pause and next: the
ones that the app takes. It is what Windows itself knows of it, from a browser as from a player.

## Settings

**Settings**, in the quick settings, the start panel and the Dock, takes the place of those of Windows. It holds the style
and the options of AzOS, and changes in Windows: the light or dark theme, the wallpaper, the sound devices, the
resolution and the refresh rate, the mouse and the keyboard, when the screen and the computer sleep, the apps that open
at sign-in, and the programs to uninstall. A display mode goes back by itself after 15 seconds without an answer.

Nothing in it asks for an administrator. What it does not change yet, such as Wi-Fi, Bluetooth, the accounts or Windows
Update, opens the right page of the Settings of Windows, which stay in the start panel as **Windows Settings**.

## Files

**Files**, in the start panel and the Dock, takes the place of the Explorer of Windows. It shows your folders and drives as
pictures or as a list, searches in a folder, and opens, renames, copies, moves and recycles, with the mouse or the usual
keys. Windows does the work itself: its progress, its questions about files with the same name and its request for an
administrator are the ones you know, and the recycle bin gives everything back. Copy and paste work both ways with the other apps.

In the list, a file opens with Enter or its menu: a double click and a drag wait for Veka. The Explorer of Windows stays in
the start panel, and Win+E still opens it.

## Tasks

**Tasks**, in the start panel, takes the place of the Task Manager of Windows. It shows what the processor, the memory and the
network do, and what each program takes, all its processes together. Delete or **End** ends the chosen one, after a
question. What Windows needs to run is never ended, and what belongs to an administrator stays too. Ctrl+Shift+Esc
still opens the Task Manager.

## Photos

**Photos**, in the start panel, shows the pictures of the Pictures folder. A picture opened in Files opens there too, with
the others of its folder. The wheel, a pinch or a double click zooms where the pointer is, a drag moves the picture, the
arrow keys go to the next one, Delete sends it to the recycle bin and Escape goes back to all of them. It reads what Windows
can read, and the other programs stay in "Open with…". A GIF shows its first image only. Turning a picture waits for Veka.

## Paint

**Paint**, in the start panel, has a brush, an eraser, lines, rectangles, ellipses, a fill and a color picker. Photos opens a
picture there with "Draw on it". Save writes a PNG, and never writes over a picture of another format. Ctrl+Z, Y, N, O, S and C do
what they do everywhere, and Undo also brings back what was there before a new or an opened picture. The drawing comes back as it
was after a restart. Choosing a part, writing text and zooming are not there yet.

## Terminal

**Terminal**, in the start panel, runs PowerShell and the Command Prompt, each in its tab. Ctrl+Shift+T opens a tab, Ctrl+Shift+W
closes it, Ctrl+Tab goes to the next one, and Ctrl with +, - and 0 changes the size of the letters. Ctrl+C copies when something is
selected and stops the program otherwise, Ctrl+V pastes, and a right click does one or the other. A double click takes a word, a
triple click a line. Shift with Page Up and Page Down, or the wheel, goes back up to 10,000 lines. Closing the window ends what
runs in it. The mouse inside programs, and being the terminal that Windows opens by itself, are not there yet.

## Music

**Music**, in the start panel, plays the songs of the Music folder, by song or by album, with what their files say of them and
their covers. A song opened in Files plays there too, then those after it in its folder. A click plays, a right click puts a
song next, Space pauses, and Ctrl with the left and right arrows changes the song. It goes on with its window closed: the
panel of the bar and the keys of the keyboard drive it, like any other app that plays. It reads what Windows can read.

## Videos

**Videos**, in the start panel, shows those of the Videos folder, and Files opens the others there. A video starts again where it
was left. A click or Space pauses, a double click or F fills the screen, the left and right arrows skip ten seconds, the wheel and
the up and down arrows set the volume, Ctrl with the left and right arrows changes the video, and Escape goes back. The buttons
go when the pointer stays still. It reads what Windows can read, straight on the graphics card. Subtitles and the choice of a
sound track are not there yet, and the pointer stays over the video.

## Notes

**Notes**, in the start panel, writes plain texts, each in its tab. Files opens its texts there (`.txt`, `.log`, `.md`, `.ini`,
`.nfo`) up to 1 MB, and so does a file dropped on the window. A file keeps its encoding and its line ends, and Notes asks before
it writes over what another program changed. Nothing has to be saved before leaving: the tabs come back as they were, even
after a power cut. Ctrl+N, O, S, Shift+S and W do what they do everywhere, Ctrl+Tab goes to the next tab, and Ctrl with +, -
and 0 changes the size of the letters. Find and Replace wait for Veka.

## Calculator

**Calculator**, in the start panel, reads a calculation as it is written, such as `2(3+4)×10%`, with the keyboard or its keys,
and shows the result as it goes. Fractions stay exact: 0.1 + 0.2 - 0.3 is 0. A point or a comma makes the decimals, `50+10%` is
55, and a click on a calculation above takes its result.

## Screenshot

PrintScreen, or **Screenshot** in the start panel, stops the screen that the pointer is on: a drag takes a part of it, a click
takes a window, Enter takes the whole screen and Esc leaves. The picture goes to the clipboard and to `Pictures\Screenshots`,
and it shows for a moment in the corner, where a click opens it in Photos. PrintScreen no longer opens the Snipping
Tool of Windows while AzOS runs. Over an app run as administrator, Ctrl+PrintScreen does the same.

## Clock

**Clock**, in the start panel, has alarms, on the days that you choose or once, a timer, and a stopwatch with its laps. They go
on with its window closed, and when AzOS starts again. What rings shows under the bar, with the alarm sound of Windows: an alarm
can ring again in 10 minutes. Nothing rings while the computer sleeps, but an alarm still does up to 10 minutes late.

## Buttons of the windows (beta)

The power menu can put the buttons of AzOS (minimize, maximize, close) over those of the other apps, browsers with their
own title bar included. It is off until you ask for it. AzOS enters no app and changes nothing in them: it asks each
window where its buttons are, as Windows does under the pointer, and keeps a small window of its own over them. Without
AzOS, the buttons of the app are there again.

Where Windows draws the title bar, they can also go **on the left, with the title centered**, from the same menu. AzOS
then draws the whole bar: a drag moves the window, a double click maximizes it and a right click opens its menu. Where
Windows does not let the window follow the pointer by itself, AzOS moves it, without the snap to the edges: Win and the
arrows still do it. A browser or another app with its own bar keeps the buttons on its right, where nothing else is.

Some apps do not say where their buttons are: these keep them, like the apps that run as administrator and the old ones
that Windows enlarges. Resting on Maximize does not open the layouts of Windows; Win+Z does. `azos-probe buttons` tells
what each open window answers.

## Updates

Under `azos-rescue`, AzOS looks for a new version when it starts, then every four hours, and downloads it in the
background. The quick settings then offer **Restart AzOS**; without a click, the new version takes its place the next
time AzOS starts. If it does not start or keeps crashing, `azos-rescue` puts the last version back, and AzOS waits for
the one after. The power menu of the start panel shows the version in use.

Each change merged in `main` is published in the [releases](https://github.com/TheMiniBoss/AzOS/releases), where AzOS
looks for them. The sums of `azos-update.txt` find a damaged download. They do not prove who made it: whoever can publish
there can update every AzOS.

Programs built here have no number and look for no update. To try one: `AZOS_BUILD=1 cargo build --release`, and
`AZOS_RELEASES=file:///C:/folder`, filled by [`.github/release.ps1`](.github/release.ps1).

## Without Windows

Without Windows, `cargo run -p azos` shows the views with sample data, through the
[test driver of Veka](https://github.com/TheMiniBoss/Veka/blob/main/Docs/TEST_DRIVER.md).

## Try the foundation

`azos-probe` shows in a terminal what the foundation sees of Windows: `azos-probe windows`, `azos-probe watch` to see the
changes live, `azos-probe apps`, `azos-probe status` (sound, network, battery), `azos-probe help` for the rest. Only
`volume` and `mute` change a setting of Windows.

To build it: `cargo run -p azos-probe -- system`.

`azos-rescue` starts a program, watches it, and gives the Windows desktop back if it fails. To try it without AzOS:
`azos-rescue patient.exe crash` (or `freeze`, `silent`, `quit`). It changes no setting of Windows.
