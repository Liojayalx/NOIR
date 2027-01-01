//! Notifications. Windows decides which ones pop up and when. NOIR hides the window they pop up in, draws them itself,
//! and passes every click on to the hidden one, so each app reacts exactly as it always does. What NOIR cannot draw,
//! such as a field to type an answer into, stays with Windows.
use crate::{
    apps,
    config::cfg,
    shell::{Cmd, post, quiet},
};
use std::{
    sync::{
        LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI32, Ordering::Relaxed},
        mpsc::*,
    },
    time::{Duration, Instant, SystemTime},
};
use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access},
        NotificationKinds, ToastNotificationManager, UserNotification,
    },
    Win32::{
        Foundation::*,
        Storage::EnhancedStorage::PKEY_AppUserModel_ToastActivatorCLSID,
        System::{Com::*, SystemInformation::GetSystemTimeAsFileTime},
        UI::{Accessibility::*, Notifications::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

// ---- Pop-ups ---------------------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
pub struct Card {
    pub app: String,
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
}

impl Card {
    /// Whether this is the same notification. Its buttons go first when it goes.
    fn same(&self, other: &Card) -> bool {
        (&self.app, &self.title, &self.text) == (&other.app, &other.title, &other.text)
    }
}

pub enum Press {
    Open,
    Dismiss,
    Button(usize),
}

enum Banner {
    /// The window that notifications pop up in has appeared.
    Shown(isize),
    Press(Press),
}

static CARD: Mutex<Option<Card>> = Mutex::new(None);
static BANNERS: OnceLock<Sender<Banner>> = OnceLock::new();

pub fn card() -> Option<Card> {
    CARD.lock().unwrap().clone()
}

pub fn press(p: Press) {
    if let Some(tx) = BANNERS.get() {
        _ = tx.send(Banner::Press(p));
    }
}

/// What Windows calls the window that notifications pop up in, in the user's language.
static TITLE: LazyLock<String> = LazyLock::new(|| {
    let root = std::env::var("SystemRoot").unwrap_or_default();
    let name = r"Windows.UI.ShellCommon.pri?ms-resource://Windows.UI.ShellCommon/ActionCenter/AC_ToastCenter_Title";
    let mut b = [0u16; 128];
    let from = HSTRING::from(format!(r"@{{{root}\SystemResources\Windows.UI.ShellCommon\{name}}}"));
    unsafe { _ = SHLoadIndirectString(&from, &mut b, None) };
    String::from_utf16_lossy(&b).trim_end_matches('\0').to_string()
});
const CORE_WINDOW: PCWSTR = w!("Windows.UI.Core.CoreWindow");

fn is_banner(h: HWND) -> bool {
    let host = |h| apps::process_file(apps::pid(h)).is_some_and(|f| f.ends_with(r"\ShellExperienceHost.exe"));
    apps::class(h) == "Windows.UI.Core.CoreWindow" && !TITLE.is_empty() && apps::title(h) == *TITLE && host(h)
}

/// Whether NOIR's takes the place of Windows' own window now.
static STANDING_IN: AtomicBool = AtomicBool::new(false);

fn hide(h: HWND) {
    STANDING_IN.store(true, Relaxed);
    unsafe { _ = ShowWindowAsync(h, SW_HIDE) };
}

/// A window has come on screen. If it is Windows' own for notifications, NOIR's takes its place.
pub fn appeared(h: HWND) {
    if cfg().notes
        && !quiet()
        && is_banner(h)
        && let Some(tx) = BANNERS.get()
    {
        hide(h);
        _ = tx.send(Banner::Shown(h.0 as isize));
        look();
    }
}

/// A window was shown that was there before. Windows does that with its own when the next notification comes.
pub fn shown(h: HWND) {
    if STANDING_IN.load(Relaxed) && is_banner(h) {
        hide(h);
    }
}

/// In case NOIR ended while that window was hidden.
pub fn give_back() {
    unsafe {
        if let Ok(h) = FindWindowExW(None, None, CORE_WINDOW, &HSTRING::from(TITLE.as_str())) {
            _ = ShowWindowAsync(h, SW_SHOWNA);
        }
    }
}

/// A notification in the hidden window: the parts that can be pressed, and what it says.
struct Toast {
    open: IUIAutomationElement,
    dismiss: IUIAutomationElement,
    buttons: Vec<IUIAutomationElement>,
    card: Card,
}

struct Reader {
    uia: IUIAutomation,
    all: IUIAutomationCondition,
    wanted: IUIAutomationCacheRequest,
}

impl Reader {
    fn new() -> Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let wanted = uia.CreateCacheRequest()?;
            for p in [UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId] {
                wanted.AddProperty(p)?;
            }
            Ok(Reader { all: uia.CreateTrueCondition()?, uia, wanted })
        }
    }

    /// `None` if there is nothing yet, an error for something NOIR cannot stand in for.
    fn read(&self, h: HWND) -> Result<Option<Toast>> {
        let (mut open, mut dismiss, mut app) = (None, None, String::new());
        let (mut buttons, mut names, mut texts) = (vec![], vec![], vec![]);
        unsafe {
            let window = self.uia.ElementFromHandle(h)?;
            let found = window.FindAllBuildCache(TreeScope_Descendants, &self.all, &self.wanted)?;
            for i in 0..found.Length()? {
                let e = found.GetElement(i)?;
                let (id, name) = (e.CachedAutomationId()?.to_string(), e.CachedName()?.to_string());
                match (e.CachedControlType()?, id.as_str()) {
                    (_, "NormalToastView") if open.is_some() => break, // Another one below it.
                    (_, "NormalToastView") => open = Some(e),
                    (_, "SenderName") => app = name,
                    (_, "DismissButton") => dismiss = Some(e),
                    (_, "SettingsButton" | "VerbText") => {}
                    (t, _) if t == UIA_ButtonControlTypeId => {
                        buttons.push(e);
                        names.push(name);
                    }
                    (t, _) if t == UIA_TextControlTypeId => texts.push(name),
                    (t, _) if [UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_ProgressBarControlTypeId].contains(&t) => {
                        return Err(E_NOTIMPL.into());
                    }
                    _ => {}
                }
            }
        }
        texts.retain(|t| !t.trim().is_empty());
        let (Some(open), Some(dismiss), false) = (open, dismiss, texts.is_empty()) else { return Ok(None) };
        let title = texts.remove(0);
        Ok(Some(Toast { open, dismiss, buttons, card: Card { app, title, text: texts.join("\n"), buttons: names } }))
    }

    /// The same once it stays as it is, because its parts come and go one after the other. `old` is what was on show last:
    /// it can still be in the window for a second when that comes for the next one.
    fn steady(&self, h: HWND, old: Option<&Card>) -> Result<Option<Toast>> {
        let (mut before, mut empty) = (None, 0);
        for i in 0..if old.is_some() { 60 } else { 20 } {
            let toast = self.read(h)?;
            let card = toast.as_ref().map(|t| t.card.clone());
            empty += card.is_none() as u32;
            let gone = empty > 4 || i > 50 || !card.as_ref().zip(old).is_some_and(|(a, b)| a.same(b));
            if gone && card.is_some() && card == before {
                return Ok(toast);
            }
            before = card;
            std::thread::sleep(Duration::from_millis(40));
        }
        Ok(None)
    }
}

impl Toast {
    fn press(&self, p: Press) -> Result<()> {
        let e = match p {
            Press::Open => Some(&self.open),
            Press::Dismiss => Some(&self.dismiss),
            Press::Button(i) => self.buttons.get(i),
        };
        unsafe {
            let probe: u32 = std::env::var("NOIR_PROBE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
            let before = GetForegroundWindow();
            // Only the program behind the last click may bring another one to the front.
            if probe != 1 || e.is_none_or(|e| *e != self.dismiss) {
                _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            let r = e.ok_or(E_FAIL)?.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke();
            if probe >= 2 {
                std::thread::sleep(Duration::from_millis(40));
                let now = GetForegroundWindow();
                if is_banner(now) {
                    match probe {
                        2 => crate::shell::activate(before),
                        3 => SwitchToThisWindow(before, true),
                        4 => {
                            use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
                            let (me, it) = (GetCurrentThreadId(), GetWindowThreadProcessId(now, None));
                            _ = AttachThreadInput(me, it, true);
                            _ = SetForegroundWindow(before);
                            _ = AttachThreadInput(me, it, false);
                        }
                        _ => {
                            crate::shell::send_keys(&[
                                (windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0x87), true),
                                (windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0x87), false),
                            ]);
                            _ = SetForegroundWindow(before);
                        }
                    }
                }
            }
            r
        }
    }
}

fn show(card: Option<Card>) {
    let mut now = CARD.lock().unwrap();
    if *now != card {
        *now = card;
        post(Cmd::Toast, 0);
    }
}

fn stand_in(rx: Receiver<Banner>) -> Result<()> {
    let reader = Reader::new()?;
    // Finding out for the first time takes a moment.
    LazyLock::force(&TITLE);
    let mut last: Option<(Card, Instant)> = None;
    while let Ok(m) = rx.recv() {
        let Banner::Shown(h) = m else { continue };
        let h = apps::hwnd(h);
        hide(h); // Once more, in case it was given back just now.
        // Later than that it is the same notification once more.
        let old = last.as_ref().filter(|l| l.1.elapsed() < Duration::from_secs(2)).map(|l| &l.0);
        if let Ok(mut toast @ Some(_)) = reader.steady(h, old) {
            // One that was clicked takes a moment to go, and then there is nothing for another moment.
            let (mut done, mut empty) = (false, 0);
            while !apps::cloaked(h) {
                show(toast.as_ref().filter(|_| !done).map(|t| t.card.clone()));
                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(Banner::Press(p)) => {
                        done = true;
                        show(None);
                        _ = toast.as_ref().map(|t| t.press(p));
                    }
                    // An app can change it, and another can take its place.
                    _ => match reader.read(h) {
                        Ok(None) => {
                            empty += 1;
                            if empty > 1 {
                                toast = None;
                            }
                        }
                        Ok(Some(t)) if toast.as_ref().is_some_and(|o| o.card.same(&t.card)) => (toast, empty) = (Some(t), 0),
                        Ok(_) => match reader.steady(h, None) {
                            Ok(t @ Some(_)) => (toast, done, empty) = (t, false, 0),
                            Ok(None) => {}
                            Err(_) => break,
                        },
                        Err(_) => break,
                    },
                }
            }
            show(None);
            last = toast.map(|t| (t.card, Instant::now()));
        }
        // So that Windows can show the next one, or this one if it is nothing for NOIR.
        STANDING_IN.store(false, Relaxed);
        unsafe { _ = ShowWindowAsync(h, SW_SHOWNA) };
    }
    Ok(())
}

// ---- The list --------------------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    /// The app's id, for its icon and to open it.
    pub aumid: String,
    pub title: String,
    pub text: String,
    /// When it came, in 100 ns units since 1601.
    pub time: i64,
}

enum Order {
    Look,
    Remove(u32),
    Clear,
    Open(u32),
}

/// Newest first. `None` while Windows does not let NOIR read them.
static LIST: Mutex<Option<Vec<Note>>> = Mutex::new(None);
static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();

pub fn list() -> Option<Vec<Note>> {
    LIST.lock().unwrap().clone()
}

/// What Windows 11 calls "do not disturb": 0 lets notifications pop up, -1 is not known. It also turns it on by itself,
/// such as after an update, and only says so here.
static MODE: AtomicI32 = AtomicI32::new(-1);

pub fn mode() -> Option<i32> {
    Some(MODE.load(Relaxed)).filter(|&m| m >= 0)
}

/// What it is about to be, until Windows says so.
pub fn expect_mode(m: i32) {
    if mode().is_some() {
        MODE.store(m, Relaxed);
    }
}

pub fn count() -> Option<usize> {
    LIST.lock().unwrap().as_ref().map(Vec::len)
}

fn order(o: Order) {
    if let Some(tx) = ORDERS.get() {
        _ = tx.send(o);
    }
}

pub fn look() {
    order(Order::Look)
}

pub fn remove(id: u32) {
    order(Order::Remove(id))
}

pub fn clear() {
    order(Order::Clear)
}

pub fn open(id: u32) {
    order(Order::Open(id))
}

pub fn watch() {
    let ((tx, rx), (notes_tx, notes_rx)) = (channel(), channel());
    _ = BANNERS.set(tx);
    _ = ORDERS.set(notes_tx);
    let mta = || unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    std::thread::spawn(move || {
        mta();
        _ = stand_in(rx);
    });
    std::thread::spawn(move || {
        mta();
        _ = keep_list(notes_rx);
    });
}

/// When Windows last wrote down a notification. Asking for the list is slow, and makes Windows write as well.
fn stamp() -> [Option<(SystemTime, u64)>; 2] {
    static DIR: LazyLock<String> = LazyLock::new(|| std::env::var("LOCALAPPDATA").unwrap_or_default());
    ["wpndatabase.db", "wpndatabase.db-wal"].map(|f| {
        let m = std::fs::metadata(format!(r"{}\Microsoft\Windows\Notifications\{f}", *DIR)).ok()?;
        Some((m.modified().ok()?, m.len()))
    })
}

fn keep_list(rx: Receiver<Order>) -> Result<()> {
    let (from, toasts) = (Listener::Current()?, ToastNotificationManager::GetDefault()?);
    _ = toasts.NotificationModeChanged(&TypedEventHandler::new(|_, _| {
        look();
        Ok(())
    }));
    loop {
        let list = read_list(&from);
        let mode = toasts.NotificationMode().map_or(-1, |m| m.0);
        let changed = {
            let mut now = LIST.lock().unwrap();
            let changed = (MODE.swap(mode, Relaxed) != mode) | (*now != list);
            *now = list;
            changed
        };
        if changed {
            post(Cmd::Stats, 0);
        }
        std::thread::sleep(Duration::from_millis(500));
        let seen = stamp();
        let next = loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(o) => break o,
                Err(RecvTimeoutError::Timeout) if quiet() || stamp() == seen => {}
                Err(RecvTimeoutError::Timeout) => break Order::Look,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        };
        // It takes Windows a moment to forget one, but not the list on show.
        let forget = |id| LIST.lock().unwrap().iter_mut().for_each(|l| l.retain(|n| n.id != id));
        match next {
            Order::Look => {}
            Order::Remove(id) => {
                _ = from.RemoveNotification(id);
                forget(id);
            }
            Order::Clear => {
                for id in list_ids() {
                    _ = from.RemoveNotification(id);
                    forget(id);
                }
            }
            Order::Open(id) => {
                let note = LIST.lock().unwrap().iter().flatten().find(|n| n.id == id).cloned();
                if let Some(n) = note
                    && activate(&n).is_err()
                {
                    apps::launch(&format!("{}{}", apps::APPS_FOLDER, n.aumid));
                }
                _ = from.RemoveNotification(id);
                forget(id);
            }
        }
        post(Cmd::Stats, 0);
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn list_ids() -> Vec<u32> {
    LIST.lock().unwrap().iter().flatten().map(|n| n.id).collect()
}

fn read_list(from: &Listener) -> Option<Vec<Note>> {
    let allowed = from.GetAccessStatus().is_ok_and(|s| s == Access::Allowed)
        || from.RequestAccessAsync().and_then(|r| r.get()).is_ok_and(|s| s == Access::Allowed);
    let all = from.GetNotificationsAsync(NotificationKinds::Toast).ok().filter(|_| allowed)?.get().ok()?;
    let mut v: Vec<Note> = all.into_iter().filter_map(|n| read_note(&n).ok()).collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.time));
    Some(v)
}

fn read_note(n: &UserNotification) -> Result<Note> {
    let (info, mut lines) = (n.AppInfo()?, vec![]);
    for t in n.Notification()?.Visual()?.Bindings()?.GetAt(0)?.GetTextElements()? {
        lines.push(t.Text()?.to_string());
    }
    lines.retain(|t| !t.trim().is_empty());
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.DisplayInfo()?.DisplayName()?.to_string(),
        aumid: info.AppUserModelId()?.to_string(),
        title,
        text: lines.join(" "),
        time: n.CreationTime()?.UniversalTime,
    })
}

/// Tells an app that its notification was clicked, the way Windows does for apps that have registered for it. The
/// others are only opened.
fn activate(n: &Note) -> Result<()> {
    let id = HSTRING::from(&n.aumid);
    let toasts = ToastNotificationManager::GetDefault()?.History()?.GetHistoryWithId(&id)?;
    let is = |t: &windows::UI::Notifications::ToastNotification| {
        t.Content().and_then(|c| c.InnerText()).is_ok_and(|s| s.to_string().contains(&n.title))
    };
    let root = toasts.into_iter().find(is).ok_or(E_FAIL)?.Content()?.DocumentElement()?;
    let launch = root.GetAttribute(h!("launch"))?;
    if root.GetAttribute(h!("activationType"))?.to_string() == "protocol" {
        apps::launch(&launch.to_string());
        return Ok(());
    }
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!("{}{id}", apps::APPS_FOLDER)), None)?;
        let class = item.GetCLSID(&PKEY_AppUserModel_ToastActivatorCLSID)?;
        let app: INotificationActivationCallback = CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)?;
        _ = AllowSetForegroundWindow(ASFW_ANY);
        app.Activate(&id, &launch, &[])
    }
}

/// How long ago that was, in short.
pub fn ago(time: i64) -> String {
    let now = unsafe { GetSystemTimeAsFileTime() };
    since((now.dwHighDateTime as i64) << 32 | now.dwLowDateTime as i64, time)
}

fn since(now: i64, time: i64) -> String {
    match (now - time) / 600_000_000 {
        m if m < 1 => "now".into(),
        m if m < 60 => format!("{m} min"),
        m if m < 1440 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_since() {
        let ago = |minutes: i64| super::since(1_000_000_000_000_000, 1_000_000_000_000_000 - minutes * 600_000_000);
        assert_eq!([ago(0), ago(-5), ago(59), ago(60), ago(1439), ago(3000)], ["now", "now", "59 min", "1 h", "23 h", "2 d"]);
    }
}
