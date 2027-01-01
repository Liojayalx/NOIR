# NOIR

A new look for the whole of Windows 10, in one program: the desktop, the app drawer and the settings.

| Windows 10 | NOIR |
| --- | --- |
| Taskbar | Top status bar and floating dock |
| Start menu, search | App drawer: tap **Win** and type to find apps, settings, files and commands, or ask for a sum, another unit or the time elsewhere |
| Settings | NOIR Settings: **Win+I**, with a page for every setting |
| File Explorer | NOIR Files: tabs, search, details pane |
| Alt+Tab, Task View | NOIR's own, with live pictures of the windows |
| Notifications, quick settings | Pop-ups, list and switches in NOIR's style |
| Calendar, volume mixer, clipboard history, emoji panel, snap layouts | NOIR's own |
| Themes | 24, each with its own colors and wallpaper |
| Light title bars | Dark, in every app that uses the standard ones |
| Desktop icons | Hidden (they are in NOIR Files → Desktop) |

The Windows taskbar does **not** come back when the mouse touches the edge. It is not auto-hidden: it is hidden and
its clickable area is emptied, so there is nothing left to hover.

## What it can do

**Bar.** Desktops 1, 2, 3 (click or scroll) · what is playing, with pause · clock, with a calendar behind it · tray icons, and a
button for those that do not fit · notifications · CPU and RAM · keyboard layout, if you use more than one · network, volume
and battery. Click the volume for a slider, one for every app that plays, and the choice of speaker. A right click on the bar has
the desktop, Task Manager and Run. Settings → Personalization → NOIR has switches for seconds in the clock, for CPU and RAM, and for
what is playing.

**Dock.** Rest the mouse on an app for live pictures of its windows. Progress, badges and "look here" show as on the
taskbar. Drag an app to move it or to pin a running one. A right click has the files opened lately, run as administrator, file
location, pin and close, and empties the Recycle Bin.

**Notifications.** Windows still decides what pops up and when, so focus assist and each app's settings keep working. NOIR draws
it, and passes your click on. For the list behind the bell, Windows has to allow apps to read notifications; if it does not, the
panel has a button for that. To have Windows' own pop-ups back, turn off **Notifications in NOIR style** in the gear's panel.

**Emoji and signs.** **Win+.** opens about 1,650 emoji, 680 signs (money, maths, Greek letters, arrows, ...) and 110 text faces such as
`¯\_(ツ)_/¯`. It begins with the ones you used last and popular ones. Type to search, use the arrow keys or the mouse, and what you
choose is typed into the window in use. With Shift held you can choose several. The hand at the top changes the skin tone. Emoji that
your version of Windows has no picture of are left out.

**Themes.** A dot for each in the gear's panel changes the color of everything in NOIR at once. *Quick themes* under Settings →
Personalization also change the wallpaper, Windows' accent color and dark mode. The wallpapers come in six styles, drawn for your screen
in the colors of the theme.

**Windows and keys.** See [Shortcuts](#shortcuts).

NOIR sends nothing anywhere, unless you choose *Search the web* yourself. It keeps no history except the emoji you used last. The
clipboard list is the one Windows keeps, and only if you turn it on. Names, tips and buttons are there for screen readers too.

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

To remove NOIR, exit it, then delete `NOIR.exe`, `apps.json` and the folder `%LocalAppData%\NOIR`. If you no longer use one of its
wallpapers, also `%LocalAppData%\NoirSettings`. What you chose in NOIR is under `HKEY_CURRENT_USER\Software\NOIR`.

## Shortcuts

| Keys | Action |
| --- | --- |
| Win, Alt+Space, Win+S, Win+Q, Win+X, Ctrl+Esc | App drawer |
| Win+I | Settings |
| Win+E | NOIR Files |
| Win+A, Win+N | Notifications and switches |
| Win+V | Clipboard history |
| Win+. | Emoji, signs and text faces (Win+; is left to Windows, whose own panel has GIFs) |
| Win+Tab | All windows and desktops |
| Alt+Tab, Alt+Shift+Tab | Switch windows |
| Win+Z | Places for the window in use: halves, thirds, quarters |
| Win+Ctrl+T | Keep the window in use on top, or let it go |
| Win+1 … Win+9 | Dock item |

Other Windows shortcuts (Win+L, Win+R, Win+D, Win+Shift+S, Win+arrows, …) are unchanged.
A middle-click on the dock opens a new window, on a picture of a window it closes that one, and on the volume it mutes. Scroll on
the volume to change it.

## Still drawn by Windows

Right-click menus, notifications with a field to type an answer into, dragging a window to another desktop (**Move windows** in Win+Tab
opens Windows' own view for that), the lock screen, and the insides of other apps.

Explorer keeps running underneath because Store apps and notifications depend on it, so the old taskbar can show for a moment at
sign-in. While an app running as administrator has focus, Windows does not let NOIR see the keyboard, so the Win key opens the
old Start menu there. On several monitors the bar and dock are on the main one only.

## One part only

`NOIR.exe launcher` runs the drawer without the desktop, and `NOIR.exe settings` only the settings (`NOIR.exe settings sound`
opens a page). More about both is in [app/](app/).

## NOIR's look for Seelen UI

If you would rather use [Seelen UI](https://github.com/eythaann/Seelen-UI), the free desktop by other people, [seelen/](seelen/) makes it look
like NOIR: theme, bar, dock and wallpapers, with an installer that can take it all out again. The latest build has it as
**noir-for-seelen**. NOIR itself does not need it.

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
| `themes.txt` | The themes, for both of them |
| `seelen/` | NOIR's look for Seelen UI, a desktop by others |
| `tests/` | Tests; the `.ps1` files drive the real program on Windows |

The emoji's names and the places in the world clock come from Unicode and GeoNames: see [THIRD-PARTY.md](THIRD-PARTY.md).

The `.ps1` tests take over the desktop, so run them in Windows Sandbox (Windows Pro): put `NOIR.exe` next to `tests` and open
`tests\sandbox.cmd`. It runs all of them in a clean copy of Windows and leaves NOIR open there to try by hand.
