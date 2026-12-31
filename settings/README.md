# NOIR // SETTINGS

Settings for Windows 10 in the Dark Angel Noir look: Home and thirteen categories, live CPU, RAM, GPU, storage and network
readings, and a search over every setting (Alt+S).

Everything shown is read from the PC it runs on: name, account, devices, programs, update and security status.

## What it changes itself, and what it opens

Rows with a switch, slider or list change Windows directly: volume, brightness, screen and sleep timeouts, snapping,
Bluetooth, Wi-Fi, hotspot, mouse, keyboard, dark mode, transparency, accent, wallpaper, startup programs, time zone, voice,
typing, Game Mode, captures, accessibility tools, search, app permissions and more. After a change the row shows what
Windows reports back, and controls for hardware the PC lacks are left out.

Rows with a small window symbol open the matching Windows page, because Windows offers no way for another program to change
those settings (display layout, printers, sign-in, installing updates and so on).

Nothing changes until you click it. The app needs no administrator rights; only renaming the PC asks for them.

Quick themes save their wallpaper in `%LocalAppData%\NoirSettings` and replace the current wallpaper, accent color and
dark mode. To go back, choose your old picture under Background.

## Build

```
dotnet publish settings -c Release -o out
```

needs the .NET 8 SDK or later and makes an exe that needs the .NET Desktop Runtime 8 or later. For one that needs nothing:

```
dotnet publish settings -c Release -o out --self-contained -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true
```

`NoirSettings.exe network` opens a page directly.

## Files

| File | Purpose |
| --- | --- |
| `Pages.cs` | Every page and row. Add or reorder settings here |
| `Win.cs` | Reading and changing Windows |
| `Live.cs` | The panels at the top of pages, and the quick themes |
| `MainWindow.xaml`, `App.xaml` | Layout and look |
| `Logic.cs` | Small rules, tested in `tests/settings` |
