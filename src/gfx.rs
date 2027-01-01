//! Drawing (Direct2D into per-pixel-alpha layered windows) and the window host every NOIR surface runs in.
use crate::config::{self, Config, THEMES, cfg};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Mutex,
};
use windows::Win32::{
    Foundation::*,
    Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dwm::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Gdi::*,
        Imaging::*,
    },
    System::{Com::*, LibraryLoader::GetModuleHandleW},
    UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

pub const CLASS: PCWSTR = w!("NOIR");
/// Settings changed in some NOIR process.
pub const M_CONFIG: u32 = WM_APP + 1;
/// A popup entry was chosen; wparam is its id.
pub const M_MENU: u32 = WM_APP + 2;
/// Background work finished, or a view-specific command.
pub const M_POKE: u32 = WM_APP + 3;

pub const M_DESTROY: u32 = WM_APP + 4;
/// `load_later` has something for this process.
const M_LOADED: u32 = WM_APP + 5;
/// Fills `THINGS`, for `things`.
const M_THINGS: u32 = WM_APP + 6;
/// A screen reader or a test presses the button with this id.
pub const M_PRESS: u32 = WM_APP + 7;

const T_FRAME: usize = 1;
pub const T_TICK: usize = 2;
const T_TIP: usize = 3;

// Hit ids the host handles itself.
pub const CAPTION: usize = 1;
const MIN: usize = 2;
const MAX: usize = 3;
const CLOSE: usize = 4;
/// Ids in this range are reachable with Tab; larger ids are list items with their own arrow-key handling.
const TABBABLE: std::ops::Range<usize> = 100..10_000;

/// x, y, width, height in device-independent pixels.
pub type R = (f32, f32, f32, f32);

pub enum Ev {
    Click(usize),
    Double(usize),
    Right(usize),
    Middle(usize),
    /// The left button went down on this id and the mouse then moved away with it held.
    Drag(usize),
    /// What `View::drags` was let go.
    Drop(usize),
    /// A slider was moved, to a value from 0 to 1.
    Slide(usize, f32),
    /// The mouse came over this id, 0 for nothing.
    Hover(usize),
    /// The window has gone off screen.
    Hidden,
    Wheel(usize, f32),
    Key(VIRTUAL_KEY),
    Char(char),
    Blur,
    Tick,
    Menu(usize),
    Poke(usize),
}

pub trait View {
    fn draw(&mut self, ui: &mut Ui);
    fn event(&mut self, h: HWND, ev: Ev);
    fn close(&mut self, h: HWND) {
        fade_out(h)
    }
    /// Smallest size, for windows the user can resize.
    fn resizable(&self) -> Option<(i32, i32)> {
        None
    }
    /// Whether the view moves this id along with the mouse; `Ui::dragged` then says so until `Ev::Drop`.
    fn drags(&self, _id: usize) -> bool {
        false
    }
    /// Whether the up and down keys go from button to button, as Tab does.
    fn arrows(&self) -> bool {
        false
    }
    /// A panel that Esc or a click elsewhere closes. The window that was in use before gets the focus back.
    fn flyout(&self) -> bool {
        false
    }
}

pub struct Gfx {
    pub rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    formats: RefCell<HashMap<(String, u32, i32, i32), IDWriteTextFormat>>,
    glass: RefCell<Option<ID2D1Bitmap>>,
    glass_asked: Cell<bool>,
    pub icons: RefCell<HashMap<String, Option<ID2D1Bitmap>>>,
}

thread_local! { static GFX: Rc<Gfx> = Rc::new(Gfx::new().expect("Direct2D is unavailable")); }

pub fn gfx() -> Rc<Gfx> {
    GFX.with(Rc::clone)
}

fn color(rgba: u32) -> D2D1_COLOR_F {
    let f = |s: u32| ((rgba >> s) & 255) as f32 / 255.;
    D2D1_COLOR_F { r: f(24), g: f(16), b: f(8), a: f(0) }
}

/// `rgb` with an opacity from 0 to 1, as 0xRRGGBBAA.
pub fn a(rgb: u32, alpha: f32) -> u32 {
    rgb << 8 | (alpha.clamp(0., 1.) * 255.) as u32
}

pub const WHITE: u32 = 0xffffff;

/// What the names of emoji in `Gfx::icons` begin with.
pub const EMOJI: &str = "emoji ";

/// Emoji keep their colours, also in the titles and notifications of other programs.
const TEXT_OPTIONS: D2D1_DRAW_TEXT_OPTIONS =
    D2D1_DRAW_TEXT_OPTIONS(D2D1_DRAW_TEXT_OPTIONS_CLIP.0 | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT.0);

const PIXELS: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

impl Gfx {
    fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            // Software: no device-lost handling and no GPU memory, and the surfaces are small.
            let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: PIXELS,
                ..Default::default()
            })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Gfx {
                brush: rt.CreateSolidColorBrush(&color(0), None)?,
                rt,
                dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                formats: Default::default(),
                glass: Default::default(),
                glass_asked: Default::default(),
                icons: Default::default(),
            })
        }
    }

    /// Premultiplied BGRA pixels to a bitmap.
    pub fn bitmap(&self, w: u32, h: u32, px: &[u8]) -> Result<ID2D1Bitmap> {
        assert!(px.len() >= (w * h * 4) as usize);
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96., dpiY: 96. };
        unsafe { self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &props) }
    }

    fn emoji(&self, s: &str, size: f32, (w, h): (f32, f32)) -> Result<ID2D1Bitmap> {
        let s: Vec<u16> = s.encode_utf16().collect();
        let f = self.format("Segoe UI Emoji", size, 400, Align::Center);
        unsafe {
            let to = D2D_SIZE_F { width: w, height: h };
            let t = self.rt.CreateCompatibleRenderTarget(Some(&to), None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.brush.SetColor(&color(a(WHITE, 1.)));
            t.BeginDraw();
            t.Clear(None);
            t.DrawText(&s, &f, &rect((0., 0., w, h)), &self.brush, TEXT_OPTIONS, DWRITE_MEASURING_MODE_NATURAL);
            t.EndDraw(None, None)?;
            t.GetBitmap()
        }
    }

    /// The installed ones among these fonts.
    pub fn fonts(&self, names: &[&str]) -> Vec<IDWriteFont> {
        let find = |name: &&str| unsafe {
            let (mut all, mut at, mut there) = (None, 0, BOOL(0));
            self.dw.GetSystemFontCollection(&mut all, false).ok()?;
            let all = all?;
            all.FindFamilyName(&HSTRING::from(*name), &mut at, &mut there).ok()?;
            let family = there.as_bool().then(|| all.GetFontFamily(at).ok())??;
            family.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()
        };
        names.iter().filter_map(find).collect()
    }

    /// Width and height of a text, which can have several lines.
    pub fn measure(&self, font: &str, s: &str, size: f32, weight: i32) -> (f32, f32) {
        let f = self.format(font, size, weight, Align::Left);
        let s: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self.dw.CreateTextLayout(&s, &f, 10_000., 100.) {
                _ = l.GetMetrics(&mut m);
            }
        }
        (m.widthIncludingTrailingWhitespace, m.height)
    }

    fn paragraph(&self, font: &str, s: &str, size: f32, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let s: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let l = self.dw.CreateTextLayout(&s, &self.format(font, size, 400, Align::Left), w, h)?;
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            Ok(l)
        }
    }

    fn load_glass(&self) {
        if !self.glass_asked.replace(true) {
            load_later(String::new(), glass_pixels);
        }
    }

    /// Picks up what `load_later` finished.
    fn collect(&self) {
        for (id, px) in LOADED.lock().unwrap().drain(..) {
            let b = px.and_then(|(w, h, px)| self.bitmap(w, h, &px).ok());
            if id.is_empty() { *self.glass.borrow_mut() = b } else { _ = self.icons.borrow_mut().insert(id, b) }
        }
    }

    fn format(&self, font: &str, size: f32, weight: i32, align: Align) -> IDWriteTextFormat {
        let key = (font.to_string(), (size * 10.) as u32, weight, align as i32);
        self.formats
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| unsafe {
                let f = self
                    .dw
                    .CreateTextFormat(
                        &HSTRING::from(font),
                        None,
                        DWRITE_FONT_WEIGHT(weight),
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!(""),
                    )
                    .expect("text format");
                _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                _ = f.SetTextAlignment(match align {
                    Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                });
                if let Ok(dots) = self.dw.CreateEllipsisTrimmingSign(&f) {
                    let t = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                    _ = f.SetTrimming(&t, &dots);
                }
                f
            })
            .clone()
    }
}

/// Width, height and premultiplied BGRA.
pub type Pixels = (u32, u32, Vec<u8>);

/// Pictures on their way from a worker to the window's thread. An empty name is the glass.
static LOADED: Mutex<Vec<(String, Option<Pixels>)>> = Mutex::new(vec![]);

/// Loads a picture without making any window wait: a slow disk, network path or shell extension can take seconds.
pub fn load_later(id: String, load: impl FnOnce() -> Result<Pixels> + Send + 'static) {
    std::thread::spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let px = load().ok();
        CoUninitialize();
        LOADED.lock().unwrap().push((id, px));
        wake();
    });
}

/// Has every window of this process drawn again, with what a worker has found meanwhile. For any thread.
pub fn wake() {
    for h in noir_windows().into_iter().filter(|&h| crate::apps::pid(h) == std::process::id()) {
        unsafe { _ = PostMessageW(Some(h), M_LOADED, WPARAM(0), LPARAM(0)) };
    }
}

/// A picture from a file or a stream at the size asked for, which it fills. A height of 0 follows from the width.
pub fn picture(file: Option<PCWSTR>, stream: Option<&IStream>, (w, h): (u32, u32)) -> Result<Pixels> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let how = WICDecodeMetadataCacheOnDemand;
        let dec = match file {
            Some(f) => wic.CreateDecoderFromFilename(f, None, GENERIC_READ, how)?,
            None => wic.CreateDecoderFromStream(stream, std::ptr::null(), how)?,
        };
        let frame = dec.GetFrame(0)?;
        let (mut fw, mut fh) = (0, 0);
        frame.GetSize(&mut fw, &mut fh)?;
        let (fw, fh) = (fw.max(1), fh.max(1));
        let h = if h == 0 { (w * fh / fw).clamp(1, 1024) } else { h };
        // The middle part with the right shape.
        let (cw, ch) = if fw * h > fh * w { (fh * w / h, fh) } else { (fw, fw * h / w) };
        let (cw, ch) = (cw.max(1), ch.max(1));
        let clip = wic.CreateBitmapClipper()?;
        let middle = WICRect {
            X: ((fw - cw.min(fw)) / 2) as i32,
            Y: ((fh - ch.min(fh)) / 2) as i32,
            Width: cw.min(fw) as i32,
            Height: ch.min(fh) as i32,
        };
        clip.Initialize(&frame, &middle)?;
        let conv = wic.CreateFormatConverter()?;
        let (to, plain) = (&GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone);
        conv.Initialize(&clip, to, plain, None, 0., WICBitmapPaletteTypeCustom)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&conv, w, h, WICBitmapInterpolationModeFant)?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok((w, h, px))
    }
}

/// A tiny, heavily blurred copy of the wallpaper. Stretched back up, it is the frosted glass behind every panel.
fn glass_pixels() -> Result<Pixels> {
    unsafe {
        let mut path = [0u16; 1024];
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, 1024, Some(path.as_mut_ptr() as _), Default::default())?;
        let (sw, sh, mut px) = picture(Some(PCWSTR(path.as_ptr())), None, (192, 0))?;
        for _ in 0..3 {
            box_blur(&mut px, sw as usize, sh as usize, 4);
        }
        Ok((sw, sh, px))
    }
}

/// One horizontal and one vertical pass over BGRA pixels.
fn box_blur(px: &mut [u8], w: usize, h: usize, r: usize) {
    let mut pass = |lines: usize, len: usize, line_step: usize, step: usize| {
        let mut src = vec![[0u32; 4]; len];
        for l in 0..lines {
            for (i, s) in src.iter_mut().enumerate() {
                let o = (l * line_step + i * step) * 4;
                *s = std::array::from_fn(|c| px[o + c] as u32);
            }
            for i in 0..len {
                let window = &src[i.saturating_sub(r)..(i + r + 1).min(len)];
                let o = (l * line_step + i * step) * 4;
                for c in 0..4 {
                    px[o + c] = (window.iter().map(|p| p[c]).sum::<u32>() / window.len() as u32) as u8;
                }
            }
        }
    };
    pass(h, w, w, 1);
    pass(w, h, 1, w);
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    size: SIZE,
}

impl Surface {
    fn new(size: SIZE) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
            SelectObject(dc, bmp.into());
            Surface { dc, bmp, size }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            _ = DeleteDC(self.dc);
            _ = DeleteObject(self.bmp.into());
        }
    }
}

struct State {
    surface: Option<Surface>,
    hits: Vec<(R, usize)>,
    /// What is at the edge of a list that goes on there, and which way to scroll when the Tab key gets to it.
    edges: Vec<(usize, f32)>,
    /// What was written where, and the names of what shows no text, with whether the mouse shows them too.
    texts: RefCell<Vec<(R, String)>>,
    names: HashMap<usize, (String, bool)>,
    sliders: HashMap<usize, (R, f32)>,
    dragged: usize,
    flyout: bool,
    /// The window that was in use when a flyout opened.
    before: isize,
    anims: HashMap<usize, f32>,
    mouse: (f32, f32),
    hover: usize,
    down: usize,
    down_at: (f32, f32),
    focus: usize,
    chosen: usize,
    alpha: f32,
    hiding: bool,
    /// How often this window may still ask for the keyboard, which Windows refused when it opened.
    asks: u8,
}

struct Host {
    view: RefCell<Box<dyn View>>,
    st: RefCell<State>,
}

/// One frame of a window. Coordinates are in device-independent pixels.
pub struct Ui<'a> {
    pub g: Rc<Gfx>,
    pub window: HWND,
    pub w: f32,
    pub h: f32,
    pub cfg: Config,
    pub maximized: bool,
    st: &'a mut State,
    animating: bool,
    motion: bool,
    /// Monitor rectangle relative to this window, for aligning the glass with the wallpaper.
    monitor: R,
    clipped: Option<R>,
}

fn rect((x, y, w, h): R) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn inside((x, y, w, h): R, (px, py): (f32, f32)) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

impl Ui<'_> {
    pub fn accent(&self) -> u32 {
        THEMES[self.cfg.theme].1
    }

    fn brush(&self, rgba: u32) -> &ID2D1SolidColorBrush {
        unsafe { self.g.brush.SetColor(&color(rgba)) };
        &self.g.brush
    }

    pub fn fill(&self, r: R, rgba: u32, radius: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.g.rt.FillRoundedRectangle(&rr, self.brush(rgba)) }
    }

    pub fn stroke(&self, (x, y, w, h): R, rgba: u32, radius: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: rect((x + 0.5, y + 0.5, w - 1., h - 1.)), radiusX: radius, radiusY: radius };
        unsafe { self.g.rt.DrawRoundedRectangle(&rr, self.brush(rgba), 1., None) }
    }

    pub fn gradient(&self, r: R, top: u32, bottom: u32, radius: f32) {
        let stops = [
            D2D1_GRADIENT_STOP { position: 0., color: color(top) },
            D2D1_GRADIENT_STOP { position: 1., color: color(bottom) },
        ];
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: r.0, Y: r.1 },
            endPoint: Vector2 { X: r.0 + r.2 * 0.4, Y: r.1 + r.3 },
        };
        unsafe {
            let rt = &self.g.rt;
            let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let Ok(b) = rt.CreateLinearGradientBrush(&p, None, &s) else { return };
            let rr = D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radius, radiusY: radius };
            rt.FillRoundedRectangle(&rr, &b);
        }
    }

    pub fn text(&self, r: R, s: &str, size: f32, weight: i32, rgba: u32, align: Align) {
        if s.is_empty() {
            return;
        }
        self.st.texts.borrow_mut().push((r, s.into()));
        self.draw_text(r, s, &self.g.format(&self.cfg.font, size, weight, align), rgba)
    }

    /// Text over as many lines as it needs, from the top.
    pub fn paragraph(&self, r: R, s: &str, size: f32, rgba: u32) {
        self.st.texts.borrow_mut().push((r, s.into()));
        if let Ok(l) = self.g.paragraph(&self.cfg.font, s, size, r.2, r.3) {
            let at = Vector2 { X: r.0, Y: r.1 };
            unsafe { self.g.rt.DrawTextLayout(at, &l, self.brush(rgba), TEXT_OPTIONS) };
        }
    }

    pub fn icon(&self, r: R, glyph: char, size: f32, rgba: u32) {
        let f = self.g.format("Segoe MDL2 Assets", size, 400, Align::Center);
        self.draw_text(r, glyph.encode_utf8(&mut [0; 4]), &f, rgba)
    }

    /// An emoji in colour. It is drawn once and kept in `Gfx::icons`, as all its layers of colour take their time.
    // shortcut: Windows 11 takes 65 MB for its emoji font once some are drawn, draw them with factories of their own if that matters.
    pub fn emoji(&self, r: R, s: &str, size: f32) {
        let k = scale(self.window);
        let id = format!("{EMOJI}{s} {size} {k}");
        if !self.g.icons.borrow().contains_key(&id) {
            let drawn = self.g.emoji(s, size, (r.2, r.3));
            self.g.icons.borrow_mut().insert(id.clone(), drawn.ok());
        }
        if let Some(Some(b)) = self.g.icons.borrow().get(&id) {
            // On whole pixels, or it would look blurred.
            let (whole, size) = (|v: f32| (v * k).round() / k, unsafe { b.GetSize() });
            self.image((whole(r.0), whole(r.1), size.width, size.height), b, 1.);
        }
    }

    fn draw_text(&self, r: R, s: &str, f: &IDWriteTextFormat, rgba: u32) {
        let s: Vec<u16> = s.encode_utf16().collect();
        let b = self.brush(rgba);
        unsafe {
            self.g.rt.DrawText(&s, f, &rect(r), b, TEXT_OPTIONS, DWRITE_MEASURING_MODE_NATURAL)
        }
    }

    pub fn measure(&self, s: &str, size: f32, weight: i32) -> f32 {
        self.g.measure(&self.cfg.font, s, size, weight).0
    }

    /// Says what a button without text does, when the mouse rests on it and to screen readers.
    pub fn tip(&mut self, id: usize, text: impl Into<String>) {
        self.st.names.insert(id, (text.into(), true));
    }

    /// The same for screen readers alone, where it can be seen anyway.
    pub fn name(&mut self, id: usize, text: impl Into<String>) {
        self.st.names.insert(id, (text.into(), false));
    }

    pub fn mouse(&self) -> (f32, f32) {
        self.st.mouse
    }

    /// The id that moves along with the mouse, 0 for none.
    pub fn dragged(&self) -> usize {
        self.st.dragged
    }

    /// A value from 0 to 1 that the mouse, or the arrow keys, can set.
    pub fn slider(&mut self, (x, y, w, h): R, id: usize, v: f32) {
        self.st.hits.push((self.seen((x - 7., y, w + 14., h)), id));
        self.st.sliders.insert(id, ((x, y, w, h), v));
        let (m, c) = (y + h / 2., a(self.accent(), 1.));
        self.fill((x, m - 2., w, 4.), a(WHITE, 0.16), 2.);
        self.fill((x, m - 2., w * v, 4.), c, 2.);
        let near = self.st.hover == id || self.st.focus == id;
        let k = if near { 7. } else { 6. };
        self.fill((x + w * v - k, m - k, k * 2., k * 2.), if near { c } else { a(WHITE, 0.95) }, k);
    }

    pub fn image(&self, r: R, b: &ID2D1Bitmap, opacity: f32) {
        unsafe { self.g.rt.DrawBitmap(b, Some(&rect(r)), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
    }

    pub fn clip(&self, r: R) {
        unsafe { self.g.rt.PushAxisAlignedClip(&rect(r), D2D1_ANTIALIAS_MODE_ALIASED) }
    }

    pub fn unclip(&self) {
        unsafe { self.g.rt.PopAxisAlignedClip() }
    }

    /// A list of `len` rows, `row` high each, that scrolls in `r`: draws the ones in view, with their buttons only where
    /// they can be seen. `scroll` stays within what there is.
    pub fn list(&mut self, r: R, len: usize, row: f32, scroll: &mut f32, mut draw: impl FnMut(&mut Self, usize, R)) {
        let (x, y, w, h) = r;
        let all = len as f32 * row;
        *scroll = scroll.clamp(0., (all - h).max(0.));
        self.clip(r);
        self.clipped = Some(r);
        let (from, to) = ((*scroll / row) as usize, len.min(((*scroll + h) / row).ceil() as usize));
        for i in from..to {
            let first = self.st.hits.len();
            draw(self, i, (x, y + i as f32 * row - *scroll, w, row));
            let (up, down) = (*scroll > 0.5, *scroll + h < all - 0.5);
            let on = if down && i + 1 == to { -1. } else if up && i == from { 1. } else { continue };
            self.st.edges.extend(self.st.hits[first..].iter().map(|x| (x.1, on)));
        }
        if all > h {
            self.fill((x + w - 3., y + h * *scroll / all, 3., h * h / all), a(WHITE, 0.25), 1.5);
        }
        self.clipped = None;
        self.unclip();
    }

    /// Frosted panel: the blurred wallpaper exactly where it sits behind this window, under a dark tint.
    pub fn glass(&self, r: R, radius: f32, tint: f32) {
        let base = THEMES[self.cfg.theme].2;
        self.g.load_glass();
        let glass = self.g.glass.borrow().clone();
        match glass.filter(|_| self.cfg.blur) {
            Some(b) => unsafe {
                let s = b.GetSize();
                let (mx, my, mw, mh) = self.monitor;
                // shortcut: assumes the wallpaper is set to "Fill", handle the other fit modes if someone uses them.
                let k = (mw / s.width).max(mh / s.height);
                let m = Matrix3x2 {
                    M11: k,
                    M12: 0.,
                    M21: 0.,
                    M22: k,
                    M31: mx + (mw - s.width * k) / 2.,
                    M32: my + (mh - s.height * k) / 2.,
                };
                if let Ok(br) = self.g.rt.CreateBitmapBrush(&b, None, None) {
                    br.SetExtendModeX(D2D1_EXTEND_MODE_CLAMP);
                    br.SetExtendModeY(D2D1_EXTEND_MODE_CLAMP);
                    br.SetTransform(&m);
                    let rr = D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radius, radiusY: radius };
                    self.g.rt.FillRoundedRectangle(&rr, &br);
                }
                self.fill(r, a(base, tint), radius);
            },
            None => self.fill(r, a(base, 0.98), radius),
        }
        if self.cfg.borders {
            self.stroke(r, a(WHITE, 0.13), radius);
        }
    }

    /// Eases a per-id value towards `target` across frames.
    pub fn anim(&mut self, id: usize, target: f32) -> f32 {
        let v = self.st.anims.entry(id).or_insert(target);
        if !self.motion || (target - *v).abs() < 0.01 {
            *v = target;
        } else {
            *v += (target - *v) * 0.35;
            self.animating = true;
        }
        *v
    }

    /// Ask for another frame right after this one.
    pub fn again(&mut self) {
        self.animating = true;
    }

    /// The part of `r` that a list around it lets through.
    fn seen(&self, r: R) -> R {
        self.clipped.map_or(r, |c| {
            let (top, bottom) = (r.1.max(c.1), (r.1 + r.3).min(c.1 + c.3));
            (r.0, top, r.2, (bottom - top).max(0.))
        })
    }

    /// Makes `r` clickable and no more, for many small things: every step of a highlight draws all of them again.
    pub fn hit(&mut self, r: R, id: usize) {
        self.st.hits.push((self.seen(r), id));
    }

    /// Makes `r` clickable. Returns how strongly to highlight it, easing from 0 to 1 on hover.
    pub fn hot(&mut self, r: R, id: usize) -> f32 {
        self.hit(r, id);
        if self.st.focus == id {
            self.stroke(r, a(self.accent(), 1.), 5.);
        }
        let t = if self.st.hover != id { 0. } else if self.st.down == id { 1.6 } else { 1. };
        // Long lists would otherwise keep one entry per item ever hovered.
        if t == 0. && !self.st.anims.contains_key(&id) { 0. } else { self.anim(id, t) }
    }

    /// Marks what Enter would choose, where the arrow keys go through a view's own list. Screen readers hear about it.
    pub fn chosen(&mut self, r: R, id: usize, radius: f32) {
        self.stroke(r, a(self.accent(), 0.95), radius);
        self.st.chosen = id;
    }

    pub fn button(&mut self, r: R, id: usize, radius: f32) {
        let h = self.hot(r, id);
        self.fill(r, a(WHITE, 0.09 * h), radius);
    }

    pub fn icon_button(&mut self, r: R, id: usize, glyph: char, size: f32, enabled: bool) {
        if enabled {
            self.button(r, id, 5.);
        }
        self.icon(r, glyph, size, a(WHITE, if enabled { 0.86 } else { 0.28 }));
    }

    /// Minimise, maximise and close, right-aligned in a title bar of height `h`.
    pub fn caption_buttons(&mut self, h: f32, max: bool) {
        let bw = 34.;
        let mut x = self.w - bw - 4.;
        let hv = self.hot((x, 4., bw, h - 8.), CLOSE);
        self.name(CLOSE, "Close");
        self.fill((x, 4., bw, h - 8.), a(0xc4384a, hv), 5.);
        self.icon((x, 4., bw, h - 8.), '\u{e8bb}', 10., a(WHITE, 0.9));
        if max {
            x -= bw;
            let g = if self.maximized { '\u{e923}' } else { '\u{e922}' };
            self.icon_button((x, 4., bw, h - 8.), MAX, g, 10., true);
            self.name(MAX, if self.maximized { "Restore" } else { "Maximise" });
        }
        x -= bw;
        self.icon_button((x, 4., bw, h - 8.), MIN, '\u{e921}', 10., true);
        self.name(MIN, "Minimise");
    }

    pub fn drag_area(&mut self, r: R) {
        self.st.hits.insert(0, (r, CAPTION));
    }

    pub fn toggle(&mut self, (x, y): (f32, f32), id: usize, on: bool) {
        // Offset keeps the knob's animation apart from the row's hover animation.
        let t = self.anim(id + 1_000_000, on as u32 as f32);
        self.fill((x, y, 26., 14.), a(self.accent(), t), 7.);
        if t < 0.99 {
            self.stroke((x, y, 26., 14.), a(WHITE, 0.5 * (1. - t)), 7.);
        }
        let c = if t > 0.5 { a(0x161616, 1.) } else { a(WHITE, 0.75) };
        self.fill((x + 3. + 12. * t, y + 3., 8., 8.), c, 4.);
    }
}

fn host(h: HWND) -> Option<&'static Host> {
    unsafe { (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Host).as_ref() }
}

/// Same-process NOIR windows and those of other NOIR processes.
pub fn noir_windows() -> Vec<HWND> {
    let mut v = vec![];
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, CLASS, None) } {
        v.push(h);
        prev = Some(h);
    }
    v
}

/// Live pictures of other windows inside one of NOIR's. Windows itself draws them, on top of what NOIR draws.
#[derive(Default)]
pub struct Thumbs(Vec<(isize, isize)>);

impl Thumbs {
    /// Shows these windows, each as large as fits its place, and no others.
    pub fn show(&mut self, ui: &Ui, all: &[(isize, R)]) {
        self.keep(|w| all.iter().any(|a| a.0 == w));
        let k = scale(ui.window);
        for &(w, (x, y, rw, rh)) in all {
            unsafe {
                let t = match self.0.iter().find(|t| t.0 == w) {
                    Some(t) => t.1,
                    None => {
                        let Ok(t) = DwmRegisterThumbnail(ui.window, HWND(w as _)) else { continue };
                        self.0.push((w, t));
                        t
                    }
                };
                let size = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
                let (sw, sh) = (size.cx.max(1) as f32, size.cy.max(1) as f32);
                let f = (rw / sw).min(rh / sh).min(1. / k);
                let (left, top) = (x + (rw - sw * f) / 2., y + (rh - sh * f) / 2.);
                let px = |v: f32| (v * k).round() as i32;
                let to = RECT { left: px(left), top: px(top), right: px(left + sw * f), bottom: px(top + sh * f) };
                let look = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                    rcDestination: to,
                    opacity: (ui.st.alpha * 255.) as u8,
                    fVisible: true.into(),
                    ..Default::default()
                };
                _ = DwmUpdateThumbnailProperties(t, &look);
            }
        }
    }

    pub fn clear(&mut self) {
        self.keep(|_| false);
    }

    fn keep(&mut self, f: impl Fn(isize) -> bool) {
        self.0.retain(|&(w, t)| {
            let keep = f(w);
            if !keep {
                unsafe { _ = DwmUnregisterThumbnail(t) };
            }
            keep
        });
    }
}

/// A button or a text in a window, in words.
pub struct Thing {
    /// The button's id, or a number of its own for a text.
    pub key: usize,
    pub name: String,
    /// What it does, where the name does not say so.
    pub help: String,
    pub rect: RECT,
    pub button: bool,
    pub focused: bool,
}

static THINGS: Mutex<Vec<Thing>> = Mutex::new(vec![]);

/// What is in a window of this process now. For any thread.
pub fn things(h: HWND) -> Vec<Thing> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    unsafe { SendMessageTimeoutW(h, M_THINGS, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None) };
    std::mem::take(&mut *THINGS.lock().unwrap())
}

fn on_screen(h: HWND, (x, y, w, hh): R) -> RECT {
    let (k, mut o) = (scale(h), RECT::default());
    unsafe { _ = GetWindowRect(h, &mut o) };
    RECT {
        left: o.left + (x * k) as i32,
        top: o.top + (y * k) as i32,
        right: o.left + ((x + w) * k) as i32,
        bottom: o.top + ((y + hh) * k) as i32,
    }
}

/// Where a button is on the screen.
pub fn rect_of(h: HWND, id: usize) -> Option<RECT> {
    let st = host(h)?.st.try_borrow().ok()?;
    let r = st.hits.iter().find(|x| x.1 == id)?.0;
    Some(on_screen(h, r))
}

fn list_things(h: HWND, st: &State) -> Vec<Thing> {
    let texts = st.texts.borrow();
    let within = |r: R, t: R| inside(r, (t.0 + t.2 / 2., t.1 + t.3 / 2.));
    let hits: Vec<(R, usize)> = st.hits.iter().filter(|h| h.1 != CAPTION).copied().collect();
    let mut all: Vec<Thing> = hits
        .iter()
        .map(|&(r, id)| {
            // A button is called what is written on it, unless the view knows better. A tip adds to that.
            let written = texts.iter().filter(|t| within(r, t.0)).map(|t| &t.1[..]).collect::<Vec<_>>().join(", ");
            let (name, help) = match st.names.get(&id).cloned() {
                Some((tip, true)) if !written.is_empty() => (written, tip),
                Some((name, _)) => (name, String::new()),
                None => (written, String::new()),
            };
            let focused = id == if st.focus == 0 { st.chosen } else { st.focus };
            Thing { key: id, name, help, rect: on_screen(h, r), button: true, focused }
        })
        .collect();
    let alone = texts.iter().enumerate().filter(|(_, t)| !hits.iter().any(|h| within(h.0, t.0)));
    all.extend(alone.map(|(i, (r, s))| Thing {
        key: 100_000_000 + i,
        name: s.clone(),
        help: String::new(),
        rect: on_screen(h, *r),
        button: false,
        focused: false,
    }));
    all
}

struct Tip;
thread_local! {
    static TIP: Cell<Option<HWND>> = const { Cell::new(None) };
    static TIP_TEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

impl View for Tip {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 6., 0.92);
        TIP_TEXT.with_borrow(|s| ui.text((11., 0., ui.w - 12., ui.h), s, 11.5, 400, a(WHITE, 0.95), Align::Left));
    }
    fn event(&mut self, _: HWND, _: Ev) {}
}

fn hide_tip(h: HWND) {
    unsafe {
        _ = KillTimer(Some(h), T_TIP);
        if let Some(t) = TIP.get() {
            _ = ShowWindow(t, SW_HIDE);
        }
    }
}

/// Shows the name of what the mouse rests on: below it, or above it in the lower half of the screen.
fn show_tip(h: HWND, host: &Host) {
    let Ok(st) = host.st.try_borrow() else { return };
    let Some((text, true)) = st.names.get(&st.hover) else { return };
    let Some(&(r, _)) = st.hits.iter().rev().find(|t| t.1 == st.hover) else { return };
    let (k, m, r) = (scale(h), monitor_rect(h, false), on_screen(h, r));
    let (tw, th) = gfx().measure(&cfg().font, text, 11.5, 400);
    let (tw, th) = (((tw + 22.) * k) as i32, ((th + 12.) * k) as i32);
    let left = ((r.left + r.right - tw) / 2).clamp(m.left + 4, (m.right - tw - 4).max(m.left + 4));
    let (above, below) = (r.top - th - 6, r.bottom + 6);
    let top = if below < (m.top + m.bottom) / 2 { below } else { above };
    TIP_TEXT.set(text.clone());
    drop(st);
    let t = TIP.get().unwrap_or_else(|| window("NOIR Tip", true, (0, 0, 10, 10), Box::new(Tip)));
    TIP.set(Some(t));
    unsafe { _ = SetWindowPos(t, Some(HWND_TOPMOST), left, top, tw, th, SWP_NOACTIVATE) };
    show(t, false);
}

/// How high `Ui::paragraph` is at a width.
pub fn paragraph_height(s: &str, size: f32, w: f32) -> f32 {
    let mut m = DWRITE_TEXT_METRICS::default();
    if let Ok(l) = gfx().paragraph(&cfg().font, s, size, w, 10_000.) {
        unsafe { _ = l.GetMetrics(&mut m) };
    }
    m.height.ceil()
}

/// Schedules a repaint. Repeated calls before the next frame coalesce.
pub fn redraw(h: HWND) {
    unsafe { SetTimer(Some(h), T_FRAME, USER_TIMER_MINIMUM, None) };
}

pub fn scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) as f32 / 96. }
}

pub fn monitor_rect(h: HWND, work: bool) -> RECT {
    screen_rect(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }, work)
}

fn screen_rect(m: HMONITOR, work: bool) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { _ = GetMonitorInfoW(m, &mut mi) };
    if work { mi.rcWork } else { mi.rcMonitor }
}

fn render(h: HWND, host: &Host) {
    let (Ok(mut view), Ok(mut st)) = (host.view.try_borrow_mut(), host.st.try_borrow_mut()) else { return };
    let g = gfx();
    unsafe {
        let mut wr = RECT::default();
        if GetWindowRect(h, &mut wr).is_err() || IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() {
            return; // `show` asks for a frame.
        }
        let size = SIZE { cx: wr.right - wr.left, cy: wr.bottom - wr.top };
        if size.cx <= 0 || size.cy <= 0 {
            return;
        }
        if st.surface.as_ref().is_none_or(|s| s.size != size) {
            st.surface = Some(Surface::new(size));
        }
        let dc = st.surface.as_ref().unwrap().dc;
        let k = scale(h);
        let m = monitor_rect(h, false);
        let mut motion = BOOL(1);
        _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut motion as *mut _ as _),
            Default::default(),
        );
        g.rt.SetDpi(96. * k, 96. * k);
        if g.rt.BindDC(dc, &RECT { left: 0, top: 0, right: size.cx, bottom: size.cy }).is_err() {
            return;
        }
        g.rt.BeginDraw();
        g.rt.Clear(None);
        st.hits.clear();
        st.edges.clear();
        st.names.clear();
        st.sliders.clear();
        st.texts.borrow_mut().clear();
        let chosen = std::mem::take(&mut st.chosen);
        let mut ui = Ui {
            g: g.clone(),
            window: h,
            w: size.cx as f32 / k,
            h: size.cy as f32 / k,
            cfg: cfg(),
            maximized: IsZoomed(h).as_bool(),
            st: &mut st,
            animating: false,
            motion: motion.as_bool(),
            clipped: None,
            monitor: (
                (m.left - wr.left) as f32 / k,
                (m.top - wr.top) as f32 / k,
                (m.right - m.left) as f32 / k,
                (m.bottom - m.top) as f32 / k,
            ),
        };
        // Pictures of other windows are drawn as see-through as the rest of this frame.
        let goal = if ui.st.hiding { 0. } else { 1. };
        ui.st.alpha += (goal - ui.st.alpha) * if ui.motion { 0.4 } else { 1. };
        if (goal - ui.st.alpha).abs() < 0.03 {
            ui.st.alpha = goal;
        } else {
            ui.animating = true;
        }
        view.draw(&mut ui);
        let animating = ui.animating;
        _ = g.rt.EndDraw(None, None);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (st.alpha * 255.) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        _ = UpdateLayeredWindow(
            h,
            None,
            None,
            Some(&size),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let hidden = st.hiding && st.alpha == 0.;
        let now = if st.chosen == chosen { 0 } else { st.chosen };
        let ask = st.asks > 0 && !st.hiding && GetForegroundWindow() != h;
        st.asks = if ask { st.asks - 1 } else { 0 };
        drop(st);
        crate::access::focused(h, now);
        if hidden {
            _ = ShowWindow(h, SW_HIDE);
            view.event(h, Ev::Hidden);
        } else if animating || ask {
            redraw(h);
        }
        drop(view);
        if ask {
            take_keyboard(h);
        }
    }
}

pub fn visible(h: HWND) -> bool {
    let hiding = |x: &Host| x.st.try_borrow().is_ok_and(|s| s.hiding);
    host(h).is_some_and(|x| !hiding(x)) && unsafe { IsWindowVisible(h).as_bool() }
}

pub fn fade_out(h: HWND) {
    let mut before = 0;
    if let Some(Ok(mut st)) = host(h).map(|x| x.st.try_borrow_mut()) {
        st.hiding = true;
        before = std::mem::take(&mut st.before);
    }
    let before = HWND(before as _);
    unsafe {
        if GetForegroundWindow() == h && IsWindowVisible(before).as_bool() {
            _ = SetForegroundWindow(before);
        }
    }
    redraw(h);
}

/// In front alone is not enough: after an opening for which Windows refused the keyboard, keys would reach no window at all.
fn take_keyboard(h: HWND) {
    crate::shell::activate(h);
    unsafe { _ = SetFocus(Some(h)) };
}

pub fn show(h: HWND, activate: bool) {
    if !visible(h) {
        if let Some(Ok(mut st)) = host(h).map(|x| x.st.try_borrow_mut()) {
            (st.hiding, st.alpha, st.focus, st.hover, st.chosen) = (false, 0., 0, 0, 0);
            if st.flyout {
                st.before = unsafe { GetForegroundWindow() }.0 as isize;
            }
        }
    }
    unsafe { _ = ShowWindow(h, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE }) };
    if activate {
        take_keyboard(h);
        // Windows can refuse it, such as when a key of the shortcut goes up at that moment.
        let refused = unsafe { GetForegroundWindow() } != h;
        if let Some(Ok(mut st)) = host(h).map(|x| x.st.try_borrow_mut()) {
            st.asks = if refused { 40 } else { 0 };
        }
    }
    redraw(h);
}

/// Opens a flyout below (or above) a button elsewhere, as wide and high as given, or just fits it if it is open already.
pub fn drop_down(h: HWND, from: RECT, w: f32, hh: f32) {
    let screen = unsafe { MonitorFromRect(&from, MONITOR_DEFAULTTONEAREST) };
    let (k, m, top) = (scale(h), screen_rect(screen, false), screen_rect(screen, true).top);
    let (w, hh) = ((w * k) as i32, (hh * k) as i32);
    let x = ((from.left + from.right - w) / 2).min(m.right - w - 8).max(m.left + 8);
    let y = if from.top < (m.top + m.bottom) / 2 { from.bottom + 8 } else { from.top - hh - 8 };
    // Next to the middle of a small screen there may be too little room either way.
    place(h, x, y.min(m.bottom - hh - 8).max(top), w, hh);
    if visible(h) { redraw(h) } else { show(h, true) }
}

/// Moves and sizes a window, in physical pixels.
pub fn place(h: HWND, x: i32, y: i32, w: i32, hh: i32) {
    unsafe { _ = SetWindowPos(h, None, x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE) };
}

/// Creates a hidden window. `floating` surfaces sit on top and never take focus from the app in use.
pub fn window(title: &str, floating: bool, (x, y, w, h): (i32, i32, i32, i32), view: Box<dyn View>) -> HWND {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc); // Fails harmlessly after the first call.
        let (resizable, flyout) = (view.resizable().is_some(), view.flyout());
        let host = Host {
            view: RefCell::new(view),
            st: RefCell::new(State {
                surface: None,
                hits: vec![],
                edges: vec![],
                texts: Default::default(),
                names: HashMap::new(),
                sliders: HashMap::new(),
                dragged: 0,
                flyout,
                before: 0,
                anims: HashMap::new(),
                mouse: (-1., -1.),
                hover: 0,
                down: 0,
                down_at: (0., 0.),
                focus: 0,
                chosen: 0,
                alpha: 0.,
                hiding: false,
                asks: 0,
            }),
        };
        let (ex, mut style) = if floating {
            (WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, WS_POPUP)
        } else {
            (WS_EX_APPWINDOW, WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU)
        };
        if resizable {
            style |= WS_THICKFRAME | WS_MAXIMIZEBOX;
        }
        let ptr = Box::into_raw(Box::new(host));
        let title = HSTRING::from(title);
        CreateWindowExW(WS_EX_LAYERED | ex, CLASS, &title, style, x, y, w, h, None, None, Some(inst), Some(ptr as _))
            .expect("create window")
    }
}

extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(l.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        let default = || DefWindowProcW(h, msg, w, l);
        let Some(host) = host(h) else { return default() };
        if crate::files::menu_message(msg, w, l) {
            return LRESULT(0);
        }
        // Shell calls can pump messages while a view is borrowed; such nested events are dropped on purpose.
        let send = |ev: Ev| {
            if let Ok(mut v) = host.view.try_borrow_mut() {
                v.event(h, ev);
            }
            redraw(h);
        };
        let client = |x: i32, y: i32| (x as f32 / scale(h), y as f32 / scale(h));
        let xy = || ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let hit = |p: (f32, f32)| {
            let Ok(st) = host.st.try_borrow() else { return 0 };
            st.hits.iter().rev().find(|(r, _)| inside(*r, p)).map_or(0, |x| x.1)
        };
        let flyout = || host.st.try_borrow().is_ok_and(|s| s.flyout);
        let press = |id: usize| match id {
            CLOSE => _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)),
            MIN => _ = ShowWindow(h, SW_MINIMIZE),
            MAX => _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }),
            _ => send(Ev::Click(id)),
        };
        // Where the mouse is on a slider, if the button went down on one.
        let slide = |x: f32| {
            let st = host.st.try_borrow().ok()?;
            let &((left, _, w, _), _) = st.sliders.get(&st.down)?;
            Some(Ev::Slide(st.down, ((x - left) / w).clamp(0., 1.)))
        };
        match msg {
            WM_NCDESTROY => {
                SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                drop(Box::from_raw(host as *const Host as *mut Host));
            }
            WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return LRESULT(1),
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => {
                let (sx, sy) = xy();
                let mut r = RECT::default();
                _ = GetWindowRect(h, &mut r);
                if GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 && !IsZoomed(h).as_bool() {
                    let e = (5. * scale(h)) as i32;
                    let col = if sx < r.left + e { 0 } else if sx >= r.right - e { 2 } else { 1 };
                    let row = if sy < r.top + e { 0 } else if sy >= r.bottom - e { 2 } else { 1 };
                    let edge = [
                        [HTTOPLEFT, HTTOP, HTTOPRIGHT],
                        [HTLEFT, HTCLIENT, HTRIGHT],
                        [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT],
                    ][row][col];
                    if edge != HTCLIENT {
                        return LRESULT(edge as isize);
                    }
                }
                let id = hit(client(sx - r.left, sy - r.top));
                return LRESULT(if id == CAPTION { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_GETMINMAXINFO => {
                let mm = &mut *(l.0 as *mut MINMAXINFO);
                let (m, wk) = (monitor_rect(h, false), monitor_rect(h, true));
                mm.ptMaxPosition = POINT { x: wk.left - m.left, y: wk.top - m.top };
                mm.ptMaxSize = POINT { x: wk.right - wk.left, y: wk.bottom - wk.top };
                if let Some((w, hh)) = host.view.try_borrow().ok().and_then(|v| v.resizable()) {
                    let k = scale(h);
                    mm.ptMinTrackSize = POINT { x: (w as f32 * k) as i32, y: (hh as f32 * k) as i32 };
                }
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                place(h, r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
            WM_SIZE | WM_MOVE => render(h, host),
            WM_TIMER if w.0 == T_FRAME => {
                _ = KillTimer(Some(h), T_FRAME);
                render(h, host);
            }
            WM_TIMER if w.0 == T_TIP => {
                _ = KillTimer(Some(h), T_TIP);
                show_tip(h, host);
            }
            WM_GETOBJECT => return crate::access::answer(h, w, l).unwrap_or_else(default),
            M_THINGS => {
                if let Ok(st) = host.st.try_borrow() {
                    *THINGS.lock().unwrap() = list_things(h, &st);
                }
            }
            // Only what is there, as the window can have changed since the question for its buttons.
            M_PRESS if host.st.try_borrow().is_ok_and(|s| s.hits.iter().any(|x| x.1 == w.0)) => press(w.0),
            WM_TIMER => send(Ev::Tick),
            M_CONFIG => {
                config::reload();
                redraw(h);
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                // NOIR sets the work area itself, and that says nothing about the wallpaper.
                if msg != WM_SETTINGCHANGE || w.0 != SPI_SETWORKAREA.0 as usize {
                    gfx().glass_asked.set(false);
                }
                redraw(h);
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy();
                let p = client(x, y);
                let id = hit(p);
                let held = w.0 as u32 & MK_LBUTTON_BIT != 0;
                let (mut drag, mut over) = (0, None);
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    st.mouse = p;
                    let far = (p.0 - st.down_at.0).abs() + (p.1 - st.down_at.1).abs() > 6.;
                    if st.down != 0 && far && held && !st.sliders.contains_key(&st.down) {
                        drag = std::mem::take(&mut st.down);
                    }
                    if st.dragged != 0 {
                        st.dragged = if held { st.dragged } else { 0 };
                        redraw(h);
                    }
                    if st.hover != id {
                        st.hover = id;
                        over = Some(st.names.get(&id).is_some_and(|n| n.1));
                    }
                }
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                _ = TrackMouseEvent(&mut t);
                if let Some(tip) = over {
                    hide_tip(h);
                    if tip && !held {
                        SetTimer(Some(h), T_TIP, 500, None);
                    }
                    send(Ev::Hover(id));
                }
                if let Some(ev) = slide(p.0).filter(|_| held) {
                    send(ev);
                }
                if drag != 0 {
                    let moves = host.view.try_borrow().is_ok_and(|v| v.drags(drag));
                    if moves {
                        host.st.borrow_mut().dragged = drag;
                    }
                    send(Ev::Drag(drag));
                    // The view may keep handling a press that only wobbled, so releasing still clicks non-list ids.
                    if TABBABLE.contains(&drag) && !moves {
                        host.st.borrow_mut().down = drag;
                        host.st.borrow_mut().down_at = (f32::MIN, f32::MIN);
                    }
                }
            }
            WM_MOUSELEAVE => {
                let was = host.st.try_borrow_mut().map_or(0, |mut st| std::mem::take(&mut st.hover));
                hide_tip(h);
                if was != 0 {
                    send(Ev::Hover(0));
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy();
                let p = client(x, y);
                let id = hit(p);
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    (st.down, st.down_at, st.focus) = (id, p, 0);
                }
                hide_tip(h);
                SetCapture(h);
                redraw(h);
                if let Some(ev) = slide(p.0) {
                    send(ev);
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = xy();
                let id = hit(client(x, y));
                let (down, dragged, slider) = host.st.try_borrow_mut().map_or((0, 0, false), |mut st| {
                    let down = std::mem::take(&mut st.down);
                    (down, std::mem::take(&mut st.dragged), st.sliders.contains_key(&down))
                });
                _ = ReleaseCapture();
                if dragged != 0 {
                    send(Ev::Drop(dragged));
                } else if id != down || slider {
                    redraw(h);
                } else {
                    press(id);
                }
            }
            WM_CAPTURECHANGED => {
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    st.dragged = 0;
                }
                redraw(h);
            }
            WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = xy();
                let id = hit(client(x, y));
                send(match msg {
                    WM_LBUTTONDBLCLK if id < 10_000 => {
                        // Fast clicks on a button are separate clicks, not a double-click.
                        if let Ok(mut st) = host.st.try_borrow_mut() {
                            st.down = id;
                        }
                        return LRESULT(0);
                    }
                    WM_LBUTTONDBLCLK => Ev::Double(id),
                    WM_RBUTTONUP => Ev::Right(id),
                    _ => Ev::Middle(id),
                })
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: xy().0, y: xy().1 };
                _ = ScreenToClient(h, &mut p);
                send(Ev::Wheel(hit(client(p.x, p.y)), (w.0 >> 16) as i16 as f32 / 120.))
            }
            WM_KEYDOWN => {
                let k = VIRTUAL_KEY(w.0 as u16);
                let mut click = None;
                hide_tip(h);
                if k == VK_ESCAPE && flyout() {
                    fade_out(h);
                    return LRESULT(0);
                }
                let arrows = host.view.try_borrow().is_ok_and(|v| v.arrows());
                let step = match k {
                    VK_TAB if !key(VK_CONTROL) => Some(key(VK_SHIFT)),
                    VK_UP | VK_DOWN if arrows => Some(k == VK_UP),
                    _ => None,
                };
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    let ids: Vec<usize> = st.hits.iter().map(|x| x.1).filter(|i| TABBABLE.contains(i)).collect();
                    if let Some(back) = step.filter(|_| !ids.is_empty()) {
                        let n = ids.len();
                        let focus = match ids.iter().position(|&i| i == st.focus) {
                            Some(i) if back => ids[(i + n - 1) % n],
                            Some(i) => ids[(i + 1) % n],
                            None => ids[if back { n - 1 } else { 0 }],
                        };
                        st.focus = focus;
                        let edge = st.edges.iter().find(|x| x.0 == focus).map(|x| x.1);
                        drop(st);
                        if let Some(d) = edge {
                            send(Ev::Wheel(focus, d));
                        }
                        render(h, host);
                        crate::access::focused(h, focus);
                        return LRESULT(0);
                    }
                    if let (Some(&(_, v)), VK_LEFT | VK_RIGHT) = (st.sliders.get(&st.focus), k) {
                        let (id, by) = (st.focus, if k == VK_RIGHT { 0.05 } else { -0.05 });
                        drop(st);
                        send(Ev::Slide(id, (v + by).clamp(0., 1.)));
                        return LRESULT(0);
                    }
                    if st.focus != 0 && (k == VK_RETURN || k == VK_SPACE) {
                        click = Some(st.focus);
                    } else {
                        st.focus = 0;
                    }
                }
                send(click.map_or(Ev::Key(k), Ev::Click));
            }
            WM_CHAR => {
                let focused = host.st.try_borrow().is_ok_and(|s| s.focus != 0);
                if let Some(c) = char::from_u32(w.0 as u32).filter(|c| !c.is_control() && !focused) {
                    send(Ev::Char(c));
                }
            }
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => {
                if flyout() && visible(h) {
                    if let Ok(mut st) = host.st.try_borrow_mut() {
                        st.before = 0; // Another window has the focus already.
                    }
                    fade_out(h);
                }
                send(Ev::Blur)
            }
            M_LOADED => {
                gfx().collect();
                redraw(h);
            }
            M_MENU => send(Ev::Menu(w.0)),
            M_POKE => send(Ev::Poke(w.0)),
            M_DESTROY => _ = DestroyWindow(h),
            WM_CLOSE => {
                if let Ok(mut v) = host.view.try_borrow_mut() {
                    v.close(h);
                }
            }
            _ => return default(),
        }
        LRESULT(0)
    }
}

/// Whole turns of the wheel, for what goes in steps. A touchpad sends many small parts of one.
#[derive(Default)]
pub struct Notches(f32);

impl Notches {
    pub fn turn(&mut self, by: f32) -> i32 {
        // A change of direction starts afresh.
        self.0 = if self.0 * by < 0. { by } else { self.0 + by };
        let whole = self.0.trunc();
        self.0 -= whole;
        whole as i32
    }
}

const MK_LBUTTON_BIT: u32 = 1;

pub fn key(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

/// A single line of editable text.
#[derive(Default)]
pub struct Edit {
    pub s: String,
    /// Byte offset of the caret, always on a character boundary.
    pub at: usize,
}

impl Edit {
    pub fn new(s: &str, at: usize) -> Self {
        Edit { s: s.into(), at }
    }

    pub fn insert(&mut self, t: &str) {
        self.s.insert_str(self.at, t);
        self.at += t.len();
    }

    /// Returns whether the key was an editing key.
    pub fn key(&mut self, k: VIRTUAL_KEY) -> bool {
        let prev = self.s[..self.at].chars().next_back().map_or(0, char::len_utf8);
        let next = self.s[self.at..].chars().next().map_or(0, char::len_utf8);
        match k {
            VK_LEFT => self.at -= prev,
            VK_RIGHT => self.at += next,
            VK_HOME => self.at = 0,
            VK_END => self.at = self.s.len(),
            VK_BACK if key(VK_CONTROL) => {
                self.s.replace_range(..self.at, "");
                self.at = 0;
            }
            VK_BACK => {
                self.s.replace_range(self.at - prev..self.at, "");
                self.at -= prev;
            }
            VK_DELETE => self.s.replace_range(self.at..self.at + next, ""),
            VK_V if key(VK_CONTROL) => {
                let t = clipboard_text().unwrap_or_default();
                self.insert(t.lines().next().unwrap_or(""));
            }
            _ => return false,
        }
        true
    }

    pub fn draw(&self, ui: &Ui, r: R, size: f32, focused: bool, hint: &str) {
        if self.s.is_empty() {
            ui.text(r, hint, size, 400, a(WHITE, 0.45), Align::Left);
        }
        // Keep the caret in view by sliding long text left.
        let caret = ui.measure(&self.s[..self.at], size, 400);
        let slide = (caret - r.2 + 2.).max(0.);
        ui.clip(r);
        ui.text((r.0 - slide, r.1, r.2 + slide + 2000., r.3), &self.s, size, 400, a(WHITE, 0.95), Align::Left);
        if focused {
            ui.fill((r.0 + caret - slide, r.1 + r.3 / 2. - size * 0.65, 1., size * 1.3), a(ui.accent(), 1.), 0.);
        }
        ui.unclip();
    }
}

fn clipboard_text() -> Option<String> {
    use windows::Win32::System::{DataExchange::*, Memory::*};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            let s = (!p.is_null()).then(|| PCWSTR(p).to_string().unwrap_or_default());
            _ = GlobalUnlock(g);
            s
        });
        _ = CloseClipboard();
        text
    }
}

struct Menu {
    owner: HWND,
    items: Vec<(String, usize)>,
}

/// Height of a menu entry. One without a text is a line between others.
fn entry_height(label: &str) -> f32 {
    if label.is_empty() { 9. } else { 30. }
}

/// Opens a menu at a screen position. The chosen id comes back to `owner` as `Ev::Menu`.
pub fn popup(owner: HWND, at: POINT, items: Vec<(String, usize)>) {
    let k = scale(owner);
    let widest = items.iter().map(|i| gfx().measure(&cfg().font, &i.0, 12., 400).0).fold(0., f32::max);
    let high: f32 = items.iter().map(|i| entry_height(&i.0)).sum();
    let (w, h) = (((widest + 40.).clamp(210., 420.) * k) as i32, ((high + 10.) * k) as i32);
    let m = monitor_rect(owner, false);
    let (x, y) = (at.x.min(m.right - w - 6), if at.y + h > m.bottom - 6 { at.y - h } else { at.y });
    let win = window("NOIR Menu", true, (x, y, w, h), Box::new(Menu { owner, items }));
    show(win, true);
}

pub fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe { _ = GetCursorPos(&mut p) };
    p
}

impl View for Menu {
    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), 8., 0.88);
        let mut y = 5.;
        for (i, (label, _)) in self.items.iter().enumerate() {
            let r = (5., y, ui.w - 10., entry_height(label));
            y += r.3;
            if label.is_empty() {
                ui.fill((13., r.1 + 4., ui.w - 26., 1.), a(WHITE, 0.12), 0.);
                continue;
            }
            ui.button(r, 100 + i, 5.);
            ui.text((r.0 + 12., r.1, r.2 - 20., r.3), label, 12., 400, a(WHITE, 0.92), Align::Left);
        }
    }

    fn arrows(&self) -> bool {
        true
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        let post = |to, m, w| unsafe { _ = PostMessageW(Some(to), m, WPARAM(w), LPARAM(0)) };
        match ev {
            Ev::Click(i) if i >= 100 => {
                post(self.owner, M_MENU, self.items[i - 100].1);
                post(h, WM_CLOSE, 0);
            }
            Ev::Blur | Ev::Key(VK_ESCAPE) => post(h, WM_CLOSE, 0),
            _ => {}
        }
    }

    fn close(&mut self, h: HWND) {
        // Destroying frees the view, so it has to wait until this call has returned.
        unsafe { _ = PostMessageW(Some(h), M_DESTROY, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touchpad_turns_the_wheel_in_small_parts() {
        let mut n = Notches::default();
        assert_eq!([1., 1., -1.].map(|d| n.turn(d)), [1, 1, -1]);
        assert_eq!([0.25; 5].map(|d| n.turn(d)), [0, 0, 0, 1, 0]);
        assert_eq!([-0.5, -0.5].map(|d| n.turn(d)), [0, -1]);
    }

    #[test]
    fn edit_moves_by_character_not_byte() {
        let mut e = Edit::new("aé.txt", 3);
        e.key(VK_BACK);
        assert_eq!((e.s.as_str(), e.at), ("a.txt", 1));
        e.key(VK_LEFT);
        e.key(VK_LEFT);
        e.insert("ñ");
        assert_eq!((e.s.as_str(), e.at), ("ña.txt", 2));
    }

    #[test]
    fn blur_keeps_flat_colour_and_spreads_edges() {
        let mut flat = vec![80u8; 8 * 8 * 4];
        box_blur(&mut flat, 8, 8, 2);
        assert!(flat.iter().all(|&p| p == 80));
        let mut dot = vec![0u8; 9 * 9 * 4];
        dot[(4 * 9 + 4) * 4] = 255;
        box_blur(&mut dot, 9, 9, 1);
        assert!(dot[(4 * 9 + 4) * 4] < 255 && dot[(3 * 9 + 3) * 4] > 0);
    }
}
