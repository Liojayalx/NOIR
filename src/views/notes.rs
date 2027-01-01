//! Notifications: the one that pops up, and the list below the bell.
use super::dock::app_icon;
use crate::{
    apps::{self, APPS_FOLDER},
    gfx::*,
    notes::{self, Press},
    shell::{self, below_bar},
    views::bar::BELL,
};
use std::{
    cell::RefCell,
    sync::{OnceLock, mpsc::*},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Input::KeyboardAndMouse::*,
};

const W: f32 = 350.;
const ROW: f32 = 74.;
const HEAD: f32 = 44.;

/// The row of switches.
const TILES: f32 = 78.;
const SLIDER: f32 = 36.;

const CLEAR: usize = 100;
const SETTINGS: usize = 101;
const IN_WINDOWS: usize = 102;
const ALLOW: usize = 103;
const BRIGHTNESS: usize = 104;
const SNIP: usize = 105;
const SWITCH: usize = 110;
const NOTE: usize = 1_000;
const REMOVE: usize = 5_000;

/// The switches that the settings app knows how to flip.
const FOCUS: &str = "focus";
const SWITCHES: [(&str, &str, char); 4] = [
    ("wifi", "Wi-Fi", '\u{e701}'),
    ("bluetooth", "Bluetooth", '\u{e702}'),
    (FOCUS, "Focus assist", '\u{e708}'),
    ("night", "Night light", '\u{e793}'),
];

thread_local! {
    /// How they are, for those that this PC has.
    static QUICK: RefCell<Vec<(String, i32)>> = const { RefCell::new(vec![]) };
}

/// Takes what the settings app reports, such as "wifi=1 night=0".
pub fn set_quick(all: &str) {
    let one = |s: &str| s.split_once('=').and_then(|(n, v)| Some((n.to_string(), v.parse().ok()?)));
    QUICK.set(all.split(' ').filter_map(one).collect());
    notes::look();
}

fn quick(name: &str) -> Option<i32> {
    let told = QUICK.with_borrow(|q| q.iter().find(|x| x.0 == name).map(|x| x.1));
    if name == FOCUS { told.and(notes::mode()).or(told) } else { told }
}

/// Whether notifications go straight to the list, as far as NOIR knows.
pub fn held_back() -> bool {
    notes::mode().or_else(|| quick(FOCUS)).is_some_and(|m| m != 0)
}

/// Asks the settings app, one after the other.
fn ask(order: String) {
    static ASK: OnceLock<Sender<String>> = OnceLock::new();
    let asker = || {
        let (tx, rx) = channel::<String>();
        std::thread::spawn(move || rx.iter().for_each(|o| apps::tell(&o)));
        tx
    };
    _ = ASK.get_or_init(asker).send(order);
}

/// Shows a switch the new way at once, and asks the settings app to do it.
fn turn(name: &str, to: i32) {
    if quick(name) != Some(to) {
        QUICK.with_borrow_mut(|q| q.iter_mut().filter(|x| x.0 == name).for_each(|x| x.1 = to));
        if name == FOCUS {
            notes::expect_mode(to);
        }
        ask(format!("quick {name} {to}"));
    }
}

#[derive(Default)]
struct Notes {
    scroll: f32,
}

/// Where the notifications start.
fn top() -> f32 {
    TILES + if quick("brightness").is_some() { SLIDER } else { 0. }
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
        let known: Vec<_> = (0..SWITCHES.len()).filter(|&i| quick(SWITCHES[i].0).is_some()).collect();
        let w = (ui.w - 16. - 6. * known.len() as f32) / (known.len() + 1) as f32;
        let tile = |ui: &mut Ui, n: usize, id: usize, (name, glyph): (&str, char), on: bool| {
            let r = (8. + n as f32 * (w + 6.), 10., w, TILES - 18.);
            ui.fill(r, if on { a(ui.accent(), 0.3) } else { a(WHITE, 0.055) }, 7.);
            ui.button(r, id, 7.);
            ui.icon((r.0, r.1 + 6., w, 26.), glyph, 16., if on { a(ui.accent(), 1.) } else { a(WHITE, 0.85) });
            ui.text((r.0, r.1 + 34., w, 18.), name, 10., 400, a(WHITE, 0.8), Align::Center);
        };
        for (n, &i) in known.iter().enumerate() {
            let (key, mut name, glyph) = SWITCHES[i];
            if key == FOCUS && notes::mode().is_some() {
                name = "Do not disturb"; // Its name since Windows 11.
            }
            let on = quick(key) != Some(0);
            tile(ui, n, SWITCH + i, (name, glyph), on);
            ui.tip(SWITCH + i, if on { "On" } else { "Off" });
        }
        tile(ui, known.len(), SNIP, ("Screenshot", '\u{e722}'), false);
        if let Some(b) = quick("brightness") {
            ui.icon((12., TILES, 28., SLIDER), '\u{e706}', 14., a(WHITE, 0.85));
            ui.slider((52., TILES, ui.w - 80., SLIDER), BRIGHTNESS, b as f32 / 100.);
            ui.name(BRIGHTNESS, "Brightness");
        }
        let head = top();
        ui.text((16., head, 200., HEAD), "Notifications", 13., 600, a(WHITE, 0.95), Align::Left);
        ui.icon_button((ui.w - 40., head + 8., 30., 28.), SETTINGS, '\u{e713}', 12., true);
        ui.tip(SETTINGS, "Notification settings");
        let head = head + HEAD;
        let Some(all) = notes::list() else {
            let say = "Windows does not let apps read notifications on this PC.";
            ui.text((16., head, ui.w - 32., 22.), say, 11.5, 400, a(WHITE, 0.7), Align::Left);
            for (i, (id, label)) in [(ALLOW, "Change that"), (IN_WINDOWS, "Show in Windows")].into_iter().enumerate() {
                let r = (16. + i as f32 * 140., head + 32., 132., 28.);
                ui.fill(r, a(WHITE, 0.08), 5.);
                ui.button(r, id, 5.);
                ui.text(r, label, 11.5, 400, a(WHITE, 0.92), Align::Center);
            }
            return;
        };
        if all.is_empty() {
            ui.text((0., head, ui.w, ui.h - head - 16.), "Nothing new", 12., 400, a(WHITE, 0.5), Align::Center);
            return;
        }
        ui.button((ui.w - 114., head - HEAD + 8., 70., 28.), CLEAR, 5.);
        ui.text((ui.w - 114., head - HEAD + 8., 70., 28.), "Clear all", 11., 400, a(WHITE, 0.8), Align::Center);
        let area = (8., head, ui.w - 16., ui.h - head - 8.);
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
                    ask("quick".into());
                } else if !visible(h) {
                    return;
                }
                let rows = notes::count().unwrap_or(0) as f32;
                below_bar(h, BELL, (W, top() + HEAD + (rows * ROW + 8.).clamp(84., 5.5 * ROW)));
            }
            Ev::Wheel(_, d) => self.scroll -= d * ROW,
            Ev::Click(CLEAR) => notes::clear(),
            Ev::Click(SETTINGS) => apps::launch("noir:settings notifications"),
            Ev::Click(ALLOW) => apps::launch("noir:settings userNotificationListener"),
            Ev::Click(IN_WINDOWS) => {
                fade_out(h);
                shell::send_keys(&[(VK_LWIN, true), (VK_A, true), (VK_A, false), (VK_LWIN, false)]);
            }
            Ev::Click(SNIP) => {
                fade_out(h);
                apps::launch("ms-screenclip:");
            }
            Ev::Click(i @ SWITCH..NOTE) => {
                if let Some((name, ..)) = SWITCHES.get(i - SWITCH) {
                    turn(name, (quick(name) == Some(0)) as i32);
                }
            }
            Ev::Slide(BRIGHTNESS, v) => turn("brightness", (v * 100.).round() as i32),
            Ev::Click(i) if i >= REMOVE => _ = id(i - REMOVE).map(notes::remove),
            Ev::Click(i) if i >= NOTE => {
                _ = id(i - NOTE).map(notes::open);
                fade_out(h);
            }
            Ev::Middle(i) if i >= NOTE => _ = id((i - NOTE) % (REMOVE - NOTE)).map(notes::remove),
            _ => {}
        }
    }

    fn arrows(&self) -> bool {
        true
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
