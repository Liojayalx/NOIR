//! Notification-area icons. Apps look for a window of class Shell_TrayWnd and send their icons to it; ours sits in
//! front of Explorer's, keeps a copy for the bar and passes everything on so Explorer stays in step.
use crate::apps::{self, from_hicon, hwnd};
use std::cell::RefCell;
use windows::Win32::{
    Foundation::*,
    Graphics::Direct2D::ID2D1Bitmap,
    System::DataExchange::COPYDATASTRUCT,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub struct TrayIcon {
    owner: u32,
    uid: u32,
    guid: Option<[u8; 16]>,
    callback: u32,
    version: u32,
    hidden: bool,
    tip: String,
    pub image: Option<ID2D1Bitmap>,
}

impl TrayIcon {
    /// What the app calls it, or else the app's own name.
    pub fn name(&self) -> String {
        if !self.tip.is_empty() {
            return self.tip.clone();
        }
        apps::process_file(apps::pid(hwnd(self.owner as i32 as isize))).map(|f| apps::name_soon(&f)).unwrap_or_default()
    }
}

thread_local! { pub static ICONS: RefCell<Vec<TrayIcon>> = const { RefCell::new(vec![]) }; }

/// The parts of a Shell_NotifyIcon message NOIR uses. Fields are 32-bit even from 64-bit apps.
#[derive(Debug, PartialEq)]
struct Notify {
    message: u32,
    owner: u32,
    uid: u32,
    flags: u32,
    callback: u32,
    icon: u32,
    tip: String,
    state: u32,
    state_mask: u32,
    version: u32,
    guid: [u8; 16],
}

fn parse(b: &[u8]) -> Option<Notify> {
    // 8 bytes of header, then NOTIFYICONDATAW up to and including guidItem.
    if b.len() < 8 + 952 {
        return None;
    }
    let n = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let tip: Vec<u16> =
        b[32..288].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(Notify {
        message: n(4),
        owner: n(12),
        uid: n(16),
        flags: n(20),
        callback: n(24),
        icon: n(28),
        tip: String::from_utf16_lossy(&tip),
        state: n(288),
        state_mask: n(292),
        version: n(808),
        guid: b[944..960].try_into().unwrap(),
    })
}

/// Handles WM_COPYDATA. Returns whether it was a tray icon message NOIR understood.
pub fn receive(cds: &COPYDATASTRUCT) -> bool {
    if cds.dwData != 1 || cds.lpData.is_null() {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) };
    let Some(n) = parse(bytes) else { return false };
    let guid = (n.flags & NIF_GUID.0 != 0).then_some(n.guid);
    // Explorer's own volume, network, power and action centre icons: the bar already has those. Its others, such as the
    // one for removing a USB drive, belong here.
    if guid.is_some_and(|g| (0x7820ae73..=0x7820ae76).contains(&u32::from_le_bytes(g[..4].try_into().unwrap()))) {
        return false;
    }
    ICONS.with_borrow_mut(|v| {
        let at = v.iter().position(|i| match guid {
            Some(_) => i.guid == guid,
            None => i.owner == n.owner && i.uid == n.uid,
        });
        let i = match (NOTIFY_ICON_MESSAGE(n.message), at) {
            (NIM_DELETE, Some(at)) => {
                v.remove(at);
                return true;
            }
            (NIM_ADD | NIM_MODIFY, None) => {
                v.push(TrayIcon {
                    owner: n.owner,
                    uid: n.uid,
                    guid,
                    callback: 0,
                    version: 0,
                    hidden: false,
                    tip: String::new(),
                    image: None,
                });
                v.last_mut().unwrap()
            }
            (NIM_ADD | NIM_MODIFY, Some(at)) => &mut v[at],
            (NIM_SETVERSION, Some(at)) => {
                v[at].version = n.version;
                return true;
            }
            _ => return false,
        };
        if n.flags & NIF_MESSAGE.0 != 0 {
            i.callback = n.callback;
        }
        if n.flags & NIF_ICON.0 != 0 {
            i.image = from_hicon(HICON(n.icon as i32 as isize as _), true); // Apps blink an icon by taking it away.
        }
        if n.flags & NIF_TIP.0 != 0 {
            i.tip = n.tip;
        }
        if n.flags & NIF_STATE.0 != 0 && n.state_mask & NIS_HIDDEN.0 != 0 {
            i.hidden = n.state & NIS_HIDDEN.0 != 0;
        }
        true
    })
}

/// Drops icons whose app has died. Returns whether any were.
pub fn prune() -> bool {
    ICONS.with_borrow_mut(|v| {
        let n = v.len();
        v.retain(|i| unsafe { IsWindow(Some(hwnd(i.owner as i32 as isize))).as_bool() });
        v.len() != n
    })
}

/// Indices of the icons to show.
pub fn shown() -> Vec<usize> {
    ICONS.with_borrow(|v| (0..v.len()).filter(|&i| !v[i].hidden).collect())
}

/// Shell_NotifyIconGetRect: what is asked (1 for the place, 2 for the size) and about which icon.
pub fn rect_wanted(cds: &COPYDATASTRUCT) -> Option<(u32, usize)> {
    if cds.dwData != 3 || cds.cbData < 40 || cds.lpData.is_null() {
        return None;
    }
    let b = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, 40) };
    let n = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (owner, uid, guid) = (n(16), n(20), &b[24..40]);
    let is = |i: &TrayIcon| match i.guid {
        Some(g) if guid != [0; 16] => g == guid,
        _ => i.owner == owner && i.uid == uid,
    };
    Some((n(4), ICONS.with_borrow(|v| v.iter().position(is))?))
}

/// Tells the app what the mouse did to its icon, as the taskbar would.
pub fn mouse(index: usize, messages: &[u32]) {
    ICONS.with_borrow(|v| unsafe {
        let Some(i) = v.get(index) else { return };
        let owner = hwnd(i.owner as i32 as isize);
        let mut pid = 0;
        GetWindowThreadProcessId(owner, Some(&mut pid));
        _ = AllowSetForegroundWindow(pid); // Otherwise its menu would not close when clicked away.
        let p = crate::gfx::cursor();
        for &m in messages {
            if matches!(m, NIN_SELECT | WM_CONTEXTMENU) && i.version < NOTIFYICON_VERSION {
                continue;
            }
            let (w, l) = if i.version >= NOTIFYICON_VERSION_4 {
                ((p.x as u16 as usize) | (p.y as u16 as usize) << 16, m as isize | (i.uid as u16 as isize) << 16)
            } else {
                (i.uid as usize, m as isize)
            };
            _ = PostMessageW(Some(owner), i.callback, WPARAM(w), LPARAM(l));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_notify_icon_layout() {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[8 + at..12 + at].copy_from_slice(&v.to_le_bytes());
        put(4, 0x1234); // hWnd
        put(8, 7); // uID
        put(12, NIF_TIP.0); // uFlags
        put(16, 0x8001); // uCallbackMessage
        put(20, 0xabc); // hIcon
        put(24, 'H' as u32 | ('i' as u32) << 16); // szTip
        put(280, 1); // dwState
        put(800, 4); // uVersion
        put(936, 0x7820ae73); // guidItem
        b[4] = NIM_MODIFY.0 as u8;
        let n = parse(&b).unwrap();
        assert_eq!((n.message, n.owner, n.uid, n.callback, n.icon), (1, 0x1234, 7, 0x8001, 0xabc));
        assert_eq!((n.tip.as_str(), n.state, n.version, n.guid[0]), ("Hi", 1, 4, 0x73));
        assert_eq!(parse(&b[..500]), None);
    }
}
