//! The windows of an app, live, above its place in the dock.
use crate::{
    apps::{self, AppWin},
    gfx::*,
    shell::activate,
};
use std::cell::RefCell;
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::PtInRect,
    UI::WindowsAndMessaging::*,
};

const CARD: (f32, f32) = (208., 152.);
const GAP: f32 = 8.;
const TITLE: f32 = 28.;

const ITEM: usize = 100;
const CLOSE_ONE: usize = 200;

thread_local! {
    /// The windows to show next, and where the dock has their app.
    static WANTED: RefCell<(Vec<AppWin>, RECT)> = const { RefCell::new((vec![], RECT { left: 0, top: 0, right: 0, bottom: 0 })) };
}

#[derive(Default)]
struct Preview {
    wins: Vec<AppWin>,
    from: RECT,
    columns: usize,
    /// How often in a row the mouse was somewhere else.
    away: u32,
    thumbs: Thumbs,
}

pub fn create() -> HWND {
    window("NOIR Preview", true, (0, 0, 10, 10), Box::new(Preview::default()))
}

pub fn open(h: HWND, wins: Vec<AppWin>, from: RECT) {
    WANTED.set((wins, from));
    crate::shell::poke(h, 0);
}

impl Preview {
    fn fit(&mut self, h: HWND) {
        let (k, m) = (scale(h), monitor_rect(h, false));
        let fit = |room: i32, card: f32| (((room as f32 / k - 40.) / (card + GAP)) as usize).max(1);
        let (across, down) = (fit(m.right - m.left, CARD.0), fit(self.from.top - m.top, CARD.1));
        self.wins.truncate(across * down); // Alt+Tab has the rest.
        self.columns = across.min(self.wins.len().max(1));
        let rows = self.wins.len().div_ceil(self.columns) as f32;
        let w = ((self.columns as f32 * (CARD.0 + GAP) + GAP) * k) as i32;
        let hh = ((rows * (CARD.1 + GAP) + GAP) * k) as i32;
        let x = ((self.from.left + self.from.right - w) / 2).min(m.right - w - 8).max(m.left + 8);
        place(h, x, self.from.top - hh - (10. * k) as i32, w, hh);
    }
}

impl View for Preview {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.86);
        let mut pictures = vec![];
        for (i, w) in self.wins.iter().enumerate() {
            let (col, row) = ((i % self.columns) as f32, (i / self.columns) as f32);
            let r = (GAP + col * (CARD.0 + GAP), GAP + row * (CARD.1 + GAP), CARD.0, CARD.1);
            ui.button(r, ITEM + i, 7.);
            ui.name(ITEM + i, w.title.clone());
            ui.text((r.0 + 8., r.1, r.2 - 38., TITLE), &w.title, 11.5, 400, a(WHITE, 0.92), Align::Left);
            ui.icon_button((r.0 + r.2 - 28., r.1 + 2., 24., 24.), CLOSE_ONE + i, '\u{e8bb}', 9., true);
            ui.name(CLOSE_ONE + i, format!("Close {}", w.title));
            pictures.push((w.hwnd, (r.0 + 6., r.1 + TITLE, r.2 - 12., r.3 - TITLE - 6.)));
        }
        self.thumbs.show(ui, &pictures);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let window = |i: usize| self.wins.get(i).map(|w| w.hwnd);
        match ev {
            Ev::Poke(0) => {
                (self.wins, self.from) = WANTED.take();
                self.away = 0;
                self.fit(h);
                show(h, false);
                unsafe { SetTimer(Some(h), T_TICK, 100, None) };
            }
            Ev::Poke(_) => fade_out(h),
            // It stays while the mouse is on it, on its app in the dock, or on the way from one to the other.
            Ev::Tick => {
                let (p, mut area) = (cursor(), RECT::default());
                unsafe { _ = GetWindowRect(h, &mut area) };
                area.bottom = self.from.top + 1;
                let near = unsafe { PtInRect(&area, p).as_bool() || PtInRect(&self.from, p).as_bool() };
                self.away = if near { 0 } else { self.away + 1 };
                let n = self.wins.len();
                self.wins.retain(|w| apps::is_app_window(apps::hwnd(w.hwnd)));
                if self.away > 2 || self.wins.is_empty() {
                    fade_out(h);
                } else if self.wins.len() != n {
                    self.fit(h);
                    redraw(h);
                }
            }
            Ev::Click(i) if i >= CLOSE_ONE => _ = window(i - CLOSE_ONE).map(apps::close),
            Ev::Middle(i) if i >= ITEM => _ = window((i - ITEM) % (CLOSE_ONE - ITEM)).map(apps::close),
            Ev::Click(i) if i >= ITEM => {
                if let Some(w) = window(i - ITEM) {
                    activate(apps::hwnd(w));
                }
                fade_out(h);
            }
            Ev::Hidden => {
                unsafe { _ = KillTimer(Some(h), T_TICK) };
                self.thumbs.clear();
            }
            _ => {}
        }
    }
}
