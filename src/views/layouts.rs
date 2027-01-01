//! Places the window in use in a part of the screen (Win+Z).
use crate::{apps, gfx::*, shell};
use std::time::Duration;
use windows::Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*};

/// Parts of the screen, side by side or one above the other.
const LAYOUTS: [&[R]; 6] = [
    &[(0., 0., 0.5, 1.), (0.5, 0., 0.5, 1.)],
    &[(0., 0., 0.66, 1.), (0.66, 0., 0.34, 1.)],
    &[(0., 0., 0.3333, 1.), (0.3333, 0., 0.3334, 1.), (0.6667, 0., 0.3333, 1.)],
    &[(0., 0., 0.5, 0.5), (0.5, 0., 0.5, 0.5), (0., 0.5, 0.5, 0.5), (0.5, 0.5, 0.5, 0.5)],
    &[(0., 0., 0.5, 1.), (0.5, 0., 0.5, 0.5), (0.5, 0.5, 0.5, 0.5)],
    &[(0., 0., 0.25, 1.), (0.25, 0., 0.5, 1.), (0.75, 0., 0.25, 1.)],
];

const TILE: (f32, f32) = (132., 78.);
const GAP: f32 = 14.;
const HEAD: f32 = 34.;
const PART: usize = 100;

#[derive(Default)]
struct Layouts {
    /// The window to place.
    target: isize,
}

pub fn create() -> HWND {
    window("NOIR Layouts", true, (0, 0, 10, 10), Box::new(Layouts::default()))
}

impl View for Layouts {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.9);
        let title = apps::title(apps::hwnd(self.target));
        ui.text((GAP, 4., ui.w - 2. * GAP, HEAD - 4.), &title, 11.5, 600, a(WHITE, 0.85), Align::Left);
        for (n, parts) in LAYOUTS.iter().enumerate() {
            let at = ((n % 3) as f32, (n / 3) as f32);
            let (x, y) = (GAP + at.0 * (TILE.0 + GAP), HEAD + at.1 * (TILE.1 + GAP));
            for (i, p) in parts.iter().enumerate() {
                let id = PART + n * 10 + i;
                let r = (x + p.0 * TILE.0 + 1.5, y + p.1 * TILE.1 + 1.5, p.2 * TILE.0 - 3., p.3 * TILE.1 - 3.);
                let hv = ui.hot(r, id).min(1.);
                ui.fill(r, a(WHITE, 0.12 * (1. - hv)), 4.);
                ui.fill(r, a(ui.accent(), 0.8 * hv), 4.);
                ui.name(id, format!("Layout {}, part {}", n + 1, i + 1));
            }
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                let target = unsafe { GetForegroundWindow() };
                if !apps::is_app_window(target) {
                    return;
                }
                self.target = target.0 as isize;
                let m = monitor_rect(h, true);
                let top = RECT { bottom: m.top + 4, ..m };
                drop_down(h, top, 3. * (TILE.0 + GAP) + GAP, HEAD + 2. * (TILE.1 + GAP));
            }
            Ev::Click(id) if id >= PART => {
                let part = LAYOUTS[(id - PART) / 10][(id - PART) % 10];
                let target = self.target;
                fade_out(h);
                std::thread::spawn(move || arrange(apps::hwnd(target), part));
            }
            _ => {}
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

/// Puts a window in a part of its monitor, without the bar and dock. On a worker: other programs can be slow.
fn arrange(h: HWND, part: R) {
    unsafe {
        if IsZoomed(h).as_bool() {
            _ = ShowWindowAsync(h, SW_RESTORE);
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(20));
                if !IsZoomed(h).as_bool() {
                    break;
                }
            }
        }
        // Windows counts an invisible border at the sides and bottom as part of a window.
        let (mut all, mut seen) = (RECT::default(), RECT::default());
        let size = size_of::<RECT>() as u32;
        if GetWindowRect(h, &mut all).is_err()
            || DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size).is_err()
        {
            return;
        }
        let m = monitor_rect(h, true);
        let r = within(m, part);
        let (x, y) = (r.left - (seen.left - all.left), r.top - (seen.top - all.top));
        let (right, bottom) = (r.right + all.right - seen.right, r.bottom + all.bottom - seen.bottom);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        _ = SetWindowPos(h, None, x, y, right - x, bottom - y, flags);
    }
    shell::activate(h);
}

fn within(m: RECT, (x, y, w, h): R) -> RECT {
    let (mw, mh) = ((m.right - m.left) as f32, (m.bottom - m.top) as f32);
    let at = |start: i32, size: f32, part: f32| start + (size * part).round() as i32;
    RECT {
        left: at(m.left, mw, x),
        top: at(m.top, mh, y),
        right: at(m.left, mw, x + w),
        bottom: at(m.top, mh, y + h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_cover_the_screen_without_overlap() {
        let m = RECT { left: 1920, top: 28, right: 1920 + 2560, bottom: 1380 };
        for parts in LAYOUTS {
            let all: Vec<RECT> = parts.iter().map(|&p| within(m, p)).collect();
            let area = |r: &RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
            assert_eq!(all.iter().map(area).sum::<i64>(), area(&m));
            assert!(all.iter().all(|r| r.left >= m.left && r.top >= m.top && r.right <= m.right && r.bottom <= m.bottom));
        }
    }
}
