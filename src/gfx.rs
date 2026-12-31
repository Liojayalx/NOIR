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

const T_FRAME: usize = 1;
pub const T_TICK: usize = 2;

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
        for h in noir_windows() {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() {
                _ = PostMessageW(Some(h), M_LOADED, WPARAM(0), LPARAM(0));
            }
        }
    });
}

/// A tiny, heavily blurred copy of the wallpaper. Stretched back up, it is the frosted glass behind every panel.
fn glass_pixels() -> Result<Pixels> {
    unsafe {
        let mut path = [0u16; 1024];
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, 1024, Some(path.as_mut_ptr() as _), Default::default())?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let dec = wic.CreateDecoderFromFilename(
            PCWSTR(path.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = dec.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let (sw, sh) = (192, (192 * h / w.max(1)).clamp(1, 1024));
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&conv, sw, sh, WICBitmapInterpolationModeFant)?;
        let mut px = vec![0u8; (sw * sh * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), sw * 4, &mut px)?;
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
    anims: HashMap<usize, f32>,
    mouse: (f32, f32),
    hover: usize,
    down: usize,
    down_at: (f32, f32),
    focus: usize,
    alpha: f32,
    hiding: bool,
}

struct Host {
    view: RefCell<Box<dyn View>>,
    st: RefCell<State>,
}

/// One frame of a window. Coordinates are in device-independent pixels.
pub struct Ui<'a> {
    pub g: Rc<Gfx>,
    pub w: f32,
    pub h: f32,
    pub cfg: Config,
    pub maximized: bool,
    st: &'a mut State,
    animating: bool,
    motion: bool,
    /// Monitor rectangle relative to this window, for aligning the glass with the wallpaper.
    monitor: R,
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
        self.draw_text(r, s, &self.g.format(&self.cfg.font, size, weight, align), rgba)
    }

    pub fn icon(&self, r: R, glyph: char, size: f32, rgba: u32) {
        let f = self.g.format("Segoe MDL2 Assets", size, 400, Align::Center);
        self.draw_text(r, glyph.encode_utf8(&mut [0; 4]), &f, rgba)
    }

    fn draw_text(&self, r: R, s: &str, f: &IDWriteTextFormat, rgba: u32) {
        let s: Vec<u16> = s.encode_utf16().collect();
        let b = self.brush(rgba);
        unsafe {
            self.g.rt.DrawText(&s, f, &rect(r), b, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL)
        }
    }

    pub fn measure(&self, s: &str, size: f32, weight: i32) -> f32 {
        let f = self.g.format(&self.cfg.font, size, weight, Align::Left);
        let s: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self.g.dw.CreateTextLayout(&s, &f, 10_000., 100.) {
                _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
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

    /// Makes `r` clickable. Returns how strongly to highlight it, easing from 0 to 1 on hover.
    pub fn hot(&mut self, r: R, id: usize) -> f32 {
        self.st.hits.push((r, id));
        if self.st.focus == id {
            self.stroke(r, a(self.accent(), 1.), 5.);
        }
        let t = if self.st.hover != id { 0. } else if self.st.down == id { 1.6 } else { 1. };
        // Long lists would otherwise keep one entry per item ever hovered.
        if t == 0. && !self.st.anims.contains_key(&id) { 0. } else { self.anim(id, t) }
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
        self.fill((x, 4., bw, h - 8.), a(0xc4384a, hv), 5.);
        self.icon((x, 4., bw, h - 8.), '\u{e8bb}', 10., a(WHITE, 0.9));
        if max {
            x -= bw;
            let g = if self.maximized { '\u{e923}' } else { '\u{e922}' };
            self.icon_button((x, 4., bw, h - 8.), MAX, g, 10., true);
        }
        x -= bw;
        self.icon_button((x, 4., bw, h - 8.), MIN, '\u{e921}', 10., true);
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

/// Schedules a repaint. Repeated calls before the next frame coalesce.
pub fn redraw(h: HWND) {
    unsafe { SetTimer(Some(h), T_FRAME, USER_TIMER_MINIMUM, None) };
}

pub fn scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) as f32 / 96. }
}

pub fn monitor_rect(h: HWND, work: bool) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) };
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
        let mut ui = Ui {
            g: g.clone(),
            w: size.cx as f32 / k,
            h: size.cy as f32 / k,
            cfg: cfg(),
            maximized: IsZoomed(h).as_bool(),
            st: &mut st,
            animating: false,
            motion: motion.as_bool(),
            monitor: (
                (m.left - wr.left) as f32 / k,
                (m.top - wr.top) as f32 / k,
                (m.right - m.left) as f32 / k,
                (m.bottom - m.top) as f32 / k,
            ),
        };
        view.draw(&mut ui);
        let mut animating = ui.animating;
        _ = g.rt.EndDraw(None, None);

        let goal = if st.hiding { 0. } else { 1. };
        st.alpha += (goal - st.alpha) * if motion.as_bool() { 0.4 } else { 1. };
        if (goal - st.alpha).abs() < 0.03 {
            st.alpha = goal;
        } else {
            animating = true;
        }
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
        drop((view, st));
        if hidden {
            _ = ShowWindow(h, SW_HIDE);
        } else if animating {
            redraw(h);
        }
    }
}

pub fn visible(h: HWND) -> bool {
    host(h).is_some_and(|x| !x.st.borrow().hiding) && unsafe { IsWindowVisible(h).as_bool() }
}

pub fn fade_out(h: HWND) {
    if let Some(Ok(mut st)) = host(h).map(|x| x.st.try_borrow_mut()) {
        st.hiding = true;
    }
    redraw(h);
}

pub fn show(h: HWND, activate: bool) {
    if !visible(h) {
        if let Some(Ok(mut st)) = host(h).map(|x| x.st.try_borrow_mut()) {
            (st.hiding, st.alpha, st.focus, st.hover) = (false, 0., 0, 0);
        }
    }
    unsafe { _ = ShowWindow(h, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE }) };
    if activate {
        crate::shell::activate(h);
    }
    redraw(h);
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
        let resizable = view.resizable().is_some();
        let host = Host {
            view: RefCell::new(view),
            st: RefCell::new(State {
                surface: None,
                hits: vec![],
                anims: HashMap::new(),
                mouse: (-1., -1.),
                hover: 0,
                down: 0,
                down_at: (0., 0.),
                focus: 0,
                alpha: 0.,
                hiding: false,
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
                let mut drag = 0;
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    st.mouse = p;
                    let far = (p.0 - st.down_at.0).abs() + (p.1 - st.down_at.1).abs() > 6.;
                    if st.down != 0 && far && w.0 as u32 & MK_LBUTTON_BIT != 0 {
                        drag = std::mem::take(&mut st.down);
                    }
                    if st.hover != id {
                        st.hover = id;
                        redraw(h);
                    }
                }
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                _ = TrackMouseEvent(&mut t);
                if drag != 0 {
                    send(Ev::Drag(drag));
                    // The view may keep handling a press that only wobbled, so releasing still clicks non-list ids.
                    if TABBABLE.contains(&drag) {
                        host.st.borrow_mut().down = drag;
                        host.st.borrow_mut().down_at = (f32::MIN, f32::MIN);
                    }
                }
            }
            WM_MOUSELEAVE => {
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    st.hover = 0;
                }
                redraw(h);
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy();
                let id = hit(client(x, y));
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    (st.down, st.down_at, st.focus) = (id, client(x, y), 0);
                }
                SetCapture(h);
                redraw(h);
            }
            WM_LBUTTONUP => {
                let (x, y) = xy();
                let id = hit(client(x, y));
                _ = ReleaseCapture();
                let down = host.st.try_borrow_mut().map_or(0, |mut st| std::mem::take(&mut st.down));
                match id {
                    _ if id != down => redraw(h),
                    CLOSE => _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)),
                    MIN => _ = ShowWindow(h, SW_MINIMIZE),
                    MAX => _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }),
                    _ => send(Ev::Click(id)),
                }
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
                if let Ok(mut st) = host.st.try_borrow_mut() {
                    let ids: Vec<usize> = st.hits.iter().map(|x| x.1).filter(|i| TABBABLE.contains(i)).collect();
                    if k == VK_TAB && !key(VK_CONTROL) && !ids.is_empty() {
                        let n = ids.len();
                        st.focus = match ids.iter().position(|&i| i == st.focus) {
                            Some(i) if key(VK_SHIFT) => ids[(i + n - 1) % n],
                            Some(i) => ids[(i + 1) % n],
                            None => ids[0],
                        };
                        redraw(h);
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
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => send(Ev::Blur),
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

/// Opens a menu at a screen position. The chosen id comes back to `owner` as `Ev::Menu`.
pub fn popup(owner: HWND, at: POINT, items: Vec<(String, usize)>) {
    let k = scale(owner);
    let (w, h) = ((210. * k) as i32, ((items.len() as f32 * 30. + 10.) * k) as i32);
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
        for (i, (label, _)) in self.items.iter().enumerate() {
            let r = (5., 5. + i as f32 * 30., ui.w - 10., 30.);
            ui.button(r, 100 + i, 5.);
            ui.text((r.0 + 12., r.1, r.2 - 20., r.3), label, 12., 400, a(WHITE, 0.92), Align::Left);
        }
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
