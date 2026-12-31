//! Notifications: the one that pops up, and the list below the bell.
use super::dock::app_icon;
use crate::{
    apps::{self, APPS_FOLDER},
    gfx::*,
    notes::{self, Press},
    shell::below_bar,
    views::bar::BELL,
};
use windows::Win32::Foundation::{HWND, RECT};

const W: f32 = 350.;
const ROW: f32 = 74.;
const HEAD: f32 = 44.;

const CLEAR: usize = 100;
const SETTINGS: usize = 101;
const NOTE: usize = 10_000;
const REMOVE: usize = 20_000;

#[derive(Default)]
struct Notes {
    scroll: f32,
}

pub fn create() -> HWND {
    window("NOIR Notifications", true, (0, 0, 10, 10), Box::new(Notes::default()))
}

/// The icon of an app, or a bell while it is not known.
fn icon(ui: &mut Ui, r: R, aumid: Option<&str>) {
    match aumid {
        Some(id) => app_icon(ui, r, &format!("{APPS_FOLDER}{id}")),
        None => ui.icon(r, '\u{ea8f}', r.2 * 0.7, a(WHITE, 0.8)),
    }
}

impl View for Notes {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.88);
        ui.text((16., 0., 200., HEAD), "Notifications", 13., 600, a(WHITE, 0.95), Align::Left);
        ui.icon_button((ui.w - 40., 8., 30., 28.), SETTINGS, '\u{e713}', 12., true);
        ui.tip(SETTINGS, "Notification settings");
        let all = notes::list().unwrap_or_default();
        if all.is_empty() {
            ui.text((0., HEAD, ui.w, ui.h - HEAD - 16.), "Nothing new", 12., 400, a(WHITE, 0.5), Align::Center);
            return;
        }
        ui.button((ui.w - 114., 8., 70., 28.), CLEAR, 5.);
        ui.text((ui.w - 114., 8., 70., 28.), "Clear all", 11., 400, a(WHITE, 0.8), Align::Center);
        let area = (8., HEAD, ui.w - 16., ui.h - HEAD - 8.);
        ui.list(area, all.len(), ROW, &mut self.scroll, |ui, i, (x, y, w, h)| {
            let n = &all[i];
            ui.fill((x, y, w, h - 6.), a(WHITE, 0.045), 7.);
            ui.button((x, y, w, h - 6.), NOTE + i, 7.);
            icon(ui, (x + 10., y + 10., 22., 22.), Some(&n.aumid));
            let (left, room) = (x + 42., w - 84.);
            let from = format!("{}  •  {}", n.app, notes::ago(n.time));
            ui.text((left, y + 5., room, 16.), &from, 10., 400, a(WHITE, 0.55), Align::Left);
            ui.text((left, y + 21., room, 19.), &n.title, 12., 600, a(WHITE, 0.95), Align::Left);
            ui.text((left, y + 41., room + 30., 18.), &n.text, 11., 400, a(WHITE, 0.7), Align::Left);
            ui.icon_button((x + w - 34., y + 5., 26., 24.), REMOVE + i, '\u{e711}', 9., true);
            ui.tip(REMOVE + i, "Dismiss");
        });
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let id = |i: usize| notes::list().and_then(|l| l.get(i).map(|n| n.id));
        match ev {
            Ev::Poke(open) => {
                if open == 0 {
                    self.scroll = 0.;
                    notes::look();
                }
                let rows = notes::count().unwrap_or(0) as f32;
                below_bar(h, BELL, (W, HEAD + (rows * ROW + 8.).clamp(90., 6. * ROW)));
            }
            Ev::Wheel(_, d) => self.scroll -= d * ROW,
            Ev::Click(CLEAR) => notes::clear(),
            Ev::Click(SETTINGS) => apps::launch("noir:settings notifications"),
            Ev::Click(i) if i >= REMOVE => _ = id(i - REMOVE).map(notes::remove),
            Ev::Click(i) if i >= NOTE => {
                _ = id(i - NOTE).map(notes::open);
                fade_out(h);
            }
            Ev::Middle(i) if i >= NOTE => _ = id((i - NOTE) % (REMOVE - NOTE)).map(notes::remove),
            _ => {}
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

const DISMISS: usize = 100;
const OPEN: usize = 101;
const BUTTON: usize = 200;

/// The pop-up.
struct Toast;

pub fn create_toast() -> HWND {
    window("NOIR Notification", true, (0, 0, 10, 10), Box::new(Toast))
}

/// How high the text is, over at most five lines.
fn text_height(s: &str) -> f32 {
    paragraph_height(s, 11.5, W - 32.).min(80.)
}

impl View for Toast {
    fn draw(&mut self, ui: &mut Ui) {
        let Some(c) = notes::card() else { return };
        ui.glass((0., 0., ui.w, ui.h), 11., 0.9);
        ui.button((4., 4., ui.w - 8., ui.h - 8.), OPEN, 8.);
        let list = notes::list().unwrap_or_default();
        let aumid = list.iter().find(|n| n.app == c.app).map(|n| n.aumid.as_str());
        icon(ui, (16., 13., 16., 16.), aumid);
        ui.text((40., 11., ui.w - 90., 20.), &c.app, 10.5, 400, a(WHITE, 0.6), Align::Left);
        ui.text((16., 34., ui.w - 32., 20.), &c.title, 13., 600, a(WHITE, 0.96), Align::Left);
        let high = text_height(&c.text);
        ui.paragraph((16., 55., ui.w - 32., high), &c.text, 11.5, a(WHITE, 0.78));
        ui.icon_button((ui.w - 36., 8., 26., 24.), DISMISS, '\u{e711}', 9., true);
        ui.name(DISMISS, "Dismiss");
        let n = c.buttons.len().max(1) as f32;
        let w = (ui.w - 32. - (n - 1.) * 6.) / n;
        for (i, b) in c.buttons.iter().enumerate() {
            let r = (16. + i as f32 * (w + 6.), 63. + high, w, 28.);
            ui.fill(r, a(WHITE, 0.08), 5.);
            ui.button(r, BUTTON + i, 5.);
            ui.text(r, b, 11.5, 400, a(WHITE, 0.92), Align::Center);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                let Some(c) = notes::card() else { return fade_out(h) };
                let (k, m) = (scale(h), monitor_rect(h, true));
                let buttons = if c.buttons.is_empty() { 0. } else { 36. };
                let high = 55. + text_height(&c.text) + buttons + 14.;
                let (w, hh, gap) = ((W * k) as i32, (high * k) as i32, (12. * k) as i32);
                let RECT { right, top, .. } = m;
                place(h, right - w - gap, top + gap, w, hh);
                show(h, false);
            }
            Ev::Click(DISMISS) => notes::press(Press::Dismiss),
            Ev::Click(i) if i >= BUTTON => notes::press(Press::Button(i - BUTTON)),
            Ev::Click(OPEN) => notes::press(Press::Open),
            _ => {}
        }
    }
}
