//! Emoji, signs and text faces (Win+.): click one and it is typed into the window that was in use.
use super::clip::caret;
use crate::{
    config::{KEY, get_dword, get_str, set_dword, set_str},
    gfx::*,
    shell,
};
use std::collections::HashSet;
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::DirectWrite::IDWriteFont,
    UI::Input::KeyboardAndMouse::*,
};

/// A cell is as wide as high. A text face takes several.
const CELL: f32 = 40.;
const COLUMNS: usize = 9;
const HEAD: f32 = 44.;
const TABS: f32 = 32.;
const FOOT: f32 = 32.;
const W: f32 = CELL * COLUMNS as f32 + 20.;
const H: f32 = HEAD + TABS + 7. * CELL + FOOT + 4.;

const TAB: usize = 100;
const TONE: usize = 150;
/// Above what Tab reaches, as the arrow keys go through these.
const ITEM: usize = 10_000;

const RECENT: usize = 0;
const PEOPLE: usize = 2;
const SIGNS: usize = 9;
const FACES: usize = 10;
/// How many of the last used are kept: four rows.
const KEPT: usize = 4 * COLUMNS;
/// On the tabs from Smileys to Symbols.
const ICONS: [&str; 8] =
    ["\u{1f600}", "\u{1f44b}", "\u{1f43b}", "\u{1f354}", "\u{1f697}", "\u{26bd}", "\u{1f4a1}", "\u{1f523}"];
/// What people use most, best first: after the last used, and to begin with when several fit.
const LIKED: &str = "😂❤🤣👍😭🙏😘🥰😍😊🎉😁💕🥺😅🔥☺🤦♥🤷🙄😆🤗😉🎂🤔👏🙂😳🥳😎👌💜😔💪✨💖👀😋😏😢👉💗😩💯🌹💞🎈💙😃😡💐😜🙈🤞😄🤤🙌🤪❣😀💋💀👇💔😌💓🤩🙃😬😱😴🤭😐🌞😒😇🌸😈🎶✌🎊🥵😞💚☀🖤💰😚👑🎁💥🙋☹😑🥴👈💩✅👋🤮😤🤢🌟❗😥🌈💛😝😫😲🖕‼🔴🌻🤯💃👊🤬🏃😕👁⚡☕🍀💦⭐🦋🤨🌺😹🤘🌷💝💤🤝🐰😓💘🍻😟😣🧐😠🤠😻🌙😛🤙🙊";
const TONES: [&str; 6] = ["none", "light", "medium-light", "medium", "medium-dark", "dark"];
const EMOJI_FONT: &str = "Segoe UI Emoji";

struct Entry {
    s: &'static str,
    name: &'static str,
    more: &'static str,
    tab: usize,
    /// Comes in the five skin tones.
    tones: bool,
}

/// The entries in the file, with the tab they are under, and the names of the tabs.
fn read(file: &'static str) -> (Vec<Entry>, Vec<&'static str>) {
    let (mut all, mut tabs) = (vec![], vec!["Recent and popular"]);
    for l in file.lines().filter(|l| !l.starts_with("# ")) {
        let mut parts = l.split('\t');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(s), Some(name), Some(more)) => {
                let tones = s.len() > 1 && s.ends_with('+');
                all.push(Entry { s: if tones { &s[..s.len() - 1] } else { s }, name, more, tab: tabs.len() - 1, tones });
            }
            _ => tabs.extend(l.strip_prefix('@')),
        }
    }
    (all, tabs)
}

/// How well an entry fits what is typed, best first: its very name, then words in it before any others it goes by. Among
/// those come the ones people like most, then names that begin so.
fn rank(e: &Entry, typed: &str) -> Option<(bool, bool, usize, bool)> {
    let has = |text: &str, w: &str| text.split([' ', '-', ':', ',', '(']).any(|t| t.starts_with(w));
    let (name, mut words) = (e.name.to_lowercase(), typed.split_whitespace());
    let named = name.starts_with(typed) || words.clone().all(|w| has(&name, w));
    if !named && !words.all(|w| has(&name, w) || has(e.more, w)) {
        return None;
    }
    Some((name != typed, !named, liked(e).unwrap_or(usize::MAX), !name.starts_with(typed)))
}

/// The place among those people use most.
fn liked(e: &Entry) -> Option<usize> {
    let mut alone = e.s.trim_end_matches('\u{fe0f}').chars();
    alone.next().filter(|_| alone.next().is_none()).and_then(|c| LIKED.find(c))
}

/// The column of each thing, row by row, for how many columns each takes.
fn rows(spans: impl Iterator<Item = usize>) -> Vec<Vec<(usize, usize, usize)>> {
    let (mut all, mut at) = (vec![], COLUMNS);
    for (i, span) in spans.enumerate() {
        if at + span > COLUMNS {
            all.push(vec![]);
            at = 0;
        }
        all.last_mut().unwrap().push((i, at, span));
        at += span;
    }
    all
}

/// The emoji with a skin tone from 1 to 5, or as it is for 0. `hands` are the characters that take one.
fn toned(s: &str, tone: u32, hands: &HashSet<char>) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if let Some(t) = char::from_u32(0x1f3fa + tone).filter(|_| tone > 0 && hands.contains(&c)) {
            out.push(t);
            chars.next_if_eq(&'\u{fe0f}');
        }
    }
    out
}

#[derive(Default)]
struct Emoji {
    all: Vec<Entry>,
    tabs: Vec<&'static str>,
    hands: HashSet<char>,
    find: Edit,
    tab: usize,
    /// What the tab or the search shows, by place in `all`, and where. Empty rows mean that it has to be laid out.
    shown: Vec<usize>,
    rows: Vec<Vec<(usize, usize, usize)>>,
    sel: usize,
    scroll: f32,
    tone: u32,
    recent: Vec<usize>,
    popular: Vec<usize>,
    /// Chosen with Shift, waiting for the last one.
    picked: String,
    /// Where the mouse was when a key went down. What moves under it is not meant.
    mouse: POINT,
}

pub fn create() -> HWND {
    window("NOIR Emoji", true, (0, 0, 10, 10), Box::new(Emoji::default()))
}

impl Emoji {
    /// Leaves out what this PC's fonts have no picture of: every version of Windows knows more emoji.
    fn load(&mut self) {
        let (mut all, tabs) = read(include_str!("../emoji.txt"));
        let g = gfx();
        let has = |fonts: &[IDWriteFont], s: &str| {
            let there = |c| fonts.iter().any(|f| unsafe { f.HasCharacter(c as u32) }.is_ok_and(|b| b.as_bool()));
            s.chars().filter(|c| !matches!(c, '\u{fe0f}' | '\u{200d}')).all(there)
        };
        let (emoji, signs) = (g.fonts(&[EMOJI_FONT]), g.fonts(&["Segoe UI", "Segoe UI Symbol", "Cambria Math", EMOJI_FONT]));
        // A joined emoji that the font does not know comes out as its parts, side by side.
        let one = g.measure(EMOJI_FONT, "\u{1f600}", 20., 400).0 * 1.5;
        let joined = |s: &str| s.contains('\u{200d}');
        all.retain(|e| match e.tab {
            FACES => true,
            SIGNS => has(&signs, e.s),
            _ => has(&emoji, e.s) && (!joined(e.s) || g.measure(EMOJI_FONT, e.s, 20., 400).0 < one),
        });
        let alone = |e: &Entry| Some(e.s.trim_end_matches('\u{fe0f}')).filter(|s| e.tones && s.chars().count() == 1);
        self.hands = all.iter().filter_map(alone).flat_map(str::chars).collect();
        let kept = get_str(KEY, "Emoji").unwrap_or_default();
        self.recent = kept.split('\t').filter_map(|s| all.iter().position(|e| e.s == s)).take(KEPT).collect();
        self.popular = (0..all.len()).filter(|&i| liked(&all[i]).is_some()).collect();
        self.popular.sort_by_key(|&i| liked(&all[i]));
        self.tone = get_dword(KEY, "SkinTone").unwrap_or(0).min(5);
        (self.all, self.tabs) = (all, tabs);
    }

    fn look(&mut self) {
        let typed = self.find.s.trim().to_lowercase();
        self.shown = if typed.is_empty() {
            let tab = self.tab;
            if tab == RECENT {
                let others = self.popular.iter().filter(|i| !self.recent.contains(i));
                self.recent.iter().chain(others).copied().collect()
            } else {
                (0..self.all.len()).filter(|&i| self.all[i].tab == tab).collect()
            }
        } else {
            let mut fit: Vec<_> = (0..self.all.len()).filter_map(|i| Some((rank(&self.all[i], &typed)?, i))).collect();
            fit.sort();
            fit.into_iter().map(|f| f.1).collect()
        };
        (self.rows, self.sel, self.scroll) = (vec![], 0, 0.);
    }

    fn text(&self, i: usize) -> String {
        let e = &self.all[i];
        toned(e.s, if e.tones { self.tone } else { 0 }, &self.hands)
    }

    /// Up and down go to what is above or below, left and right to what is next.
    fn step(&mut self, k: VIRTUAL_KEY) {
        let last = self.shown.len().saturating_sub(1);
        let place = |i| self.rows.iter().enumerate().find_map(|(r, row)| Some((r, row.iter().find(|c| c.0 == i)?.1)));
        let Some((row, column)) = place(self.sel) else { return };
        let there = |row: usize| self.rows.get(row).and_then(|r| r.iter().rev().find(|c| c.1 <= column)).map(|c| c.0);
        self.sel = match k {
            VK_LEFT => self.sel.saturating_sub(1),
            VK_RIGHT => (self.sel + 1).min(last),
            VK_UP => row.checked_sub(1).and_then(there).unwrap_or(self.sel),
            _ => there(row + 1).unwrap_or(self.sel),
        };
        if let Some((row, _)) = place(self.sel) {
            let top = row as f32 * CELL;
            self.scroll = self.scroll.clamp(top - 6. * CELL, top);
        }
    }

    fn choose(&mut self, h: HWND, at: usize) {
        let Some(&i) = self.shown.get(at) else { return };
        self.picked += &self.text(i);
        self.recent.retain(|&r| r != i);
        self.recent.insert(0, i);
        self.recent.truncate(KEPT);
        set_str(KEY, "Emoji", &self.recent.iter().map(|&i| self.all[i].s).collect::<Vec<_>>().join("\t"));
        if key(VK_SHIFT) {
            return redraw(h);
        }
        let text = std::mem::take(&mut self.picked);
        fade_out(h);
        std::thread::spawn(move || {
            shell::until_back();
            shell::type_text(&text);
        });
    }
}

impl View for Emoji {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.92);
        let field = (10., 9., ui.w - 60., 28.);
        ui.fill(field, a(WHITE, 0.06), 6.);
        ui.icon((field.0 + 4., field.1, 24., field.3), '\u{e721}', 11., a(WHITE, 0.6));
        self.find.draw(ui, (field.0 + 30., field.1, field.2 - 38., field.3), 12.5, true, "Search, such as heart or arrow");
        let hand = (ui.w - 42., 9., 32., 28.);
        ui.button(hand, TONE, 6.);
        ui.emoji(hand, &toned("\u{270b}", self.tone, &self.hands), 15.);
        ui.tip(TONE, format!("Skin tone: {}", TONES[self.tone as usize]));

        let searching = !self.find.s.trim().is_empty();
        let each = (ui.w - 20.) / self.tabs.len() as f32;
        for (i, name) in self.tabs.iter().enumerate() {
            let r = (10. + i as f32 * each, HEAD, each, TABS - 5.);
            ui.button(r, TAB + i, 5.);
            ui.tip(TAB + i, *name);
            match i {
                RECENT => ui.icon(r, '\u{e81c}', 13., a(WHITE, 0.85)),
                SIGNS => ui.text(r, "\u{3a9}", 14., 400, a(WHITE, 0.85), Align::Center),
                FACES => ui.text(r, ";-)", 11.5, 600, a(WHITE, 0.85), Align::Center),
                _ => ui.emoji(r, ICONS[i - 1], 14.),
            }
            if i == self.tab && !searching {
                ui.fill((r.0 + 8., HEAD + TABS - 5., each - 16., 2.), a(ui.accent(), 1.), 1.);
            }
        }

        let area = (10., HEAD + TABS, ui.w - 20., ui.h - HEAD - TABS - FOOT);
        if self.shown.is_empty() {
            ui.text(area, "Nothing goes by that name", 12., 400, a(WHITE, 0.5), Align::Center);
        }
        if self.rows.is_empty() {
            let span = |&i: &usize| {
                let e = &self.all[i];
                let wide = if e.tab == FACES { ui.measure(e.s, 13., 400) + 16. } else { 0. };
                ((wide / CELL).ceil() as usize).clamp(1, COLUMNS)
            };
            self.rows = rows(self.shown.iter().map(span));
        }
        let mut scroll = self.scroll;
        ui.list(area, self.rows.len(), CELL, &mut scroll, |ui, row, (x, y, ..)| {
            for &(at, column, span) in &self.rows[row] {
                let (i, id) = (self.shown[at], ITEM + at);
                let r = (x + column as f32 * CELL + 1., y + 1., span as f32 * CELL - 2., CELL - 2.);
                ui.hit(r, id);
                if at == self.sel {
                    ui.fill(r, a(WHITE, 0.09), 6.);
                    ui.chosen(r, id, 6.);
                }
                match self.all[i].tab {
                    SIGNS => ui.text(r, self.all[i].s, 18., 400, a(WHITE, 0.95), Align::Center),
                    FACES => ui.text(r, self.all[i].s, 13., 400, a(WHITE, 0.95), Align::Center),
                    _ => ui.emoji(r, &self.text(i), 22.),
                }
                ui.name(id, self.all[i].name);
            }
        });
        self.scroll = scroll;

        let foot = (16., ui.h - FOOT, ui.w - 32., FOOT);
        if !self.picked.is_empty() {
            return ui.text(foot, &self.picked, 14., 400, a(WHITE, 0.95), Align::Left);
        }
        if let Some(&i) = self.shown.get(self.sel) {
            ui.text(foot, self.all[i].name, 11.5, 400, a(WHITE, 0.8), Align::Left);
        }
        ui.text(foot, "Shift: several", 10.5, 400, a(WHITE, 0.45), Align::Right);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        if matches!(ev, Ev::Poke(_) | Ev::Key(_) | Ev::Char(_)) {
            self.mouse = cursor();
        }
        match ev {
            Ev::Poke(_) => {
                if self.all.is_empty() {
                    self.load();
                }
                (self.find, self.picked, self.tab) = Default::default();
                self.look();
                drop_down(h, caret(), W, H);
            }
            Ev::Hover(id) if id >= ITEM => {
                let p = cursor();
                if (p.x - self.mouse.x).abs() + (p.y - self.mouse.y).abs() > 8 {
                    self.sel = id - ITEM;
                }
            }
            Ev::Wheel(_, d) => self.scroll -= d * CELL * 1.5,
            Ev::Click(TONE) => {
                self.tone = (self.tone + 1) % TONES.len() as u32;
                set_dword(KEY, "SkinTone", Some(self.tone));
                if self.tab < PEOPLE {
                    self.tab = PEOPLE; // Where it can be seen.
                    self.look();
                }
            }
            Ev::Click(id) | Ev::Double(id) if id >= ITEM => self.choose(h, id - ITEM),
            Ev::Click(id) if id >= TAB => {
                (self.tab, self.find) = (id - TAB, Edit::default());
                self.look();
            }
            Ev::Char(c) => {
                self.find.insert(c.encode_utf8(&mut [0; 4]));
                self.look();
            }
            Ev::Key(VK_RETURN) => self.choose(h, self.sel),
            Ev::Key(k @ (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN)) => self.step(k),
            Ev::Key(k) if self.find.key(k) => self.look(),
            Ev::Hidden => gfx().icons.borrow_mut().retain(|k, _| !k.starts_with(EMOJI)), // Not for longer than they are on show.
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
    fn the_list_is_whole() {
        let (all, tabs) = read(include_str!("../emoji.txt"));
        assert_eq!(all.len(), 2443);
        assert_eq!((tabs.len(), tabs[PEOPLE], tabs[SIGNS], tabs[FACES]), (11, "People", "Signs", "Faces"));
        let once: HashSet<_> = all.iter().map(|e| e.s).collect();
        assert_eq!(once.len(), all.len());
        assert!(all.iter().all(|e| !e.s.is_empty() && !e.name.is_empty()));
        assert!(all.iter().any(|e| e.s == "+" && !e.tones)); // The plus sign itself.
        assert_eq!(all.iter().filter_map(liked).collect::<HashSet<_>>().len(), LIKED.chars().count());
    }

    #[test]
    fn search_puts_the_name_first() {
        let (all, _) = read(include_str!("../emoji.txt"));
        let best = |typed: &str| {
            let mut fit: Vec<_> = all.iter().enumerate().filter_map(|(i, e)| Some((rank(e, typed)?, i))).collect();
            fit.sort();
            fit.iter().map(|f| all[f.1].s).collect::<Vec<_>>()
        };
        for (typed, first) in [("fire", "🔥"), ("heart", "❤️"), ("christmas", "🎄"), ("ok", "👌"), ("cat", "🐈"), ("cake", "🎂"), ("→", "")] {
            assert_eq!(best(typed).first().copied().unwrap_or_default(), first, "{typed}");
        }
        assert_eq!(best("thumbs up")[0], "\u{1f44d}");
        assert!(best("lol").contains(&"\u{1f602}") && best("shrug").contains(&"¯\\_(ツ)_/¯"));
        assert!(best("heart red").contains(&"\u{2764}\u{fe0f}"));
        assert!(best("no such thing").is_empty());
        // Everything can be found by its own name, capitals and all.
        for e in &all {
            assert!(rank(e, &e.name.to_lowercase()).is_some_and(|r| !r.0), "{}", e.name);
        }
    }

    #[test]
    fn skin_tones_go_where_unicode_wants_them() {
        let hands = HashSet::from(['\u{270c}', '\u{1f469}', '\u{1f9d1}']);
        assert_eq!(toned("\u{270c}\u{fe0f}", 1, &hands), "\u{270c}\u{1f3fb}");
        assert_eq!(toned("\u{1f469}\u{200d}\u{2708}\u{fe0f}", 5, &hands), "\u{1f469}\u{1f3ff}\u{200d}\u{2708}\u{fe0f}");
        let two = "\u{1f9d1}\u{200d}\u{1f91d}\u{200d}\u{1f9d1}";
        assert_eq!(toned(two, 3, &hands), "\u{1f9d1}\u{1f3fd}\u{200d}\u{1f91d}\u{200d}\u{1f9d1}\u{1f3fd}");
        assert_eq!(toned(two, 0, &hands), two);
    }

    #[test]
    fn wide_things_go_to_the_next_row() {
        let r = rows([1, 4, 4, 1, 9, 1].into_iter());
        assert_eq!(r, [vec![(0, 0, 1), (1, 1, 4), (2, 5, 4)], vec![(3, 0, 1)], vec![(4, 0, 9)], vec![(5, 0, 1)]]);
        assert!(rows(std::iter::empty()).is_empty());
    }
}
