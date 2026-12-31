//! NOIR Suite: every setting, and the way back to plain Windows.
use crate::{
    apps,
    config::{Config, FONTS, THEMES, update},
    gfx::*,
    shell::{self, Cmd},
};
use windows::Win32::Foundation::HWND;

const W: f32 = 314.;
const ROW: f32 = 32.;
const FONT: usize = 100;
const EXIT: usize = 152;
const ALL: usize = 153;
const THEME: usize = 200;
/// Themes in a row, one dot each.
const DOTS: usize = 12;
const DOT: f32 = 22.;

type Field = fn(&mut Config) -> &mut bool;
const TOGGLES: [(char, &str, Field); 7] = [
    ('\u{e7b3}', "Acrylic Glass Blur", |c| &mut c.blur),
    ('\u{e739}', "Thin Window Borders", |c| &mut c.borders),
    ('\u{e790}', "Dark App Windows", |c| &mut c.theming),
    ('\u{e76f}', "Compact Top Status Bar", |c| &mut c.bar),
    ('\u{e90e}', "Floating Dock", |c| &mut c.dock),
    ('\u{ea8f}', "Notifications in NOIR Style", |c| &mut c.notes),
    ('\u{e7e8}', "Start with Windows", |_| unreachable!()),
];
const LAST: usize = TOGGLES.len() - 1;

struct Suite;

pub fn create() -> HWND {
    window("NOIR Suite", false, (0, 0, W as i32, 10), Box::new(Suite))
}

/// Height of the card with the themes.
fn themes() -> f32 {
    40. + DOT * THEMES.len().div_ceil(DOTS) as f32
}

impl View for Suite {
    fn draw(&mut self, ui: &mut Ui) {
        let mut c = ui.cfg.clone();
        ui.glass((0., 0., ui.w, ui.h), 9., 0.86);
        ui.drag_area((0., 0., ui.w, 40.));
        ui.text((14., 0., 200., 40.), "NOIR Suite", 12.5, 600, a(WHITE, 0.95), Align::Left);
        ui.caption_buttons(40., false);

        let inner = ui.w - 28.;
        let card = |ui: &Ui, y: f32, h: f32| ui.fill((14., y, inner, h), a(WHITE, 0.045), 7.);
        let mut y = 40.;
        card(ui, y, 44.);
        ui.icon((22., y, 20., 44.), '\u{e771}', 15., a(WHITE, 0.9));
        ui.text((48., y + 6., 200., 17.), "System", 11.5, 600, a(WHITE, 0.95), Align::Left);
        ui.text((48., y + 22., 200., 15.), "Personalization  •  Active", 9.5, 400, a(WHITE, 0.6), Align::Left);
        ui.fill((ui.w - 32., y + 19., 6., 6.), a(ui.accent(), 1.), 3.);

        y += 52.;
        card(ui, y, ROW * (TOGGLES.len() + 1) as f32);
        let row = |ui: &mut Ui, y: f32, id: usize, glyph: char, name: &str, value: &str, right: f32| {
            ui.button((16., y + 2., inner - 4., ROW - 4.), id, 6.);
            ui.icon((22., y, 20., ROW), glyph, 13., a(WHITE, 0.88));
            ui.text((48., y, 180., ROW), name, 11.5, 400, a(WHITE, 0.95), Align::Left);
            ui.text((ui.w - 24. - right - 120., y, 120., ROW), value, 11., 400, a(WHITE, 0.65), Align::Right);
        };
        row(ui, y, FONT, '\u{e8d2}', "Custom Font", &c.font, 14.);
        ui.icon((ui.w - 34., y, 12., ROW), '\u{e76c}', 8., a(WHITE, 0.6));
        for (i, (glyph, name, field)) in TOGGLES.iter().enumerate() {
            y += ROW;
            ui.fill((22., y, inner - 16., 1.), a(WHITE, 0.06), 0.);
            let on = if i == LAST { shell::autostart() } else { *field(&mut c) };
            row(ui, y, FONT + 1 + i, *glyph, name, if on { "ON" } else { "OFF" }, 34.);
            ui.toggle((ui.w - 50., y + (ROW - 14.) / 2.), FONT + 1 + i, on);
        }

        y += ROW + 8.;
        card(ui, y, themes());
        ui.icon((22., y, 20., 34.), '\u{e790}', 14., a(WHITE, 0.88));
        ui.text((48., y, 160., 34.), "Theme Profile", 11.5, 400, a(WHITE, 0.95), Align::Left);
        ui.text((ui.w - 172., y, 148., 34.), THEMES[c.theme].0, 11., 400, a(WHITE, 0.65), Align::Right);
        let left = (ui.w - DOT * DOTS as f32) / 2.;
        for (i, &(name, accent, _)) in THEMES.iter().enumerate() {
            let r = (left + DOT * (i % DOTS) as f32, y + 34. + DOT * (i / DOTS) as f32, DOT, DOT);
            let k = 6.5 + ui.hot(r, THEME + i).min(1.);
            ui.fill((r.0 + 11. - k, r.1 + 11. - k, k * 2., k * 2.), a(accent, 1.), k);
            if i == c.theme {
                ui.stroke((r.0 + 1., r.1 + 1., 20., 20.), a(WHITE, 0.9), 10.);
            }
            ui.tip(THEME + i, name);
        }

        y += themes() + 8.;
        card(ui, y, 76.);
        ui.button((16., y + 2., inner - 4., 34.), ALL, 6.);
        ui.icon((22., y, 20., 38.), '\u{e713}', 13., a(WHITE, 0.88));
        ui.text((48., y, 230., 38.), "All settings", 11.5, 400, a(WHITE, 0.95), Align::Left);
        ui.icon((ui.w - 34., y, 12., 38.), '\u{e76c}', 8., a(WHITE, 0.6));
        y += 38.;
        ui.button((16., y + 2., inner - 4., 34.), EXIT, 6.);
        ui.icon((22., y, 20., 38.), '\u{e7a7}', 13., a(WHITE, 0.88));
        ui.text((48., y, 230., 38.), "Exit NOIR and restore Windows", 11.5, 400, a(WHITE, 0.95), Align::Left);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                let (k, m) = (scale(h), monitor_rect(h, true));
                let high = 40. + 44. + 8. + ROW * (TOGGLES.len() + 1) as f32 + 8. + themes() + 8. + 76. + 14.;
                let (w, hh, gap) = ((W * k) as i32, (high * k) as i32, (24. * k) as i32);
                place(h, m.right - w - gap, (m.top + gap).min(m.bottom - hh).max(m.top), w, hh);
                show(h, true);
            }
            Ev::Click(FONT) => popup(h, cursor(), FONTS.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect()),
            Ev::Menu(i) => update(|c| c.font = FONTS[i].into()),
            Ev::Click(i) if i >= THEME => update(|c| c.theme = i - THEME),
            Ev::Click(ALL) => apps::launch(apps::SETTINGS),
            Ev::Click(EXIT) => shell::post(Cmd::Quit, 0),
            Ev::Click(i) if i == FONT + 1 + LAST => shell::set_autostart(!shell::autostart()),
            Ev::Click(i) if i > FONT && i <= FONT + LAST => update(|c| {
                let b = TOGGLES[i - FONT - 1].2(c);
                *b = !*b;
            }),
            _ => {}
        }
    }
}
