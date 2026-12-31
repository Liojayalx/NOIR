//! Replaces the Start menu: type to find an app, or open anything the Run dialog would.
use super::dock::app_icon;
use crate::{
    apps::{self, App},
    gfx::*,
};
use std::{os::windows::process::CommandExt, sync::Mutex};
use windows::Win32::{
    Foundation::*,
    System::{Com::*, Power::SetSuspendState, Shutdown::*, Threading::CREATE_NO_WINDOW},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const COLS: usize = 6;
const TILE_W: f32 = 100.;
const TILE_H: f32 = 86.;
const W: f32 = COLS as f32 * TILE_W + 32.;
const H: f32 = 5. * TILE_H + 124.;
const GRID_TOP: f32 = 66.;
const GRID_H: f32 = H - GRID_TOP - 54.;

const POWER: usize = 100;
const TILE: usize = 10_000;
const POWER_ITEMS: [(char, &str); 5] = [
    ('\u{e72e}', "Lock"),
    ('\u{e708}', "Sleep"),
    ('\u{f3b1}', "Sign out"),
    ('\u{e777}', "Restart"),
    ('\u{e7e8}', "Shut down"),
];
const LOADED: usize = 1;

/// Filled by a worker thread; listing every app can take a second.
static FOUND: Mutex<Vec<App>> = Mutex::new(vec![]);

#[derive(Default)]
struct Launcher {
    apps: Vec<App>,
    query: Edit,
    sel: usize,
    scroll: f32,
    /// A power button that ends the session and has been clicked once.
    armed: Option<usize>,
}

pub fn create() -> HWND {
    let h = window("NOIR Launcher", true, (0, 0, 10, 10), Box::new(Launcher::default()));
    load(h);
    h
}

fn load(h: HWND) {
    let h = h.0 as isize;
    std::thread::spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        *FOUND.lock().unwrap() = apps::installed();
        _ = PostMessageW(Some(apps::hwnd(h)), M_POKE, WPARAM(LOADED), LPARAM(0));
    });
}

/// Matches where the query starts a word come before matches in the middle of one.
fn search(names: &[&str], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut v: Vec<(u8, usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let n = n.to_lowercase();
            let rank = if n.starts_with(&q) { 0 } else if n.contains(&format!(" {q}")) { 1 } else { 2 };
            n.contains(&q).then_some((rank, i))
        })
        .collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

impl Launcher {
    fn results(&self) -> Vec<usize> {
        search(&self.apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), &self.query.s)
    }

    fn open(&mut self, h: HWND, n: usize) {
        match self.results().get(n) {
            Some(&i) => apps::launch(&self.apps[i].key),
            None if !self.query.s.trim().is_empty() => apps::launch(self.query.s.trim()),
            None => return,
        }
        fade_out(h);
    }

    fn power(&mut self, h: HWND, i: usize) {
        if i >= 2 && self.armed != Some(i) {
            self.armed = Some(i);
            return;
        }
        fade_out(h);
        let shutdown = |mode| {
            let mut c = std::process::Command::new("shutdown");
            _ = c.args([mode, "/t", "0"]).creation_flags(CREATE_NO_WINDOW.0).spawn();
        };
        unsafe {
            match i {
                0 => _ = LockWorkStation(),
                1 => _ = std::thread::spawn(|| SetSuspendState(false, false, false)),
                2 => _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED),
                3 => shutdown("/r"),
                _ => shutdown("/s"),
            }
        }
    }

    fn keep_selection_visible(&mut self) {
        let top = (self.sel / COLS) as f32 * TILE_H;
        self.scroll = self.scroll.clamp((top + TILE_H - GRID_H).max(0.), top);
    }
}

impl View for Launcher {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 14., 0.8);
        let field = (16., 16., ui.w - 32., 38.);
        ui.fill(field, a(0, 0.28), 9.);
        ui.stroke(field, a(ui.accent(), 0.45), 9.);
        ui.icon((26., 16., 20., 38.), '\u{e721}', 14., a(WHITE, 0.7));
        self.query.draw(ui, (56., 16., ui.w - 90., 38.), 14., true, "Search apps, or type a command");

        let found = self.results();
        let rows = found.len().div_ceil(COLS) as f32;
        self.scroll = self.scroll.clamp(0., (rows * TILE_H - GRID_H).max(0.));
        let scroll = ui.anim(1_000_001, self.scroll);
        ui.clip((0., GRID_TOP, ui.w, GRID_H));
        let mut budget = 3; // Loading an icon takes milliseconds; spread a page of them over a few frames.
        for (n, &i) in found.iter().enumerate() {
            let y = GRID_TOP + (n / COLS) as f32 * TILE_H - scroll;
            if y + TILE_H < GRID_TOP || y > GRID_TOP + GRID_H {
                continue;
            }
            let r = (16. + (n % COLS) as f32 * TILE_W, y, TILE_W, TILE_H);
            let cell = (r.0 + 3., r.1 + 3., r.2 - 6., r.3 - 6.);
            // Only the visible part of a half-scrolled tile may take clicks.
            let shown = y.max(GRID_TOP);
            let hv = ui.hot((r.0, shown, r.2, (y + TILE_H).min(GRID_TOP + GRID_H) - shown), TILE + n);
            ui.fill(cell, a(WHITE, 0.07 * hv + if n == self.sel { 0.09 } else { 0. }), 9.);
            let key = &self.apps[i].key;
            if apps::has_icon(&ui.g, key) || budget > 0 {
                if !apps::has_icon(&ui.g, key) {
                    budget -= 1;
                }
                app_icon(ui, (r.0 + (TILE_W - 34.) / 2., y + 13., 34., 34.), key);
            } else {
                ui.again();
            }
            let label = (r.0 + 8., y + 54., TILE_W - 16., 18.);
            ui.text(label, &self.apps[i].name, 11., 400, a(WHITE, 0.9), Align::Center);
        }
        ui.unclip();
        if found.is_empty() && !self.query.s.trim().is_empty() {
            let s = format!("Press Enter to run “{}”", self.query.s.trim());
            ui.text((0., GRID_TOP, ui.w, GRID_H), &s, 13., 400, a(WHITE, 0.6), Align::Center);
        }

        ui.fill((16., ui.h - 48., ui.w - 32., 1.), a(WHITE, 0.08), 0.);
        let user = std::env::var("USERNAME").unwrap_or_default();
        ui.text((22., ui.h - 44., 200., 40.), &user, 12., 600, a(WHITE, 0.8), Align::Left);
        let mut x = ui.w - 16.;
        for (i, (glyph, name)) in POWER_ITEMS.iter().enumerate().rev() {
            let label = if self.armed == Some(i) { format!("{name}?") } else { name.to_string() };
            let w = ui.measure(&label, 11., 400) + 36.;
            x -= w;
            ui.button((x, ui.h - 39., w, 28.), POWER + i, 6.);
            let c = if self.armed == Some(i) { a(ui.accent(), 1.) } else { a(WHITE, 0.8) };
            ui.icon((x + 8., ui.h - 39., 14., 28.), *glyph, 12., c);
            ui.text((x + 27., ui.h - 39., w, 28.), &label, 11., 400, c, Align::Left);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(LOADED) => self.apps = std::mem::take(&mut FOUND.lock().unwrap()),
            Ev::Poke(_) => {
                (self.query, self.sel, self.scroll, self.armed) = Default::default();
                let k = scale(h);
                let m = monitor_rect(h, false);
                let (w, hh) = ((W * k) as i32, ((H * k) as i32).min(m.bottom - m.top - (100. * k) as i32));
                place(h, (m.left + m.right - w) / 2, m.bottom - hh - (68. * k) as i32, w, hh);
                show(h, true);
                load(h); // Picks up anything installed since last time, for the next opening at the latest.
            }
            Ev::Click(i) if i >= TILE => self.open(h, i - TILE),
            Ev::Click(i) if i >= POWER => self.power(h, i - POWER),
            Ev::Wheel(_, d) => self.scroll -= d * TILE_H,
            Ev::Char(c) => {
                self.query.insert(c.encode_utf8(&mut [0; 4]));
                (self.sel, self.scroll) = (0, 0.);
            }
            Ev::Blur => fade_out(h),
            Ev::Key(k) => match k {
                VK_ESCAPE => fade_out(h),
                VK_RETURN => self.open(h, self.sel),
                VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT => {
                    let last = self.results().len().saturating_sub(1);
                    self.sel = match k {
                        VK_DOWN => self.sel + COLS,
                        VK_RIGHT => self.sel + 1,
                        VK_UP => self.sel.saturating_sub(COLS),
                        _ => self.sel.saturating_sub(1),
                    }
                    .min(last);
                    self.keep_selection_visible();
                }
                _ if self.query.key(k) => (self.sel, self.scroll) = (0, 0.),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_prefers_word_starts() {
        let names = ["Notepad", "Paint", "Sticky Notes", "Keynote"];
        assert_eq!(super::search(&names, " NOTE"), [0, 2, 3]);
        assert_eq!(super::search(&names, "").len(), 4);
        assert!(super::search(&names, "zzz").is_empty());
    }
}
