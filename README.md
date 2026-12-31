# NOIR

A new look for the whole of Windows 10, in one program: the desktop, the app drawer and the settings.

| Windows 10 | NOIR |
| --- | --- |
| Taskbar | Top status bar and floating dock |
| Start menu, search | App drawer: tap **Win** and type |
| Settings | NOIR Settings: **Win+I**, with a page for every setting |
| File Explorer | NOIR Files: tabs, search, details pane |
| Alt+Tab, volume pop-up | NOIR's own |
| Light title bars | Dark, in every app that uses the standard ones |
| Desktop icons | Hidden (they are in NOIR Files → Desktop) |

The Windows taskbar does **not** come back when the mouse touches the edge. It is not auto-hidden: it is hidden and
its clickable area is emptied, so there is nothing left to hover.

## Install

You need Windows 10 version 1903 or later, 64-bit. Download `NOIR.exe` from the latest
[build](https://github.com/liojayalx/noir/actions) (you need to be signed in to GitHub) and run it. There are two:

- **noir-standalone** needs nothing else.
- **noir** is much smaller and needs the [.NET Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/8.0), version 8 or later.

Keep it in a folder you can write to: the drawer's `apps.json` is created next to it. To start NOIR when you sign in, open
Settings → Personalization → NOIR and turn on **Start with Windows**.

If you used the earlier `noir.exe`, `NoirLaunch.exe` or `NoirSettings.exe`, exit them and delete them first. An `apps.json` in
the same folder is kept.

## Going back

Choose **Exit NOIR** in NOIR Suite (the gear), in the tray menu, or in the settings. If the desktop is killed, a
small guard process restores the taskbar, desktop icons and theme by itself. After a crash, or when the desktop has not
answered for about 20 seconds, the guard also starts it again, up to twice in two minutes. If both were killed, run
`%LocalAppData%\NOIR\noir-shell.exe restore`. Changes made in the settings are changes to Windows, and stay.

To remove NOIR, exit it, then delete `NOIR.exe`, `apps.json` and the folder `%LocalAppData%\NOIR`.

## Shortcuts

| Keys | Action |
| --- | --- |
| Win, Alt+Space, Win+S, Win+Q, Win+X, Ctrl+Esc | App drawer |
| Win+I | Settings |
| Win+E | NOIR Files |
| Win+1 … Win+9 | Dock item |
| Alt+Tab, Alt+Shift+Tab | Switch windows |

Other Windows shortcuts (Win+L, Win+R, Win+V, Win+Shift+S, …) are unchanged.
On the dock, middle-click opens a new window and right-click pins or closes. Scroll on the volume to change it.

## Still drawn by Windows

Notification pop-ups and their list (the bell), right-click menus, Task View, the lock screen, and the
insides of other apps. Explorer keeps running underneath because Store apps and notifications depend on it, so the old
taskbar can show for a moment at sign-in. While an app running as administrator has focus, Windows does not let NOIR see the
keyboard, so the Win key opens the old Start menu there. On several monitors the bar and dock are on the main one only.

## One part only

`NOIR.exe launcher` runs the drawer without the desktop, and `NOIR.exe settings` only the settings (`NOIR.exe settings sound`
opens a page). More about both is in [app/](app/).

## Build

Install [Rust](https://rustup.rs) and the [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0) or later, then:

```
cargo build --release
dotnet publish app -c Release -o out
```

The first line makes the desktop, the second packs it into `out\NOIR.exe`. For the version that needs no .NET runtime, add
`--self-contained -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true` to the second.

| Folder | What it is |
| --- | --- |
| `src/` | The desktop, in Rust: bar, dock, files, window switcher |
| `app/` | The program itself, in C#: starting everything, the drawer and the settings |
| `tests/` | Tests; the `.ps1` files drive the real program on Windows |

The `.ps1` tests take over the desktop, so run them in Windows Sandbox (Windows Pro): put `NOIR.exe` next to `tests` and open
`tests\sandbox.cmd`. It runs all of them in a clean copy of Windows and leaves NOIR open there to try by hand.
