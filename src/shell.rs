//! Taking over from the Windows 10 shell, and giving it back.
//!
//! Explorer keeps running underneath, because Store apps, notifications and virtual desktops live in it. Its taskbar
//! is not auto-hidden (that is what makes it pop back up on hover): it is hidden *and* given an empty window region,
//! so even if Explorer shows it again there is no pixel of it to see or touch.
use crate::{
    apps::{self, class},
    config::{self, cfg, delete, get_bin, get_dword, get_str, set_dword, set_str},
    gfx::{self, M_POKE, redraw},
    sys, tray,
    views::{bar, dock, suite, switcher},
};
use std::{
    cell::{Cell, OnceCell},
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering::Relaxed},
        mpsc::*,
    },
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Registry::*,
        RemoteDesktop::ProcessIdToSessionId, Threading::*, Variant::VARIANT,
    },
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum Cmd {
    Launcher,
    Settings,
    Files,
    Suite,
    /// Activate the n-th dock item.
    Dock,
    /// Alt+Tab: 1 forwards, -1 back.
    Switch,
    Commit,
    Cancel,
    /// Percent step; 0 toggles mute.
    Volume,
    /// Something the bar shows has changed; 1 also shows the volume overlay.
    Stats,
    Config,
    Quit,
}
const CMDS: [Cmd; 12] = [
    Cmd::Launcher,
    Cmd::Settings,
    Cmd::Files,
    Cmd::Suite,
    Cmd::Dock,
    Cmd::Switch,
    Cmd::Commit,
    Cmd::Cancel,
    Cmd::Volume,
    Cmd::Stats,
    Cmd::Config,
    Cmd::Quit,
];

const M_CMD: u32 = WM_APP + 50;
/// The settings app changed something under HKCU\Software\NOIR.
const M_RELOAD: u32 = WM_APP + 51;
const T_SECOND: usize = 1;
const T_WINDOWS: usize = 2;
/// Marks input NOIR injected itself, so its own keyboard hook lets it through.
const OURS: usize = 0x4e4f4952;
/// An unassigned key. Pressing it while Win or Alt is held stops Windows treating that as a lone tap.
const NOTHING_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

static HUB: AtomicIsize = AtomicIsize::new(0);
/// Wakes the worker that keeps Windows' own desktop away.
static ENFORCE: OnceLock<SyncSender<()>> = OnceLock::new();

struct Surfaces {
    bar: HWND,
    dock: HWND,
    suite: HWND,
    switcher: HWND,
    osd: HWND,
}
thread_local! {
    static SURFACES: OnceCell<Surfaces> = const { OnceCell::new() };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    /// Explorer did not answer in time; it is left alone until the next second.
    static EXPLORER_SLOW: Cell<bool> = const { Cell::new(false) };
}

/// Sends a command to the shell from any thread. Does nothing in a NOIR Files process.
pub fn post(c: Cmd, arg: isize) {
    let h = HUB.load(Relaxed);
    if h != 0 {
        unsafe { _ = PostMessageW(Some(apps::hwnd(h)), M_CMD, WPARAM(c as usize), LPARAM(arg)) };
    }
}

pub fn poke(h: HWND, code: usize) {
    unsafe { _ = PostMessageW(Some(h), M_POKE, WPARAM(code), LPARAM(0)) };
}

pub fn run() -> Result<()> {
    unsafe {
        let _instance = CreateMutexW(None, false, w!("NOIR.Shell"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let work: Vec<String> = monitors()
            .iter()
            .flat_map(|m| [m.rcWork.left, m.rcWork.top, m.rcWork.right, m.rcWork.bottom])
            .map(|n| n.to_string())
            .collect();
        let pid = std::process::id().to_string();
        let mut args = vec!["guard", &pid];
        args.extend(work.iter().map(String::as_str));
        apps::spawn_self(&args);

        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(hub_proc),
            hInstance: inst,
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let hub = CreateWindowExW(ex, wc.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;

        let s = Surfaces {
            bar: bar::create(),
            dock: dock::create(),
            suite: suite::create(),
            switcher: switcher::create(),
            osd: switcher::create_osd(),
        };
        _ = SURFACES.with(|c| c.set(s));
        HUB.store(hub.0 as isize, Relaxed);

        std::thread::spawn(keyboard_thread);
        sys::watch();
        let (tx, rx) = sync_channel(1); // One waiting request covers all that follow.
        _ = ENFORCE.set(tx);
        std::thread::spawn(move || enforcer(rx));
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(from, to, None, Some(on_window_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        SetTimer(Some(hub), T_SECOND, 1000, None);
        apply_config();
        gfx_loop();
        // Settings are already saved, and a DLL stuck in its own cleanup would leave the guard waiting forever.
        _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}

pub fn gfx_loop() {
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn with(f: impl FnOnce(&Surfaces)) {
    SURFACES.with(|s| s.get().map(f));
}

extern "system" fn hub_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            M_CMD => with(|s| command(s, CMDS[w.0], l.0)),
            M_RELOAD => config::announce(),
            WM_CLOSE => PostQuitMessage(0), // The rest of NOIR is closing.
            WM_TIMER if w.0 == T_SECOND => {
                enforce();
                let icons = tray::prune();
                EXPLORER_SLOW.set(false);
                with(|s| {
                    if icons {
                        redraw(s.bar);
                    }
                    // In case the Alt key went up where the hook could not see it, such as on the lock screen.
                    if gfx::visible(s.switcher) && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 {
                        poke(s.switcher, switcher::COMMIT);
                    }
                });
            }
            WM_TIMER => {
                _ = KillTimer(Some(h), T_WINDOWS);
                windows_changed();
            }
            WM_COPYDATA => {
                let handled = tray::receive(&*(l.0 as *const COPYDATASTRUCT));
                let mut result = 0usize;
                // shortcut: Explorer misses icon changes while it is stuck, resend them if that shows after leaving NOIR.
                if let Some(real) = taskbars().first().filter(|_| !EXPLORER_SLOW.get()) {
                    // Without SMTO_BLOCK every message that arrives meanwhile starts the 250 ms again.
                    let how = SMTO_ABORTIFHUNG | SMTO_BLOCK;
                    let sent = SendMessageTimeoutW(*real, msg, w, l, how, 250, Some(&mut result));
                    EXPLORER_SLOW.set(sent.0 == 0);
                }
                if handled {
                    with(|s| redraw(s.bar));
                    return LRESULT(1);
                }
                return LRESULT(result as isize);
            }
            WM_DISPLAYCHANGE => apply_config(),
            _ if msg == TASKBAR_CREATED.get() && msg != 0 => enforce(), // Explorer restarted.
            _ => return DefWindowProcW(h, msg, w, l),
        }
        LRESULT(0)
    }
}

fn command(s: &Surfaces, c: Cmd, arg: isize) {
    let toggle = |h| if gfx::visible(h) { gfx::fade_out(h) } else { poke(h, 0) };
    match c {
        Cmd::Launcher => apps::launch(apps::LAUNCHER),
        Cmd::Settings => apps::launch(apps::SETTINGS),
        Cmd::Files => apps::launch(apps::FILES),
        Cmd::Suite => toggle(s.suite),
        Cmd::Dock => poke(s.dock, 1 + arg as usize),
        Cmd::Switch => poke(s.switcher, if arg > 0 { switcher::NEXT } else { switcher::PREV }),
        Cmd::Commit => poke(s.switcher, switcher::COMMIT),
        Cmd::Cancel => poke(s.switcher, switcher::CANCEL),
        Cmd::Volume => {
            sys::change_volume(arg as i32, true)
        }
        Cmd::Stats => {
            redraw(s.bar);
            if arg != 0 {
                poke(s.osd, 0);
            }
        }
        Cmd::Config => apply_config(),
        Cmd::Quit => unsafe {
            apps::tell("exit");
            PostQuitMessage(0)
        }, // The guard process puts Windows back.
    }
}

fn apply_config() {
    let c = cfg();
    if c.theming { theme_apps() } else { restore_theme() }
    enforce();
    windows_changed();
}

fn windows_changed() {
    let c = cfg();
    let full = fullscreen_app();
    with(|s| {
        for (h, on) in [(s.bar, c.bar), (s.dock, c.dock)] {
            let want = on && !full;
            if want != gfx::visible(h) {
                if want { gfx::show(h, false) } else { gfx::fade_out(h) }
            }
        }
        poke(s.bar, 0);
        poke(s.dock, 0);
    });
}

fn fullscreen_app() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        if h.is_invalid() || GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let (w, hh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let covers = r.left <= 0 && r.top <= 0 && r.right >= w && r.bottom >= hh;
        covers && !matches!(class(h).as_str(), "Progman" | "WorkerW" | "NOIR" | "Windows.UI.Core.CoreWindow")
    }
}

extern "system" fn on_window_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    unsafe {
        if obj != 0 || child != 0 || GetAncestor(h, GA_ROOT) != h {
            return;
        }
        if ev == EVENT_OBJECT_CREATE || ev == EVENT_OBJECT_SHOW {
            match class(h).as_str() {
                "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => enforce(),
                "CabinetWClass" if ev == EVENT_OBJECT_CREATE => {
                    let h = h.0 as isize;
                    std::thread::spawn(move || redirect_explorer(h));
                }
                _ => {}
            }
        }
        // Events come in bursts; one refresh afterwards is enough.
        let hub = apps::hwnd(HUB.load(Relaxed));
        SetTimer(Some(hub), T_WINDOWS, 50, None);
    }
}

/// Swaps an Explorer folder window for NOIR Files. Explorer views that are not plain folders, such as Control Panel
/// or a zip file, stay as they are.
// shortcut: "Show in folder" opens the folder without selecting the file, read Document.SelectedItems if that matters.
fn redirect_explorer(hwnd: isize) {
    let find = || -> Result<Option<(IWebBrowser2, String)>> {
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            for i in 0..all.Count()? {
                let Ok(w) = all.Item(&VARIANT::from(i)).and_then(|d| d.cast::<IWebBrowser2>()) else { continue };
                if w.HWND()?.0 != hwnd {
                    continue;
                }
                let url = w.LocationURL()?;
                if !url.to_string().starts_with("file:") {
                    return Ok(None);
                }
                let (mut path, mut n) = ([0u16; 2048], 2048);
                PathCreateFromUrlW(&HSTRING::from(url.to_string()), PWSTR(path.as_mut_ptr()), &mut n, 0)?;
                return Ok(Some((w, String::from_utf16_lossy(&path[..n as usize]))));
            }
            Ok(None)
        }
    };
    unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(40));
        if let Ok(Some((window, path))) = find() {
            if std::path::Path::new(&path).is_dir() {
                apps::spawn_self(&["files", &path]);
                unsafe { _ = window.Quit() };
            }
            return;
        }
    }
}

// ---- Hiding what Windows draws -------------------------------------------------------------------------------------

/// Explorer's own taskbars, not NOIR's stand-in, across all monitors.
fn taskbars() -> Vec<HWND> {
    let ours = HUB.load(Relaxed);
    let mut v = vec![];
    for c in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut prev = None;
        while let Ok(h) = unsafe { FindWindowExW(None, prev, c, None) } {
            if h.0 as isize != ours {
                v.push(h);
            }
            prev = Some(h);
        }
    }
    v
}

fn desktop_icons() -> Option<HWND> {
    for c in [w!("Progman"), w!("WorkerW")] {
        let mut prev = None;
        while let Ok(h) = unsafe { FindWindowExW(None, prev, c, None) } {
            prev = Some(h);
            unsafe {
                if let Ok(v) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) {
                    return FindWindowExW(Some(v), None, w!("SysListView32"), None).ok();
                }
            }
        }
    }
    None
}

/// Asks for `take_over` without waiting for it.
fn enforce() {
    if let Some(tx) = ENFORCE.get() {
        _ = tx.try_send(());
    }
}

/// Changing another program's window waits for that program, so this never happens on the thread that draws.
fn enforcer(rx: Receiver<()>) {
    take_over();
    // Apps answer this by adding their tray icons again, now to NOIR.
    unsafe {
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
    }
    for () in rx {
        take_over();
    }
}

/// Puts the desktop into its NOIR state. Cheap when nothing has moved, so it also runs every second.
fn take_over() {
    unsafe {
        let real = taskbars();
        for &h in &real {
            let rgn = CreateRectRgn(0, 0, 0, 0);
            let empty = GetWindowRgn(h, rgn) == NULLREGION;
            _ = DeleteObject(rgn.into());
            if !empty {
                SetWindowRgn(h, Some(CreateRectRgn(0, 0, 0, 0)), true);
            }
            if IsWindowVisible(h).as_bool() {
                _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
        if let Some(h) = desktop_icons().filter(|&h| IsWindowVisible(h).as_bool()) {
            _ = ShowWindowAsync(h, SW_HIDE);
        }
        // Apps send tray icons to whichever Shell_TrayWnd is in front.
        let hub = apps::hwnd(HUB.load(Relaxed));
        if FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|h| h != hub) {
            _ = SetWindowPos(hub, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let c = cfg();
        let k = gfx::scale(hub);
        for m in monitors() {
            let mut want = m.rcMonitor;
            if m.dwFlags & MONITORINFOF_PRIMARY != 0 {
                want.top += if c.bar { (bar::HEIGHT * k) as i32 } else { 0 };
                want.bottom -= if c.dock { (dock::RESERVED * k) as i32 } else { 0 };
            }
            if m.rcWork != want {
                set_work_area(want);
            }
        }
    }
}

fn monitors() -> Vec<MONITORINFO> {
    extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            if GetMonitorInfoW(m, &mut mi).as_bool() {
                (*(l.0 as *mut Vec<MONITORINFO>)).push(mi);
            }
        }
        true.into()
    }
    let mut v = vec![];
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v
}

fn set_work_area(mut r: RECT) {
    unsafe { _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as _), Default::default()) };
    announce(SPI_SETWORKAREA.0 as usize, PCWSTR::null()); // SPIF_SENDCHANGE would wait for programs that hang.
}

/// `noir guard <pid> <work areas>`: waits for the shell to end, however it ends, then puts Windows back.
pub fn guard(args: &[String]) {
    let n: Vec<i32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let Some((&pid, work)) = n.split_first() else { return };
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid as u32) {
            WaitForSingleObject(p, INFINITE);
        }
    }
    restore(work);
}

pub fn restore(work: &[i32]) {
    unsafe {
        for h in taskbars() {
            SetWindowRgn(h, None, true);
            _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        if let Some(h) = desktop_icons() {
            _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
    }
    for r in work.chunks_exact(4) {
        set_work_area(RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] });
    }
    restore_theme();
}

// ---- Dark title bars and accent for every other app ----------------------------------------------------------------

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const BACKUP: &str = r"Software\NOIR\Backup";
const THEME_VALUES: [(&str, &str, u32); 5] = [
    (PERSONALIZE, "AppsUseLightTheme", 0),
    (PERSONALIZE, "SystemUsesLightTheme", 0),
    (DWM, "ColorPrevalence", 1),
    (DWM, "AccentColor", 0xff1c1c1c),
    (DWM, "AccentColorInactive", 0xff141414),
];

fn theme_apps() {
    let mut changed = false;
    for (key, name, dark) in THEME_VALUES {
        let now = get_dword(key, name);
        // A backup left by an earlier run holds the user's real value; never overwrite it with NOIR's.
        if get_str(BACKUP, name).is_none() {
            set_str(BACKUP, name, &now.map_or("none".into(), |v| v.to_string()));
        }
        if now != Some(dark) {
            set_dword(key, name, Some(dark));
            changed = true;
        }
    }
    if changed {
        announce_theme();
    }
}

fn restore_theme() {
    let mut changed = false;
    for (key, name, _) in THEME_VALUES {
        if let Some(old) = get_str(BACKUP, name) {
            set_dword(key, name, old.parse().ok());
            delete(BACKUP, name);
            changed = true;
        }
    }
    if changed {
        announce_theme();
    }
}

fn announce_theme() {
    announce(0, w!("ImmersiveColorSet"));
}

/// Tells every window that a Windows setting changed. `what` has to be a literal, as other threads read it.
fn announce(setting: usize, what: PCWSTR) {
    let l = what.0 as isize;
    let tell = move || unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(setting), LPARAM(l), SMTO_ABORTIFHUNG, 200, None);
    };
    // The shell must not wait on slow apps, but the short-lived guard process must not exit before they are told.
    if HUB.load(Relaxed) != 0 { _ = std::thread::spawn(tell) } else { tell() }
}

// ---- Start with Windows --------------------------------------------------------------------------------------------

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// What Windows runs at sign-in. An entry for another copy, such as an older version, does not count as on.
fn startup() -> String {
    format!("\"{}\"", apps::app().display())
}

pub fn autostart() -> bool {
    get_str(RUN, "NOIR").is_some_and(|s| s == startup())
}

pub fn set_autostart(on: bool) {
    if on { set_str(RUN, "NOIR", &startup()) } else { delete(RUN, "NOIR") }
}

// ---- Virtual desktops ----------------------------------------------------------------------------------------------

/// (how many, which one is current). Windows has no public API for this; Explorer keeps it in the registry.
pub fn desktops() -> (usize, usize) {
    const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
    let mut session = 0;
    unsafe { _ = ProcessIdToSessionId(std::process::id(), &mut session) };
    let read = |k: String, n| get_bin(&k, n, RRF_RT_REG_BINARY);
    let ids = read(format!(r"{EXPLORER}\VirtualDesktops"), "VirtualDesktopIDs").unwrap_or_default();
    let now = read(format!(r"{EXPLORER}\SessionInfo\{session}\VirtualDesktops"), "CurrentVirtualDesktop")
        .or_else(|| read(format!(r"{EXPLORER}\VirtualDesktops"), "CurrentVirtualDesktop"))
        .unwrap_or_default();
    ((ids.len() / 16).max(1), ids.chunks_exact(16).position(|c| c == now).unwrap_or(0))
}

/// Switches to desktop `n`, creating it first if there are not that many, through Windows' own shortcuts.
pub fn go_to_desktop(n: usize) {
    let (count, now) = desktops();
    let (key, times) = desktop_steps(count, now, n);
    let press = [(VK_LWIN, true), (VK_CONTROL, true), (key, true), (key, false), (VK_CONTROL, false), (VK_LWIN, false)];
    for _ in 0..times {
        send_keys(&press);
    }
}

fn desktop_steps(count: usize, now: usize, to: usize) -> (VIRTUAL_KEY, usize) {
    if to >= count {
        (VK_D, to + 1 - count)
    } else if to > now {
        (VK_RIGHT, to - now)
    } else {
        (VK_LEFT, now - to)
    }
}

// ---- Keyboard ------------------------------------------------------------------------------------------------------

/// (key, pressed) pairs, invisible to NOIR's own hook.
pub fn send_keys(keys: &[(VIRTUAL_KEY, bool)]) {
    let input: Vec<INPUT> = keys
        .iter()
        .map(|&(vk, down)| {
            let extended = matches!(vk, VK_LWIN | VK_RWIN | VK_LEFT | VK_RIGHT);
            let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            let ki = KEYBDINPUT { wVk: vk, dwFlags: flags, dwExtraInfo: OURS, ..Default::default() };
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
        })
        .collect();
    unsafe { SendInput(&input, size_of::<INPUT>() as i32) };
}

/// Brings a window to the front from anywhere.
pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            _ = ShowWindowAsync(h, SW_RESTORE);
        }
        // Windows only lets the process behind the latest input change the foreground window.
        let nudge = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[nudge], size_of::<INPUT>() as i32);
        _ = SetForegroundWindow(h);
    }
}

thread_local! {
    /// Win is held and nothing else has been pressed with it.
    static LONE_WIN: Cell<bool> = const { Cell::new(false) };
    static ALT_TAB: Cell<bool> = const { Cell::new(false) };
}

/// The hook gets its own thread so a busy shell can never delay typing.
fn keyboard_thread() {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        // shortcut: not called while an elevated window has focus, needs a signed uiAccess build to cover those.
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(inst.into()), 0).is_ok() {
            gfx_loop();
        }
    }
}

/// What a key pressed with Win alone does in NOIR. `None` leaves it to Windows.
fn win_shortcut(vk: VIRTUAL_KEY) -> Option<Option<(Cmd, isize)>> {
    Some(match vk {
        VK_E => Some((Cmd::Files, 0)),
        VK_I => Some((Cmd::Settings, 0)),
        VK_S | VK_Q | VK_X => Some((Cmd::Launcher, 0)),
        VK_B | VK_T => None, // Would move focus into the hidden taskbar.
        VIRTUAL_KEY(n @ 0x31..=0x39) => Some((Cmd::Dock, (n - 0x31) as isize)),
        _ => return None,
    })
}

extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if code >= 0 && k.dwExtraInfo != OURS && swallow(VIRTUAL_KEY(k.vkCode as u16), k.flags.0 & LLKHF_UP.0 == 0) {
            return LRESULT(1);
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Acts on a key and returns whether to keep it from everyone else.
fn swallow(vk: VIRTUAL_KEY, down: bool) -> bool {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) < 0 };
    let win = held(VK_LWIN) || held(VK_RWIN);
    let (ctrl, alt, shift) = (held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT));
    match vk {
        VK_LWIN | VK_RWIN if down => {
            if !win {
                LONE_WIN.set(!(ctrl || alt || shift));
            }
            false
        }
        VK_LWIN | VK_RWIN => {
            // Release Win ourselves, with a dummy key before it, so the stock Start menu never opens.
            send_keys(&[(NOTHING_KEY, true), (NOTHING_KEY, false), (vk, false)]);
            if LONE_WIN.replace(false) {
                post(Cmd::Launcher, 0);
            }
            true
        }
        VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE => {
            if down {
                post(Cmd::Volume, if vk == VK_VOLUME_UP { 2 } else if vk == VK_VOLUME_DOWN { -2 } else { 0 });
            }
            true
        }
        VK_LMENU | VK_RMENU | VK_MENU if !down => {
            if ALT_TAB.replace(false) {
                post(Cmd::Commit, 0);
            }
            false
        }
        _ if !down => false,
        VK_TAB if alt && !win && !ctrl => {
            if !ALT_TAB.replace(true) {
                send_keys(&[(NOTHING_KEY, true), (NOTHING_KEY, false)]); // Alt alone would open the app's menu bar.
            }
            post(Cmd::Switch, if shift { -1 } else { 1 });
            true
        }
        VK_ESCAPE if ALT_TAB.get() => {
            ALT_TAB.set(false);
            post(Cmd::Cancel, 0);
            true
        }
        VK_ESCAPE if ctrl && !shift && !alt => {
            post(Cmd::Launcher, 0);
            true
        }
        _ => {
            LONE_WIN.set(false);
            if !win || ctrl || alt || shift {
                return false;
            }
            let Some(action) = win_shortcut(vk) else { return false };
            if let Some((c, arg)) = action {
                post(c, arg);
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_survive_the_message_queue() {
        for c in CMDS {
            assert_eq!(CMDS[c as usize], c);
        }
    }

    #[test]
    fn desktop_switching() {
        assert_eq!(desktop_steps(1, 0, 2), (VK_D, 2)); // Create two, landing on the third.
        assert_eq!(desktop_steps(3, 0, 2), (VK_RIGHT, 2));
        assert_eq!(desktop_steps(3, 2, 1), (VK_LEFT, 1));
        assert_eq!(desktop_steps(3, 1, 1).1, 0);
    }

    #[test]
    fn only_shell_shortcuts_are_taken() {
        assert_eq!(win_shortcut(VK_E), Some(Some((Cmd::Files, 0))));
        assert_eq!(win_shortcut(VK_3), Some(Some((Cmd::Dock, 2))));
        for k in [VK_L, VK_R, VK_D, VK_V, VK_TAB, VK_0] {
            assert_eq!(win_shortcut(k), None);
        }
    }
}
