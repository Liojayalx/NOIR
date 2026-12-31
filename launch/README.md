# NOIR // LAUNCH

An app drawer for the left edge of a Windows 10 desktop. One exe and one `apps.json`; no installer, registry changes,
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

`apps.json` is created next to the exe on first run, so keep the exe in a folder you can write to. Every setting is
explained at the top of that file. A dimmed tile means the app was not found; hover over it for the reason.

To start it with Windows, put a shortcut to it in the folder that `shell:startup` opens.

## Files

| File | Purpose |
| --- | --- |
| `App.xaml`, `App.xaml.cs` | Colours and tile styles; startup and tray icon |
| `MainWindow.xaml`, `MainWindow.xaml.cs` | The drawer |
| `Catalog.cs` | Reading `apps.json`, filtering, `*` paths |
| `Shell.cs` | Finding apps, icons, launching |
| `Hotkey.cs` | Global hotkey |
