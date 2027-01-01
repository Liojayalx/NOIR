# NOIR's look for Seelen UI

[Seelen UI](https://github.com/eythaann/Seelen-UI) is a free desktop for Windows by other people. This folder makes it look like NOIR:

- **Theme**: dark glass, thin edges and one accent color for the bar, the dock, the start menu (as *NOIR // LAUNCH*), all panels,
  notifications, menus, Alt+Tab and the power menu, in the same 24 color themes as NOIR
- **Bar**: desktops 01, 02, 03 · what is playing · clock · tray · notifications · CPU and RAM · keyboard, network, sound and battery
- **Dock**: as high as NOIR's, always there, with plain icons
- **Six wallpapers** that take the color of the theme
- **Games**: while a game is in front, Seelen closes its bar, dock and wallpaper, and opens them again afterwards. To keep them open, turn
  off *Suspend widgets on Game Mode* in Seelen's settings → General

Nothing in Seelen UI itself is changed or copied. These are only files for its theme folder.

## Install

1. If NOIR is running, choose **Exit NOIR** in its gear. Both replace the taskbar, so use one at a time.
2. Extract the ZIP file and double-click `Install.cmd`. If Windows warns you because the file is not signed, choose **More info** →
   **Run anyway**.

If Seelen UI is not on the PC yet, `Install.cmd` gets version 2.9.0 from
[its makers](https://github.com/eythaann/Seelen-UI/releases/tag/v2.9.0) and runs its setup. Windows asks for your permission then.
If you have it already, from there or from the Microsoft Store, it uses that one.

**Colors:** Seelen's settings → Resources → Themes → the gear next to NOIR → *Color theme* → **Save**.
**Wallpapers:** Seelen's settings → Wallpaper Manager → *Default wallpaper or collection* → **Save**.

Keep the folder: `Undo.cmd` in it takes everything out again and gives you back your own bar, dock, theme and wallpaper. Other
things you changed in Seelen in the meantime stay. Your old files are in `%AppData%\com.seelen.seelen-ui\before-noir` until then.

## Good to know

- To close Seelen, for example to use NOIR again: its settings → Account & Extras → **Quit/Exit**. To remove it: Windows' settings → Apps.
- Seelen's settings window does not take themes, so it keeps its own look.
- For network, sound, Bluetooth and power, Seelen opens the settings of Windows.
- It needs more memory than NOIR, as every part of it is a web page.
