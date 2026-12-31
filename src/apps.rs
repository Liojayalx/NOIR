//! Open windows, installed apps, their icons, and launching.
use crate::gfx::{CLASS, Gfx, gfx};
use std::{os::windows::process::CommandExt, path::Path};
use windows::Win32::{
    Foundation::*,
    Graphics::{Direct2D::ID2D1Bitmap, Dwm::*, Gdi::*},
    Storage::{EnhancedStorage::PKEY_AppUserModel_ID, FileSystem::WIN32_FIND_DATAW},
    System::{Com::*, Threading::*},
    UI::{Shell::PropertiesSystem::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

pub const FILES: &str = "noir:files";
pub const SUITE: &str = "noir:suite";

#[derive(Clone, PartialEq)]
pub struct AppWin {
    pub hwnd: isize,
    pub title: String,
    /// What to launch for another one: an exe path, a shell:AppsFolder path, or a noir: name.
    pub key: String,
}

pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}

pub fn title(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}

pub fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}

/// The windows Alt+Tab would list on this virtual desktop, front to back.
pub fn windows() -> Vec<AppWin> {
    extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = unsafe { &mut *(l.0 as *mut Vec<AppWin>) };
        if is_app_window(h) {
            v.push(AppWin { hwnd: h.0 as isize, title: title(h), key: window_key(h).unwrap_or_default() });
        }
        true.into()
    }
    let mut v = vec![];
    unsafe { _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v
}

fn is_app_window(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if !IsWindowVisible(h).as_bool() || ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        if ex & WS_EX_APPWINDOW.0 == 0
            && (ex & WS_EX_NOACTIVATE.0 != 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()))
        {
            return false;
        }
        // Cloaked: suspended Store apps, and windows on other virtual desktops.
        let mut cloaked = 0u32;
        _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0 && !matches!(class(h).as_str(), "Progman" | "WorkerW")
    }
}

fn window_key(h: HWND) -> Option<String> {
    if class(h) == unsafe { CLASS.to_string().unwrap_or_default() } {
        return Some(if title(h) == "NOIR Suite" { SUITE } else { FILES }.into());
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let exe = process_path(pid)?;
    if exe.to_lowercase().ends_with("applicationframehost.exe") {
        // Store apps all share this host process; the window itself says which app it is.
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            return Some(format!("shell:AppsFolder\\{}", store.GetValue(&PKEY_AppUserModel_ID).ok()?));
        }
    }
    Some(exe)
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

fn stem(p: &str) -> String {
    Path::new(p).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Target of a .lnk file.
pub fn link_target(lnk: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, &mut WIN32_FIND_DATAW::default(), 0).ok()?;
        let s = String::from_utf16_lossy(&b).trim_end_matches('\0').to_string();
        (!s.is_empty()).then_some(s)
    }
}

/// Whether a pinned key and a window's key are the same app. Updaters such as Discord's pin a launcher
/// whose target is not the running exe, so the shortcut's own name counts too.
pub fn same_app(pin: &str, pin_target: Option<&str>, key: &str) -> bool {
    pin.eq_ignore_ascii_case(key)
        || pin_target.is_some_and(|t| t.eq_ignore_ascii_case(key))
        || (pin.to_lowercase().ends_with(".lnk") && stem(pin) == stem(key))
}

/// The dock's first-run contents: NOIR Files, whatever was pinned to the Windows taskbar, then NOIR Suite.
pub fn default_pins() -> Vec<String> {
    let dir = std::env::var("APPDATA").unwrap_or_default()
        + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
    let mut lnks: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().to_string_lossy().into_owned())
        .filter(|p| p.to_lowercase().ends_with(".lnk") && stem(p) != "file explorer")
        .collect();
    lnks.sort();
    [FILES.into()].into_iter().chain(lnks).chain([SUITE.into()]).collect()
}

/// Cached icon for a launch key, in greyscale to match the shell.
pub fn icon(g: &Gfx, key: &str) -> Option<ID2D1Bitmap> {
    cached(g, key, key, true)
}

pub fn has_icon(g: &Gfx, key: &str) -> bool {
    g.icons.borrow().contains_key(key)
}

/// Files of one type share an icon, except the types that carry their own.
pub fn file_icon_id(path: &Path) -> String {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    match ext.as_str() {
        "" | "exe" | "lnk" | "ico" | "url" | "msc" | "cpl" | "scr" => format!("file:{}", path.display()),
        _ => format!("file:.{ext}"),
    }
}

pub fn file_icon(g: &Gfx, path: &Path) -> Option<ID2D1Bitmap> {
    cached(g, &file_icon_id(path), &path.to_string_lossy(), false)
}

fn cached(g: &Gfx, id: &str, path: &str, mono: bool) -> Option<ID2D1Bitmap> {
    if let Some(i) = g.icons.borrow().get(id) {
        return i.clone();
    }
    let i = load_icon(g, path, mono).ok();
    g.icons.borrow_mut().insert(id.into(), i.clone());
    i
}

fn load_icon(g: &Gfx, key: &str, mono: bool) -> Result<ID2D1Bitmap> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(key), None)?;
        let bmp = f.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY)?;
        let r = bitmap_from(g, bmp, mono);
        _ = DeleteObject(bmp.into());
        r
    }
}

/// Converts any GDI bitmap, assuming 32-bit ones carry premultiplied alpha as shell icons do.
unsafe fn bitmap_from(g: &Gfx, bmp: HBITMAP, mono: bool) -> Result<ID2D1Bitmap> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if w <= 0 || h <= 0 {
            return Err(E_FAIL.into());
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if px.iter().all(|&b| b == 0) {
            return Err(E_FAIL.into()); // No picture at all; let the caller draw a stand-in.
        }
        finish_pixels(&mut px, mono);
        g.bitmap(w as u32, h as u32, &px)
    }
}

fn finish_pixels(px: &mut [u8], mono: bool) {
    // Bitmaps without an alpha channel come back fully transparent.
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    if mono {
        for p in px.chunks_exact_mut(4) {
            let y = (p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8;
            p[..3].fill(y as u8);
        }
    }
}

/// Copies a tray icon owned by another process.
pub fn from_hicon(icon: HICON) -> Option<ID2D1Bitmap> {
    const N: i32 = 32;
    unsafe {
        let dc = CreateCompatibleDC(None);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: N,
                biHeight: -N,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(dc, bmp.into());
        let drawn = DrawIconEx(dc, 0, 0, icon, N, N, 0, None, DI_NORMAL).is_ok();
        SelectObject(dc, old);
        let mut px = std::slice::from_raw_parts(bits as *const u8, (N * N * 4) as usize).to_vec();
        _ = DeleteObject(bmp.into());
        _ = DeleteDC(dc);
        finish_pixels(&mut px, true);
        drawn.then(|| gfx().bitmap(N as u32, N as u32, &px).ok())?
    }
}

pub struct App {
    pub name: String,
    pub key: String,
}

/// Everything the Start menu would list, Store apps included.
pub fn installed() -> Vec<App> {
    list("shell:AppsFolder")
}

fn list(folder: &str) -> Vec<App> {
    let read = || -> Result<Vec<App>> {
        unsafe {
            let root: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(folder), None)?;
            let items: IEnumShellItems = root.BindToHandler(None, &BHID_EnumItems)?;
            let mut v = vec![];
            loop {
                let mut one = [None];
                if items.Next(&mut one, None).is_err() {
                    break;
                }
                let Some(it) = one[0].take() else { break };
                let name = |k| it.GetDisplayName(k).map(take_string);
                if let (Ok(name), Ok(id)) = (name(SIGDN_NORMALDISPLAY), name(SIGDN_PARENTRELATIVEPARSING)) {
                    v.push(App { name, key: format!("{folder}\\{id}") });
                }
            }
            Ok(v)
        }
    };
    let mut v = read().unwrap_or_default();
    v.sort_by_cached_key(|a| a.name.to_lowercase());
    v
}

pub fn take_string(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Starts an app, file, folder or URL without ever blocking the shell's own thread.
pub fn launch(key: &str) {
    let key = key.to_string();
    match key.as_str() {
        FILES => spawn_self(&["files"]),
        SUITE => crate::shell::post(crate::shell::Cmd::Suite, 0),
        k if k.starts_with("ms-settings:") && noir_settings().is_some() => {
            // shortcut: an open NOIR Settings window only comes to the front, pass the page on if that gets annoying.
            let page = if k.contains("network") { "network" } else { "system" };
            _ = std::process::Command::new(noir_settings().unwrap()).arg(page).spawn();
        }
        _ => _ = std::thread::spawn(move || unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            ShellExecuteW(None, None, &HSTRING::from(&key), None, None, SW_SHOWNORMAL);
        }),
    }
}

/// NOIR Settings, when it sits in the same folder as the shell.
fn noir_settings() -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("NoirSettings.exe")).filter(|p| p.exists())
}

pub fn spawn_self(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        _ = std::process::Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW.0).spawn();
    }
}

/// Wine lacks a few shell features, so the tests that need them only run on real Windows.
#[cfg(test)]
pub fn on_wine() -> bool {
    use windows::Win32::System::LibraryLoader::*;
    unsafe { GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|m| GetProcAddress(m, s!("wine_get_version")).is_some()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_match_their_windows() {
        assert!(same_app(r"C:\a\Edge.lnk", Some(r"C:\Edge\msedge.exe"), r"c:\edge\MSEDGE.exe"));
        assert!(same_app(r"C:\a\Discord.lnk", Some(r"C:\d\Update.exe"), r"C:\d\app-1\Discord.exe"));
        assert!(!same_app(r"C:\a\Discord.lnk", Some(r"C:\d\Update.exe"), r"C:\d\Slack.exe"));
        assert!(!same_app(r"C:\a\code.exe", None, r"C:\b\code.exe"));
    }

    #[test]
    fn lists_a_shell_folder() {
        if on_wine() {
            return; // It has no BHID_EnumItems.
        }
        unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let d = std::env::temp_dir().join(format!("noir-list-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["b.txt", "A.txt", "c.txt"] {
            std::fs::write(d.join(n), "").unwrap();
        }
        let v = list(&d.to_string_lossy());
        std::fs::remove_dir_all(&d).unwrap();
        let ids: Vec<&str> = v.iter().map(|a| a.key.rsplit('\\').next().unwrap()).collect();
        assert_eq!(ids, ["A.txt", "b.txt", "c.txt"]);
        assert!(!installed().is_empty());
    }

    #[test]
    fn grey_and_opaque_fallback() {
        let mut px = [0, 0, 255, 0];
        finish_pixels(&mut px, true);
        assert_eq!(px, [76, 76, 76, 255]);
    }
}
