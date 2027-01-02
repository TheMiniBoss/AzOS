# The Windows foundation of AzOS

Status: approved on December 29, 2026. The five steps are built, and `azos-probe` works on a real PC.

## Goal

Give the future interface all it needs to know about Windows: open windows, apps, sound, network, battery, shortcuts.
The foundation draws nothing and does not depend on Veka, so it moves forward while the blocking gaps are filled in Veka.

## What it does

| Part | What it gives | Windows functions |
|---|---|---|
| Windows | the live list and the active one; activate, minimize, close | `EnumWindows`, `SetWinEventHook`, DWM |
| Apps | the installed apps (Store included) and their icons; start them | Applications folder of the shell, `IShellItemImageFactory` |
| Sound | volume, mute, live changes | `IAudioEndpointVolume` |
| Network and battery | connected or not, level, charging | `GetNetworkConnectivityHint`, `GetSystemPowerStatus` |
| Shortcuts | shortcuts that work everywhere | `RegisterHotKey` |
| Rescue | a separate program that starts AzOS, watches it, and gives the Windows desktop back if it does not start, crashes or freezes | process watching |

## What it does not do

- It does not replace Explorer. AzOS hides the taskbar only under the rescue program, which shows it again.
- It writes in the registry only what the user changes in the Settings app.
- It writes files only in its own folder: `update` holds the next version, then the last one.
- No DLL in other apps, no administrator rights.
- Not yet the AzOS window buttons in other apps (Chrome and Discord included). They are planned later, as an experimental
  option: `azos-windows` already gives the state of each window.
- Not yet the Windows key alone, the notification icons or the window previews.

## Planned next: open AzOS before the Windows desktop

At sign-in, AzOS must appear first, without the Windows desktop showing. This is an option in the settings, off by
default, that comes once version 1 is stable. Nothing is written in Windows during the foundation.

1. The option registers `azos-rescue` as the shell of the session, for this user only:
   `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon`, value `Shell`. The old value is kept.
2. `azos-rescue` starts AzOS and waits for its "ready" signal.
3. Once AzOS is on screen, Explorer starts hidden, then come the startup apps.
4. Without a "ready" signal, or after repeated crashes, `azos-rescue` puts the old value back and opens the Windows desktop.
5. Turning the option off or uninstalling AzOS also puts the old value back.

Last resort, if the screen stays black: Ctrl+Alt+Delete, Task Manager, run `explorer.exe`.

To check on a real PC, first with a test Windows account: the Home edition (Microsoft's official policy for changing the
shell only names Pro, Enterprise, Education and IoT), that the Windows desktop does not flash when Explorer starts hidden,
and that the startup apps start only once.

What it means for the foundation: `azos-rescue` is designed from step 4 on to start AzOS, not only to watch it.

## Approaches

1. **A library in the same program as the interface, with the rescue apart (chosen).** Simple and fast: changes come from
   a background thread. If the interface crashes, the foundation goes down with it, hence the separate rescue.
2. **A separate service that talks to the interface.** It survives a crash of the interface, but it needs a protocol
   between the two, and every click makes a round trip. Too heavy to start with.

## Layout

- `crates/azos-core`: the types and the rules (which window goes in the Dock, how to group by app). No call to Windows, so
  it can be tested anywhere.
- `crates/azos-windows`: the calls to Windows, by subject.
- `crates/azos-rescue`: the rescue program.
- `crates/azos-probe`: a command that shows the live state in a terminal, to check the foundation without an interface.
- `crates/azos`: the interface. It is written in Rust: since 0.127.4, another thread can change what Veka's views read
  (`Shared::remote`), so the data needs no detour through `.vk`.

## Order

1. Project, automatic tests on Windows, `azos-probe`.
2. Windows.
3. Apps and icons.
4. Rescue.
5. Sound, network, battery, shortcuts.

## Verification

- The rules of `azos-core` have their tests. GitHub Actions builds and tests on Windows at each change.
- Some things only show on a real PC: `azos-probe` is to be run on one after each step.
- The foundation is a success if `azos-probe` shows live the same windows as the taskbar, and if the rescue gives the
  desktop back when the program it watches is killed.
