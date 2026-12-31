# NOIR

A full desktop shell for Windows 10, in one small Rust program. It replaces what Windows draws instead of painting over it.

| Windows 10 | NOIR |
| --- | --- |
| Taskbar | Top status bar and floating dock |
| Start menu, search | Launcher: tap **Win** and type |
| File Explorer | NOIR Files: tabs, search, details pane |
| Alt+Tab, volume pop-up | NOIR's own |
| Light title bars | Dark, in every app that uses the standard ones |
| Desktop icons | Hidden (they are in NOIR Files → Desktop) |

The Windows taskbar does **not** come back when the mouse touches the edge. It is not auto-hidden: it is hidden and
its clickable area is emptied, so there is nothing left to hover.

## Install

You need Windows 10 version 1903 or later, 64-bit. Run `noir.exe`. To start it at sign-in, open NOIR Suite (the gear)
and turn on **Start with Windows**.

To build it yourself, install [Rust](https://rustup.rs), then:

```
cargo build --release
```

The program is `target\release\noir.exe`.

## Going back

Open NOIR Suite and choose **Exit NOIR and restore Windows**. If NOIR crashes or is killed, a small guard process
restores the taskbar, desktop icons and theme by itself. If both were killed, run `noir.exe restore`.

## Shortcuts

| Keys | Action |
| --- | --- |
| Win, Win+S, Win+Q, Win+X, Ctrl+Esc | Launcher |
| Win+E | NOIR Files |
| Win+1 … Win+9 | Dock item |
| Alt+Tab, Alt+Shift+Tab | Switch windows |

Other Windows shortcuts (Win+L, Win+R, Win+V, Win+Shift+S, …) are unchanged.
On the dock, middle-click opens a new window and right-click pins or closes. Scroll on the volume to change it.

## Still drawn by Windows

Notification pop-ups and their list (the bell), the Settings app, right-click menus, Task View, the lock screen, and the
insides of other apps. Explorer keeps running underneath because Store apps and notifications depend on it, so the old
taskbar can show for a moment at sign-in. While an app running as administrator has focus, Windows does not let NOIR see the
keyboard, so the Win key opens the old Start menu there. On several monitors the bar and dock are on the main one only.

## NOIR // LAUNCH

A separate, optional app drawer in C# (.NET 8, WPF). It works with or without the shell above: see [launch/](launch/).

## NOIR // SETTINGS

A dark replacement for the Windows Settings app, also in C#: see [settings/](settings/). Put `NoirSettings.exe` next to
`noir.exe` and the shell opens it instead of Windows' own.
