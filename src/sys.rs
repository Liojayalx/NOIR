//! Clock, CPU, memory, network, battery and volume.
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
    /// Percent, and whether muted. `None` without an audio device.
    pub volume: Option<(u32, bool)>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Net {
    #[default]
    Offline,
    Wifi,
    Ethernet,
}

static STATS: LazyLock<Mutex<Stats>> = LazyLock::new(Default::default);
/// Volume steps on their way to the worker, and whether to show the overlay.
static STEPS: OnceLock<Sender<(i32, bool)>> = OnceLock::new();
thread_local! { static LAST_CPU: Cell<(u64, u64)> = const { Cell::new((0, 0)) }; }

pub fn stats() -> Stats {
    STATS.lock().unwrap().clone()
}

/// Keeps `stats` fresh from its own thread: sound and network drivers can take seconds to answer.
pub fn watch() {
    let (tx, rx) = channel();
    _ = STEPS.set(tx);
    std::thread::spawn(move || {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut step = None;
        loop {
            let changed = match step {
                Some((s, _)) => set_volume(s),
                None if quiet() => false,
                None => refresh(),
            };
            let overlay = step.is_some_and(|(_, o)| o);
            if changed || overlay {
                post(Cmd::Stats, overlay as isize);
            }
            step = rx.recv_timeout(Duration::from_secs(1)).ok();
        }
    });
}

/// `step` in percent; 0 toggles mute.
pub fn change_volume(step: i32, overlay: bool) {
    if let Some(tx) = STEPS.get() {
        _ = tx.send((step, overlay));
    }
}

/// Returns whether anything the bar shows has changed.
fn refresh() -> bool {
    let s = Stats { clock: clock(), cpu: cpu(), ram: ram(), net: net(), battery: battery(), volume: volume() };
    let mut old = STATS.lock().unwrap();
    let changed = *old != s;
    *old = s;
    changed
}

fn clock() -> String {
    let (mut d, mut t) = ([0u16; 64], [0u16; 64]);
    unsafe {
        let now = GetLocalTime();
        let n = GetDateFormatEx(None, Default::default(), Some(&now), w!("ddd d MMM"), Some(&mut d), None);
        let m = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&now), None, Some(&mut t));
        let s = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]);
        format!("{}, {}", s(&d, n), s(&t, m))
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

fn cpu() -> u32 {
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    let now = (t(idle), t(kernel) + t(user)); // Kernel time includes idle time.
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

fn battery() -> Option<(u32, bool)> {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut p).ok()? };
    (p.BatteryLifePercent <= 100 && p.BatteryFlag & 128 == 0)
        .then_some((p.BatteryLifePercent as u32, p.ACLineStatus == 1))
}

/// The connected adapter that has a gateway, preferring a cable as Windows itself does.
fn net() -> Net {
    let mut len = 32 * 1024u32;
    let mut best = Net::Offline;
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
                match a.IfType {
                    IF_TYPE_IEEE80211 if best == Net::Offline => best = Net::Wifi,
                    IF_TYPE_ETHERNET_CSMACD => best = Net::Ethernet,
                    _ => {}
                }
            }
            p = a.Next;
        }
        break;
    }
    best
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn volume() -> Option<(u32, bool)> {
    unsafe {
        let v = endpoint().ok()?;
        Some(((v.GetMasterVolumeLevelScalar().ok()? * 100.).round() as u32, v.GetMute().ok()?.as_bool()))
    }
}

fn set_volume(step: i32) -> bool {
    let (Ok(v), Some((now, mute))) = (endpoint(), volume()) else { return false };
    unsafe {
        if step == 0 {
            _ = v.SetMute(!mute, std::ptr::null());
        } else {
            _ = v.SetMute(false, std::ptr::null());
            let level = (now as i32 + step).clamp(0, 100) as f32 / 100.;
            _ = v.SetMasterVolumeLevelScalar(level, std::ptr::null());
        }
    }
    let now = volume();
    STATS.lock().unwrap().volume = now;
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
