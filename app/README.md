# The app drawer and the settings

## App drawer

Each time it opens, the drawer looks through the Start menu (Store apps included), desktop shortcuts, and installed Steam
and Epic games. New apps show up and removed ones disappear on their own. It only reads, and nothing leaves the PC.

- **Favorites** are the Recycle Bin and the three apps this PC starts most, from the counters Windows keeps for the Start menu.
- **Sections** come from the words listed under each category in `apps.json`. About 1,600 more apps and games are known by name
  (`Launch/known.txt`): Elden Ring, for example, goes where Roblox goes. An app that nothing fits goes to AI & Utilities.
- **Windows' own tools** are in the Tools tab and in search, not in All.
- **Script buttons** appear only on a PC with matching scripts on the desktop.
- **Search** also finds settings (by name, and opens them on their page), files (from Windows Search's index, by the beginnings of
  words in their name) and commands such as *restart* or *lock*. A program with arguments, such as `ping localhost`, runs as in the
  Run dialog. *Search the web* opens your browser; the search engine is in `apps.json`.
- **Answers**, which Enter copies: sums such as `200 * 15%` or `sqrt(2)`; units such as `10 km in miles`, `5'11 in cm`, `72 f in c` or
  `255 in hex`; the time in about 3,400 places, such as `time in tokyo` or `3 pm london in new york`. `timer 10 min` tells you when the
  time is up, for as long as NOIR runs. Money is not converted, as rates would have to come from the internet.
- **A right click** on an app has run as administrator, its file location, pin to dock and uninstall.
- **Enter** starts the first match, or opens what you typed as the Run dialog would.
- **Power** (bottom left) locks, sleeps, signs out, restarts and shuts down.

`apps.json` is created next to the exe on first run. Edit it from Settings → Personalization → NOIR to move an app to another
section, hide one, or add one by hand; every setting is explained at the top. It is read again the next time the drawer opens.

## Settings

Home, thirteen categories and about a hundred pages below them, live CPU, RAM, GPU, storage and network readings, and a
search (Alt+S). Everything shown is read from the PC it runs on, and after a change the row shows what Windows reports back.
Controls for hardware the PC lacks are left out.

Nothing changes until you click it. Settings that count for everybody on the PC, such as Windows Update, users or the
firewall, ask for an administrator each time.

A few things Windows does not let another program do. They have a button that says so and continues in Windows:

- signing in with a Microsoft, work or school account, and joining the Insider Program
- setting up a PIN, face or fingerprint
- starting eye control, linking a phone, and the reset of the PC
- picking a default app, which happens in Windows' own small chooser

Real-time virus protection can be seen but not switched off, because Windows blocks that for every program. Not included:
spatial sound, the strength and schedule of night light, removing single updates, and downloading offline maps. The volume of each
app is in the panel behind the volume in the bar.

Quick themes save their wallpaper in `%LocalAppData%\NoirSettings` and replace the current wallpaper, accent color,
dark mode and NOIR's own theme. To go back, choose your old picture under Background. The page NOIR has the theme without the rest, the
style of the wallpaper, and every font on the PC.

## Files

| File | Purpose |
| --- | --- |
| `App.xaml.cs` | One running copy; starts and closes the desktop, the drawer and the settings |
| `App.xaml`, `Theme.cs` | Colors and controls for everything; the themes |
| `Launch/Scan.cs`, `Launch/Catalog.cs` | Finding the apps on this PC; `apps.json` and sorting |
| `Launch/Shell.cs`, `Launch/Hotkey.cs` | Icons and launching; the keyboard shortcut |
| `Launch/Sum.cs`, `Units.cs`, `Places.cs` | Answers in the search; `places.txt` has the places |
| `Settings/Pages.cs`, `Settings/More.cs` | Every page and row. Add or reorder settings here |
| `Settings/Win.cs`, `Extra.cs`, `Display.cs`, `Sound.cs`, `Wireless.cs` | Reading and changing Windows |
| `Settings/Admin.cs` | Changes that need an administrator |
| `Settings/Live.cs` | The panels at the top of pages, and the wallpapers |
| `Settings/Logic.cs` | Small rules, tested in `tests/settings` |
