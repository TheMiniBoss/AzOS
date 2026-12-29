# AzOS

A desktop for Windows 11, drawn with [Veka](https://github.com/TheMiniBoss/Veka). Windows keeps the kernel, the drivers
and the apps; AzOS replaces what you see.

Status: the foundation is in place, the interface comes next. The plan is in [`docs/FOUNDATION.md`](docs/FOUNDATION.md).

## Rules

- Veka is used as it is. We do not change it from here, copy it or work around its gaps: we list them in
  [`VEKA_MANQUES.md`](VEKA_MANQUES.md).
- Everything in this repository is in English: code, documents, commands and interface.

## Try the foundation

`azos-probe` shows in a terminal what the foundation sees of Windows: `azos-probe windows`, `azos-probe watch` to see the
changes live, `azos-probe apps`, `azos-probe status` (sound, network, battery), `azos-probe help` for the rest. Only
`volume` and `mute` change a setting of Windows.

The program comes with each CI run (GitHub, **Actions** tab, `azos-foundation` artifact). To build it:
`cargo run -p azos-probe -- system`.

`azos-rescue` starts a program, watches it, and gives the Windows desktop back if it fails. To try it without AzOS:
`azos-rescue patient.exe crash` (or `freeze`, `silent`, `quit`). It changes no setting of Windows.
