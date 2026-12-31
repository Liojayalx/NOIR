//! Floating dock: pinned apps, then anything else that is running.
use crate::{
    apps::{self, AppWin, FILES, LAUNCHER, SETTINGS, SUITE},
    config::{cfg, update},
    gfx::*,
    shell::activate,
};
use std::path::Path;
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const CELL: f32 = 44.;
const PANEL: f32 = 48.;
const MARGIN: f32 = 6.;
/// Transparent, click-through space above the panel for the hovered item's name.
const LABEL: f32 = 34.;
/// Kept free of maximised windows.
pub const RESERVED: f32 = PANEL + MARGIN * 2.;

const ITEM: usize = 100;
const PIN: usize = 1;
const NEW: usize = 2;
const CLOSE_ALL: usize = 3;

struct Item {
    key: String,
    /// What a pinned shortcut points at.
    target: Option<String>,
    pinned: bool,
    wins: Vec<AppWin>,
}

impl Item {
    fn name(&self) -> String {
        if let Some(w) = self.wins.first() {
            return w.title.clone();
        }
        match self.key.as_str() {
            FILES => "NOIR Files".into(),
            SUITE => "NOIR Suite".into(),
            LAUNCHER => "Apps".into(),
            SETTINGS => "NOIR Settings".into(),
            k => Path::new(k).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        }
    }
}

#[derive(Default)]
struct Dock {
    items: Vec<Item>,
    foreground: isize,
    menu_for: usize,
}

pub fn create() -> HWND {
    window("NOIR Dock", true, (0, 0, 10, 10), Box::new(Dock::default()))
}

fn pins() -> Vec<String> {
    cfg().pins.unwrap_or_else(apps::default_pins)
}

impl Dock {
    fn refresh(&mut self, h: HWND) {
        let old = std::mem::take(&mut self.items);
        self.items = pins()
            .into_iter()
            .map(|key| {
                // Reading a shortcut touches the disk, so keep what is already known.
                let target = match old.iter().find(|i| i.key == key) {
                    Some(i) => i.target.clone(),
                    None if key.to_lowercase().ends_with(".lnk") => apps::link_target(&key),
                    None => None,
                };
                Item { key, target, pinned: true, wins: vec![] }
            })
            .collect();
        // Oldest handle order would be arbitrary; reversing the z-order keeps new apps to the right.
        let mut wins = apps::windows();
        wins.reverse();
        // Keep unpinned apps where they already were, so icons do not shuffle on every focus change.
        wins.sort_by_key(|w| old.iter().position(|i| !i.pinned && i.key == w.key).unwrap_or(usize::MAX));
        for w in wins {
            match self.items.iter_mut().find(|i| apps::same_app(&i.key, i.target.as_deref(), &w.key)) {
                Some(i) => i.wins.push(w),
                None => self.items.push(Item { key: w.key.clone(), target: None, pinned: false, wins: vec![w] }),
            }
        }
        for i in &mut self.items {
            i.wins.sort_by_key(|w| w.hwnd);
        }
        // Clicking a floating surface must not count as leaving the app.
        let fg = unsafe { GetForegroundWindow() };
        self.foreground = fg.0 as isize;

        let k = scale(h);
        let w = (self.items.len() as f32 * CELL + 10.).max(200.);
        let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let (pw, ph) = ((w * k) as i32, ((LABEL + PANEL) * k) as i32);
        place(h, (sw - pw) / 2, sh - ph - (MARGIN * k) as i32, pw, ph);
    }

    fn press(&mut self, i: usize) {
        let Some(it) = self.items.get(i) else { return };
        let at = it.wins.iter().position(|w| w.hwnd == self.foreground);
        match (it.wins.len(), at) {
            (0, _) => apps::launch(&it.key),
            (1, Some(_)) => unsafe { _ = ShowWindowAsync(apps::hwnd(self.foreground), SW_MINIMIZE) },
            (n, at) => activate(apps::hwnd(it.wins[at.map_or(0, |a| (a + 1) % n)].hwnd)),
        }
    }
}

impl View for Dock {
    fn draw(&mut self, ui: &mut Ui) {
        let n = self.items.len();
        let width = n as f32 * CELL + 10.;
        let left = (ui.w - width) / 2.;
        ui.glass((left, LABEL, width, PANEL), 12., 0.72);
        let mut label = None;
        for (i, it) in self.items.iter().enumerate() {
            let x = left + 5. + i as f32 * CELL;
            let r = (x, LABEL + 2., CELL, PANEL - 4.);
            let hv = ui.hot(r, ITEM + i).min(1.);
            let active = it.wins.iter().any(|w| w.hwnd == self.foreground);
            let cell = (x + 3., LABEL + 5., CELL - 6., PANEL - 10.);
            ui.fill(cell, a(WHITE, 0.07 * hv + if active { 0.09 } else { 0. }), 8.);
            let (s, lift) = (26. + 3. * hv, 2. * hv);
            app_icon(ui, (x + (CELL - s) / 2., LABEL + 9. - lift, s, s), &it.key);
            if !it.wins.is_empty() {
                let w = ui.anim(ITEM + i + 1_000_000, if active { 14. } else { 4. });
                let c = if active { a(ui.accent(), 1.) } else { a(WHITE, 0.5) };
                ui.fill((x + (CELL - w) / 2., LABEL + PANEL - 7., w, 2.5), c, 1.25);
            }
            if hv > 0.3 {
                label = Some((it.name(), x + CELL / 2., hv));
            }
        }
        if let Some((name, cx, hv)) = label {
            let w = (ui.measure(&name, 11.5, 400) + 22.).min(ui.w);
            let r = ((cx - w / 2.).clamp(0., ui.w - w), 2., w, 26.);
            ui.glass(r, 7., 0.9);
            ui.text((r.0 + 10., r.1, w - 20., r.3), &name, 11.5, 400, a(WHITE, 0.95 * hv), Align::Center);
        }
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(0) => self.refresh(h),
            Ev::Poke(n) => self.press(n - 1),
            Ev::Click(i) if i >= ITEM => self.press(i - ITEM),
            Ev::Middle(i) if i >= ITEM => {
                if let Some(it) = self.items.get(i - ITEM) {
                    apps::launch(&it.key);
                }
            }
            Ev::Right(i) if i >= ITEM => {
                let Some(it) = self.items.get(i - ITEM) else { return };
                self.menu_for = i - ITEM;
                let mut m = vec![
                    ("Open new window".into(), NEW),
                    (if it.pinned { "Unpin from dock" } else { "Pin to dock" }.into(), PIN),
                ];
                if !it.wins.is_empty() {
                    m.push((if it.wins.len() > 1 { "Close all windows" } else { "Close window" }.into(), CLOSE_ALL));
                }
                popup(h, cursor(), m);
            }
            Ev::Menu(c) => {
                let Some(it) = self.items.get(self.menu_for) else { return };
                match c {
                    NEW => apps::launch(&it.key),
                    CLOSE_ALL => {
                        for w in &it.wins {
                            unsafe { _ = PostMessageW(Some(apps::hwnd(w.hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                        }
                    }
                    PIN => {
                        let mut p = pins();
                        if it.pinned { p.retain(|k| *k != it.key) } else { p.push(it.key.clone()) }
                        update(|c| c.pins = Some(p));
                        self.refresh(h);
                    }
                    _ => {}
                }
            }
            Ev::Key(VK_ESCAPE) => {}
            _ => {}
        }
    }
}

/// An app's own icon in greyscale, or a drawn one for NOIR's own windows.
pub fn app_icon(ui: &mut Ui, r: R, key: &str) {
    let (x, y, w, h) = r;
    let own = apps::app().to_string_lossy().into_owned();
    match key {
        FILES => folder(ui, r, 0xf2f2f2, 0xa8a8a8, ' '),
        SUITE => ui.icon(r, '\u{e713}', w * 0.86, a(0xdadada, 1.)),
        LAUNCHER => ui.icon(r, '\u{e71d}', w * 0.86, a(0xdadada, 1.)),
        _ => match apps::icon(&ui.g, if key == SETTINGS { &own } else { key }) {
            Some(b) => ui.image(r, &b, 1.),
            None => {
                ui.fill((x + 1., y + 1., w - 2., h - 2.), a(WHITE, 0.12), 6.);
                ui.icon(r, '\u{ecaa}', w * 0.5, a(WHITE, 0.8));
            }
        },
    }
}

/// A folder in NOIR's own style, with an optional glyph on its front.
pub fn folder(ui: &Ui, (x, y, w, h): R, light: u32, dark: u32, glyph: char) {
    let u = w / 32.;
    let shade = |c: u32, k: f32| (0..3).fold(0, |v, i| v | (((c >> (i * 8) & 255) as f32 * k) as u32) << (i * 8));
    let top = y + (h - 26. * u) / 2.;
    ui.fill((x, top, 14. * u, 10. * u), a(shade(dark, 0.72), 1.), 3. * u);
    ui.fill((x, top + 3. * u, w, 20. * u), a(shade(dark, 0.72), 1.), 3. * u);
    ui.gradient((x, top + 6. * u, w, 20. * u), a(light, 1.), a(dark, 1.), 3. * u);
    if glyph != ' ' {
        ui.icon((x, top + 6. * u, w, 20. * u), glyph, 13. * u, a(WHITE, 0.95));
    }
}
