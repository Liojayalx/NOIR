# NOIR // LAUNCH

An app drawer for the left edge of a Windows 10 desktop. It finds the apps on the PC it runs on and sorts them. One exe and one `apps.json`; no installer, registry changes,
telemetry or timers. To remove it, choose Exit in the tray menu and delete the two files.

## Build

With the [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0) or later:

```
dotnet publish launch -c Release -o out
```

`out\NoirLaunch.exe` needs the .NET Desktop Runtime, version 8 or later. For an exe that needs nothing installed, but
is far larger:

```
dotnet publish launch -c Release -o out --self-contained -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true
```

## Use

| Input | Action |
| --- | --- |
| Alt+Space, or the tray icon | Open (Alt+Space also closes) |
| Typing, then Enter | Search, then launch the first match |
| Esc, or a click elsewhere | Close |
| Gear | Edit `apps.json`; it is read again the next time the drawer opens |

## What it shows

Each time it opens, the drawer looks through the Start menu (Store apps included), desktop shortcuts, and installed Steam
and Epic games. New apps show up and removed ones disappear on their own. It only reads, and nothing leaves the PC.

- **Favorites** are the Recycle Bin and the three apps this PC starts most, from the counters Windows keeps for the Start menu.
- **Sections** come from the words listed under each category in `apps.json`. An app that matches none goes to AI & Utilities.
- **Windows' own tools** are in the Tools tab and in search, not in All.
- **Script buttons** appear only on a PC with matching scripts on the desktop.

`apps.json` is created next to the exe on first run, so keep the exe in a folder you can write to. Edit it to move an app
to another section, hide one, or add one by hand; every setting is explained at the top. An `apps.json` from the first
version, which was a fixed list, is kept as `apps.old-<date>.json`.

To start it with Windows, put a shortcut to it in the folder that `shell:startup` opens.

## Files

| File | Purpose |
| --- | --- |
| `App.xaml`, `App.xaml.cs` | Colours and tile styles; startup and tray icon |
| `MainWindow.xaml`, `MainWindow.xaml.cs` | The drawer |
| `Catalog.cs` | Reading `apps.json`, sorting, filtering, `*` paths |
| `Scan.cs` | Finding the apps on this PC |
| `Shell.cs` | Icons, launching |
| `Hotkey.cs` | Global hotkey |
