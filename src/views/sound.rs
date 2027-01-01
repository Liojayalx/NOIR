//! The panel below the volume: what is playing, the volume of everything and of each app, and where sound comes out.
use super::dock::app_icon;
use crate::{
    apps,
    gfx::*,
    media, mixer,
    shell::below_bar,
    sys::{self, Order, volume_glyph},
    views::bar::VOLUME,
};
use windows::Win32::Foundation::HWND;

const W: f32 = 320.;
const COVER: f32 = 56.;

const MUTE: usize = 100;
const LEVEL: usize = 101;
const PREVIOUS: usize = 102;
const PLAY: usize = 103;
const NEXT: usize = 104;
const SETTINGS: usize = 105;
const OUTPUT: usize = 200;
const VOICE: usize = 300;
const VOICE_LEVEL: usize = 400;

const VOICE_ROW: f32 = 36.;

#[derive(Default)]
struct Sound {
    /// The cover on show, to let go of it when the next one comes.
    cover: String,
    /// How high the list of apps is, and how far it is scrolled.
    list: f32,
    scroll: f32,
}

pub fn create() -> HWND {
    window("NOIR Sound", true, (0, 0, 10, 10), Box::new(Sound::default()))
}

/// The height of the panel and of the list of apps in it, on a screen with `room`.
fn heights(room: f32) -> (f32, f32) {
    let m = mixer::now();
    let playing = if media::now().is_some() { COVER + 26. } else { 0. };
    let outputs = if m.outputs.len() > 1 { 30. + m.outputs.len() as f32 * 30. } else { 0. };
    let heading = if m.voices.is_empty() { 0. } else { 30. };
    let rest = 14. + playing + 40. + heading + outputs + 44.;
    let list = (m.voices.len() as f32 * VOICE_ROW).min((room - rest).max(VOICE_ROW * 2.));
    (rest + list, list)
}

impl View for Sound {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.88);
        let inner = ui.w - 28.;
        let heading = |ui: &Ui, y: f32, s: &str| ui.text((16., y, inner, 26.), s, 10.5, 600, a(WHITE, 0.5), Align::Left);
        let mut y = 14.;
        if let Some(t) = media::now() {
            self.playing(ui, y, &t);
            y += COVER + 14.;
            ui.fill((14., y, inner, 1.), a(WHITE, 0.08), 0.);
            y += 12.;
        }

        let (level, muted) = sys::stats().volume.unwrap_or((0, true));
        ui.icon_button((10., y + 4., 32., 32.), MUTE, volume_glyph(Some((level, muted))), 15., true);
        ui.tip(MUTE, if muted { "Turn the sound on" } else { "Mute" });
        ui.slider((52., y, inner - 80., 40.), LEVEL, level as f32 / 100.);
        ui.name(LEVEL, "Volume");
        ui.text((ui.w - 50., y, 36., 40.), &level.to_string(), 12., 600, a(WHITE, 0.9), Align::Right);
        y += 40.;

        let m = mixer::now();
        if !m.voices.is_empty() {
            heading(ui, y + 4., "APPS");
            y += 30.;
            let area = (0., y, ui.w, self.list);
            ui.list(area, m.voices.len(), VOICE_ROW, &mut self.scroll, |ui, i, (_, y, ..)| {
                let (v, r) = (&m.voices[i], (10., y + 2., 32., 32.));
                ui.button(r, VOICE + i, 5.);
                match v.key.as_str() {
                    "" => ui.icon(r, '\u{e770}', 15., a(WHITE, 0.85)),
                    k => app_icon(ui, (r.0 + 6., r.1 + 6., 20., 20.), k),
                }
                if v.muted {
                    ui.icon((r.0 + 16., r.1 + 15., 16., 16.), '\u{e74f}', 10., a(WHITE, 1.));
                }
                ui.tip(VOICE + i, format!("{} {}", if v.muted { "Turn on" } else { "Mute" }, v.name));
                ui.text((52., y, inner - 60., 18.), &v.name, 11., 400, a(WHITE, 0.8), Align::Left);
                ui.slider((52., y + 16., inner - 80., 18.), VOICE_LEVEL + i, if v.muted { 0. } else { v.level });
                ui.name(VOICE_LEVEL + i, format!("Volume of {}", v.name));
                let percent = ((v.level * 100.).round() as i32).to_string();
                ui.text((ui.w - 50., y + 7., 36., 26.), &percent, 11., 400, a(WHITE, 0.75), Align::Right);
            });
            y += self.list;
        }
        if m.outputs.len() > 1 {
            heading(ui, y + 4., "PLAY THROUGH");
            y += 30.;
            for (i, (id, name)) in m.outputs.iter().enumerate() {
                let on = *id == m.output;
                ui.button((10., y, ui.w - 20., 28.), OUTPUT + i, 5.);
                ui.icon((14., y, 24., 28.), '\u{e7f5}', 13., a(WHITE, 0.85));
                ui.text((46., y, inner - 60., 28.), name, 11.5, if on { 600 } else { 400 }, a(WHITE, 0.9), Align::Left);
                if on {
                    ui.icon((ui.w - 36., y, 20., 28.), '\u{e73e}', 11., a(ui.accent(), 1.));
                }
                y += 30.;
            }
        }
        ui.button((10., y + 6., ui.w - 20., 28.), SETTINGS, 5.);
        ui.text((20., y + 6., inner, 28.), "Sound settings", 11.5, 400, a(WHITE, 0.75), Align::Left);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let voice = |i: usize| mixer::now().voices.get(i).map(|v| v.key.clone());
        match ev {
            Ev::Poke(open) => {
                if open == 0 {
                    sys::order(Order::Mixer);
                    self.scroll = 0.;
                    self.cover.clear(); // A player can name the song before it has the picture.
                }
                let m = monitor_rect(h, true);
                let (high, list) = heights((m.bottom - m.top) as f32 / scale(h) - 16.);
                self.list = list;
                below_bar(h, VOLUME, (W, high));
            }
            Ev::Click(MUTE) => sys::order(Order::Mute(false)),
            Ev::Slide(LEVEL, v) => sys::order(Order::Level(v)),
            Ev::Wheel(i, d) if i >= VOICE => self.scroll -= d * VOICE_ROW,
            Ev::Wheel(_, d) => sys::order(Order::Volume(d * 2., false)),
            Ev::Slide(i, v) if i >= VOICE_LEVEL => {
                if let Some(k) = voice(i - VOICE_LEVEL) {
                    sys::order(Order::Voice(k, Some(v)));
                }
            }
            Ev::Click(i @ VOICE..VOICE_LEVEL) => {
                if let Some(k) = voice(i - VOICE) {
                    sys::order(Order::Voice(k, None));
                }
            }
            Ev::Click(i @ OUTPUT..VOICE) => {
                if let Some(o) = mixer::now().outputs.get(i - OUTPUT) {
                    sys::order(Order::Output(o.0.clone()));
                }
            }
            Ev::Click(PREVIOUS) => media::order(media::Order::Previous),
            Ev::Click(PLAY) => media::order(media::Order::Toggle),
            Ev::Click(NEXT) => media::order(media::Order::Next),
            Ev::Click(SETTINGS) => apps::launch("noir:settings sound"),
            _ => {}
        }
    }

    fn flyout(&self) -> bool {
        true
    }
}

impl Sound {
    fn playing(&mut self, ui: &mut Ui, y: f32, t: &media::Track) {
        let id = format!("cover {} {}", t.title, t.artist);
        if self.cover != id {
            ui.g.icons.borrow_mut().remove(&self.cover);
            self.cover = id.clone();
            load_later(id.clone(), media::cover);
        }
        let r = (14., y, COVER, COVER);
        ui.fill(r, a(WHITE, 0.08), 5.);
        match ui.g.icons.borrow().get(&id).cloned().flatten() {
            Some(b) => ui.image(r, &b, 1.),
            None => ui.icon(r, '\u{ec4f}', 20., a(WHITE, 0.5)),
        }
        let x = COVER + 26.;
        ui.text((x, y - 2., ui.w - x - 14., 18.), &t.title, 12.5, 600, a(WHITE, 0.95), Align::Left);
        ui.text((x, y + 15., ui.w - x - 14., 16.), &t.artist, 11., 400, a(WHITE, 0.65), Align::Left);
        let play = if t.playing { ('\u{e769}', "Pause") } else { ('\u{e768}', "Play") };
        let buttons = [(PREVIOUS, ('\u{e892}', "Previous")), (PLAY, play), (NEXT, ('\u{e893}', "Next"))];
        for (i, (id, (glyph, name))) in buttons.into_iter().enumerate() {
            ui.icon_button((x - 6. + i as f32 * 34., y + 32., 30., 26.), id, glyph, 12., true);
            ui.name(id, name);
        }
    }
}
