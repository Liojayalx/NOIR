//! Taking over from the Windows 10 shell, and giving it back.
//!
//! Explorer keeps running underneath, because Store apps, notifications and virtual desktops live in it. Its taskbar
//! is not auto-hidden (that is what makes it pop back up on hover): it is hidden *and* given an empty window region,
//! so even if Explorer shows it again there is no pixel of it to see or touch.
use crate::{
    apps::{self, class},
    config::{self, cfg, delete, get_bin, get_dword, get_str, set_dword, set_str},
    gfx::{self, M_POKE, redraw},
    media, notes, sys, taskband, tray,
    views::{bar, calendar, clip, dock, emoji, layouts, notes as note_views, preview, sound, suite, switcher},
};
use std::{
    cell::{Cell, OnceCell},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
        mpsc::*,
    },
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Registry::*,
        RemoteDesktop::ProcessIdToSessionId, SystemInformation::*, Threading::*, Variant::VARIANT,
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
    Calendar,
    Sound,
    Notes,
    /// The tray icons that do not fit in the bar.
    More,
    Clipboard,
    Emoji,
    Layouts,
    /// All windows at a glance.
    Overview,
    /// Keeps the window in use above the others, or no longer.
    OnTop,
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
    /// A notification has come, changed or gone.
    Toast,
    Config,
    Quit,
}
const CMDS: [Cmd; 22] = [
    Cmd::Launcher,
    Cmd::Settings,
    Cmd::Files,
    Cmd::Suite,
    Cmd::Calendar,
    Cmd::Sound,
    Cmd::Notes,
    Cmd::More,
    Cmd::Clipboard,
    Cmd::Emoji,
    Cmd::Layouts,
    Cmd::Overview,
    Cmd::OnTop,
    Cmd::Dock,
    Cmd::Switch,
    Cmd::Commit,
    Cmd::Cancel,
    Cmd::Volume,
    Cmd::Stats,
    Cmd::Toast,
    Cmd::Config,
    Cmd::Quit,
];

/// Class of the window that takes orders. NOIR.exe looks for it too.
const HUB_CLASS: PCWSTR = w!("NOIR.Desktop");
const M_CMD: u32 = WM_APP + 50;
/// The settings app changed something under HKCU\Software\NOIR.
const M_RELOAD: u32 = WM_APP + 51;
/// Explorer is ready (1) or gone (0).
const M_EXPLORER: u32 = WM_APP + 52;
const T_SECOND: usize = 1;
const T_WINDOWS: usize = 2;
/// Marks input NOIR injected itself, so its own keyboard hook lets it through.
const OURS: usize = 0x4e4f4952;
/// An unassigned key. Pressing it while Win or Alt is held stops Windows treating that as a lone tap.
const NOTHING_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

static HUB: AtomicIsize = AtomicIsize::new(0);
/// The stand-in taskbar window that apps send their tray icons to. 0 while Explorer is starting.
static TRAY: AtomicIsize = AtomicIsize::new(0);
/// The event that the desktop sets every second, for the guard.
static ALIVE: AtomicIsize = AtomicIsize::new(0);
const ALIVE_NAME: PCWSTR = w!("NOIR.Alive");
/// A fullscreen game or video hides the bar and dock, so NOIR does as little as it can until it is gone.
static QUIET: AtomicBool = AtomicBool::new(false);
/// Wakes the worker that keeps Windows' own desktop away.
static ENFORCE: OnceLock<SyncSender<()>> = OnceLock::new();

struct Surfaces {
    bar: HWND,
    dock: HWND,
    suite: HWND,
    switcher: HWND,
    osd: HWND,
    calendar: HWND,
    sound: HWND,
    notes: HWND,
    toast: HWND,
    more: HWND,
    preview: HWND,
    clip: HWND,
    emoji: HWND,
    layouts: HWND,
}
thread_local! {
    static SURFACES: OnceCell<Surfaces> = const { OnceCell::new() };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static SHELL_HOOK: Cell<u32> = const { Cell::new(0) };
    /// The size of the screen, and since when.
    static SCREEN: Cell<((i32, i32), u64)> = const { Cell::new(((0, 0), 0)) };
    /// The fullscreen window that had the focus last.
    static FULL: Cell<isize> = const { Cell::new(0) };
    /// Explorer did not answer in time; it is left alone until the next second.
    static EXPLORER_SLOW: Cell<bool> = const { Cell::new(false) };
}

pub fn quiet() -> bool {
    QUIET.load(Relaxed)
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
            .flat_map(|m| [free_of_taskbars(m.rcMonitor), m.rcWork])
            .flat_map(|r| [r.left, r.top, r.right, r.bottom])
            .map(|n| n.to_string())
            .collect();
        let pid = std::process::id().to_string();
        ALIVE.store(CreateEventW(None, false, false, ALIVE_NAME)?.0 as isize, Relaxed);
        let mut args = vec!["guard", &pid];
        args.extend(work.iter().map(String::as_str));
        apps::spawn_self(&args);

        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(hub_proc),
            hInstance: inst,
            lpszClassName: HUB_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(tray_proc), lpszClassName: w!("Shell_TrayWnd"), ..wc });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain_proc), lpszClassName: w!("TrayNotifyWnd"), ..wc });
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        SHELL_HOOK.set(RegisterWindowMessageW(w!("SHELLHOOK")));
        let ex = WS_EX_TOOLWINDOW;
        let hub = CreateWindowExW(ex, HUB_CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        _ = RegisterShellHookWindow(hub);

        let preview = preview::create();
        let s = Surfaces {
            bar: bar::create(),
            dock: dock::create(preview),
            suite: suite::create(),
            switcher: switcher::create(),
            osd: switcher::create_osd(),
            calendar: calendar::create(),
            sound: sound::create(),
            notes: note_views::create(),
            toast: note_views::create_toast(),
            more: bar::create_more(),
            preview,
            clip: clip::create(),
            emoji: emoji::create(),
            layouts: layouts::create(),
        };
        _ = SURFACES.with(|c| c.set(s));
        HUB.store(hub.0 as isize, Relaxed);

        std::thread::spawn(keyboard_thread);
        sys::watch();
        media::watch();
        notes::watch();
        let (tx, rx) = sync_channel(1); // One waiting request covers all that follow.
        _ = ENFORCE.set(tx);
        std::thread::spawn(move || enforcer(rx));
        std::thread::spawn(watch_explorer);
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
            M_CMD => {
                if let Some(&c) = CMDS.get(w.0) {
                    with(|s| command(s, c, l.0));
                }
            }
            M_RELOAD => config::announce(),
            WM_COPYDATA => {
                // The drawer has something for the dock or asks for a panel, or the settings know how the switches are.
                let d = &*(l.0 as *const COPYDATASTRUCT);
                if !d.lpData.is_null() {
                    let text = std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2);
                    match String::from_utf16_lossy(text).split_once(' ').unwrap_or_default() {
                        ("pin", key) => dock::pin(key.into(), usize::MAX),
                        ("show", "emoji") => post(Cmd::Emoji, 0),
                        ("quick", all) => {
                            note_views::set_quick(all);
                            with(|s| poke(s.notes, 1));
                        }
                        _ => {}
                    }
                }
                return LRESULT(1);
            }
            WM_CLOSE => PostQuitMessage(0), // The rest of NOIR is closing.
            WM_TIMER if w.0 == T_SECOND => {
                _ = SetEvent(HANDLE(ALIVE.load(Relaxed) as _));
                // A window that only changes its size causes no event.
                if fullscreen_app() != quiet() {
                    windows_changed();
                }
                EXPLORER_SLOW.set(false);
                with(|s| {
                    // In case the Alt key went up where the hook could not see it, such as on the lock screen.
                    if gfx::visible(s.switcher) && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 {
                        poke(s.switcher, switcher::COMMIT);
                    }
                    if quiet() {
                        return;
                    }
                    enforce();
                    if tray::prune() {
                        redraw(s.bar);
                    }
                    taskband::prune();
                    stay_in_front(s);
                });
            }
            WM_TIMER => {
                _ = KillTimer(Some(h), T_WINDOWS);
                windows_changed();
            }
            M_EXPLORER => stand_in(w.0 != 0),
            WM_DISPLAYCHANGE => _ = SetTimer(Some(h), T_WINDOWS, 50, None),
            _ if msg == TASKBAR_CREATED.get() && msg != 0 => {
                EXPLORER_READY.store(true, Relaxed);
                enforce()
            }
            _ if msg == SHELL_HOOK.get() && msg != 0 => {
                let on = match w.0 as u32 {
                    HSHELL_FLASH => true,
                    HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED => false,
                    _ => return LRESULT(0),
                };
                if taskband::attention(HWND(l.0 as _), on) {
                    with(|s| redraw(s.dock));
                }
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        LRESULT(0)
    }
}

/// A window wants attention. The other one that activates is for fullscreen programs.
const HSHELL_FLASH: u32 = HSHELL_HIGHBIT | 6;
const HSHELL_RUDEAPPACTIVATED: u32 = HSHELL_HIGHBIT | HSHELL_WINDOWACTIVATED;

extern "system" fn plain_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, msg, w, l) }
}

/// Puts up or takes down the window that apps take for the taskbar.
fn stand_in(up: bool) {
    unsafe {
        let old = TRAY.swap(0, Relaxed);
        if old != 0 {
            _ = DestroyWindow(apps::hwnd(old));
        }
        if !up {
            return;
        }
        let (ex, inst) = (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, GetModuleHandleW(None).unwrap_or_default());
        let class = w!("Shell_TrayWnd");
        let Ok(h) = CreateWindowExW(ex, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else {
            return;
        };
        // Programs look here for the window to tell about progress and badges.
        _ = SetPropW(h, TASK_BAND, Some(HANDLE(h.0)));
        _ = CreateWindowExW(Default::default(), NOTIFY_CLASS, w!(""), WS_CHILD, 0, 0, 0, 0, Some(h), None, None, None);
        TRAY.store(h.0 as isize, Relaxed);
        // Apps answer this by adding their tray icons again, now to NOIR.
        _ = SendNotifyMessageW(HWND_BROADCAST, TASKBAR_CREATED.get(), WPARAM(0), LPARAM(0));
    }
}
const TASK_BAND: PCWSTR = w!("TaskbandHWND");
const NOTIFY_CLASS: PCWSTR = w!("TrayNotifyWnd");

/// Some apps open their tray menu where the taskbar window is, or its part with the icons.
fn place_stand_in(bar: HWND) {
    let (h, mut r) = (apps::hwnd(TRAY.load(Relaxed)), RECT::default());
    unsafe {
        if !h.is_invalid() && GetWindowRect(bar, &mut r).is_ok() {
            let (w, hh) = (r.right - r.left, r.bottom - r.top);
            gfx::place(h, r.left, r.top, w, hh);
            if let Ok(c) = FindWindowExW(Some(h), None, NOTIFY_CLASS, None) {
                gfx::place(c, w * 2 / 3, 0, w / 3, hh);
            }
        }
    }
}

extern "system" fn tray_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COPYDATA => {
                let cds = &*(l.0 as *const COPYDATASTRUCT);
                if let Some((what, icon)) = tray::rect_wanted(cds) {
                    let mut at = None;
                    // One that does not fit is behind a button of the bar.
                    let (id, more) = (bar::TRAY + icon, bar::MORE);
                    let open = |s: &Surfaces| Some(s.more).filter(|&h| gfx::visible(h)).and_then(|h| gfx::rect_of(h, id));
                    with(|s| at = gfx::rect_of(s.bar, id).or_else(|| open(s)).or_else(|| gfx::rect_of(s.bar, more)));
                    if let Some(r) = at {
                        let (x, y) = if what == 1 { (r.left, r.top) } else { (r.right - r.left, r.bottom - r.top) };
                        return LRESULT(((x as u32 & 0xffff) | (y as u32) << 16) as i32 as isize);
                    }
                }
                let handled = tray::receive(cds);
                let result = pass_on(false, msg, w, l);
                if handled {
                    with(|s| redraw(s.bar));
                    return LRESULT(1);
                }
                LRESULT(result)
            }
            WM_CLOSE => LRESULT(0),
            _ if taskband::MESSAGES.contains(&msg) => {
                if taskband::receive(msg, w, l) {
                    with(|s| redraw(s.dock));
                }
                LRESULT(pass_on(true, msg, w, l))
            }
            _ if msg == SHELL_HOOK.get() && msg != 0 => {
                if taskband::tab(w.0, l.0) {
                    with(|s| poke(s.dock, 0));
                }
                LRESULT(pass_on(true, msg, w, l))
            }
            // Questions, such as whether a notification is welcome now, and orders, such as to minimise every window.
            WM_COMMAND | WM_USER..=0x7fff => LRESULT(pass_on(false, msg, w, l)),
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

/// Hands a message on to Explorer's taskbar, or the task band in it, and returns the answer.
// shortcut: Explorer misses icon changes while it is stuck, resend them if that shows after leaving NOIR.
fn pass_on(band: bool, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    let mut result = 0;
    unsafe {
        let real = taskbars().first().copied().filter(|_| !EXPLORER_SLOW.get());
        let to = if band { real.map(|h| HWND(GetPropW(h, TASK_BAND).0)).filter(|h| !h.is_invalid()) } else { real };
        if let Some(to) = to {
            // Without SMTO_BLOCK every message that arrives meanwhile starts the 250 ms again.
            let sent = SendMessageTimeoutW(to, msg, w, l, SMTO_ABORTIFHUNG | SMTO_BLOCK, 250, Some(&mut result));
            EXPLORER_SLOW.set(sent.0 == 0);
        }
    }
    result as isize
}

/// Explorer has said that its taskbar can take what programs send to it.
static EXPLORER_READY: AtomicBool = AtomicBool::new(false);

/// How long the program behind a window has been running, in milliseconds.
fn age(h: HWND) -> Option<u64> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, apps::pid(h)).ok()?;
        let [mut start, mut a, mut b, mut c] = [FILETIME::default(); 4];
        let read = GetProcessTimes(p, &mut start, &mut a, &mut b, &mut c);
        _ = CloseHandle(p);
        read.ok().map(|_| sys::ticks(GetSystemTimeAsFileTime()).saturating_sub(sys::ticks(start)) / 10_000)
    }
}

/// Explorer becomes the whole shell, virtual desktops included, only if it finds no other taskbar window while it
/// starts. So the stand-in goes when Explorer ends and comes back once the next one is ready. On Windows 11 Explorer
/// crashes if anything for its taskbar is passed on to it before that.
fn watch_explorer() {
    let tell = |up| unsafe {
        _ = PostMessageW(Some(apps::hwnd(HUB.load(Relaxed))), M_EXPLORER, WPARAM(up), LPARAM(0));
    };
    // It may have said so before NOIR listened. Then its age has to do.
    let mut enough = 5_000;
    loop {
        let taskbar = loop {
            if let Some(&t) = taskbars().first()
                && unsafe { !GetShellWindow().is_invalid() }
                && (EXPLORER_READY.load(Relaxed) || age(t).is_some_and(|a| a > enough))
            {
                break t;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        tell(1);
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(taskbar, Some(&mut pid));
            let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return };
            WaitForSingleObject(p, INFINITE);
            _ = CloseHandle(p);
        }
        EXPLORER_READY.store(false, Relaxed);
        tell(0);
        enough = 60_000;
    }
}

fn command(s: &Surfaces, c: Cmd, arg: isize) {
    let toggle = |h| if gfx::visible(h) { gfx::fade_out(h) } else { poke(h, 0) };
    match c {
        Cmd::Launcher => {
            say("launcher ordered");
            apps::launch(apps::LAUNCHER)
        }
        Cmd::Settings => apps::launch(apps::SETTINGS),
        Cmd::Files => apps::launch(apps::FILES),
        Cmd::Suite => toggle(s.suite),
        Cmd::Calendar => toggle(s.calendar),
        Cmd::Sound => toggle(s.sound),
        Cmd::Notes => toggle(s.notes),
        Cmd::More => toggle(s.more),
        Cmd::Clipboard => toggle(s.clip),
        Cmd::Emoji => toggle(s.emoji),
        Cmd::Layouts => toggle(s.layouts),
        Cmd::Overview => poke(s.switcher, switcher::ALL),
        Cmd::OnTop => {
            let osd = s.osd.0 as isize;
            switcher::message(toggle_on_top());
            // The window moves up a moment later, and the message belongs above it.
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(100));
                poke(apps::hwnd(osd), 0);
            });
        }
        Cmd::Dock => {
            if quiet() {
                poke(s.dock, 0); // It has not looked at the open windows for a while.
            }
            poke(s.dock, 1 + arg as usize)
        }
        Cmd::Switch => poke(s.switcher, if arg > 0 { switcher::NEXT } else { switcher::PREV }),
        Cmd::Commit => poke(s.switcher, switcher::COMMIT),
        Cmd::Cancel => poke(s.switcher, switcher::CANCEL),
        Cmd::Volume if arg == 0 => sys::order(sys::Order::Mute(true)),
        Cmd::Volume => sys::order(sys::Order::Volume(arg as f32, true)),
        Cmd::Stats => {
            redraw(s.bar);
            redraw(s.calendar);
            for h in [s.sound, s.notes, s.more] {
                if gfx::visible(h) {
                    poke(h, 1);
                }
            }
            redraw(s.toast);
            if arg != 0 && !owns_screen() {
                switcher::message("");
                poke(s.osd, 0);
            }
        }
        Cmd::Toast => poke(s.toast, 0),
        Cmd::Config => {
            apply_config();
            std::thread::spawn(|| apps::tell("theme"));
        }
        Cmd::Quit => unsafe {
            apps::tell("exit");
            PostQuitMessage(0)
        }, // The guard process puts Windows back.
    }
}

/// A game that has the screen to itself loses it to any window that is put over it.
fn owns_screen() -> bool {
    let state = unsafe { SHQueryUserNotificationState() };
    state.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE)
}

/// Opens a panel below a button of the bar, or in the corner if there is no bar.
pub fn below_bar(h: HWND, button: usize, (w, hh): (f32, f32)) {
    let m = gfx::monitor_rect(h, true);
    let corner = RECT { left: m.right, right: m.right, top: m.top, bottom: m.top };
    with(|s| {
        let at = gfx::rect_of(s.bar, button).filter(|_| gfx::visible(s.bar)).unwrap_or(corner);
        gfx::drop_down(h, at, w, hh);
    });
}

fn toggle_on_top() -> &'static str {
    unsafe {
        let h = GetForegroundWindow();
        if !apps::is_app_window(h) {
            return "No window in use";
        }
        let on = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0;
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        match SetWindowPos(h, Some(after), 0, 0, 0, 0, flags) {
            Err(_) => "Windows does not allow it for this window",
            Ok(()) if on => "Always on top",
            Ok(()) => "No longer on top",
        }
    }
}

fn apply_config() {
    let c = cfg();
    if c.theming { theme_apps() } else { restore_theme() }
    windows_changed();
}

fn windows_changed() {
    let c = cfg();
    let full = fullscreen_app();
    // A game that changes the resolution covers the new screen a moment later. The next seconds look again.
    let now = unsafe { GetTickCount64() };
    let size = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if SCREEN.get().0 != size {
        SCREEN.set((size, now));
    }
    if !full && quiet() && now - SCREEN.get().1 < 2000 {
        return;
    }
    QUIET.store(full, Relaxed);
    if !full {
        enforce();
    }
    with(|s| {
        for (h, on) in [(s.bar, c.bar), (s.dock, c.dock)] {
            let want = on && !full;
            if want != gfx::visible(h) {
                if want { gfx::show(h, false) } else { gfx::fade_out(h) }
            }
        }
        if full {
            return;
        }
        poke(s.bar, 0);
        poke(s.dock, 0);
        place_stand_in(s.bar);
        stay_in_front(s);
    });
}

/// A WinUI 3 app that opens can push the always-on-top windows of every program behind normal ones, still marked as
/// on top (microsoft-ui-xaml issue 9990).
fn stay_in_front(s: &Surfaces) {
    let on_top = |h| unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 };
    let above = |h: &HWND| unsafe { GetWindow(*h, GW_HWNDPREV).ok() };
    for h in [s.bar, s.dock, s.suite, s.switcher, s.osd, s.preview, s.toast] {
        // The limit is for windows that change places meanwhile.
        let behind = || std::iter::successors(above(&h), above).take(500).any(|w| !on_top(w) && apps::is_app_window(w));
        if gfx::visible(h) && (!on_top(h) || behind()) {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            unsafe { _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
        }
    }
}

/// Whether something covers the main screen. It still does while a window on another screen, or an overlay, has the
/// focus.
fn fullscreen_app() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if covers_screen(h) {
            FULL.set(h.0 as isize);
            return true;
        }
        let full = apps::hwnd(FULL.get());
        let screen = |h| MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        // The drawer and the suite are for use together with the bar and dock.
        let in_front = apps::title(h).starts_with("NOIR") || (apps::is_app_window(h) && screen(h) == screen(full));
        let still = covers_screen(full) && !in_front;
        if !still {
            FULL.set(0);
        }
        still
    }
}

fn covers_screen(h: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        if h.is_invalid() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        // A game on another virtual desktop, or what a screenshot tool puts over everything.
        if apps::cloaked(h) || is_overlay(h) {
            return false;
        }
        let (w, hh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let covers = r.left <= 0 && r.top <= 0 && r.right >= w && r.bottom >= hh;
        covers && !matches!(class(h).as_str(), "Progman" | "WorkerW" | "NOIR" | "Windows.UI.Core.CoreWindow")
    }
}

/// Always on top, but not a program of its own.
fn is_overlay(h: HWND) -> bool {
    let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32);
    let marks = WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    ex.contains(WS_EX_TOPMOST) && !ex.contains(WS_EX_APPWINDOW) && (ex.0 & marks.0 != 0 || apps::owned(h))
}

extern "system" fn on_window_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    unsafe {
        if obj != 0 || child != 0 || GetAncestor(h, GA_ROOT) != h {
            return;
        }
        if ev == EVENT_OBJECT_CREATE || ev == EVENT_OBJECT_SHOW {
            match class(h).as_str() {
                "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => enforce(),
                // Stands for an admin prompt until it is activated. The hidden taskbar would have flashed for it.
                "$$$Secure UAP Dummy Window Class For Interim Dialog" if !fullscreen_app() => {
                    allow_foreground();
                    SwitchToThisWindow(h, true); // It belongs to Windows itself, which refuses ShowWindow from NOIR.
                }
                "CabinetWClass" if ev == EVENT_OBJECT_CREATE => {
                    let h = h.0 as isize;
                    std::thread::spawn(move || redirect_explorer(h));
                }
                _ => {}
            }
        }
        match ev {
            EVENT_OBJECT_UNCLOAKED => notes::appeared(h),
            EVENT_OBJECT_SHOW => notes::shown(h),
            _ => {}
        }
        if ev == EVENT_OBJECT_CREATE || ev == EVENT_OBJECT_DESTROY {
            return; // Windows tells when a window shows or hides, also right before it is destroyed. Many never show.
        }
        // Tooltips and overlays come and go all the time, and never show in the dock. The desktop is a tool window too,
        // and a click on it does change which app is in use.
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let tool = ex.contains(WS_EX_TOOLWINDOW) && ev != EVENT_SYSTEM_FOREGROUND;
        if !ex.contains(WS_EX_APPWINDOW) && (tool || ex.contains(WS_EX_NOACTIVATE)) {
            return;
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
    let ours = TRAY.load(Relaxed);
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
    for () in rx {
        take_over();
        // Explorer can insist on its taskbar. Hiding it without a break has crashed Explorer elsewhere.
        std::thread::sleep(std::time::Duration::from_millis(50));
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
        let tray = apps::hwnd(TRAY.load(Relaxed));
        if !tray.is_invalid() && FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|h| h != tray) {
            _ = SetWindowPos(tray, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        if quiet() {
            return; // A new work area is announced to every window, and a game may stop to look.
        }
        let c = cfg();
        let k = gfx::scale(apps::hwnd(HUB.load(Relaxed)));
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

/// What Explorer's taskbars leave of a monitor.
fn free_of_taskbars(monitor: RECT) -> RECT {
    let auto_hide = get_bin(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3", "Settings", RRF_RT_REG_BINARY)
        .is_some_and(|b| b.get(8).is_some_and(|f| f & 1 != 0));
    let bars = if auto_hide { vec![] } else { taskbars() };
    let rects = bars.into_iter().filter_map(|h| {
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.ok().map(|()| r)
    });
    rects.fold(monitor, without)
}

/// `m` without the strip `bar` takes at one of its edges.
fn without(m: RECT, bar: RECT) -> RECT {
    let (l, t) = (bar.left.max(m.left), bar.top.max(m.top));
    let (r, b) = (bar.right.min(m.right), bar.bottom.min(m.bottom));
    if l >= r || t >= b {
        return m; // On another monitor.
    }
    match r - l >= b - t {
        true if t == m.top => RECT { top: b, ..m },
        true => RECT { bottom: t, ..m },
        false if l == m.left => RECT { left: r, ..m },
        false => RECT { right: l, ..m },
    }
}

/// What the guard ends a hanging desktop with.
const HUNG: u32 = 0xe04e4f49;
/// Ticks of the crashes so far, for the desktops and guards that follow.
const CRASHES: &str = "NOIR_CRASHES";

/// `noir guard <pid> <areas>`: waits for the shell to end, however it ends, and puts Windows back. After a crash it
/// starts the shell again. The areas are, per monitor, what the taskbar left free and what the work area was.
pub fn guard(args: &[String]) {
    let n: Vec<i32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let Some((&pid, work)) = n.split_first() else { return };
    let mut code = 0;
    unsafe {
        let rights = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
        if let Ok(p) = OpenProcess(rights, false, pid as u32) {
            let alive = CreateEventW(None, false, false, ALIVE_NAME).unwrap_or_default();
            // Counts from the first sign of life, as the start can take long on a busy PC.
            let mut silent = None;
            while WaitForSingleObject(p, 5000) == WAIT_TIMEOUT {
                silent = if WaitForSingleObject(alive, 0) == WAIT_OBJECT_0 { Some(0) } else { silent.map(|n| n + 1) };
                if silent == Some(4) {
                    _ = TerminateProcess(p, HUNG);
                }
            }
            _ = GetExitCodeProcess(p, &mut code);
        }
    }
    restore(work);
    // Without NOIR.exe, someone has already exited NOIR.
    if crashed(code) && unsafe { FindWindowExW(Some(HWND_MESSAGE), None, None, w!("NOIR.App")) }.is_ok() {
        let so_far = std::env::var(CRASHES).unwrap_or_default();
        if let (Some(all), Ok(exe)) = (one_more(&so_far, unsafe { GetTickCount64() }), std::env::current_exe()) {
            _ = std::process::Command::new(exe).env(CRASHES, all).spawn();
        }
    }
}

/// Whether a program ended by itself in a way it should not have. Task Manager and other programs that end it give 1 or
/// -1, and it stays closed then. 101 is a Rust panic.
fn crashed(code: u32) -> bool {
    code == 101 || (code >= 0x8000_0000 && code != u32::MAX)
}

/// Adds a crash to the list. `None` at the third in two minutes: starting again does not help.
fn one_more(so_far: &str, now: u64) -> Option<String> {
    let recent = so_far.split(',').filter(|t| t.parse().is_ok_and(|t: u64| now.saturating_sub(t) < 120_000));
    let all: Vec<String> = recent.map(String::from).chain([now.to_string()]).collect();
    (all.len() < 3).then(|| all.join(","))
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
    notes::give_back();
    let areas: Vec<RECT> =
        work.chunks_exact(4).map(|r| RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] }).collect();
    for m in monitors() {
        // The old work area is only right while the screen and the taskbar are as they were.
        let free = free_of_taskbars(m.rcMonitor);
        set_work_area(areas.chunks_exact(2).find(|a| a[0] == free).map_or(free, |a| a[1]));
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
/// Not Explorer about the work area: it would put its own back at once, and so on without end.
fn announce(setting: usize, what: PCWSTR) {
    extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let l = what.0 as isize;
    let owner = |h| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    let tell = move || unsafe {
        let explorer = taskbars().first().filter(|_| setting == SPI_SETWORKAREA.0 as usize).map(|&t| owner(t));
        let mut all: Vec<HWND> = vec![];
        _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        for h in all.into_iter().filter(|&h| Some(owner(h)) != explorer) {
            SendMessageTimeoutW(h, WM_SETTINGCHANGE, WPARAM(setting), LPARAM(l), SMTO_ABORTIFHUNG, 200, None);
        }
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
    let one = |&(vk, down): &(VIRTUAL_KEY, bool)| {
        let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        if matches!(vk, VK_LWIN | VK_RWIN | VK_LEFT | VK_RIGHT) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() }
    };
    send(keys.iter().map(one).collect());
}

/// Waits until the window that was in use has the keyboard again, after a panel of NOIR has closed. Not for the panel's own thread.
pub fn until_back() {
    let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
    for _ in 0..50 {
        if apps::pid(unsafe { GetForegroundWindow() }) != std::process::id() {
            break;
        }
        wait(20);
    }
    wait(100); // It has to hear of it too.
}

/// Types a text into the window in use, as a keyboard with these characters on it would.
pub fn type_text(s: &str) {
    let one = |c: u16| {
        let key = KEYBDINPUT { wScan: c, dwFlags: KEYEVENTF_UNICODE, ..Default::default() };
        [key, KEYBDINPUT { dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, ..key }]
    };
    send(s.encode_utf16().flat_map(one).collect());
}

/// From a thread of its own: from inside the hook, every other program with a keyboard hook would have to time out first.
fn send(keys: Vec<KEYBDINPUT>) {
    static OUT: OnceLock<Sender<Vec<KEYBDINPUT>>> = OnceLock::new();
    let out = OUT.get_or_init(|| {
        let (tx, rx) = channel::<Vec<_>>();
        std::thread::spawn(move || {
            unsafe { _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
            for keys in rx {
                let one = |ki| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
                let input: Vec<_> = keys.into_iter().map(|k| one(KEYBDINPUT { dwExtraInfo: OURS, ..k })).collect();
                unsafe { SendInput(&input, size_of::<INPUT>() as i32) };
            }
        });
        tx
    });
    _ = out.send(keys);
}

/// Brings a window to the front from anywhere.
pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            _ = ShowWindowAsync(h, SW_RESTORE);
        }
        allow_foreground();
        _ = SetForegroundWindow(h);
    }
}

/// Windows only lets the process behind the latest input change the foreground window.
fn allow_foreground() {
    let nudge = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[nudge], size_of::<INPUT>() as i32) };
}

thread_local! {
    /// Win is held and nothing else has been pressed with it.
    static LONE_WIN: Cell<bool> = const { Cell::new(false) };
    /// When Win went down last, in milliseconds.
    static WIN_DOWN: Cell<u64> = const { Cell::new(0) };
    static ALT_TAB: Cell<bool> = const { Cell::new(false) };
    /// The key of a shortcut that is still down. Windows repeats it, which would open and close a panel all the time.
    static HELD: Cell<u16> = const { Cell::new(0) };
    /// The hook got a key since the last look.
    static HEARD: Cell<bool> = const { Cell::new(false) };
}

fn probe() -> &'static str {
    static P: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::var("NOIR_PROBE").unwrap_or_default());
    &P
}
pub fn say(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("noir-probe.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        _ = writeln!(f, "{} {s}", unsafe { GetTickCount64() } % 1_000_000);
    }
}

/// The hook gets its own thread so a busy shell can never delay typing.
fn keyboard_thread() {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        // Every key in every program waits for this thread, also while a game keeps all cores busy.
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        // shortcut: not called while an elevated window has focus, needs a signed uiAccess build to cover those.
        let set = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(inst.into()), 0);
        let mut hook = set();
        SetTimer(None, 0, 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            // Windows may remove a hook that answers too late, and does not say so. Setting it again for no reason
            // would take keys from a remote desktop window, which hooks the keyboard after NOIR.
            // Every key, as asking resets it.
            let pressed = (0x08..0xff).filter(|&k| GetAsyncKeyState(k) & 1 != 0).count() > 0;
            if pressed || HEARD.get() {
                say(&format!("tick, pressed {pressed}, heard {}", HEARD.get()));
            }
            if pressed && !HEARD.get()
                && let Ok(new) = set()
            {
                if let Ok(old) = std::mem::replace(&mut hook, Ok(new)) {
                    _ = UnhookWindowsHookEx(old);
                }
            }
            HEARD.set(false);
        }
    }
}

/// What a key pressed with Win alone does in NOIR. `None` leaves it to Windows.
fn win_shortcut(vk: VIRTUAL_KEY) -> Option<Option<(Cmd, isize)>> {
    Some(match vk {
        VK_E => Some((Cmd::Files, 0)),
        VK_I => Some((Cmd::Settings, 0)),
        VK_S | VK_Q | VK_X => Some((Cmd::Launcher, 0)),
        VK_A | VK_N => Some((Cmd::Notes, 0)),
        VK_V => Some((Cmd::Clipboard, 0)),
        VK_OEM_PERIOD => Some((Cmd::Emoji, 0)), // Win+; stays with Windows, whose panel has moving pictures.
        VK_Z => Some((Cmd::Layouts, 0)),
        VK_TAB => Some((Cmd::Overview, 0)),
        VK_B | VK_T => None, // Would move focus into the hidden taskbar.
        VIRTUAL_KEY(n @ 0x31..=0x39) => Some((Cmd::Dock, (n - 0x31) as isize)),
        _ => return None,
    })
}

extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let ours =
            code >= 0 && k.dwExtraInfo != OURS && swallow(VIRTUAL_KEY(k.vkCode as u16), k.flags.0 & LLKHF_UP.0 == 0);
        let late = GetTickCount().wrapping_sub(k.time);
        if late >= 100 {
            say(&format!("late {late}"));
        }
        HEARD.set(late < 200 || probe() == "old");
        if ours { LRESULT(1) } else { CallNextHookEx(None, code, w, l) }
    }
}

/// Acts on a key and returns whether to keep it from everyone else.
fn swallow(vk: VIRTUAL_KEY, down: bool) -> bool {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) < 0 };
    let win = held(VK_LWIN) || held(VK_RWIN);
    let (ctrl, alt, shift) = (held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT));
    match vk {
        VK_LWIN | VK_RWIN if down => {
            // A key that is held repeats after a second at most. If it seems held for longer, its release got lost, as
            // with Win+L on the lock screen, and this is a new press.
            let now = unsafe { GetTickCount64() };
            let last = WIN_DOWN.replace(now);
            if !win || now - last > 1100 {
                LONE_WIN.set(!(ctrl || alt || shift));
            }
            say(&format!("win down, lone {} (win {win} ctrl {ctrl} alt {alt} shift {shift}, last {})", LONE_WIN.get(), now - last));
            false
        }
        VK_LWIN | VK_RWIN => {
            // Release Win ourselves, with a dummy key before it, so the stock Start menu never opens.
            send_keys(&[(NOTHING_KEY, true), (NOTHING_KEY, false), (vk, false)]);
            say(&format!("win up, lone {}", LONE_WIN.get()));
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
        _ if !down => {
            if HELD.get() == vk.0 {
                HELD.set(0);
            }
            false
        }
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
        _ => {
            LONE_WIN.set(false);
            let action = match vk {
                VK_ESCAPE if ctrl && !shift && !alt => Some(Some((Cmd::Launcher, 0))),
                VK_T if win && ctrl && !shift && !alt => Some(Some((Cmd::OnTop, 0))),
                _ if win && !(ctrl || shift || alt) => win_shortcut(vk),
                _ => None,
            };
            let Some(action) = action else { return false };
            if HELD.replace(vk.0) != vk.0
                && let Some((c, arg)) = action
            {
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
    fn work_area_without_the_taskbar() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let m = r(0, 0, 1920, 1080);
        assert_eq!(without(m, r(0, 1040, 1920, 1080)), r(0, 0, 1920, 1040));
        assert_eq!(without(m, r(0, 0, 1920, 40)), r(0, 40, 1920, 1080));
        assert_eq!(without(m, r(0, 0, 62, 1080)), r(62, 0, 1920, 1080));
        assert_eq!(without(m, r(1858, 0, 1920, 1080)), r(0, 0, 1858, 1080));
        assert_eq!(without(m, r(-1920, 1040, 0, 1080)), m); // The monitor to the left.
    }

    #[test]
    fn crashes_are_counted() {
        assert!(crashed(0xc0000005) && crashed(101) && crashed(HUNG));
        assert!(!crashed(0) && !crashed(1) && !crashed(u32::MAX));
        let one = one_more("", 1_000).unwrap();
        let two = one_more(&one, 50_000).unwrap();
        assert_eq!(two, "1000,50000");
        assert_eq!(one_more(&two, 60_000), None);
        assert_eq!(one_more(&two, 130_000).unwrap(), "50000,130000");
        assert_eq!(one_more("rubbish", 5).unwrap(), "5");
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
        for k in [VK_L, VK_R, VK_D, VK_P, VK_OEM_1, VK_0] {
            assert_eq!(win_shortcut(k), None);
        }
    }
}
