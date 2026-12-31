//! Floating dock: pinned apps, then anything else that is running.
use super::preview;
use crate::{
    apps::{self, AppWin, FILES, LAUNCHER, RECYCLE_BIN, SETTINGS, SUITE},
    config::{cfg, update},
    gfx::*,
    shell::{self, activate},
    taskband::{self, Kind},
};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::channel},
    time::Duration,
};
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

// Entries of an item's menu.
const PIN: usize = 1;
const NEW: usize = 2;
const CLOSE_ALL: usize = 3;
const ADMIN: usize = 4;
const PLACE: usize = 5;
const EMPTY: usize = 6;
const RECENT: usize = 10;

/// Pokes above every item's number.
const MENU: usize = 1000;

/// The files an item's menu offers, found by a worker.
static FILES_LATELY: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);

struct Item {
    key: String,
    /// What a pinned shortcut points at.
    target: Option<String>,
    pinned: bool,
    wins: Vec<AppWin>,
}

impl Item {
    fn new(key: String, target: Option<String>, pinned: bool) -> Self {
        Item { key, target, pinned, wins: vec![] }
    }

    fn name(&self) -> String {
        match self.key.as_str() {
            FILES => "NOIR Files".into(),
            SUITE => "NOIR Suite".into(),
            LAUNCHER => "Apps".into(),
            SETTINGS => "NOIR Settings".into(),
            k => apps::name_soon(k),
        }
    }

    fn label(&self) -> String {
        match &self.wins[..] {
            [] => self.name(),
            [one] => one.title.clone(),
            all => format!("{}, {} windows", self.name(), all.len()),
        }
    }

    /// The program itself, if it is one with a file.
    fn exe(&self) -> Option<&str> {
        let file = self.target.as_deref().unwrap_or(&self.key);
        file.to_lowercase().ends_with(".exe").then_some(file)
    }
}

#[derive(Default)]
struct Dock {
    items: Vec<Item>,
    /// The running apps that are not pinned, from left to right.
    order: Vec<String>,
    foreground: isize,
    /// Width of an item, less than usual if there are many.
    cell: f32,
    menu_for: String,
    menu_at: POINT,
    hover: usize,
    /// The item whose windows or menu are on show, so that its name would be in the way.
    open: usize,
    /// Where the item that the mouse moves would go.
    place: usize,
}

thread_local! { static PREVIEW: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) }; }

pub fn create(preview: HWND) -> HWND {
    PREVIEW.set(preview);
    window("NOIR Dock", true, (0, 0, 10, 10), Box::new(Dock { cell: CELL, ..Default::default() }))
}

fn pins() -> Vec<String> {
    cfg().pins.unwrap_or_else(apps::default_pins)
}

/// Pins an app. Finding its shortcut reads the whole Start menu, so not on this thread.
pub fn pin(key: String, at: usize) {
    std::thread::spawn(move || {
        apps::with_com(|| {
            let (key, mut all) = (apps::pin_for(&key), pins());
            // It may be there already in another form, such as a shortcut to the same program.
            let program = apps::link_target(&key).unwrap_or_else(|| key.clone());
            let there = |p: &String| *p == key || apps::same_app(p, apps::link_target(p).as_deref(), &program);
            if !all.iter().any(there) {
                all.insert(at.min(all.len()), key);
                update(|c| c.pins = Some(all));
            }
        })
    });
}

impl Dock {
    fn refresh(&mut self, h: HWND) {
        let mut old = std::mem::take(&mut self.items);
        self.items = pins()
            .into_iter()
            .map(|key| {
                // Reading a shortcut or a name touches the disk, so keep what is already known.
                let known = old.iter().position(|i| i.key == key).map(|i| old.swap_remove(i));
                known.map(|i| Item { pinned: true, wins: vec![], ..i }).unwrap_or_else(|| {
                    let points = key.to_lowercase().ends_with(".lnk") || key.starts_with(apps::APPS_FOLDER);
                    let target = if points { apps::link_target(&key) } else { None };
                    Item::new(key, target, true)
                })
            })
            .collect();
        // Oldest handle order would be arbitrary; reversing the z-order keeps new apps to the right.
        let mut wins = apps::windows();
        wins.retain(|w| !taskband::hidden(w.hwnd));
        wins.reverse();
        // Keep unpinned apps where they already were, so icons do not shuffle on every focus change.
        wins.sort_by_key(|w| self.order.iter().position(|k| *k == w.key).unwrap_or(usize::MAX));
        for w in wins {
            match self.items.iter_mut().find(|i| apps::same_app(&i.key, i.target.as_deref(), &w.key)) {
                Some(i) => i.wins.push(w),
                None => {
                    let known = old.iter().position(|i| i.key == w.key).map(|i| old.swap_remove(i));
                    let i = known.unwrap_or_else(|| Item::new(w.key.clone(), None, false));
                    self.items.push(Item { pinned: false, wins: vec![w], ..i });
                }
            }
        }
        for i in &mut self.items {
            i.wins.sort_by_key(|w| w.hwnd);
        }
        self.order = self.items.iter().filter(|i| !i.pinned).map(|i| i.key.clone()).collect();
        // Clicking a floating surface must not count as leaving the app.
        let fg = unsafe { GetForegroundWindow() };
        self.foreground = fg.0 as isize;

        let k = scale(h);
        let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let n = self.items.len().max(1) as f32;
        self.cell = CELL.min((sw as f32 / k - 30.) / n);
        let w = (n * self.cell + 10.).max(200.);
        let (pw, ph) = ((w * k) as i32, ((LABEL + PANEL) * k) as i32);
        place(h, (sw - pw) / 2, sh - ph - (MARGIN * k) as i32, pw, ph);
    }

    fn press(&mut self, i: usize) {
        shell::poke(PREVIEW.get(), 1);
        let Some(it) = self.items.get(i) else { return };
        let at = it.wins.iter().position(|w| w.hwnd == self.foreground);
        match (it.wins.len(), at) {
            (0, _) => apps::launch(&it.key),
            // As the taskbar does it, so that the app can do something else, such as going to the tray.
            (1, Some(_)) => apps::command(self.foreground, SC_MINIMIZE),
            (n, at) => activate(apps::hwnd(it.wins[at.map_or(0, |a| (a + 1) % n)].hwnd)),
        }
    }

    fn preview(&mut self, h: HWND) {
        let i = self.hover.wrapping_sub(ITEM);
        let Some(it) = self.items.get(i).filter(|it| !it.wins.is_empty()) else { return };
        if let Some(mut from) = rect_of(h, ITEM + i) {
            from.top -= (2. * scale(h)) as i32;
            preview::open(PREVIEW.get(), it.wins.clone(), from);
            self.open = ITEM + i;
        }
    }

    /// Opens the menu of an item once its files are known.
    fn menu(&self, h: HWND) {
        let Some(it) = self.items.iter().find(|i| i.key == self.menu_for) else { return };
        let mut m: Vec<(String, usize)> = vec![];
        for (i, f) in FILES_LATELY.lock().unwrap().iter().enumerate() {
            m.push((f.file_name().unwrap_or_default().to_string_lossy().into_owned(), RECENT + i));
        }
        let mut add = |line: bool, entries: &[(&str, usize, bool)]| {
            let new = entries.iter().filter(|e| e.2).map(|e| (e.0.to_string(), e.1));
            if line && !m.is_empty() {
                m.push((String::new(), 0));
            }
            m.extend(new);
        };
        let bin = it.key == RECYCLE_BIN;
        let open = if it.wins.is_empty() || bin { "Open" } else { "Open new window" };
        let exe = it.exe().is_some();
        add(true, &[
            (open, NEW, true),
            ("Empty Recycle Bin", EMPTY, bin),
            ("Run as administrator", ADMIN, exe),
            ("Open file location", PLACE, exe),
        ]);
        add(true, &[(if it.pinned { "Unpin from dock" } else { "Pin to dock" }, PIN, true)]);
        let close = if it.wins.len() > 1 { "Close all windows" } else { "Close window" };
        add(false, &[(close, CLOSE_ALL, !it.wins.is_empty())]);
        popup(h, self.menu_at, m);
    }

    fn chosen(&mut self, h: HWND, entry: usize) {
        let Some(it) = self.items.iter().find(|i| i.key == self.menu_for) else { return };
        match entry {
            NEW => apps::launch(&it.key),
            ADMIN => apps::launch_as(&it.key, true),
            PLACE => {
                if let Some(folder) = it.exe().and_then(|e| Path::new(e).parent()) {
                    apps::spawn_self(&["files", &folder.to_string_lossy()]);
                }
            }
            EMPTY => apps::empty_recycle_bin(),
            CLOSE_ALL => it.wins.iter().for_each(|w| apps::close(w.hwnd)),
            PIN if it.pinned => {
                let key = it.key.clone();
                update(|c| c.pins = Some(pins().into_iter().filter(|k| *k != key).collect()));
                self.refresh(h);
            }
            PIN => pin(it.key.clone(), usize::MAX),
            i if i >= RECENT => {
                if let Some(f) = FILES_LATELY.lock().unwrap().get(i - RECENT) {
                    apps::launch(&f.to_string_lossy());
                }
            }
            _ => {}
        }
    }

    /// Moves an item to where the mouse let go of it. An app that was only running is pinned there.
    fn drop(&mut self, h: HWND, i: usize) {
        let (mut all, Some(it)) = (pins(), self.items.get(i)) else { return };
        if it.pinned && i < all.len() {
            let k = all.remove(i);
            all.insert(self.place.min(all.len()), k);
            update(|c| c.pins = Some(all));
            self.refresh(h);
        } else if self.place < all.len() {
            pin(it.key.clone(), self.place);
        }
    }
}

/// The line that shows how far an app is.
fn progress_colour(ui: &Ui, kind: Kind) -> u32 {
    match kind {
        Kind::Busy => a(ui.accent(), 0.45),
        Kind::Running => a(ui.accent(), 1.),
        Kind::Paused => a(0xe8b339, 1.),
        Kind::Failed => a(0xe5484d, 1.),
    }
}

impl View for Dock {
    fn draw(&mut self, ui: &mut Ui) {
        let (n, cell) = (self.items.len(), self.cell);
        let width = n as f32 * cell + 10.;
        let left = (ui.w - width) / 2.;
        ui.glass((left, LABEL, width, PANEL), 12., 0.72);
        let pinned = self.items.iter().filter(|i| i.pinned).count();
        if pinned > 0 && pinned < n {
            ui.fill((left + 4.5 + pinned as f32 * cell, LABEL + 13., 1., PANEL - 26.), a(WHITE, 0.14), 0.);
        }
        let dragged = ui.dragged().checked_sub(ITEM).filter(|&d| d < n);
        if let Some(d) = dragged {
            let at = ((ui.mouse().0 - left - 5.) / cell).max(0.) as usize;
            // Pinned apps stay among each other.
            self.place = at.min(if self.items[d].pinned { pinned - 1 } else { n - 1 });
        }
        let mut label = None;
        for (i, it) in self.items.iter().enumerate() {
            // The others make room for the one that is being moved.
            let slot = match dragged {
                Some(d) if d != i => {
                    let j = if i > d { i - 1 } else { i };
                    if j >= self.place { j + 1 } else { j }
                }
                _ => i,
            };
            let moved = dragged == Some(i);
            let x = if moved { ui.mouse().0 - cell / 2. } else { left + 5. + slot as f32 * cell };
            let r = (x, LABEL + 2., cell, PANEL - 4.);
            let hv = ui.hot(r, ITEM + i).min(1.);
            ui.name(ITEM + i, it.label());
            let active = it.wins.iter().any(|w| w.hwnd == self.foreground);
            let b = taskband::of(it.wins.iter().map(|w| w.hwnd));
            let round = (x + 3., LABEL + 5., cell - 6., PANEL - 10.);
            if b.attention && !active {
                ui.fill(round, a(ui.accent(), 0.34), 8.);
            }
            ui.fill(round, a(WHITE, 0.07 * hv + if active { 0.09 } else { 0. }), 8.);
            let full = 26. * (cell / CELL);
            let (s, lift) = (full + 3. * hv, 2. * hv);
            let icon = (x + (cell - s) / 2., LABEL + 22. - full / 2. - lift, s, s);
            app_icon(ui, icon, &it.key);
            if let Some(badge) = &b.badge {
                ui.image((icon.0 + s - 9., icon.1 - 3., 14., 14.), badge, 1.);
            }
            if let Some(p) = b.progress {
                let w = cell - 14.;
                ui.fill((x + 7., LABEL + PANEL - 8., w, 3.), a(WHITE, 0.16), 1.5);
                ui.fill((x + 7., LABEL + PANEL - 8., w * taskband::part(p), 3.), progress_colour(ui, p.0), 1.5);
            } else if !it.wins.is_empty() {
                let w = ui.anim(ITEM + i + 1_000_000, if active { 14. } else { 4. });
                let c = if active || b.attention { a(ui.accent(), 1.) } else { a(WHITE, 0.5) };
                ui.fill((x + (cell - w) / 2., LABEL + PANEL - 7., w, 2.5), c, 1.25);
            }
            if hv > 0.3 && dragged.is_none() && self.open != ITEM + i {
                label = Some((it.label(), x + cell / 2., hv));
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
            Ev::Poke(MENU) => self.menu(h),
            Ev::Poke(n) => self.press(n - 1),
            Ev::Click(i) if i >= ITEM => self.press(i - ITEM),
            Ev::Middle(i) if i >= ITEM => {
                if let Some(it) = self.items.get(i - ITEM) {
                    apps::launch(&it.key);
                }
            }
            Ev::Hover(i) => {
                (self.hover, self.open) = (i, 0);
                // Shorter when the previews of another app are open already.
                let wait = if visible(PREVIEW.get()) { 60 } else { 450 };
                unsafe { SetTimer(Some(h), T_TICK, wait, None) };
            }
            Ev::Tick => {
                unsafe { _ = KillTimer(Some(h), T_TICK) };
                self.preview(h);
            }
            Ev::Drag(_) => {
                self.hover = 0;
                shell::poke(PREVIEW.get(), 1);
            }
            Ev::Drop(i) if i >= ITEM => self.drop(h, i - ITEM),
            Ev::Right(i) if i >= ITEM => {
                let Some(it) = self.items.get(i - ITEM) else { return };
                shell::poke(PREVIEW.get(), 1);
                (self.menu_for, self.menu_at, self.hover, self.open) = (it.key.clone(), cursor(), 0, i);
                if let Some(r) = rect_of(h, i) {
                    self.menu_at.y = r.top - (6. * scale(h)) as i32;
                }
                let (key, h) = (it.exe().unwrap_or(&it.key).to_string(), h.0 as isize);
                let (tx, rx) = channel();
                std::thread::spawn(move || tx.send(apps::with_com(|| apps::recent(&key))));
                std::thread::spawn(move || {
                    // Files on a server that is away take long to miss. The menu does not wait for that.
                    let found = rx.recv_timeout(Duration::from_millis(400));
                    *FILES_LATELY.lock().unwrap() = found.unwrap_or_default();
                    shell::poke(apps::hwnd(h), MENU);
                });
            }
            Ev::Menu(entry) => self.chosen(h, entry),
            Ev::Key(VK_ESCAPE) => {}
            _ => {}
        }
    }

    fn drags(&self, id: usize) -> bool {
        id >= ITEM && self.items.len() > 1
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
