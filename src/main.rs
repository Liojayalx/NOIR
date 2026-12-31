#![windows_subsystem = "windows"]
mod access;
mod apps;
mod config;
mod files;
mod gfx;
mod media;
mod mixer;
mod notes;
mod shell;
mod sys;
mod taskband;
mod tray;
mod views;

use windows::Win32::{
    System::{LibraryLoader::*, Ole::*, Registry::*},
    UI::HiDpi::*,
};
use windows::core::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = OleInitialize(None); // Includes COM; the clipboard and drag and drop need the rest.
    }
    match args.first().map(String::as_str) {
        Some("guard") => shell::guard(&args[1..]),
        Some("restore") => shell::restore(&[]),
        Some("files") => {
            dark_menus();
            files::run(args.get(1).map(Into::into))
        }
        _ => {
            if let Err(e) = shell::run() {
                eprintln!("{e}");
            }
        }
    }
}

/// Lets classic right-click menus follow the dark theme. Undocumented, but every dark Win32 app relies on it.
fn dark_menus() {
    let mut b = [0u8; 32];
    let mut n = b.len() as u32;
    unsafe {
        let r = RegGetValueA(
            HKEY_LOCAL_MACHINE,
            s!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            s!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr() as _),
            Some(&mut n),
        );
        let build: u32 = std::str::from_utf8(&b).ok().and_then(|s| s.trim_end_matches('\0').parse().ok()).unwrap_or(0);
        // Ordinal 135 means something else before version 1903.
        if r.is_err() || build < 18362 {
            return;
        }
        let Ok(ux) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as _)) {
            let set_preferred_app_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set_preferred_app_mode(2); // ForceDark
        }
    }
}
