//! Top status bar: virtual desktops, clock, tray icons and system status.
use crate::{
    apps,
    gfx::*,
    shell::{self, Cmd},
    sys::{Net, STATS, change_volume, volume_glyph},
    tray,
};
use windows::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const HEIGHT: f32 = 28.;

const DESKTOP: usize = 100;
const GEAR: usize = 200;
const BATTERY: usize = 201;
const VOLUME: usize = 202;
const NETWORK: usize = 203;
const LOAD: usize = 204;
const BELL: usize = 205;
const TRAY: usize = 300;

struct Bar {
    desktops: (usize, usize),
}

pub fn create() -> HWND {
    let h = window("NOIR Bar", true, (0, 0, 100, 10), Box::new(Bar { desktops: (1, 0) }));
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

        let (count, now) = self.desktops;
        for i in 0..count.max(3) {
            let r = (12. + i as f32 * 27., 4., 24., h - 8.);
            ui.button(r, DESKTOP + i, 4.);
            let on = ui.anim(DESKTOP + i + 1_000_000, (i == now) as u32 as f32);
            ui.fill(r, a(ui.accent(), 0.22 * on), 4.);
            let c = if i == now { a(ui.accent(), 1.) } else { a(WHITE, if i < count { 0.75 } else { 0.35 }) };
            ui.text(r, &format!("{:02}", i + 1), 11., 600, c, Align::Center);
        }

        let s = STATS.with_borrow(Clone::clone);
        ui.text((0., 0., w, h), &s.clock, 11.5, 600, a(WHITE, 0.95), Align::Center);

        // Status, laid out from the right edge.
        let mut x = w - 10.;
        let mut item = |ui: &mut Ui, id: usize, glyph: char, label: &str, divider: bool| {
            let tw = if label.is_empty() { 0. } else { ui.measure(label, 11., 400) + 5. };
            let iw = 27. + tw;
            x -= iw;
            ui.button((x, 3., iw, h - 6.), id, 4.);
            ui.icon((x + 5., 0., 16., h), glyph, 12., a(WHITE, 0.85));
            ui.text((x + 25., 0., tw + 4., h), label, 11., 400, a(WHITE, 0.85), Align::Left);
            if divider {
                ui.fill((x - 4., 9., 1., h - 18.), a(WHITE, 0.16), 0.);
            }
            x -= 7.;
        };
        item(ui, GEAR, '\u{e713}', "", true);
        if let Some((p, mains)) = s.battery {
            item(ui, BATTERY, battery_glyph(p, mains), &format!("{p}%"), true);
        }
        let vol = s.volume.map_or("No audio".into(), |(v, mute)| if mute { "Muted".into() } else { format!("{v}%") });
        item(ui, VOLUME, volume_glyph(s.volume), &vol, true);
        let (glyph, net) = match s.net {
            Net::Wifi => ('\u{e701}', "Wi-Fi"),
            Net::Ethernet => ('\u{e839}', "Ethernet"),
            Net::Offline => ('\u{f384}', "Offline"),
        };
        item(ui, NETWORK, glyph, net, true);
        item(ui, LOAD, '\u{e950}', &format!("CPU {}%  •  RAM {}%", s.cpu, s.ram), false);
        item(ui, BELL, '\u{ea8f}', "", false);

        for i in tray::shown().into_iter().rev() {
            x -= 22.;
            let r = (x, 3., 22., h - 6.);
            ui.button(r, TRAY + i, 4.);
            tray::ICONS.with_borrow(|v| match &v[i].image {
                Some(b) => ui.image((x + 3.5, (h - 15.) / 2., 15., 15.), b, 0.9),
                None => ui.icon(r, '\u{ecaa}', 12., a(WHITE, 0.8)),
            });
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                self.desktops = shell::desktops();
                fit(h);
            }
            Ev::Click(i @ DESKTOP..GEAR) => shell::go_to_desktop(i - DESKTOP),
            Ev::Click(GEAR) => shell::post(Cmd::Suite, 0),
            Ev::Click(BATTERY) => apps::launch("noir:settings power"),
            Ev::Click(VOLUME) => change_volume(0),
            Ev::Wheel(VOLUME, d) => shell::post(Cmd::Volume, (d * 2.) as isize),
            Ev::Right(VOLUME) => apps::launch("noir:settings sound"),
            Ev::Click(NETWORK) => apps::launch("noir:settings network"),
            Ev::Click(LOAD) => apps::launch("taskmgr.exe"),
            // Notifications belong to Windows and cannot be redrawn, so this opens its own list of them.
            Ev::Click(BELL) => shell::send_keys(&[(VK_LWIN, true), (VK_A, true), (VK_A, false), (VK_LWIN, false)]),
            Ev::Click(i) if i >= TRAY => tray::click(i - TRAY, false),
            Ev::Right(i) if i >= TRAY => tray::click(i - TRAY, true),
            _ => {}
        }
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
