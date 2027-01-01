//! What apps tell the taskbar about their button: progress, a badge, that they want attention, or that they want none.
//! Windows sends it to the window that the stand-in taskbar names as its "task band", here the stand-in itself.
use crate::apps::{self, from_hicon};
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::{
    Foundation::*,
    Graphics::Direct2D::ID2D1Bitmap,
    UI::{Shell::*, WindowsAndMessaging::*},
};

const PROGRESS: u32 = WM_USER + 64;
const STATE: u32 = WM_USER + 65;
const BADGE: u32 = WM_USER + 79;
/// All of them, the ones for buttons in the preview and the badge's description included.
pub const MESSAGES: std::ops::RangeInclusive<u32> = PROGRESS..=WM_USER + 90;

/// In order of importance, for an app with several windows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// It cannot say how far it is.
    Busy,
    Running,
    Paused,
    Failed,
}

/// The kind, and the part that is done in 65534ths.
pub type Progress = (Kind, u32);
const DONE: u32 = 65_534;

#[derive(Clone, Default)]
pub struct Button {
    pub progress: Option<Progress>,
    pub badge: Option<ID2D1Bitmap>,
    pub attention: bool,
    /// The app took its button away.
    hidden: bool,
}

thread_local! { static ALL: RefCell<HashMap<isize, Button>> = RefCell::default(); }

fn change<T>(h: isize, f: impl FnOnce(&mut Button) -> T) -> T {
    ALL.with_borrow_mut(|all| f(all.entry(h).or_default()))
}

/// Handles one of `MESSAGES`. Returns whether the dock looks different now.
pub fn receive(msg: u32, w: WPARAM, l: LPARAM) -> bool {
    let h = w.0 as isize;
    if !unsafe { IsWindow(Some(apps::hwnd(h))) }.as_bool() {
        return false;
    }
    change(h, |b| {
        // Apps report hundreds of small steps.
        let look = |p: Option<Progress>| p.map(|(k, v)| (k, v * 100 / DONE));
        let old = look(b.progress);
        match msg {
            PROGRESS => b.progress = Some(with_value(b.progress, l.0 as u32)),
            STATE => b.progress = with_state(b.progress, TBPFLAG(l.0 as i32)),
            BADGE => {
                b.badge = from_hicon(HICON(l.0 as _), false);
                return true;
            }
            _ => {}
        }
        look(b.progress) != old
    })
}

/// A value alone starts the progress, or ends not knowing. Paused and failed stay until the app says otherwise.
fn with_value(old: Option<Progress>, value: u32) -> Progress {
    (old.map_or(Kind::Running, |p| p.0.max(Kind::Running)), value.min(DONE))
}

fn with_state(old: Option<Progress>, state: TBPFLAG) -> Option<Progress> {
    let kind = match state {
        TBPF_ERROR => Kind::Failed,
        TBPF_PAUSED => Kind::Paused,
        TBPF_NORMAL => Kind::Running,
        TBPF_INDETERMINATE => Kind::Busy,
        _ => return None,
    };
    Some((kind, old.map_or(0, |p| p.1)))
}

/// ITaskbarList's AddTab and DeleteTab, which arrive as if the window had been opened or closed.
pub fn tab(code: usize, h: isize) -> bool {
    let hidden = code as u32 == HSHELL_WINDOWDESTROYED;
    (hidden || code as u32 == HSHELL_WINDOWCREATED) && change(h, |b| std::mem::replace(&mut b.hidden, hidden) != hidden)
}

/// A window started to flash (true) or was activated. Returns whether the dock looks different now.
pub fn attention(h: HWND, on: bool) -> bool {
    if on && unsafe { GetForegroundWindow() } == h {
        return false;
    }
    let mut to = vec![h.0 as isize];
    if on && !apps::is_app_window(h) {
        // Some chat programs flash a hidden window.
        let owner = apps::pid(h);
        to = apps::windows().iter().map(|w| w.hwnd).filter(|&w| apps::pid(apps::hwnd(w)) == owner).collect();
    }
    let mut changed = false;
    for h in to {
        changed |= change(h, |b| std::mem::replace(&mut b.attention, on) != on);
    }
    changed
}

pub fn hidden(h: isize) -> bool {
    ALL.with_borrow(|all| all.get(&h).is_some_and(|b| b.hidden))
}

/// What a dock item shows for its windows: the progress that matters most, or else the one furthest behind.
pub fn of(windows: impl Iterator<Item = isize>) -> Button {
    ALL.with_borrow(|all| {
        windows.filter_map(|h| all.get(&h)).fold(Button::default(), |sum, b| Button {
            progress: sum.progress.into_iter().chain(b.progress).max_by_key(|p| (p.0, std::cmp::Reverse(p.1))),
            badge: sum.badge.or(b.badge.clone()),
            attention: sum.attention || b.attention,
            hidden: false,
        })
    })
}

/// How much of a line to fill, from 0 to 1.
pub fn part((kind, value): Progress) -> f32 {
    match (kind, value) {
        (Kind::Running, v) => v as f32 / DONE as f32,
        (Kind::Busy, _) | (_, 0) => 1., // The colour is what counts.
        (_, v) => v as f32 / DONE as f32,
    }
}

/// Forgets closed windows.
pub fn prune() {
    ALL.with_borrow_mut(|all| all.retain(|&h, _| unsafe { IsWindow(Some(apps::hwnd(h))).as_bool() }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_as_the_taskbar_takes_it() {
        let half = Some(with_value(None, 32_767));
        assert_eq!(half, Some((Kind::Running, 32_767)));
        assert_eq!(with_value(None, u32::MAX).1, DONE);
        let failed = with_state(half, TBPF_ERROR);
        assert_eq!(failed, Some((Kind::Failed, 32_767)));
        assert_eq!(with_value(failed, 40_000).0, Kind::Failed); // A value alone does not make it run again.
        assert_eq!(with_state(failed, TBPF_NORMAL), half);
        assert_eq!(with_value(with_state(None, TBPF_INDETERMINATE), 10), (Kind::Running, 10));
        assert_eq!(with_state(half, TBPF_NOPROGRESS), None);
    }

    #[test]
    fn a_dock_item_shows_what_matters_most() {
        for (h, p) in [(1, (Kind::Running, 60_000)), (2, (Kind::Running, 9)), (3, (Kind::Paused, 500)), (4, (Kind::Busy, 0))] {
            change(h, |b| b.progress = Some(p));
        }
        assert_eq!(of([1, 2, 4].into_iter()).progress, Some((Kind::Running, 9)));
        assert_eq!(of([1, 2, 3].into_iter()).progress, Some((Kind::Paused, 500)));
        assert_eq!(of([9].into_iter()).progress, None);
        assert!(!of([1].into_iter()).attention && tab(2, 1) && hidden(1) && !tab(2, 1) && tab(1, 1) && !hidden(1));
        assert_eq!((part((Kind::Failed, 0)), part((Kind::Running, 0)), part((Kind::Running, DONE))), (1., 0., 1.));
    }
}
