//! Clock, CPU, memory, network, battery, keyboard layout and volume.
use crate::shell::{Cmd, post, quiet};
use std::{
    cell::Cell,
    sync::{LazyLock, Mutex, OnceLock, mpsc::*},
    time::Duration,
};
use windows::Win32::{
    Foundation::*,
    Globalization::*,
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    System::{Com::*, Power::*, SystemInformation::*, Threading::GetSystemTimes, Time::*},
    UI::{
        Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
        WindowsAndMessaging::*,
    },
};
use windows::core::*;

#[derive(Clone, Default, PartialEq)]
pub struct Stats {
    pub clock: String,
    pub cpu: u32,
    pub ram: u32,
    pub net: Net,
    /// Percent, and whether on mains power. `None` on a desktop PC.
    pub battery: Option<(u32, bool)>,
    /// Minutes the battery lasts, when Windows has an idea.
    pub lasts: Option<u32>,
    /// Percent, and whether muted. `None` without an audio device.
    pub volume: Option<(u32, bool)>,
    /// The keyboard layout in use, such as "ENG", if there are several.
    pub layout: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Net {
    #[default]
    Offline,
    Wifi,
    Ethernet,
}

static STATS: LazyLock<Mutex<Stats>> = LazyLock::new(Default::default);
/// Work on its way to the worker.
static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();
thread_local! { static LAST_CPU: Cell<(u64, u64)> = const { Cell::new((0, 0)) }; }

pub enum Order {
    /// Changes the volume by this many percent; and whether to show the overlay.
    Volume(f32, bool),
    /// Turns the sound off or on, and whether to show the overlay.
    Mute(bool),
    /// Sets it, from 0 to 1.
    Level(f32),
    /// One app in the mixer: its volume, or `None` to toggle mute.
    Voice(String, Option<f32>),
    /// Plays through this device from now on.
    Output(String),
    /// Reads the mixer again.
    Mixer,
}

pub fn stats() -> Stats {
    STATS.lock().unwrap().clone()
}

/// Keeps `stats` fresh from its own thread: sound and network drivers can take seconds to answer.
pub fn watch() {
    let (tx, rx) = channel();
    _ = ORDERS.set(tx);
    std::thread::spawn(move || {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut order = None;
        loop {
            let mut overlay = false;
            let changed = match order {
                Some(o) => {
                    overlay = matches!(o, Order::Volume(_, true) | Order::Mute(true));
                    carry_out(o)
                }
                None if quiet() => false,
                None => refresh(),
            };
            if changed || overlay {
                post(Cmd::Stats, overlay as isize);
            }
            // On the full second, so that the clock is right. Not right after an order, as the load takes time to measure.
            let wait = 1010 - unsafe { GetLocalTime() }.wMilliseconds as u64;
            order = rx.recv_timeout(Duration::from_millis(if wait < 300 { wait + 1000 } else { wait })).ok();
            // A slider sends more than the device can take: only where it is now counts.
            while let Some(Order::Level(_) | Order::Voice(_, Some(_))) = &order {
                match rx.try_recv() {
                    Ok(next) if same_slider(order.as_ref(), &next) => order = Some(next),
                    Ok(next) => {
                        order.replace(next).map(carry_out);
                    }
                    Err(_) => break,
                }
            }
        }
    });
}

pub fn order(o: Order) {
    // What a slider shows follows the mouse at once, the device a moment later.
    match &o {
        Order::Level(v) => STATS.lock().unwrap().volume = Some(((v * 100.).round() as u32, false)),
        Order::Voice(key, Some(v)) => crate::mixer::shows(key, *v),
        _ => {}
    }
    if let Some(tx) = ORDERS.get() {
        _ = tx.send(o);
    }
}

fn same_slider(a: Option<&Order>, b: &Order) -> bool {
    match (a, b) {
        (Some(Order::Level(_)), Order::Level(_)) => true,
        (Some(Order::Voice(a, Some(_))), Order::Voice(b, Some(_))) => a == b,
        _ => false,
    }
}

fn carry_out(o: Order) -> bool {
    match o {
        Order::Volume(step, _) => return set_volume(Some(step)),
        Order::Mute(_) => return set_volume(None),
        Order::Level(v) => {
            _ = endpoint().and_then(|e| unsafe {
                e.SetMute(false, std::ptr::null())?;
                e.SetMasterVolumeLevelScalar(v, std::ptr::null())
            });
            STATS.lock().unwrap().volume = volume();
        }
        Order::Voice(key, level) => crate::mixer::set(&key, level),
        Order::Output(id) => crate::mixer::set_output(&id),
        Order::Mixer => {}
    }
    crate::mixer::read();
    true
}

/// Returns whether anything the bar shows has changed.
fn refresh() -> bool {
    let (battery, lasts) = battery();
    let (clock, layout) = (clock(), layout());
    let s = Stats { clock, cpu: cpu(), ram: ram(), net: net(), battery, lasts, volume: volume(), layout };
    let mut old = STATS.lock().unwrap();
    let changed = *old != s;
    *old = s;
    changed
}

fn clock() -> String {
    let now = unsafe { GetLocalTime() };
    let seconds = if crate::config::cfg().seconds { Default::default() } else { TIME_NOSECONDS };
    format!("{}, {}", date(&now, w!("ddd d MMM")), time_of(&now, seconds))
}

/// A day in the user's language. A null format is their long one.
pub fn date(t: &SYSTEMTIME, format: PCWSTR) -> String {
    let mut b = [0u16; 96];
    let flags = if format.is_null() { DATE_LONGDATE } else { Default::default() };
    let n = unsafe { GetDateFormatEx(None, flags, Some(t), format, Some(&mut b), None) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

pub fn time(t: &SYSTEMTIME) -> String {
    time_of(t, TIME_NOSECONDS)
}

fn time_of(t: &SYSTEMTIME, how: TIME_FORMAT_FLAGS) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(None, how, Some(t), None, Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// Something about the user's language and region.
pub fn locale(of: PCWSTR, what: u32) -> String {
    let mut b = [0u16; 96];
    let n = unsafe { GetLocaleInfoEx(of, what, Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// The layout of the window in use.
fn current_layout() -> HKL {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) }
}

fn layouts() -> Vec<HKL> {
    let mut v = [HKL::default(); 32];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut v)) };
    v[..n.max(0) as usize].to_vec()
}

fn layout() -> String {
    if layouts().len() < 2 {
        return String::new();
    }
    let mut name = [0u16; 85];
    unsafe { LCIDToLocaleName(current_layout().0 as u32 & 0xffff, Some(&mut name), 0) };
    locale(PCWSTR(name.as_ptr()), LOCALE_SISO639LANGNAME2).to_uppercase()
}

/// Switches the window in use to the next keyboard layout, as Win+Space does.
pub fn next_layout() {
    let (now, all) = (current_layout(), layouts());
    let next = all.iter().position(|&l| l == now).map_or(0, |i| (i + 1) % all.len().max(1));
    if let Some(l) = all.get(next) {
        let to = unsafe { GetForegroundWindow() };
        unsafe { _ = PostMessageW(Some(to), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(l.0 as isize)) };
    }
}

/// A file's timestamp (100 ns units since 1601, UTC) in local time and the user's format.
pub fn stamp(t: u64) -> String {
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let (mut d, mut h) = ([0u16; 64], [0u16; 64]);
    unsafe {
        _ = FileTimeToSystemTime(&ft, &mut utc);
        _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
        let n = GetDateFormatEx(None, DATE_SHORTDATE, Some(&local), None, Some(&mut d), None);
        let m = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut h));
        let s = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]);
        format!("{} {}", s(&d, n), s(&h, m))
    }
}

/// In units of 100 ns.
pub fn ticks(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

fn cpu() -> u32 {
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let now = (ticks(idle), ticks(kernel) + ticks(user)); // Kernel time includes idle time.
    let old = LAST_CPU.replace(now);
    busy_percent(old, now)
}

fn busy_percent(old: (u64, u64), now: (u64, u64)) -> u32 {
    let total = now.1.saturating_sub(old.1);
    let idle = now.0.saturating_sub(old.0).min(total);
    if total == 0 { 0 } else { ((total - idle) * 100 / total) as u32 }
}

fn ram() -> u32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { _ = GlobalMemoryStatusEx(&mut m) };
    m.dwMemoryLoad
}

/// Percent and whether on mains power, and the minutes left.
fn battery() -> (Option<(u32, bool)>, Option<u32>) {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { _ = GetSystemPowerStatus(&mut p) };
    let there = p.BatteryLifePercent <= 100 && p.BatteryFlag & 128 == 0;
    let lasts = (there && p.BatteryLifeTime != u32::MAX).then_some(p.BatteryLifeTime / 60);
    (there.then_some((p.BatteryLifePercent as u32, p.ACLineStatus == 1)), lasts)
}

/// The connected adapter that has a gateway, preferring a cable as Windows itself does. The adapter of a VPN looks like
/// a cable but is no hardware, so it only counts if there is nothing else.
fn net() -> Net {
    let mut len = 32 * 1024u32;
    let (mut best, mut rank) = (Net::Offline, 0);
    for _ in 0..3 {
        let mut buf = vec![0u64; len as usize / 8 + 1]; // u64 for alignment.
        let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        let r = unsafe { GetAdaptersAddresses(0, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut len) };
        if r == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        let mut p = if r == 0 { first } else { std::ptr::null_mut() };
        while let Some(a) = unsafe { p.as_ref() } {
            if a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null() {
                let found = match a.IfType {
                    IF_TYPE_IEEE80211 => (Net::Wifi, 2),
                    IF_TYPE_ETHERNET_CSMACD if is_hardware(a.Luid) => (Net::Ethernet, 3),
                    IF_TYPE_ETHERNET_CSMACD => (Net::Ethernet, 1),
                    _ => (Net::Offline, 0),
                };
                if found.1 > rank {
                    (best, rank) = found;
                }
            }
            p = a.Next;
        }
        break;
    }
    best
}

fn is_hardware(luid: windows::Win32::NetworkManagement::Ndis::NET_LUID_LH) -> bool {
    let mut row = MIB_IF_ROW2 { InterfaceLuid: luid, ..Default::default() };
    unsafe { GetIfEntry2(&mut row).is_ok() && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 }
}

/// Where sound comes out now.
pub fn output() -> Result<IMMDevice> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe { output()?.Activate(CLSCTX_ALL, None) }
}

fn volume() -> Option<(u32, bool)> {
    unsafe {
        let v = endpoint().ok()?;
        Some(((v.GetMasterVolumeLevelScalar().ok()? * 100.).round() as u32, v.GetMute().ok()?.as_bool()))
    }
}

/// Changes the volume by a few percent, or without a step turns the sound off or on.
fn set_volume(step: Option<f32>) -> bool {
    let (Ok(v), Some((_, mute))) = (endpoint(), volume()) else { return false };
    unsafe {
        _ = match step {
            None => v.SetMute(!mute, std::ptr::null()),
            Some(s) => {
                // Turning it down keeps it off, turning it up is meant to be heard.
                _ = v.SetMute(mute && s < 0., std::ptr::null());
                let level = v.GetMasterVolumeLevelScalar().unwrap_or(0.) + s / 100.;
                v.SetMasterVolumeLevelScalar(level.clamp(0., 1.), std::ptr::null())
            }
        };
    }
    STATS.lock().unwrap().volume = volume();
    true
}

pub fn volume_glyph(v: Option<(u32, bool)>) -> char {
    match v {
        None | Some((_, true)) => '\u{e74f}',
        Some((0, _)) => '\u{e992}',
        Some((1..=33, _)) => '\u{e993}',
        Some((34..=66, _)) => '\u{e994}',
        _ => '\u{e995}',
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cpu_percent() {
        assert_eq!(super::busy_percent((0, 0), (75, 100)), 25);
        assert_eq!(super::busy_percent((5, 100), (5, 100)), 0);
        assert_eq!(super::busy_percent((0, 0), (120, 100)), 0);
    }
}
