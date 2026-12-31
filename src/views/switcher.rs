//! Alt+Tab, all windows at a glance (Win+Tab), and the overlay for the volume and other short messages.
use super::dock::app_icon;
use crate::{
    apps::{self, AppWin},
    gfx::*,
    shell::{self, activate},
    sys::{stats, volume_glyph},
};
use std::cell::RefCell;
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const NEXT: usize = 0;
pub const PREV: usize = 1;
pub const COMMIT: usize = 2;
pub const CANCEL: usize = 3;
/// All windows at a glance, which stays open.
pub const ALL: usize = 4;

const GAP: f32 = 12.;
const TITLE: f32 = 30.;
/// Height of a picture for its width.
const SHAPE: f32 = 0.62;
/// The row with the virtual desktops.
const DESKTOPS: f32 = 46.;

const DESKTOP: usize = 100;
const TASK_VIEW: usize = 199;
const ITEM: usize = 10_000;
const CLOSE_ONE: usize = 20_000;

#[derive(Default)]
struct Switcher {
    wins: Vec<AppWin>,
    sel: usize,
    /// Stays open until something is chosen.
    all: bool,
    columns: usize,
    /// Where the mouse was. Windows that open under it are not meant.
    mouse: POINT,
    desktops: (usize, usize),
    thumbs: Thumbs,
}

pub fn create() -> HWND {
    window("NOIR Switcher", true, (0, 0, 10, 10), Box::new(Switcher::default()))
}

/// How many columns make the cards largest, and how wide they are, when `n` of them have to fit.
fn grid(n: usize, (w, h): (f32, f32), max: f32) -> (usize, f32) {
    let width = |columns: usize| {
        let rows = n.div_ceil(columns) as f32;
        let across = (w - GAP) / columns as f32 - GAP;
        across.min(((h - GAP) / rows - GAP - TITLE) / SHAPE).min(max)
    };
    let better = |a: (usize, f32), c| if width(c) > a.1 + 1. { (c, width(c)) } else { a };
    (2..=n).fold((1, width(1)), better)
}

impl Switcher {
    fn open(&mut self, h: HWND, all: bool) {
        (self.all, self.mouse, self.desktops) = (all, cursor(), shell::desktops());
        let n = self.wins.len().max(1);
        let (k, m) = (scale(h), monitor_rect(h, true));
        let (sw, sh) = ((m.right - m.left) as f32 / k, (m.bottom - m.top) as f32 / k);
        let (part, max, top) = if all { (0.92, 420., DESKTOPS) } else { (0.8, 250., 0.) };
        let (columns, card) = grid(n, (sw * part, sh * part - top), max);
        self.columns = columns;
        let rows = n.div_ceil(columns) as f32;
        let w = (columns as f32 * (card + GAP) + GAP).max(if all { 460. } else { 0. });
        let hh = rows * (card * SHAPE + TITLE + GAP) + GAP + top;
        let (w, hh) = ((w * k) as i32, (hh * k) as i32);
        place(h, (m.left + m.right - w) / 2, (m.top + m.bottom - hh) / 2, w, hh);
        if visible(h) { redraw(h) } else { show(h, all) }
    }

    fn step(&mut self, by: isize) {
        let n = self.wins.len().max(1) as isize;
        self.sel = (self.sel as isize + by).rem_euclid(n) as usize;
    }

    fn choose(&mut self, h: HWND) {
        fade_out(h);
        if let Some(w) = self.wins.get(self.sel) {
            activate(apps::hwnd(w.hwnd));
        }
    }

    fn close_one(&mut self, h: HWND, i: usize) {
        if let Some(w) = self.wins.get(i) {
            apps::close(w.hwnd);
            unsafe { SetTimer(Some(h), T_TICK, 250, None) }; // It may ask something first, and stay.
        }
    }
}

impl View for Switcher {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 14., 0.84);
        let top = if self.all { DESKTOPS } else { 0. };
        if self.all {
            let (count, now) = self.desktops;
            for i in 0..=count {
                let r = (GAP + i as f32 * 92., 10., 86., 30.);
                let (on, new) = (i == now, i == count);
                ui.fill(r, if on { a(ui.accent(), 0.25) } else { a(WHITE, 0.05) }, 6.);
                ui.button(r, DESKTOP + i, 6.);
                let label = if new { "New".into() } else { format!("Desktop {}", i + 1) };
                ui.text(r, &label, 11.5, if on { 600 } else { 400 }, a(WHITE, 0.9), Align::Center);
            }
            let r = (ui.w - 104., 10., 92., 30.);
            ui.button(r, TASK_VIEW, 6.);
            ui.text(r, "Move windows", 11., 400, a(WHITE, 0.65), Align::Center);
            ui.tip(TASK_VIEW, "Opens Windows' own view, where windows can be dragged to another desktop");
        }
        if self.wins.is_empty() {
            ui.text((0., top, ui.w, ui.h - top), "No open windows", 13., 400, a(WHITE, 0.6), Align::Center);
        }
        let (columns, card) = (self.columns.max(1), (ui.w - GAP) / self.columns.max(1) as f32 - GAP);
        // The last row is centred.
        let mut pictures = vec![];
        for (i, w) in self.wins.iter().enumerate() {
            let (row, col) = (i / columns, i % columns);
            let in_row = columns.min(self.wins.len() - row * columns);
            let indent = (columns - in_row) as f32 * (card + GAP) / 2.;
            let high = (ui.h - top - GAP) / self.wins.len().div_ceil(columns) as f32 - GAP;
            let r = (GAP + indent + col as f32 * (card + GAP), top + GAP + row as f32 * (high + GAP), card, high);
            let hv = ui.hot(r, ITEM + i);
            let on = i == self.sel;
            ui.fill(r, a(WHITE, 0.05 + 0.05 * hv + if on { 0.07 } else { 0. }), 9.);
            if on {
                ui.stroke(r, a(ui.accent(), 0.95), 9.);
            }
            app_icon(ui, (r.0 + 10., r.1 + 7., 16., 16.), &w.key);
            ui.text((r.0 + 33., r.1, r.2 - 60., TITLE), &w.title, 11.5, 400, a(WHITE, 0.92), Align::Left);
            ui.name(ITEM + i, w.title.clone());
            if hv > 0.3 {
                let x = (r.0 + r.2 - 28., r.1 + 3., 24., 24.);
                ui.icon_button(x, CLOSE_ONE + i, '\u{e8bb}', 9., true);
                ui.name(CLOSE_ONE + i, format!("Close {}", w.title));
            }
            pictures.push((w.hwnd, (r.0 + 6., r.1 + TITLE, r.2 - 12., r.3 - TITLE - 6.)));
        }
        self.thumbs.show(ui, &pictures);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let open = visible(h);
        match ev {
            Ev::Poke(d @ (NEXT | PREV)) => {
                if !open || self.all {
                    (self.wins, self.sel) = (apps::windows(), 0);
                    if self.wins.is_empty() {
                        return;
                    }
                    self.open(h, false);
                }
                self.step(if d == NEXT { 1 } else { -1 });
            }
            Ev::Poke(ALL) if open && self.all => fade_out(h),
            Ev::Poke(ALL) => {
                (self.wins, self.sel) = (apps::windows(), 0);
                self.open(h, true);
            }
            Ev::Poke(COMMIT) if open && !self.all => self.choose(h),
            Ev::Poke(CANCEL) => fade_out(h),
            Ev::Hover(i) if (ITEM..CLOSE_ONE).contains(&i) => {
                let p = cursor();
                if (p.x - self.mouse.x).abs() + (p.y - self.mouse.y).abs() > 8 {
                    self.sel = i - ITEM;
                    redraw(h);
                }
            }
            Ev::Click(i) if i >= CLOSE_ONE => self.close_one(h, i - CLOSE_ONE),
            Ev::Middle(i) if i >= ITEM => self.close_one(h, (i - ITEM) % (CLOSE_ONE - ITEM)),
            Ev::Click(i) if i >= ITEM => {
                self.sel = i - ITEM;
                self.choose(h);
            }
            Ev::Click(TASK_VIEW) => {
                fade_out(h);
                shell::send_keys(&[(VK_LWIN, true), (VK_TAB, true), (VK_TAB, false), (VK_LWIN, false)]);
            }
            Ev::Click(i) if i >= DESKTOP => {
                fade_out(h);
                shell::go_to_desktop(i - DESKTOP);
            }
            Ev::Tick => {
                unsafe { _ = KillTimer(Some(h), T_TICK) };
                self.wins = apps::windows();
                self.step(0);
                if open {
                    self.open(h, self.all);
                }
            }
            Ev::Key(k) => match k {
                VK_LEFT => self.step(-1),
                VK_RIGHT | VK_TAB => self.step(1),
                VK_UP => self.step(-(self.columns as isize)),
                VK_DOWN => self.step(self.columns as isize),
                VK_RETURN | VK_SPACE => self.choose(h),
                VK_DELETE => self.close_one(h, self.sel),
                _ => {}
            },
            Ev::Hidden => self.thumbs.clear(),
            _ => {}
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

thread_local! {
    /// What the overlay says instead of the volume.
    static MESSAGE: RefCell<String> = const { RefCell::new(String::new()) };
}

struct Osd;

pub fn create_osd() -> HWND {
    window("NOIR Volume", true, (0, 0, 10, 10), Box::new(Osd))
}

/// What the overlay says the next time it opens. Nothing for the volume.
pub fn message(m: &str) {
    MESSAGE.set(m.into());
}

impl View for Osd {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), ui.h / 2., 0.84);
        let message = MESSAGE.with_borrow(String::clone);
        if !message.is_empty() {
            ui.text((0., 0., ui.w, ui.h), &message, 12.5, 600, a(WHITE, 0.92), Align::Center);
            return;
        }
        let v = stats().volume;
        ui.icon((16., 0., 20., ui.h), volume_glyph(v), 15., a(WHITE, 0.9));
        let (level, muted) = v.unwrap_or((0, true));
        let track = ui.w - 48. - 52.;
        ui.fill((48., ui.h / 2. - 2., track, 4.), a(WHITE, 0.15), 2.);
        let fill = ui.anim(1_000_000, track * level as f32 / 100.);
        let c = if muted { a(WHITE, 0.35) } else { a(ui.accent(), 1.) };
        ui.fill((48., ui.h / 2. - 2., fill, 4.), c, 2.);
        let label = if muted { "Mute".into() } else { level.to_string() };
        ui.text((ui.w - 48., 0., 34., ui.h), &label, 12., 600, a(WHITE, 0.9), Align::Right);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                let (k, m) = (scale(h), monitor_rect(h, true));
                let (w, hh) = ((260. * k) as i32, (42. * k) as i32);
                let (x, y) = ((m.left + m.right - w) / 2, m.bottom - hh - (14. * k) as i32);
                unsafe { _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, hh, SWP_NOACTIVATE) };
                show(h, false);
                unsafe { SetTimer(Some(h), T_TICK, 1500, None) };
            }
            Ev::Tick => {
                unsafe { _ = KillTimer(Some(h), T_TICK) };
                fade_out(h);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fit_and_are_as_large_as_can_be() {
        for n in 1..60 {
            let (columns, card) = grid(n, (1500., 800.), 420.);
            let rows = n.div_ceil(columns) as f32;
            assert!(columns as f32 * (card + GAP) + GAP <= 1500.1, "{n}: {columns} columns of {card}");
            assert!(rows * (card * SHAPE + TITLE + GAP) + GAP <= 800.1, "{n}: {rows} rows of {card}");
            assert!(card > 60., "{n}: {card}");
        }
        assert_eq!(grid(1, (1500., 800.), 250.), (1, 250.));
    }
}
