//! Open windows, installed apps, their icons, and launching.
use crate::gfx::{CLASS, Gfx, Pixels, gfx, load_later};
use std::{
    collections::HashMap,
    ffi::OsString,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::Path,
    sync::{LazyLock, Mutex},
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Direct2D::ID2D1Bitmap, Dwm::*, Gdi::*},
    Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
    Storage::{
        EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath},
        FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, WIN32_FIND_DATAW},
        Packaging::Appx::GetApplicationUserModelId,
    },
    System::{Com::*, DataExchange::COPYDATASTRUCT, Environment::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::PropertiesSystem::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

pub const FILES: &str = "noir:files";
pub const SUITE: &str = "noir:suite";
pub const LAUNCHER: &str = "noir:launcher";
pub const SETTINGS: &str = "noir:settings";
pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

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

pub fn process_file(pid: u32) -> Option<String> {
    process(pid).map(|p| p.0)
}

/// What a program, a shortcut or a shell object is called, for windows: only the file's name until a worker has found
/// out, as reading from a network drive that is gone takes many seconds.
pub fn name_soon(key: &str) -> String {
    static KNOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let mut known = KNOWN.lock().unwrap();
    if let Some(name) = known.get(key) {
        return name.clone();
    }
    let (plain, key) = (file_name(key), key.to_string());
    known.insert(key.clone(), plain.clone());
    std::thread::spawn(move || {
        let name = with_com(|| name_of(&key));
        KNOWN.lock().unwrap().insert(key, name);
        crate::gfx::wake();
    });
    plain
}

fn file_name(key: &str) -> String {
    Path::new(key).file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The same for workers, which can wait.
pub fn name_of(key: &str) -> String {
    let own = || unsafe {
        if key.starts_with("shell:") {
            return with_item(key, |i| i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(take_string));
        }
        if !key.to_lowercase().ends_with(".exe") {
            return None;
        }
        // The description in its version information, in the first language that it has.
        let file = HSTRING::from(key);
        let mut b = vec![0u8; GetFileVersionInfoSizeW(&file, None) as usize];
        GetFileVersionInfoW(&file, None, b.len() as u32, b.as_mut_ptr() as _).ok()?;
        let find = |what: &str| {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            VerQueryValueW(b.as_ptr() as _, &HSTRING::from(what), &mut p, &mut n).as_bool().then_some((p, n as usize))
        };
        let (lang, _) = find(r"\VarFileInfo\Translation").filter(|x| x.1 >= 4)?;
        let (lang, page) = *(lang as *const (u16, u16));
        let (text, n) = find(&format!(r"\StringFileInfo\{lang:04x}{page:04x}\FileDescription"))?;
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(text as *const u16, n));
        Some(text.trim_end_matches('\0').trim().to_string())
    };
    own().filter(|n| !n.is_empty()).unwrap_or_else(|| file_name(key))
}

pub fn is_app_window(h: HWND) -> bool {
    unsafe {
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if !IsWindowVisible(h).as_bool() || ex.contains(WS_EX_TOOLWINDOW) || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        if !ex.contains(WS_EX_APPWINDOW) && (ex.contains(WS_EX_NOACTIVATE) || owned(h)) {
            return false;
        }
        // The rest are parts of Windows: the desktop, search, the touch keyboard and its own messages.
        let shell = matches!(class(h).as_str(), "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow" | "Dwm");
        !shell && !empty(h) && !cloaked(h)
    }
}

/// Whether it belongs to another window, as a dialog does. The main window of a Delphi or Lazarus program is owned by
/// a visible one without any size, which does not count. A hidden owner is how a program asks for no button.
pub fn owned(h: HWND) -> bool {
    let owner = |h: &HWND| unsafe { GetWindow(*h, GW_OWNER) }.ok().filter(|o| !o.is_invalid());
    std::iter::successors(owner(&h), owner).any(|o| !unsafe { IsWindowVisible(o).as_bool() } || !empty(o))
}

pub fn pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn empty(h: HWND) -> bool {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).is_ok() && (r.right <= r.left || r.bottom <= r.top) && !IsIconic(h).as_bool() }
}

/// Suspended Store apps, and windows on other virtual desktops.
pub fn cloaked(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe { _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4) };
    cloaked != 0
}

fn window_key(h: HWND) -> Option<String> {
    if class(h) == unsafe { CLASS.to_string().unwrap_or_default() } {
        return Some(if title(h) == "NOIR Suite" { SUITE } else { FILES }.into());
    }
    let (exe, package) = process(pid(h))?;
    if exe.eq_ignore_ascii_case(&app().to_string_lossy()) {
        return Some(SETTINGS.into());
    }
    // Store apps all share a host process, and web pages installed as apps run in the browser: there the window says
    // which app it is. Other packaged apps are in a folder that gets a new name with every update.
    let host = exe.to_lowercase().ends_with("applicationframehost.exe");
    let named = || unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        (!id.is_empty() && (host || own_app_id(&id))).then_some(id)
    };
    Some(named().or(package).map_or(exe, |id| format!("{APPS_FOLDER}{id}")))
}

pub const APPS_FOLDER: &str = r"shell:AppsFolder\";

/// Whether an app id names an app of its own, not just the program that runs it.
fn own_app_id(id: &str) -> bool {
    id.contains('!') || id.contains("_crx_")
}

/// The file a process runs, and its app id if it comes from a package.
fn process(pid: u32) -> Option<(String, Option<String>)> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut id) = ([0u16; 1024], [0u16; 256]);
        let (mut n, mut len) = (b.len() as u32, id.len() as u32);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let packaged = GetApplicationUserModelId(p, &mut len, Some(PWSTR(id.as_mut_ptr()))).is_ok();
        _ = CloseHandle(p);
        r.ok()?;
        let text = |b: &[u16], n: u32| String::from_utf16_lossy(&b[..n as usize]);
        Some((text(&b, n), packaged.then(|| text(&id, len.saturating_sub(1)))))
    }
}

fn stem(p: &str) -> String {
    Path::new(p).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// What a .lnk file or an entry of the Start menu stands for: the key that the windows of its app have.
pub fn link_target(lnk: &str) -> Option<String> {
    let program = |file: String, args: String| match args.split_once("--processStart") {
        // Discord and others start through "Update.exe --processStart Discord.exe". Its folder changes with every update.
        Some((_, rest)) if stem(&file) == "update" => rest.trim_matches([' ', '=', '"']).split('"').next().map(String::from),
        _ => Some(file),
    };
    if lnk.starts_with(APPS_FOLDER) {
        return with_item(lnk, |item| unsafe {
            let read = |key| item.GetString(key).map(take_string).unwrap_or_default();
            program(read(&PKEY_Link_TargetParsingPath), read(&PKEY_Link_Arguments))
        })
        .filter(|t| t.to_lowercase().ends_with(".exe"));
    }
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let id = l.cast::<IPropertyStore>().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string());
        if let Some(id) = id.ok().filter(|id| own_app_id(id)) {
            return Some(format!("{APPS_FOLDER}{id}"));
        }
        let (mut file, mut args) = ([0u16; 1024], [0u16; 1024]);
        l.GetPath(&mut file, &mut WIN32_FIND_DATAW::default(), 0).ok()?;
        _ = l.GetArguments(&mut args);
        let text = |b: &[u16]| String::from_utf16_lossy(b).trim_end_matches('\0').to_string();
        program(text(&file), text(&args)).filter(|s| !s.is_empty())
    }
}

/// Whether a pinned key and a window's key are the same app. A target without a folder is a program that moves with
/// every update. The name of a shortcut counts too, as some point at a launcher.
pub fn same_app(pin: &str, pin_target: Option<&str>, key: &str) -> bool {
    pin.eq_ignore_ascii_case(key)
        || pin_target.is_some_and(|t| t.eq_ignore_ascii_case(key))
        || pin_target.is_some_and(|t| !t.contains('\\') && key.to_lowercase().ends_with(&format!(r"\{}", t.to_lowercase())))
        || (pin.to_lowercase().ends_with(".lnk") && !key.starts_with(APPS_FOLDER) && stem(pin) == stem(key))
}

/// Asks the shell about one of its objects.
fn with_item<T>(name: &str, f: impl FnOnce(&IShellItem2) -> Option<T>) -> Option<T> {
    f(&unsafe { SHCreateItemFromParsingName(&HSTRING::from(name), None) }.ok()?)
}

/// What to pin for a running program: its Start menu shortcut if it has one, as updates can move the program itself.
pub fn pin_for(key: &str) -> String {
    if !key.to_lowercase().ends_with(".exe") {
        return key.into();
    }
    let menu = |var| Some(Path::new(&std::env::var_os(var)?).join(r"Microsoft\Windows\Start Menu\Programs"));
    let mut folders: Vec<_> = ["APPDATA", "PROGRAMDATA"].into_iter().filter_map(menu).collect();
    let mut by_name = None;
    while let Some(f) = folders.pop() {
        for e in std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()) {
            if e.is_dir() {
                folders.push(e);
                continue;
            }
            let lnk = e.to_string_lossy().into_owned();
            if !lnk.to_lowercase().ends_with(".lnk") {
                continue;
            }
            if link_target(&lnk).is_some_and(|t| t.eq_ignore_ascii_case(key)) {
                return lnk;
            }
            if by_name.is_none() && same_app(&lnk, None, key) {
                by_name = Some(lnk);
            }
        }
    }
    by_name.unwrap_or_else(|| key.into())
}

/// The dock's first-run contents: the app drawer, NOIR Files, whatever was pinned to the Windows taskbar, then NOIR Suite.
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
    [LAUNCHER.into(), FILES.into()].into_iter().chain(lnks).chain([SUITE.into(), RECYCLE_BIN.into()]).collect()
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
    g.icons.borrow_mut().insert(id.into(), None); // A stand-in is drawn until the worker is done.
    let path = path.to_string();
    load_later(id.into(), move || load_icon(&path, mono));
    None
}

fn load_icon(key: &str, mono: bool) -> Result<Pixels> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(key), None)?;
        let bmp = f.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY)?;
        let r = pixels_from(bmp, mono);
        _ = DeleteObject(bmp.into());
        r
    }
}

/// Converts any GDI bitmap, assuming 32-bit ones carry premultiplied alpha as shell icons do.
unsafe fn pixels_from(bmp: HBITMAP, mono: bool) -> Result<Pixels> {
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
        Ok((w as u32, h as u32, px))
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

/// The files opened lately that this program (or app id) opens by default, newest first.
pub fn recent(program: &str) -> Vec<std::path::PathBuf> {
    let Some(folder) = std::env::var_os("APPDATA").map(|d| Path::new(&d).join(r"Microsoft\Windows\Recent")) else {
        return vec![];
    };
    let mut links: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(_, p)| p.extension().is_some_and(|e| e == "lnk"))
        .collect();
    links.sort_by(|a, b| b.cmp(a));
    let mut known = HashMap::new();
    let mut opens = |file: &Path| {
        let kind = file.extension()?.to_string_lossy().to_lowercase();
        Some(*known.entry(kind).or_insert_with_key(|k| opened_by(k, program)))
    };
    // Most links do not have the file's extension in their name.
    let files = links.iter().take(80).filter_map(|l| link_target(&l.1.to_string_lossy()).map(std::path::PathBuf::from));
    files.filter(|f| opens(f) == Some(true) && f.is_file()).take(6).collect()
}

fn opened_by(extension: &str, program: &str) -> bool {
    let kind = HSTRING::from(format!(".{extension}"));
    [ASSOCSTR_EXECUTABLE, ASSOCSTR_APPID].iter().any(|&what| unsafe {
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let r = AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, what, &kind, w!("open"), Some(PWSTR(b.as_mut_ptr())), &mut n);
        let by = String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(1023)]);
        r.is_ok() && by.eq_ignore_ascii_case(program.strip_prefix(APPS_FOLDER).unwrap_or(program))
    })
}

/// Windows asks first, and shows how far it is.
pub fn empty_recycle_bin() {
    std::thread::spawn(|| with_com(|| unsafe { _ = SHEmptyRecycleBinW(None, None, 0) }));
}

/// Runs `f` on a worker thread that may use the shell's objects.
pub fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = f();
        CoUninitialize();
        r
    }
}

/// Tells a window what its title bar's buttons tell it.
pub fn command(h: isize, what: u32) {
    unsafe { _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0)) };
}

pub fn close(h: isize) {
    command(h, SC_CLOSE)
}

/// Copies an icon owned by another process, in grey to match the shell, or as it is.
pub fn from_hicon(icon: HICON, mono: bool) -> Option<ID2D1Bitmap> {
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
        finish_pixels(&mut px, mono);
        drawn.then(|| gfx().bitmap(N as u32, N as u32, &px).ok())?
    }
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
    launch_as(key, false)
}

pub fn launch_as(key: &str, admin: bool) {
    let key = key.to_string();
    match key.as_str() {
        FILES => _ = std::thread::spawn(|| spawn_self(&["files"])),
        SUITE => crate::shell::post(crate::shell::Cmd::Suite, 0),
        LAUNCHER => _ = std::thread::spawn(|| tell("launcher")),
        k if k.starts_with(SETTINGS) => _ = std::thread::spawn(move || tell(&key["noir:".len()..])),
        _ => _ = std::thread::spawn(move || unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            refresh_env();
            // NOIR's surfaces never have the focus themselves, but the click lets it be passed on to the new window.
            _ = AllowSetForegroundWindow(ASFW_ANY);
            let verb = if admin { w!("runas") } else { PCWSTR::null() };
            ShellExecuteW(None, verb, &HSTRING::from(&key), None, None, SW_SHOWNORMAL);
        }),
    }
}

/// Takes over the environment variables Windows has now, as a program starts with those of the one that starts it.
// shortcut: a variable that was deleted stays until NOIR restarts, compare with the last block if that matters.
pub fn refresh_env() {
    unsafe {
        let (mut token, mut block) = (HANDLE::default(), std::ptr::null_mut());
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).is_err() {
            return;
        }
        if CreateEnvironmentBlock(&mut block, Some(token), false).is_ok() {
            let mut at = PCWSTR(block as _);
            while !at.is_empty() {
                let line = at.as_wide();
                // Names like "=C:" are a console's current folders.
                if let Some(eq) = line.iter().position(|&c| c == b'=' as u16).filter(|&i| i > 0) {
                    std::env::set_var(OsString::from_wide(&line[..eq]), OsString::from_wide(&line[eq + 1..]));
                }
                at = PCWSTR(at.0.add(line.len() + 1));
            }
            _ = DestroyEnvironmentBlock(block);
        }
        _ = CloseHandle(token);
    }
}

/// NOIR.exe, which unpacked and started this shell and holds the app drawer and the settings.
pub fn app() -> std::path::PathBuf {
    std::env::var_os("NOIR_APP").map_or_else(|| std::env::current_exe().unwrap_or_default(), Into::into)
}

/// Asks NOIR.exe for "launcher", "settings", "settings <page>", "quick" or "quick <switch> <value>", and starts it if it is
/// not running. "theme" and "exit" are only for one that is.
pub fn tell(ask: &str) {
    unsafe {
        let Ok(h) = FindWindowExW(Some(HWND_MESSAGE), None, None, w!("NOIR.App")) else {
            if !matches!(ask, "exit" | "theme") && std::env::var_os("NOIR_APP").is_some() {
                _ = std::process::Command::new(app()).args(ask.split(' ')).spawn();
            }
            return;
        };
        if ask != "theme" && !ask.starts_with("quick") {
            // Windows only lets the process behind the latest input pass on the right to come to the front.
            let nudge = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[nudge], size_of::<INPUT>() as i32);
            _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        let text: Vec<u16> = ask.encode_utf16().collect();
        let data = COPYDATASTRUCT { dwData: 0, cbData: text.len() as u32 * 2, lpData: text.as_ptr() as _ };
        let r = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 1000, None);
        crate::shell::say(&format!("told {ask}: {}", r.0));
    }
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
        assert!(same_app(r"shell:AppsFolder\com.squirrel.Discord.Discord", Some("Discord.exe"), r"C:\d\app-2\Discord.exe"));
        assert!(!same_app(r"shell:AppsFolder\com.squirrel.Discord.Discord", Some("Discord.exe"), r"C:\d\NotDiscord.exe"));
        // A web page installed as an app is not its browser.
        let web = r"shell:AppsFolder\Chrome._crx_agimnkijcaahngcdmfeangaknmldooml";
        assert!(!same_app(r"C:\a\Chrome.lnk", Some(r"C:\c\chrome.exe"), web));
        assert!(same_app(r"C:\a\YouTube.lnk", Some(web), web));
    }

    #[test]
    fn grey_and_opaque_fallback() {
        let mut px = [0, 0, 255, 0];
        finish_pixels(&mut px, true);
        assert_eq!(px, [76, 76, 76, 255]);
    }
}
