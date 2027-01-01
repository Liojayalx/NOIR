//! Settings live in HKCU\Software\NOIR, shared by the shell and every NOIR Files window.
use crate::gfx::{M_CONFIG, noir_windows};
use std::sync::{LazyLock, RwLock};
use windows::Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::PostMessageW};
use windows::core::HSTRING;

pub const KEY: &str = r"Software\NOIR";

/// (name, accent, glass tint)
pub static THEMES: LazyLock<Vec<(&str, u32, u32)>> = LazyLock::new(|| {
    let one = |l: &'static str| {
        let mut parts = l.split('\t');
        let name = parts.next()?;
        let mut colour = || u32::from_str_radix(parts.next()?, 16).ok();
        Some((name, colour()?, colour()?))
    };
    include_str!("../themes.txt").lines().filter_map(one).collect()
});
pub const FONTS: [&str; 5] = ["Segoe UI", "Bahnschrift", "Calibri", "Trebuchet MS", "Consolas"];

#[derive(Clone, Default)]
pub struct Config {
    pub font: String,
    pub theme: usize,
    pub blur: bool,
    pub borders: bool,
    pub bar: bool,
    pub dock: bool,
    /// Dark title bars and accent colour for every other app.
    pub theming: bool,
    /// Notifications pop up in NOIR's style.
    pub notes: bool,
    /// What the bar shows of it: what is playing, processor and memory, seconds.
    pub playing: bool,
    pub load: bool,
    pub seconds: bool,
    /// `None` until the user changes the dock; then a `|`-separated list of launch keys.
    pub pins: Option<Vec<String>>,
}

pub type Flag = fn(&mut Config) -> &mut bool;
/// What is on or off, by its name in the registry, and how it starts.
const FLAGS: [(&str, bool, Flag); 9] = [
    ("Blur", true, |c| &mut c.blur),
    ("Borders", true, |c| &mut c.borders),
    ("Bar", true, |c| &mut c.bar),
    ("Dock", true, |c| &mut c.dock),
    ("Theming", true, |c| &mut c.theming),
    ("Notes", true, |c| &mut c.notes),
    ("Playing", true, |c| &mut c.playing),
    ("Load", true, |c| &mut c.load),
    ("Seconds", false, |c| &mut c.seconds),
];

static CFG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(load()));

fn load() -> Config {
    let mut c = Config {
        font: get_str(KEY, "Font").unwrap_or_else(|| FONTS[0].into()),
        theme: (get_dword(KEY, "Theme").unwrap_or(0) as usize).min(THEMES.len() - 1),
        pins: get_str(KEY, "Pins").map(|s| s.split('|').filter(|p| !p.is_empty()).map(String::from).collect()),
        ..Default::default()
    };
    for (name, start, flag) in FLAGS {
        *flag(&mut c) = get_dword(KEY, name).map_or(start, |v| v != 0);
    }
    c
}

pub fn cfg() -> Config {
    CFG.read().unwrap().clone()
}

pub fn reload() {
    *CFG.write().unwrap() = load();
}

pub fn update(f: impl FnOnce(&mut Config)) {
    let mut c = cfg();
    f(&mut c);
    set_str(KEY, "Font", &c.font);
    set_dword(KEY, "Theme", Some(c.theme as u32));
    for (name, _, flag) in FLAGS {
        set_dword(KEY, name, Some(*flag(&mut c) as u32));
    }
    if let Some(p) = &c.pins {
        set_str(KEY, "Pins", &p.join("|"));
    }
    announce();
}

/// Reads the settings again and shows them everywhere.
pub fn announce() {
    reload();
    for h in noir_windows() {
        unsafe { _ = PostMessageW(Some(h), M_CONFIG, WPARAM(0), LPARAM(0)) };
    }
    crate::shell::post(crate::shell::Cmd::Config, 0);
}

pub fn get_bin(key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    unsafe {
        let mut len = 0;
        RegGetValueW(HKEY_CURRENT_USER, &k, &n, kind, None, None, Some(&mut len)).ok().ok()?;
        let mut buf = vec![0u8; len as usize];
        RegGetValueW(HKEY_CURRENT_USER, &k, &n, kind, None, Some(buf.as_mut_ptr() as _), Some(&mut len)).ok().ok()?;
        buf.truncate(len as usize);
        Some(buf)
    }
}

pub fn get_dword(key: &str, name: &str) -> Option<u32> {
    Some(u32::from_le_bytes(get_bin(key, name, RRF_RT_REG_DWORD)?.try_into().ok()?))
}

pub fn get_str(key: &str, name: &str) -> Option<String> {
    let b = get_bin(key, name, RRF_RT_REG_SZ)?;
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&w))
}

fn set(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) {
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    unsafe { _ = RegSetKeyValueW(HKEY_CURRENT_USER, &k, &n, kind.0, Some(data.as_ptr() as _), data.len() as u32) }
}

/// `None` deletes the value.
pub fn set_dword(key: &str, name: &str, v: Option<u32>) {
    match v {
        Some(v) => set(key, name, REG_DWORD, &v.to_le_bytes()),
        None => delete(key, name),
    }
}

pub fn set_str(key: &str, name: &str, v: &str) {
    let w: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    set(key, name, REG_SZ, &w)
}

pub fn delete(key: &str, name: &str) {
    unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn themes_are_complete() {
        let themes = &*super::THEMES;
        assert_eq!(themes.len(), include_str!("../themes.txt").lines().filter(|l| !l.starts_with('#')).count());
        // The first three are what earlier versions saved by number.
        assert_eq!(themes[..3].iter().map(|t| t.0).collect::<Vec<_>>(), ["Dark Angel Noir", "Blood Moon", "Halo"]);
        for (name, accent, tint) in themes {
            let light = |c: u32| [16, 8, 0].map(|s| c >> s & 255).into_iter().max().unwrap();
            assert!(light(*accent) >= 150 && light(*tint) <= 40, "{name}: the accent has to stand out on the glass");
        }
    }

    #[test]
    fn seelen_has_the_same_themes() {
        let (css, options) = (include_str!("../seelen/themes/noir-desktop/shared.css"), include_str!("../seelen/themes/noir-desktop/metadata.yml"));
        for (i, (name, accent, tint)) in super::THEMES.iter().enumerate() {
            let colours = format!("--noir-accent: #{accent:06x};{}--noir-tint: #{tint:06x};", if i == 0 { "\n  " } else { " " });
            let chosen = if i == 0 { "body {".into() } else { format!("style(--noir-theme: \"{name}\") {{ body {{ {colours}") };
            assert!(css.replace("\r\n", "\n").contains(&colours) && css.contains(&chosen), "{name} has other colours there");
            assert!(options.lines().any(|l| l.trim() == format!("- {name}")), "{name} cannot be chosen there");
        }
    }
}
