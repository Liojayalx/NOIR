//! The calendar below the clock.
use crate::{
    apps,
    gfx::*,
    shell::below_bar,
    sys::{date, locale, time},
    views::bar::CLOCK,
};
use windows::Win32::{
    Foundation::{HWND, SYSTEMTIME},
    Globalization::*,
    System::SystemInformation::GetLocalTime,
    UI::Input::KeyboardAndMouse::*,
};
use windows::core::{PCWSTR, w};

const CELL: (f32, f32) = (38., 30.);
const W: f32 = CELL.0 * 7. + 28.;
const H: f32 = 92. + 36. + 24. + CELL.1 * 6. + 14.;

const BACK: usize = 100;
const NEXT: usize = 101;
const TODAY: usize = 102;
const CLOCK_SETTINGS: usize = 103;

#[derive(Default)]
struct Calendar {
    /// The month on show, counted from this one.
    away: i32,
    wheel: Notches,
}

pub fn create() -> HWND {
    window("NOIR Calendar", true, (0, 0, 10, 10), Box::new(Calendar::default()))
}

/// Year and month (from 1), `away` months from a given one.
fn month((y, m): (i32, i32), away: i32) -> (i32, i32) {
    let n = y * 12 + m - 1 + away;
    (n.div_euclid(12), n.rem_euclid(12) + 1)
}

fn days_in(y: i32, m: i32) -> i32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 for Monday to 6 for Sunday, by Sakamoto's method.
fn weekday(y: i32, m: i32, d: i32) -> i32 {
    let y = if m < 3 { y - 1 } else { y };
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][m as usize - 1];
    (y + y / 4 - y / 100 + y / 400 + shift + d + 6) % 7
}

impl View for Calendar {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.88);
        let now = unsafe { GetLocalTime() };
        ui.button((8., 8., ui.w - 16., 72.), CLOCK_SETTINGS, 7.);
        ui.text((18., 12., ui.w - 36., 40.), &time(&now), 27., 600, a(WHITE, 0.96), Align::Left);
        ui.text((18., 50., ui.w - 36., 22.), &date(&now, PCWSTR::null()), 12., 400, a(WHITE, 0.7), Align::Left);
        ui.name(CLOCK_SETTINGS, "Date and time settings");
        ui.fill((14., 86., ui.w - 28., 1.), a(WHITE, 0.08), 0.);

        let today = (now.wYear as i32, now.wMonth as i32, now.wDay as i32);
        let (y, m) = month((today.0, today.1), self.away);
        let of = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: 1, ..Default::default() };
        ui.button((14., 94., 170., 28.), TODAY, 5.);
        ui.text((20., 94., 164., 28.), &date(&of, w!("MMMM yyyy")), 13., 600, a(WHITE, 0.95), Align::Left);
        ui.icon_button((ui.w - 78., 94., 30., 28.), BACK, '\u{e76b}', 10., true);
        ui.icon_button((ui.w - 46., 94., 30., 28.), NEXT, '\u{e76c}', 10., true);
        ui.name(BACK, "Previous month");
        ui.name(NEXT, "Next month");
        ui.tip(TODAY, "Back to today");

        let first: i32 = locale(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0);
        for i in 0..7 {
            let name = locale(PCWSTR::null(), LOCALE_SSHORTESTDAYNAME1 + ((first + i) % 7) as u32);
            let r = (14. + i as f32 * CELL.0, 126., CELL.0, 24.);
            ui.text(r, &name, 10.5, 600, a(WHITE, 0.5), Align::Center);
        }
        let lead = (weekday(y, m, 1) - first).rem_euclid(7);
        let (before, len) = (month((y, m), -1), days_in(y, m));
        for i in 0..42 {
            let d = i - lead + 1;
            let r = (14. + (i % 7) as f32 * CELL.0, 150. + (i / 7) as f32 * CELL.1, CELL.0, CELL.1);
            let (label, dim) = match d {
                d if d < 1 => (days_in(before.0, before.1) + d, true),
                d if d > len => (d - len, true),
                d => (d, false),
            };
            let is_today = (y, m, d) == today;
            if is_today {
                ui.fill((r.0 + 6., r.1 + 2., 26., 26.), a(ui.accent(), 1.), 13.);
            }
            let c = if is_today { a(0x101014, 1.) } else { a(WHITE, if dim { 0.25 } else { 0.9 }) };
            ui.text(r, &label.to_string(), 12., if is_today { 600 } else { 400 }, c, Align::Center);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(_) => {
                self.away = 0;
                below_bar(h, CLOCK, (W, H));
            }
            Ev::Click(BACK) | Ev::Key(VK_LEFT | VK_PRIOR) => self.away -= 1,
            Ev::Click(NEXT) | Ev::Key(VK_RIGHT | VK_NEXT) => self.away += 1,
            Ev::Click(TODAY) | Ev::Key(VK_HOME) => self.away = 0,
            Ev::Wheel(_, d) => self.away -= self.wheel.turn(d),
            Ev::Click(CLOCK_SETTINGS) => apps::launch("noir:settings datetime"),
            _ => {}
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_and_weekdays() {
        assert_eq!((month((2026, 12), 1), month((2026, 1), -1), month((2026, 6), -30)), ((2027, 1), (2025, 12), (2023, 12)));
        assert_eq!((days_in(2024, 2), days_in(1900, 2), days_in(2000, 2), days_in(2026, 4)), (29, 28, 29, 30));
        // Thursday, Friday, Thursday, Saturday.
        assert_eq!((weekday(2026, 12, 31), weekday(2027, 1, 1), weekday(2024, 2, 29), weekday(2000, 1, 1)), (3, 4, 3, 5));
    }
}
