//! Top status bar: virtual desktops, what is playing, clock, tray icons and system status.
use crate::{
    apps,
    gfx::*,
    media, notes,
    shell::{self, Cmd},
    sys::{self, Net, volume_glyph},
    tray,
};
use windows::Win32::{
    Foundation::{HWND, POINT},
    System::SystemInformation::GetLocalTime,
    UI::{Input::KeyboardAndMouse::*, Shell::NIN_SELECT, WindowsAndMessaging::*},
};
use windows::core::PCWSTR;

pub const HEIGHT: f32 = 28.;

const DESKTOP: usize = 100;
const GEAR: usize = 200;
const BATTERY: usize = 201;
pub const VOLUME: usize = 202;
const NETWORK: usize = 203;
const LOAD: usize = 204;
pub const BELL: usize = 205;
pub const CLOCK: usize = 206;
const PLAY: usize = 207;
const TRACK: usize = 208;
const LAYOUT: usize = 209;
pub const MORE: usize = 210;
/// Not a button like the others, so that a fast second click counts as a double-click.
pub const TRAY: usize = 10_000;
const ICON: f32 = 22.;

struct Bar {
    desktops: (usize, usize),
    wheel: Notches,
}

thread_local! {
    /// The tray icons for which the bar has no room.
    static REST: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(vec![]) };
}

pub fn create() -> HWND {
    let h = window("NOIR Bar", true, (0, 0, 100, 10), Box::new(Bar { desktops: (1, 0), wheel: Notches::default() }));
    fit(h);
    h
}

fn fit(h: HWND) {
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    place(h, 0, 0, w, (HEIGHT * scale(h)) as i32);
}

impl View for Bar {
    fn draw(&mut self, ui: &mut Ui) {
        let (w, h) = (ui.w, ui.h);
        // The bar runs edge to edge, so its own border would only show as a stray line on three sides.
        let borders = std::mem::replace(&mut ui.cfg.borders, false);
        ui.glass((0., 0., w, h), 0., 0.82);
        ui.cfg.borders = borders;
        ui.fill((0., h - 1., w, 1.), a(WHITE, 0.05), 0.);

        let s = sys::stats();
        let cw = ui.measure(&s.clock, 11.5, 600) + 24.;
        let clock = ((w - cw) / 2., 3., cw, h - 6.);
        ui.button(clock, CLOCK, 4.);
        ui.text(clock, &s.clock, 11.5, 600, a(WHITE, 0.95), Align::Center);
        ui.tip(CLOCK, sys::date(&unsafe { GetLocalTime() }, PCWSTR::null()));

        let (count, now) = self.desktops;
        // Of a great many desktops, those up to the current one.
        let fit = ((clock.0 - 20.) / 27.).max(1.) as usize;
        let shown = count.max(3).min(fit);
        let first = (now + 1).saturating_sub(fit);
        for (n, i) in (first..first + shown).enumerate() {
            let r = (12. + n as f32 * 27., 4., 24., h - 8.);
            ui.button(r, DESKTOP + i, 4.);
            let on = ui.anim(DESKTOP + i + 1_000_000, (i == now) as u32 as f32);
            ui.fill(r, a(ui.accent(), 0.22 * on), 4.);
            let c = if i == now { a(ui.accent(), 1.) } else { a(WHITE, if i < count { 0.75 } else { 0.35 }) };
            ui.text(r, &format!("{:02}", i + 1), 11., 600, c, Align::Center);
            let what = if i < count { "Desktop" } else { "New desktop" };
            ui.tip(DESKTOP + i, format!("{what} {}", i + 1));
        }

        let left = 22. + shown as f32 * 27.;
        if let Some(t) = media::now().filter(|_| ui.cfg.playing && clock.0 - left > 140.) {
            let both = if t.artist.is_empty() { t.title } else { format!("{}  •  {}", t.title, t.artist) };
            let tw = (ui.measure(&both, 11., 400) + 14.).min(clock.0 - left - 40.).min(320.);
            ui.icon_button((left, 3., 24., h - 6.), PLAY, if t.playing { '\u{e769}' } else { '\u{e768}' }, 10., true);
            ui.tip(PLAY, if t.playing { "Pause" } else { "Play" });
            let r = (left + 26., 3., tw, h - 6.);
            ui.button(r, TRACK, 4.);
            ui.text((r.0 + 6., r.1, r.2 - 10., r.3), &both, 11., 400, a(WHITE, 0.8), Align::Left);
            ui.tip(TRACK, both);
        }

        // Status, from the right edge.
        let mut items: Vec<(usize, char, String, String, bool)> = vec![];
        let mut item = |id, glyph, label: String, tip: String, divider| items.push((id, glyph, label, tip, divider));
        item(GEAR, '\u{e713}', String::new(), "NOIR Suite".into(), true);
        if let Some((p, mains)) = s.battery {
            let left = s.lasts.map(|m| format!(", {} h {} min left", m / 60, m % 60)).unwrap_or_default();
            let tip = if mains { "Battery, plugged in".into() } else { format!("Battery{left}") };
            item(BATTERY, battery_glyph(p, mains), format!("{p}%"), tip, true);
        }
        let vol = s.volume.map_or("No audio".into(), |(v, mute)| if mute { "Muted".into() } else { format!("{v}%") });
        item(VOLUME, volume_glyph(s.volume), vol, "Sound. Scroll to change the volume".into(), true);
        let (glyph, net) = match s.net {
            Net::Wifi => ('\u{e701}', "Wi-Fi"),
            Net::Ethernet => ('\u{e839}', "Ethernet"),
            Net::Offline => ('\u{f384}', "Offline"),
        };
        item(NETWORK, glyph, net.into(), "Network settings".into(), true);
        if !s.layout.is_empty() {
            item(LAYOUT, '\u{e765}', s.layout, "Keyboard layout. Click for the next one".into(), true);
        }
        if ui.cfg.load {
            item(LOAD, '\u{e950}', format!("CPU {}%  •  RAM {}%", s.cpu, s.ram), "Task Manager".into(), false);
        }
        let count = notes::count().filter(|&n| n > 0);
        let mut tip = count.map_or("Notifications".into(), |n| format!("{n} notification{}", if n == 1 { "" } else { "s" }));
        let held = super::notes::held_back();
        if held {
            tip += ". They do not pop up now";
        }
        item(BELL, if held { '\u{e708}' } else { '\u{ea8f}' }, count.map(|n| n.to_string()).unwrap_or_default(), tip, false);

        // On a narrow screen some keep only their icon, so that a few tray icons still fit next to the clock.
        let wide = |ui: &Ui, label: &str| if label.is_empty() { 27. } else { ui.measure(label, 11., 400) + 32. };
        let room = w - 10. - clock.0 - clock.2 - 8. - ICON * 3.;
        for id in [NETWORK, LOAD, VOLUME] {
            if items.iter().map(|i| wide(ui, &i.2) + 7.).sum::<f32>() > room {
                for i in items.iter_mut().filter(|i| i.0 == id) {
                    i.3 = format!("{}. {}", std::mem::take(&mut i.2), i.3);
                }
            }
        }
        let mut x = w - 10.;
        for (id, glyph, label, tip, divider) in items {
            let iw = wide(ui, &label);
            x -= iw;
            ui.button((x, 3., iw, h - 6.), id, 4.);
            ui.icon((x + 5., 0., 16., h), glyph, 12., a(WHITE, 0.85));
            ui.text((x + 25., 0., iw - 23., h), &label, 11., 400, a(WHITE, 0.85), Align::Left);
            ui.tip(id, tip);
            if divider {
                ui.fill((x - 4., 9., 1., h - 18.), a(WHITE, 0.16), 0.);
            }
            x -= 7.;
        }

        // As many tray icons as fit next to the clock.
        let mut icons = tray::shown();
        let room = ((x - clock.0 - clock.2 - 8.) / ICON).max(0.) as usize;
        let rest = if icons.len() > room { icons.split_off(room.saturating_sub(1)) } else { vec![] };
        for &i in icons.iter().rev() {
            x -= ICON;
            tray_icon(ui, (x, 3., ICON, h - 6.), i);
        }
        if !rest.is_empty() {
            x -= ICON;
            ui.icon_button((x, 3., ICON, h - 6.), MORE, '\u{e70d}', 9., true);
            ui.tip(MORE, "More icons");
        }
        if REST.with_borrow(|old| *old != rest) {
            REST.set(rest);
            shell::post(Cmd::Stats, 0); // Their panel may be open.
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                self.desktops = shell::desktops();
                fit(h);
            }
            Ev::Click(i @ DESKTOP..GEAR) => shell::go_to_desktop(i - DESKTOP),
            Ev::Wheel(DESKTOP..GEAR, d) => {
                let (count, now) = self.desktops;
                let to = (now as i32 - self.wheel.turn(d)).clamp(0, count as i32 - 1) as usize;
                if to != now {
                    shell::go_to_desktop(to);
                }
            }
            Ev::Click(GEAR) => shell::post(Cmd::Suite, 0),
            Ev::Click(CLOCK) => shell::post(Cmd::Calendar, 0),
            Ev::Click(BATTERY) => apps::launch("noir:settings power"),
            Ev::Click(VOLUME | TRACK) => shell::post(Cmd::Sound, 0),
            Ev::Middle(VOLUME) => sys::order(sys::Order::Mute(true)),
            Ev::Wheel(VOLUME, d) => sys::order(sys::Order::Volume(d * 2., true)),
            Ev::Right(VOLUME) => apps::launch("noir:settings sound"),
            Ev::Click(PLAY) | Ev::Middle(TRACK) => media::order(media::Order::Toggle),
            Ev::Click(NETWORK) => apps::launch("noir:settings network"),
            Ev::Click(LAYOUT) => sys::next_layout(),
            Ev::Right(LAYOUT) => apps::launch("noir:settings language"),
            Ev::Click(LOAD) => apps::launch("taskmgr.exe"),
            Ev::Click(BELL) => shell::post(Cmd::Notes, 0),
            Ev::Click(MORE) => shell::post(Cmd::More, 0),
            ev if tray_event(&ev) => {}
            Ev::Right(_) => {
                let all = ["Show the desktop", "Task Manager", "Files", "Run…", "", "NOIR Settings", "Exit NOIR"];
                let below = POINT { y: ((HEIGHT + 4.) * scale(h)) as i32, ..cursor() };
                popup(h, below, all.iter().enumerate().map(|(i, s)| (s.to_string(), i)).collect());
            }
            Ev::Menu(i) => match i {
                0 => shell::send_keys(&[(VK_LWIN, true), (VK_D, true), (VK_D, false), (VK_LWIN, false)]),
                1 => apps::launch("taskmgr.exe"),
                2 => shell::post(Cmd::Files, 0),
                3 => shell::send_keys(&[(VK_LWIN, true), (VK_R, true), (VK_R, false), (VK_LWIN, false)]),
                5 => shell::post(Cmd::Settings, 0),
                _ => shell::post(Cmd::Quit, 0),
            },
            _ => {}
        }
    }
}

fn tray_icon(ui: &mut Ui, r: R, i: usize) {
    ui.button(r, TRAY + i, 4.);
    let tip = tray::ICONS.with_borrow(|v| {
        let icon = v.get(i)?; // Its app can have taken it away since the bar was drawn.
        if let Some(b) = &icon.image {
            ui.image((r.0 + (r.2 - 15.) / 2., r.1 + (r.3 - 15.) / 2., 15., 15.), b, 0.9);
        }
        Some(icon.name())
    });
    ui.tip(TRAY + i, tip.unwrap_or_default());
}

/// Passes what the mouse does to a tray icon on to its app.
fn tray_event(ev: &Ev) -> bool {
    let (id, messages): (usize, &[u32]) = match *ev {
        Ev::Click(i) => (i, &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT]),
        Ev::Double(i) => (i, &[WM_LBUTTONDBLCLK, WM_LBUTTONUP]),
        Ev::Middle(i) => (i, &[WM_MBUTTONDOWN, WM_MBUTTONUP]),
        Ev::Right(i) => (i, &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU]),
        Ev::Hover(i) => (i, &[WM_MOUSEMOVE]), // Some only bring their name up to date then.
        _ => return false,
    };
    if id >= TRAY {
        tray::mouse(id - TRAY, messages);
    }
    id >= TRAY
}

/// The tray icons that did not fit in the bar.
struct More;

const CELL: f32 = 36.;
const PER_ROW: usize = 6;

pub fn create_more() -> HWND {
    window("NOIR Tray", true, (0, 0, 10, 10), Box::new(More))
}

impl View for More {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 9., 0.86);
        for (n, i) in REST.with_borrow(Vec::clone).into_iter().enumerate() {
            let (col, row) = ((n % PER_ROW) as f32, (n / PER_ROW) as f32);
            tray_icon(ui, (6. + col * CELL, 6. + row * CELL, CELL, CELL), i);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                let n = REST.with_borrow(Vec::len);
                if n == 0 {
                    return fade_out(h);
                }
                let size = (n.min(PER_ROW) as f32 * CELL + 12., n.div_ceil(PER_ROW) as f32 * CELL + 12.);
                shell::below_bar(h, MORE, size);
            }
            ev => _ = tray_event(&ev),
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

fn battery_glyph(percent: u32, mains: bool) -> char {
    let step = (percent + 5) / 10;
    let code = match (mains, step) {
        (false, 10) => 0xe83f,
        (true, 10) => 0xea93,
        (false, s) => 0xe850 + s,
        (true, 9) => 0xe83e,
        (true, s) => 0xe85a + s,
    };
    char::from_u32(code).unwrap()
}
