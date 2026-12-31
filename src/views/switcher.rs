//! Alt+Tab, and the volume overlay.
use super::dock::app_icon;
use crate::{
    apps::{self, AppWin},
    gfx::*,
    shell::activate,
    sys::{STATS, volume_glyph},
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub const NEXT: usize = 0;
pub const PREV: usize = 1;
pub const COMMIT: usize = 2;
pub const CANCEL: usize = 3;

const CELL: f32 = 76.;
const PER_ROW: usize = 10;
const ITEM: usize = 100;

#[derive(Default)]
struct Switcher {
    wins: Vec<AppWin>,
    sel: usize,
}

pub fn create() -> HWND {
    window("NOIR Switcher", true, (0, 0, 10, 10), Box::new(Switcher::default()))
}

impl View for Switcher {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 14., 0.8);
        for (i, w) in self.wins.iter().enumerate() {
            let r = (12. + (i % PER_ROW) as f32 * CELL, 12. + (i / PER_ROW) as f32 * CELL, CELL, CELL);
            let hv = ui.hot(r, ITEM + i);
            let cell = (r.0 + 3., r.1 + 3., CELL - 6., CELL - 6.);
            ui.fill(cell, a(WHITE, 0.06 * hv + if i == self.sel { 0.1 } else { 0. }), 10.);
            if i == self.sel {
                ui.stroke(cell, a(ui.accent(), 0.9), 10.);
            }
            app_icon(ui, (r.0 + 18., r.1 + 18., 40., 40.), &w.key);
        }
        if let Some(w) = self.wins.get(self.sel) {
            ui.text((16., ui.h - 36., ui.w - 32., 26.), &w.title, 12.5, 600, a(WHITE, 0.95), Align::Center);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let open = visible(h);
        match ev {
            Ev::Poke(d @ (NEXT | PREV)) => {
                if !open {
                    (self.wins, self.sel) = (apps::windows(), 0);
                    let n = self.wins.len();
                    if n == 0 {
                        return;
                    }
                    let (k, m) = (scale(h), monitor_rect(h, false));
                    let w = ((n.clamp(4, PER_ROW) as f32 * CELL + 24.) * k) as i32;
                    let hh = ((n.div_ceil(PER_ROW) as f32 * CELL + 50.) * k) as i32;
                    place(h, (m.left + m.right - w) / 2, (m.top + m.bottom - hh) / 2, w, hh);
                    show(h, false);
                }
                let n = self.wins.len().max(1);
                self.sel = (self.sel + if d == NEXT { 1 } else { n - 1 }) % n;
            }
            Ev::Poke(COMMIT) if open => {
                fade_out(h);
                if let Some(w) = self.wins.get(self.sel) {
                    activate(apps::hwnd(w.hwnd));
                }
            }
            Ev::Poke(_) => fade_out(h),
            Ev::Click(i) if i >= ITEM => {
                self.sel = i - ITEM;
                fade_out(h);
                activate(apps::hwnd(self.wins[self.sel].hwnd));
            }
            _ => {}
        }
    }
}

struct Osd;

pub fn create_osd() -> HWND {
    window("NOIR Volume", true, (0, 0, 10, 10), Box::new(Osd))
}

impl View for Osd {
    fn draw(&mut self, ui: &mut Ui) {
        let v = STATS.with_borrow(|s| s.volume);
        ui.glass((0., 0., ui.w, ui.h), ui.h / 2., 0.84);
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
                place(h, (m.left + m.right - w) / 2, m.bottom - hh - (14. * k) as i32, w, hh);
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
