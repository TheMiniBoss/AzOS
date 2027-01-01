# AzOS

A desktop for Windows 11, drawn with [Veka](https://github.com/TheMiniBoss/Veka). Windows keeps the kernel, the drivers
and the apps; AzOS replaces what you see.

Status: a first bar, Dock and launcher over the foundation, whose plan is in [`docs/FOUNDATION.md`](docs/FOUNDATION.md).

## Rules

- Veka is used as it is. We do not change it from here, copy it or work around its gaps: we list them in
  [`VEKA_MANQUES.md`](VEKA_MANQUES.md).
- Everything in this repository is in English: code, documents, commands and interface.

## Try AzOS

Each CI run comes with the programs (GitHub, **Actions** tab, `azos` artifact). Start `azos-rescue azos.exe`, which watches
over AzOS, or `azos.exe` alone. Ctrl+Alt+Space opens the launcher, and **Quit AzOS** is in it.

AzOS opens beside the Windows taskbar and changes no setting: once it is closed, everything is as before. Its whole look
is in [`crates/azos/src/theme.rs`](crates/azos/src/theme.rs).

Without Windows, `cargo run -p azos` shows the views with sample data, through the
[test driver of Veka](https://github.com/TheMiniBoss/Veka/blob/main/Docs/TEST_DRIVER.md).

## Try the foundation

`azos-probe` shows in a terminal what the foundation sees of Windows: `azos-probe windows`, `azos-probe watch` to see the
changes live, `azos-probe apps`, `azos-probe status` (sound, network, battery), `azos-probe help` for the rest. Only
`volume` and `mute` change a setting of Windows.

To build it: `cargo run -p azos-probe -- system`.

`azos-rescue` starts a program, watches it, and gives the Windows desktop back if it fails. To try it without AzOS:
`azos-rescue patient.exe crash` (or `freeze`, `silent`, `quit`). It changes no setting of Windows.
