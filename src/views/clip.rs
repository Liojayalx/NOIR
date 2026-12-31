//! What was copied lately (Win+V). Windows keeps it, passwords left out, if the user has turned that on; this shows it.
use crate::{
    apps,
    config::set_dword,
    gfx::*,
    shell::{self, send_keys},
};
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::*,
    },
    time::Duration,
};
use windows::{
    ApplicationModel::DataTransfer::{Clipboard, ClipboardHistoryItem, StandardDataFormats},
    Win32::{
        Foundation::{E_FAIL, HWND, RECT},
        Graphics::Gdi::ClientToScreen,
        System::{Com::*, WinRT::CreateStreamOverRandomAccessStream},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::Result,
};

const W: f32 = 340.;
const ROW: f32 = 58.;
const HEAD: f32 = 42.;

const CLEAR: usize = 100;
const TURN_ON: usize = 101;
/// What the names of pictures begin with.
const PICTURE: &str = "clip ";
const ITEM: usize = 200;
const REMOVE: usize = 300;

enum Order {
    Look,
    Paste(usize),
    Remove(usize),
    Clear,
    TurnOn,
}

/// The text of each entry, or for a picture its name in `Gfx::icons`. `None` while the history is off.
static LIST: Mutex<Option<Vec<(String, bool)>>> = Mutex::new(None);
/// Windows kept it off when asked to turn it on, as servers and some companies' PCs do.
static REFUSED: AtomicBool = AtomicBool::new(false);
static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();

#[derive(Default)]
struct Clip {
    scroll: f32,
}

pub fn create() -> HWND {
    window("NOIR Clipboard", true, (0, 0, 10, 10), Box::new(Clip::default()))
}

fn order(o: Order, h: HWND) {
    let h = h.0 as isize;
    let tx = ORDERS.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
            let mut items = vec![];
            for o in rx {
                if carry_out(o, &mut items).is_err() {
                    items.clear();
                }
                shell::poke(apps::hwnd(h), 1);
            }
        });
        tx
    });
    _ = tx.send(o);
}

fn carry_out(o: Order, items: &mut Vec<ClipboardHistoryItem>) -> Result<()> {
    match o {
        Order::Look => {}
        Order::Paste(i) => {
            Clipboard::SetHistoryItemAsContent(items.get(i).ok_or(E_FAIL)?)?;
            // The window that was in use gets the focus back first.
            std::thread::sleep(Duration::from_millis(120));
            send_keys(&[(VK_CONTROL, true), (VK_V, true), (VK_V, false), (VK_CONTROL, false)]);
            return Ok(());
        }
        Order::Remove(i) => _ = Clipboard::DeleteItemFromHistory(items.get(i).ok_or(E_FAIL)?)?,
        Order::Clear => _ = Clipboard::ClearHistory()?,
        Order::TurnOn => {
            set_dword(r"Software\Microsoft\Clipboard", "EnableClipboardHistory", Some(1));
            let on = (0..10).any(|_| {
                std::thread::sleep(Duration::from_millis(100));
                Clipboard::IsHistoryEnabled() == Ok(true)
            });
            REFUSED.store(!on, Relaxed);
        }
    }
    if !Clipboard::IsHistoryEnabled()? {
        *LIST.lock().unwrap() = None;
        return Ok(());
    }
    *items = Clipboard::GetHistoryItemsAsync()?.get()?.Items()?.into_iter().collect();
    let mut all = vec![];
    items.retain(|i| match read(i) {
        Ok(e) => {
            all.push(e);
            true
        }
        Err(_) => false, // Files, or something only one app understands.
    });
    *LIST.lock().unwrap() = Some(all);
    Ok(())
}

fn read(i: &ClipboardHistoryItem) -> Result<(String, bool)> {
    let c = i.Content()?;
    if c.Contains(&StandardDataFormats::Text()?)? {
        return Ok((c.GetTextAsync()?.get()?.to_string(), false));
    }
    let id = format!("{PICTURE}{}", i.Id()?);
    let bitmap = c.GetBitmapAsync()?.get()?;
    load_later(id.clone(), move || {
        let read = move || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let stream = bitmap.OpenReadAsync()?.get()?;
            picture(None, Some(&CreateStreamOverRandomAccessStream(&stream)?), (150, 84))
        };
        std::thread::spawn(read).join().unwrap_or(Err(E_FAIL.into()))
    });
    Ok((id, true))
}

/// Where text is being typed.
pub fn caret() -> Option<RECT> {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(0, &mut g).ok()?;
        let mut at = windows::Win32::Foundation::POINT { x: g.rcCaret.left, y: g.rcCaret.top };
        let there = !g.hwndCaret.is_invalid() && ClientToScreen(g.hwndCaret, &mut at).as_bool();
        let high = g.rcCaret.bottom - g.rcCaret.top;
        there.then_some(RECT { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + high })
    }
}

impl View for Clip {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 11., 0.9);
        ui.text((16., 0., 200., HEAD), "Clipboard", 13., 600, a(WHITE, 0.95), Align::Left);
        let list = LIST.lock().unwrap().clone();
        let Some(all) = list else {
            let refused = REFUSED.load(Relaxed);
            let say = if refused {
                "Windows does not keep what is copied on this PC. An administrator may have turned that off."
            } else {
                "Windows can keep what you copy, so that you can paste it again later."
            };
            ui.paragraph((16., HEAD, ui.w - 32., 36.), say, 11.5, a(WHITE, 0.7));
            if refused {
                return;
            }
            let r = (16., HEAD + 44., 150., 30.);
            ui.fill(r, a(ui.accent(), 0.3), 6.);
            ui.button(r, TURN_ON, 6.);
            return ui.text(r, "Turn on", 12., 600, a(WHITE, 0.95), Align::Center);
        };
        if all.is_empty() {
            let r = (0., HEAD, ui.w, ui.h - HEAD - 12.);
            return ui.text(r, "Nothing copied yet", 12., 400, a(WHITE, 0.5), Align::Center);
        }
        ui.button((ui.w - 84., 7., 72., 28.), CLEAR, 5.);
        ui.text((ui.w - 84., 7., 72., 28.), "Clear all", 11., 400, a(WHITE, 0.8), Align::Center);
        let area = (8., HEAD, ui.w - 16., ui.h - HEAD - 8.);
        ui.list(area, all.len(), ROW, &mut self.scroll, |ui, i, (x, y, w, h)| {
            let r = (x, y, w, h - 6.);
            ui.fill(r, a(WHITE, 0.05), 7.);
            ui.button(r, ITEM + i, 7.);
            let (text, picture) = &all[i];
            if *picture {
                ui.name(ITEM + i, "Picture");
                if let Some(Some(b)) = ui.g.icons.borrow().get(text) {
                    ui.image((x + 8., y + 5., 75., 42.), b, 1.);
                }
            } else {
                ui.paragraph((x + 12., y + 8., w - 50., 36.), text.trim(), 11.5, a(WHITE, 0.9));
            }
            ui.icon_button((x + w - 32., y + 4., 26., 24.), REMOVE + i, '\u{e711}', 9., true);
            ui.name(REMOVE + i, "Remove");
        });
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        match ev {
            Ev::Poke(again) => {
                if again == 0 {
                    self.scroll = 0.;
                    gfx().icons.borrow_mut().retain(|k, _| !k.starts_with(PICTURE)); // Not for longer than they are on show.
                }
                if again == 1 && !visible(h) {
                    return;
                }
                let rows = LIST.lock().unwrap().as_ref().map_or(1.6, |l| (l.len() as f32).clamp(1.4, 7.));
                let m = monitor_rect(h, true);
                let bottom = RECT { left: m.left, right: m.right, top: m.bottom, bottom: m.bottom };
                // Where it opened, once it is open.
                let mut now = RECT::default();
                unsafe { _ = GetWindowRect(h, &mut now) };
                let above = RECT { top: now.top - 8, bottom: now.top - 8, ..now };
                let from = if again == 0 { caret().unwrap_or(bottom) } else { above };
                let k = scale(h);
                let size = (W, HEAD + rows * ROW + 8.);
                if again == 0 {
                    drop_down(h, from, size.0, size.1);
                    order(Order::Look, h);
                } else {
                    let high = (size.1 * k) as i32;
                    let top = if now.bottom > m.bottom - 40 { now.bottom - high } else { now.top };
                    place(h, now.left, top, (W * k) as i32, high);
                    redraw(h);
                }
            }
            Ev::Wheel(_, d) => self.scroll -= d * ROW,
            Ev::Click(CLEAR) => order(Order::Clear, h),
            Ev::Click(TURN_ON) => order(Order::TurnOn, h),
            Ev::Click(i) if i >= REMOVE => order(Order::Remove(i - REMOVE), h),
            Ev::Click(i) if i >= ITEM => {
                fade_out(h);
                order(Order::Paste(i - ITEM), h);
            }
            Ev::Key(VK_RETURN) => {
                fade_out(h);
                order(Order::Paste(0), h);
            }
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
