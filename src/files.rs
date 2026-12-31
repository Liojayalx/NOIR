//! NOIR Files: the file manager that replaces Explorer windows. Runs as its own process, so a slow disk or network
//! folder can never freeze the bar or dock.
use crate::{
    apps::{self, take_string},
    gfx::*,
    shell::{gfx_loop, poke},
    sys::stamp,
    views::dock::folder,
};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    ffi::CString,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Com::*, Ole::*},
    UI::{Input::KeyboardAndMouse::*, Shell::Common::ITEMIDLIST, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

const TABS: f32 = 36.;
const NAV: f32 = 40.;
const TOOLS: f32 = 36.;
const TOP: f32 = TABS + NAV + TOOLS;
const STATUS: f32 = 26.;
const SIDE: f32 = 156.;
const DETAILS: f32 = 210.;
const ROW: f32 = 28.;
const HEAD: f32 = 28.;
const TILE: (f32, f32) = (186., 50.);

const TAB: usize = 1000;
const TAB_CLOSE: usize = 1200;
const TAB_NEW: usize = 1400;
const BACK: usize = 1401;
const FORWARD: usize = 1402;
const UP: usize = 1403;
const REFRESH: usize = 1404;
const PATH: usize = 1405;
const SEARCH: usize = 1406;
const NEW: usize = 1407;
const CUT: usize = 1408;
const COPY: usize = 1409;
const PASTE: usize = 1410;
const RENAME: usize = 1411;
const DELETE: usize = 1412;
const SORT: usize = 1413;
const VIEW: usize = 1414;
const MORE: usize = 1415;
const INFO: usize = 1416;
const CRUMB: usize = 1500;
const PLACE: usize = 1600;
const COLUMN: usize = 1700;
const BODY: usize = 9_999_999;
const ITEM: usize = 10_000;

/// (name, shell folder, icon colours, glyph, sidebar glyph)
const PLACES: [(&str, GUID, u32, u32, char); 6] = [
    ("Desktop", FOLDERID_Desktop, 0x3fd0f0, 0x1579c4, ' '),
    ("Documents", FOLDERID_Documents, 0xb4c6da, 0x64809c, '\u{e8a5}'),
    ("Downloads", FOLDERID_Downloads, 0x35c79a, 0x0d7d5c, '\u{e896}'),
    ("Pictures", FOLDERID_Pictures, 0x4fa6f7, 0x1b5dc0, '\u{eb9f}'),
    ("Music", FOLDERID_Music, 0xf5925a, 0xc64a72, '\u{ec4f}'),
    ("Videos", FOLDERID_Videos, 0xa678ee, 0x6a35bd, '\u{e714}'),
];
/// Pokes from this window's workers.
const LOADED: usize = 1;
const CHANGED: usize = 2;
const COLUMNS: [&str; 4] = ["Name", "Modified", "Type", "Size"];

struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
    modified: u64,
}

impl Entry {
    fn kind(&self) -> String {
        match self.path.extension() {
            _ if self.dir => "Folder".into(),
            Some(e) => format!("{} file", e.to_string_lossy().to_uppercase()),
            None => "File".into(),
        }
    }
}

struct Drive {
    root: String,
    label: String,
    free: u64,
    total: u64,
}

/// What a worker read from a location.
struct Loaded {
    entries: std::io::Result<Vec<Entry>>,
    changed: Option<SystemTime>,
    drives: Option<Vec<Drive>>,
}

/// `None` is Home: the user's folders and the drives.
type Location = Option<PathBuf>;

#[derive(Default)]
struct Tab {
    at: Location,
    back: Vec<Location>,
    forward: Vec<Location>,
    entries: Vec<Entry>,
    error: Option<String>,
    /// Indices into `entries`.
    sel: BTreeSet<usize>,
    /// Where a Shift selection starts, and the item arrow keys move from.
    anchor: usize,
    cursor: usize,
    scroll: f32,
    changed: Option<SystemTime>,
}

enum Focus {
    List,
    Search,
    Path(Edit),
    Rename(usize, Edit),
}

struct Files {
    tabs: Vec<Tab>,
    cur: usize,
    drives: Vec<Drive>,
    places: Vec<PathBuf>,
    search: Edit,
    focus: Focus,
    sort: (usize, bool),
    tiles: bool,
    info: bool,
    /// How many items fit across and down, from the last frame, for arrow keys and scrolling.
    fit: (usize, f32),
    window: isize,
    /// The folder is still being read.
    loading: Option<Receiver<Loaded>>,
    /// A worker is looking whether the folder has changed.
    checking: Arc<AtomicBool>,
    /// Files can be dropped into the open folder.
    droppable: bool,
}

pub fn run(start: Option<PathBuf>) {
    let places = PLACES.iter().map(|p| known_folder(&p.1)).collect();
    let f = Files {
        tabs: vec![Tab { at: start, ..Default::default() }],
        cur: 0,
        drives: vec![],
        places,
        search: Edit::default(),
        focus: Focus::List,
        sort: (0, false),
        tiles: false,
        info: false,
        fit: (1, 100.),
        window: 0,
        loading: None,
        checking: Default::default(),
        droppable: false,
    };
    let h = window("NOIR Files", false, (0, 0, 100, 100), Box::new(f));
    let (k, m) = (scale(h), monitor_rect(h, true));
    let (w, hh) = ((900. * k) as i32, (560. * k) as i32);
    let (x, y) = ((m.left + m.right - w) / 2, (m.top + m.bottom - hh) / 2);
    // A small offset per open window, so a second one does not cover the first exactly.
    let shift = (noir_windows().len() as i32 % 6) * (18. * k) as i32;
    place(h, x + shift, y + shift, w, hh);
    show(h, true);
    unsafe {
        SetTimer(Some(h), T_TICK, 1000, None);
        _ = PostMessageW(Some(h), M_POKE, WPARAM(0), LPARAM(0));
    }
    gfx_loop();
    unsafe { _ = OleFlushClipboard() }; // Copied files must stay pasteable after this window is gone.
}

fn known_folder(id: &GUID) -> PathBuf {
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(take_string).unwrap_or_default().into() }
}

/// Runs `f` on a worker and waits for it at most `ms`, so a slow disk or network never stops the window.
/// `then` runs on the worker once the answer can be received.
fn within<T: Send + 'static>(
    ms: u64,
    f: impl FnOnce() -> T + Send + 'static,
    then: impl FnOnce() + Send + 'static,
) -> std::result::Result<T, Receiver<T>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        _ = tx.send(f());
        then();
    });
    rx.recv_timeout(Duration::from_millis(ms)).map_err(|_| rx)
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

fn read(at: &Location) -> Loaded {
    match at {
        // The time first, so that a change while reading is noticed.
        Some(p) => Loaded { changed: modified(p), entries: read_folder(p), drives: None },
        None => Loaded { changed: None, entries: Ok(vec![]), drives: Some(read_drives()) },
    }
}

fn read_folder(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut v = vec![];
    for e in std::fs::read_dir(path)?.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0 {
            continue;
        }
        v.push(Entry {
            name: e.file_name().to_string_lossy().into_owned(),
            path: e.path(),
            dir: m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
            size: m.file_size(),
            modified: m.last_write_time(),
        });
    }
    Ok(v)
}

fn sort_entries(v: &mut [Entry], (column, descending): (usize, bool)) {
    let by_name = |a: &Entry, b: &Entry| {
        let (x, y) = (HSTRING::from(&a.name), HSTRING::from(&b.name));
        unsafe { StrCmpLogicalW(&x, &y) }.cmp(&0) // "file 2" before "file 10".
    };
    v.sort_by(|a, b| {
        let o = match column {
            1 => a.modified.cmp(&b.modified),
            2 => a.kind().cmp(&b.kind()),
            3 => a.size.cmp(&b.size),
            _ => std::cmp::Ordering::Equal,
        }
        .then_with(|| by_name(a, b));
        b.dir.cmp(&a.dir).then(if descending { o.reverse() } else { o })
    });
}

fn read_drives() -> Vec<Drive> {
    let mut b = [0u16; 512];
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut b)) } as usize;
    let roots = b[..n.min(512)].split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy);
    // All at once: a network drive that is gone must not hold up the others.
    let asked: Vec<_> = roots.map(|r| (r.clone(), within(0, move || read_drive(r), || ()))).collect();
    let end = Instant::now() + Duration::from_secs(2);
    asked
        .into_iter()
        .filter_map(|(root, answer)| {
            answer
                .or_else(|rx| rx.recv_timeout(end.saturating_duration_since(Instant::now())))
                .unwrap_or_else(|_| Some(Drive { label: format!("No answer ({})", &root[..2]), root, free: 0, total: 0 }))
        })
        .collect()
}

fn read_drive(root: String) -> Option<Drive> {
    let r = HSTRING::from(&root);
    let (mut free, mut total, mut name) = (0, 0, [0u16; 64]);
    unsafe {
        GetDiskFreeSpaceExW(&r, Some(&mut free), Some(&mut total), None).ok()?; // Fails on an empty reader.
        _ = GetVolumeInformationW(&r, Some(&mut name), None, None, None, None);
    }
    let name = String::from_utf16_lossy(&name).trim_end_matches('\0').to_string();
    let name = if name.is_empty() { "Local Disk".into() } else { name };
    Some(Drive { label: format!("{name} ({})", root.trim_end_matches('\\')), root, free, total })
}

fn human(n: u64) -> String {
    let (mut v, mut u) = (n as f64, 0);
    while v >= 1024. && u < 5 {
        v /= 1024.;
        u += 1;
    }
    let unit = ["B", "KB", "MB", "GB", "TB", "PB"][u];
    if u == 0 || v >= 100. { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") }
}

fn label(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// The breadcrumb trail, outermost first.
fn crumbs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = p.ancestors().filter(|a| !a.as_os_str().is_empty()).map(Into::into).collect();
    v.reverse();
    v
}

impl Files {
    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.cur]
    }

    /// Re-reads the current location. A quick one is there when this returns, a slow one arrives with `LOADED`.
    fn load(&mut self) {
        let (at, h) = (self.tab().at.clone(), self.window);
        match within(150, move || read(&at), move || poke(apps::hwnd(h), LOADED)) {
            Ok(l) => {
                self.loading = None;
                self.loaded(l);
            }
            Err(rx) => self.loading = Some(rx),
        }
    }

    /// Shows what was read, keeping the selection by name.
    fn loaded(&mut self, l: Loaded) {
        let sort = self.sort;
        if let Some(d) = l.drives {
            self.drives = d;
        }
        let t = self.tab();
        let kept: Vec<String> = t.sel.iter().filter_map(|&i| t.entries.get(i)).map(|e| e.name.clone()).collect();
        (t.entries, t.error) = match l.entries {
            Err(e) => (vec![], Some(e.to_string())),
            Ok(v) => (v, None),
        };
        sort_entries(&mut t.entries, sort);
        t.sel = (0..t.entries.len()).filter(|&i| kept.contains(&t.entries[i].name)).collect();
        t.changed = l.changed;
        if self.tab().error.is_none() && !self.droppable {
            self.accept_drops(apps::hwnd(self.window));
        }
    }

    fn arrive(&mut self, h: HWND) {
        self.focus = Focus::List;
        self.search = Edit::default();
        let t = self.tab();
        t.sel.clear();
        t.entries.clear(); // They belong to the place that was open before.
        t.error = None;
        (t.scroll, t.cursor, t.anchor) = (0., 0, 0);
        self.window = h.0 as isize;
        self.droppable = false;
        unsafe { _ = RevokeDragDrop(h) };
        self.load();
        let name = self.tabs[self.cur].at.as_deref().map_or("NOIR Files".into(), label);
        unsafe { _ = SetWindowTextW(h, &HSTRING::from(name)) };
    }

    fn go(&mut self, h: HWND, to: Location) {
        let t = self.tab();
        if t.at != to {
            let from = std::mem::replace(&mut t.at, to);
            t.back.push(from);
            t.forward.clear();
        }
        self.arrive(h);
    }

    fn history(&mut self, h: HWND, back: bool) {
        let t = self.tab();
        let (from, to) = if back { (&mut t.back, &mut t.forward) } else { (&mut t.forward, &mut t.back) };
        if let Some(p) = from.pop() {
            to.push(std::mem::replace(&mut t.at, p));
            self.arrive(h);
        }
    }

    fn up(&mut self, h: HWND) {
        if let Some(p) = self.tab().at.clone() {
            self.go(h, p.parent().map(Into::into));
        }
    }

    fn new_tab(&mut self, h: HWND, at: Location) {
        self.tabs.push(Tab { at, ..Default::default() });
        self.cur = self.tabs.len() - 1;
        self.arrive(h);
    }

    fn close_tab(&mut self, h: HWND, i: usize) {
        if self.tabs.len() == 1 {
            return self.close(h);
        }
        self.tabs.remove(i);
        if self.cur > i || self.cur == self.tabs.len() {
            self.cur -= 1;
        }
        self.arrive(h);
    }

    /// Windows' own drop handler for the open folder: copy, move and conflict handling all come with it.
    fn accept_drops(&mut self, h: HWND) {
        unsafe {
            _ = RevokeDragDrop(h);
            if let Some(p) = self.tab().at.clone() {
                let target = shell_item(&p).and_then(|i| i.BindToHandler::<_, IDropTarget>(None, &BHID_SFUIObject));
                if let Ok(t) = target {
                    self.droppable = RegisterDragDrop(h, &t).is_ok();
                }
            }
        }
    }

    /// Entries passing the search box, in order.
    fn shown(&self) -> Vec<usize> {
        let q = self.search.s.trim().to_lowercase();
        let e = &self.tabs[self.cur].entries;
        (0..e.len()).filter(|&i| q.is_empty() || e[i].name.to_lowercase().contains(&q)).collect()
    }

    /// Selected paths that are also visible, so an action never touches something filtered out of view.
    fn selected(&self) -> Vec<PathBuf> {
        let t = &self.tabs[self.cur];
        self.shown().into_iter().filter(|i| t.sel.contains(i)).map(|i| t.entries[i].path.clone()).collect()
    }

    fn open(&mut self, h: HWND, i: usize) {
        if self.tab().at.is_none() {
            let p = match i.checked_sub(PLACES.len()) {
                None => self.places[i].clone(),
                Some(d) => match self.drives.get(d) {
                    Some(d) => PathBuf::from(&d.root),
                    None => return,
                },
            };
            return self.go(h, Some(p));
        }
        let Some(e) = self.tab().entries.get(i) else { return };
        if e.dir {
            let p = e.path.clone();
            self.go(h, Some(p));
        } else {
            apps::launch(&e.path.to_string_lossy());
        }
    }

    fn select(&mut self, i: usize) {
        if self.tab().at.is_none() {
            return;
        }
        let shown = self.shown();
        let t = self.tab();
        if key(VK_SHIFT) {
            let at = |x| shown.iter().position(|&s| s == x).unwrap_or(0);
            let (p, q) = (at(t.anchor), at(i));
            t.sel = shown[p.min(q)..=p.max(q)].iter().copied().collect();
        } else {
            if !key(VK_CONTROL) {
                t.sel.clear();
            }
            if !t.sel.remove(&i) {
                t.sel.insert(i);
            }
            t.anchor = i;
        }
        t.cursor = i;
    }

    fn arrow(&mut self, k: VIRTUAL_KEY) {
        let shown = self.shown();
        if shown.is_empty() {
            return;
        }
        let cols = self.fit.0;
        let t = self.tab();
        let last = shown.len() - 1;
        let to = match shown.iter().position(|&s| s == t.cursor) {
            _ if t.sel.is_empty() => 0,
            None => 0,
            Some(p) => match k {
                VK_UP => p.saturating_sub(cols),
                VK_DOWN => (p + cols).min(last),
                VK_LEFT => p.saturating_sub(1),
                VK_RIGHT => (p + 1).min(last),
                VK_HOME => 0,
                _ => last,
            },
        };
        if key(VK_CONTROL) {
            t.sel.clear(); // Ctrl only toggles with the mouse.
        }
        if !key(VK_SHIFT) {
            t.sel = [shown[to]].into();
            (t.anchor, t.cursor) = (shown[to], shown[to]);
        } else {
            self.select(shown[to]);
        }
        let row_h = if self.tiles { TILE.1 } else { ROW };
        let y = (to / cols) as f32 * row_h;
        let fit = self.fit.1;
        let t = self.tab();
        t.scroll = t.scroll.clamp((y + row_h - fit).max(0.), y);
    }

    fn act(&mut self, h: HWND, verb: &str) {
        if self.loading.is_some() {
            return; // Windows would wait for the folder on this thread.
        }
        let paths = if verb == "paste" { self.tab().at.iter().cloned().collect() } else { self.selected() };
        if !paths.is_empty() && context_menu(&paths).and_then(|m| invoke(h, &m, verb)).is_ok() && verb != "copy" {
            self.load();
        }
    }

    fn start_rename(&mut self) {
        let t = &self.tabs[self.cur];
        if let Some(&i) = t.sel.first().filter(|_| t.sel.len() == 1) {
            let e = &t.entries[i];
            let stem = if e.dir { e.name.len() } else { e.name.rfind('.').filter(|&d| d > 0).unwrap_or(e.name.len()) };
            self.focus = Focus::Rename(i, Edit::new(&e.name, stem));
        }
    }

    fn finish_rename(&mut self, h: HWND) {
        let Focus::Rename(i, edit) = std::mem::replace(&mut self.focus, Focus::List) else { return };
        let Some(e) = self.tab().entries.get(i) else { return };
        let name = edit.s.trim().to_string();
        if name.is_empty() || name == e.name {
            return;
        }
        // Through the shell rather than std::fs::rename, which would silently replace an existing file.
        let done = rename(h, &e.path, &name);
        self.load();
        if done.is_ok() {
            let t = self.tab();
            t.sel = (0..t.entries.len()).filter(|&i| t.entries[i].name == name).collect();
        }
    }

    fn new_folder(&mut self) {
        let Some(at) = self.tab().at.clone() else { return };
        for n in 1..1000 {
            let name = if n == 1 { "New folder".to_string() } else { format!("New folder ({n})") };
            match std::fs::create_dir(at.join(&name)) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return self.tab().error = Some(e.to_string()),
                Ok(()) => {
                    self.search = Edit::default();
                    self.load();
                    let t = self.tab();
                    t.sel = (0..t.entries.len()).filter(|&i| t.entries[i].name == name).collect();
                    return self.start_rename();
                }
            }
        }
    }

    fn drag(&mut self, h: HWND, i: usize) {
        if self.tab().at.is_none() {
            return;
        }
        if !self.tab().sel.contains(&i) {
            self.tab().sel = [i].into();
        }
        unsafe {
            // Dropping files back onto their own folder is always an accident.
            _ = RevokeDragDrop(h);
            if let Ok(data) = item_array(&self.selected()).and_then(|a| a.BindToHandler(None, &BHID_DataObject)) {
                let data: IDataObject = data;
                _ = SHDoDragDrop(Some(h), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
            }
        }
        self.accept_drops(h);
        self.load();
    }

    /// The full Windows context menu, including entries added by other apps.
    fn right_click(&mut self, h: HWND) {
        if self.loading.is_some() {
            return;
        }
        let mut paths = self.selected();
        let background = paths.is_empty();
        if background {
            paths.extend(self.tab().at.clone());
        }
        if paths.is_empty() {
            return;
        }
        match show_context_menu(h, &paths).as_deref() {
            Some("rename") if !background => self.start_rename(),
            Some("open") if !background && paths.len() == 1 && paths[0].is_dir() => {
                self.go(h, Some(paths[0].clone()))
            }
            Some(_) => self.load(),
            None => {}
        }
    }

    fn commit_path(&mut self, h: HWND) {
        let Focus::Path(e) = std::mem::replace(&mut self.focus, Focus::List) else { return };
        let p = PathBuf::from(e.s.trim().trim_matches('"'));
        let q = p.clone();
        match within(500, move || (p.is_dir(), p.is_file()), || ()) {
            Ok((false, true)) => apps::launch(&q.to_string_lossy()),
            Ok((false, false)) => self.focus = Focus::Path(e),
            _ => self.go(h, Some(q)), // A slow one is most likely a network folder.
        }
    }
}

// ---- Windows shell plumbing ----------------------------------------------------------------------------------------

fn shell_item(p: &Path) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(p), None) }
}

fn item_array(paths: &[PathBuf]) -> Result<IShellItemArray> {
    unsafe {
        let ids: Vec<*const ITEMIDLIST> =
            paths.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p.as_path())) as *const _).collect();
        let r = if ids.iter().any(|p| p.is_null()) {
            Err(E_FAIL.into())
        } else {
            SHCreateShellItemArrayFromIDLists(&ids)
        };
        ids.into_iter().for_each(|p| ILFree(Some(p)));
        r
    }
}

fn context_menu(paths: &[PathBuf]) -> Result<IContextMenu> {
    unsafe { item_array(paths)?.BindToHandler(None, &BHID_SFUIObject) }
}

/// Runs a standard verb such as "copy", "paste" or "delete" (to the Recycle Bin).
fn invoke(h: HWND, m: &IContextMenu, verb: &str) -> Result<()> {
    let verb = CString::new(verb).unwrap();
    unsafe {
        let menu = CreatePopupMenu()?;
        let r = m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
            m.InvokeCommand(&CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: h,
                lpVerb: PCSTR(verb.as_ptr() as _),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            })
        });
        _ = DestroyMenu(menu);
        r
    }
}

fn rename(h: HWND, path: &Path, name: &str) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(h)?;
        op.SetOperationFlags(FOF_ALLOWUNDO)?;
        op.RenameItem(&shell_item(path)?, &HSTRING::from(name), None)?;
        op.PerformOperations()
    }
}

thread_local! { static OPEN_MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) }; }

/// Submenus such as "Open with" and "Send to" are filled in through these messages.
pub fn menu_message(msg: u32, w: WPARAM, l: LPARAM) -> bool {
    matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM)
        && OPEN_MENU.with_borrow(Clone::clone).is_some_and(|m| unsafe { m.HandleMenuMsg(msg, w, l).is_ok() })
}

/// Shows the menu and runs the choice. Returns its verb ("" if it has none), or `None` if nothing was chosen.
/// "rename", and "open" on a folder, are left to the caller.
fn show_context_menu(h: HWND, paths: &[PathBuf]) -> Option<String> {
    unsafe {
        let m = context_menu(paths).ok()?;
        let menu = CreatePopupMenu().ok()?;
        _ = m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL | CMF_CANRENAME);
        OPEN_MENU.set(m.cast().ok());
        std::thread::spawn(crate::apps::refresh_env); // Done long before something is chosen.
        let p = cursor();
        let id = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, h, None).0 as usize;
        OPEN_MENU.set(None);
        let mut chosen = None;
        if id > 0 {
            let mut b = [0u16; 128];
            _ = m.GetCommandString(id - 1, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32);
            let verb = PCWSTR(b.as_ptr()).to_string().unwrap_or_default().to_lowercase();
            if verb != "rename" && !(verb == "open" && paths.len() == 1 && paths[0].is_dir()) {
                _ = m.InvokeCommand(&CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    hwnd: h,
                    lpVerb: PCSTR((id - 1) as _),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                });
            }
            chosen = Some(verb);
        }
        _ = DestroyMenu(menu);
        chosen
    }
}

// ---- Drawing -------------------------------------------------------------------------------------------------------

/// A folder or file icon, loading at most `budget` new ones per frame.
fn entry_icon(ui: &mut Ui, r: R, e: &Entry, budget: &mut u32) {
    if e.dir {
        return folder(ui, r, 0xc9c6f4, 0x7f7bc8, ' ');
    }
    let known = apps::has_icon(&ui.g, &apps::file_icon_id(&e.path));
    if !known && *budget == 0 {
        return ui.again();
    }
    if !known {
        *budget -= 1;
    }
    match apps::file_icon(&ui.g, &e.path) {
        Some(b) => ui.image(r, &b, 1.),
        None => ui.icon(r, '\u{e8a5}', r.2 * 0.8, a(WHITE, 0.7)),
    }
}

impl Files {
    fn draw_tabs(&mut self, ui: &mut Ui) {
        ui.drag_area((0., 0., ui.w, TABS));
        let tw = ((ui.w - 180.) / self.tabs.len() as f32).clamp(60., 170.);
        for (i, t) in self.tabs.iter().enumerate() {
            let r = (6. + i as f32 * tw, 5., tw - 4., TABS - 5.);
            let hv = ui.hot(r, TAB + i);
            let on = i == self.cur;
            ui.fill(r, a(WHITE, if on { 0.09 } else { 0.05 * hv }), 6.);
            folder(ui, (r.0 + 9., r.1 + 8., 15., 15.), 0xc9c6f4, 0x7f7bc8, ' ');
            let name = t.at.as_deref().map_or("Home".into(), label);
            let weight = if on { 600 } else { 400 };
            ui.text((r.0 + 30., r.1, tw - 60., r.3), &name, 11.5, weight, a(WHITE, 0.92), Align::Left);
            ui.icon_button((r.0 + r.2 - 24., r.1 + 6., 19., 19.), TAB_CLOSE + i, '\u{e8bb}', 8., true);
        }
        let x = 6. + self.tabs.len() as f32 * tw;
        ui.icon_button((x, 8., 26., 24.), TAB_NEW, '\u{e710}', 11., true);
        ui.caption_buttons(TABS, true);
    }

    fn draw_nav(&mut self, ui: &mut Ui) {
        let y = TABS + 5.;
        ui.fill((0., TABS, ui.w, NAV), a(WHITE, 0.035), 0.);
        let t = &self.tabs[self.cur];
        let buttons = [
            (BACK, '\u{e72b}', !t.back.is_empty()),
            (FORWARD, '\u{e72a}', !t.forward.is_empty()),
            (UP, '\u{e74a}', t.at.is_some()),
            (REFRESH, '\u{e72c}', true),
        ];
        for (i, (id, g, on)) in buttons.into_iter().enumerate() {
            ui.icon_button((8. + i as f32 * 32., y, 30., 30.), id, g, 12., on);
        }
        let sw = (ui.w * 0.26).clamp(120., 230.);
        let bar = (142., y, ui.w - 142. - sw - 16., 30.);
        ui.hot(bar, PATH);
        ui.fill(bar, a(WHITE, 0.06), 6.);
        if let Focus::Path(e) = &self.focus {
            ui.stroke(bar, a(ui.accent(), 0.8), 6.);
            e.draw(ui, (bar.0 + 12., y, bar.2 - 24., 30.), 12., true, "Type a folder path");
        } else {
            ui.icon((bar.0 + 8., y, 18., 30.), '\u{e977}', 13., a(WHITE, 0.8));
            let mut names = vec!["This PC".to_string()];
            names.extend(t.at.as_deref().map(crumbs).unwrap_or_default().iter().map(|p| label(p)));
            let widths: Vec<f32> = names.iter().map(|n| (ui.measure(n, 12., 400) + 14.).min(180.)).collect();
            // Drop the outermost folders when the path is too long to fit.
            let mut first = 0;
            while first + 1 < names.len() && widths[first..].iter().map(|w| w + 14.).sum::<f32>() > bar.2 - 34. {
                first += 1;
            }
            let mut x = bar.0 + 30.;
            for i in first..names.len() {
                ui.icon((x, y, 12., 30.), '\u{e76c}', 8., a(WHITE, 0.55));
                x += 13.;
                let r = (x, y + 4., widths[i], 22.);
                ui.button(r, CRUMB + i, 4.);
                ui.text((x + 7., y, widths[i] - 10., 30.), &names[i], 12., 400, a(WHITE, 0.92), Align::Left);
                x += widths[i] + 1.;
            }
        }
        let s = (ui.w - sw - 8., y, sw, 30.);
        ui.hot(s, SEARCH);
        ui.fill(s, a(WHITE, 0.06), 6.);
        let focused = matches!(self.focus, Focus::Search);
        if focused {
            ui.stroke(s, a(ui.accent(), 0.8), 6.);
        }
        let hint = format!("Search {}", self.tabs[self.cur].at.as_deref().map_or("Home".into(), label));
        self.search.draw(ui, (s.0 + 11., y, sw - 42., 30.), 12., focused, &hint);
        ui.icon((s.0 + sw - 28., y, 20., 30.), '\u{e721}', 12., a(WHITE, 0.7));
    }

    fn draw_tools(&mut self, ui: &mut Ui) {
        let y = TABS + NAV;
        ui.fill((0., y + TOOLS - 1., ui.w, 1.), a(WHITE, 0.08), 0.);
        let in_folder = self.tabs[self.cur].at.is_some();
        let n = self.selected().len();
        let mut x = 10.;
        let mut labelled = |ui: &mut Ui, id: usize, g: char, name: &str, more: bool, on: bool| {
            let w = ui.measure(name, 11.5, 400) + if more { 50. } else { 38. };
            if on {
                ui.button((x, y + 4., w, TOOLS - 9.), id, 5.);
            }
            let c = a(WHITE, if on { 0.9 } else { 0.28 });
            ui.icon((x + 7., y, 16., TOOLS - 1.), g, 12., c);
            ui.text((x + 29., y, w, TOOLS - 1.), name, 11.5, 400, c, Align::Left);
            if more {
                ui.icon((x + w - 17., y, 10., TOOLS - 1.), '\u{e70d}', 7., c);
            }
            x += w + 4.;
            if id == NEW {
                ui.fill((x + 2., y + 9., 1., TOOLS - 19.), a(WHITE, 0.12), 0.);
                x += 8.;
                for (id, g, on) in [
                    (CUT, '\u{e8c6}', n > 0),
                    (COPY, '\u{e8c8}', n > 0),
                    (PASTE, '\u{e77f}', in_folder),
                    (RENAME, '\u{e8ac}', n == 1),
                    (DELETE, '\u{e74d}', n > 0),
                ] {
                    ui.icon_button((x, y + 4., 30., TOOLS - 9.), id, g, 13., on);
                    x += 32.;
                }
                ui.fill((x + 3., y + 9., 1., TOOLS - 19.), a(WHITE, 0.12), 0.);
                x += 10.;
            }
        };
        labelled(ui, NEW, '\u{e710}', "New folder", false, in_folder);
        labelled(ui, SORT, '\u{e8cb}', "Sort", true, in_folder);
        labelled(ui, VIEW, if self.tiles { '\u{e8a9}' } else { '\u{e8fd}' }, "View", false, in_folder);
        ui.icon_button((x, y + 4., 30., TOOLS - 9.), MORE, '\u{e712}', 13., in_folder);
        let r = (ui.w - 88., y + 4., 80., TOOLS - 9.);
        if self.info {
            ui.fill(r, a(WHITE, 0.07), 5.);
        }
        ui.button(r, INFO, 5.);
        ui.icon((r.0 + 7., y, 16., TOOLS - 1.), '\u{e90d}', 12., a(ui.accent(), 1.));
        ui.text((r.0 + 29., y, 60., TOOLS - 1.), "Details", 11.5, 400, a(WHITE, 0.9), Align::Left);
    }

    /// Sidebar destinations, in order: Home, the user's folders, then the drives.
    fn place_at(&self, i: usize) -> Option<Location> {
        match i.checked_sub(1) {
            None => Some(None),
            Some(p) if p < PLACES.len() => Some(Some(self.places[p].clone())),
            Some(d) => self.drives.get(d - PLACES.len()).map(|d| Some(PathBuf::from(&d.root))),
        }
    }

    fn draw_side(&mut self, ui: &mut Ui) {
        let bottom = ui.h - STATUS;
        ui.fill((0., TOP, SIDE, bottom - TOP), a(0, 0.16), 0.);
        ui.fill((SIDE, TOP, 1., bottom - TOP), a(WHITE, 0.07), 0.);
        ui.clip((0., TOP, SIDE, bottom - TOP));
        let mut y = TOP + 7.;
        for i in 0..1 + PLACES.len() + self.drives.len() {
            if i == 1 || i == 1 + PLACES.len() {
                ui.fill((14., y + 6., SIDE - 28., 1.), a(WHITE, 0.09), 0.);
                y += 13.;
            }
            let r = (6., y, SIDE - 12., 26.);
            ui.button(r, PLACE + i, 5.);
            if self.place_at(i) == Some(self.tabs[self.cur].at.clone()) {
                ui.fill(r, a(WHITE, 0.09), 5.);
                ui.fill((6., y + 7., 2.5, 12.), a(ui.accent(), 1.), 1.25);
            }
            let icon = (18., y + 5., 16., 16.);
            let name = match i.checked_sub(1) {
                None => {
                    ui.icon(icon, '\u{e80f}', 13., a(0xf0a070, 1.));
                    "Home"
                }
                Some(p) if p < PLACES.len() => {
                    folder(ui, icon, PLACES[p].2, PLACES[p].3, ' ');
                    PLACES[p].0
                }
                Some(d) => {
                    ui.icon(icon, '\u{eda2}', 14., a(WHITE, 0.75));
                    &self.drives[d - PLACES.len()].label
                }
            };
            ui.text((42., y, SIDE - 54., 26.), name, 11.5, 400, a(WHITE, 0.9), Align::Left);
            y += 27.;
        }
        ui.unclip();
    }

    fn draw_home(&mut self, ui: &mut Ui, (x, y, w, _): R) {
        let cols = (w / TILE.0).floor().max(1.) as usize;
        self.fit = (cols, 1.);
        let head = |ui: &Ui, y: f32, s: &str| {
            ui.icon((x + 4., y, 12., 24.), '\u{e70d}', 8., a(WHITE, 0.7));
            ui.text((x + 22., y, 200., 24.), s, 12.5, 400, a(WHITE, 0.95), Align::Left);
        };
        let cell = |i: usize, y: f32, h: f32| {
            (x + 6. + (i % cols) as f32 * TILE.0, y + (i / cols) as f32 * h, TILE.0 - 4., h - 2.)
        };
        head(ui, y, "Folders");
        for (i, p) in PLACES.iter().enumerate() {
            let r = cell(i, y + 26., TILE.1);
            ui.button(r, ITEM + i, 7.);
            folder(ui, (r.0 + 10., r.1 + 8., 32., 32.), p.2, p.3, p.4);
            ui.text((r.0 + 52., r.1, r.2 - 56., r.3), p.0, 12.5, 400, a(WHITE, 0.95), Align::Left);
        }
        let y = y + 26. + PLACES.len().div_ceil(cols) as f32 * TILE.1 + 10.;
        head(ui, y, "Drives");
        for (i, d) in self.drives.iter().enumerate() {
            let r = cell(i, y + 26., 58.);
            ui.button(r, ITEM + PLACES.len() + i, 7.);
            ui.icon((r.0 + 10., r.1 + 10., 32., 34.), '\u{eda2}', 28., a(0xd8d8d8, 1.));
            let bw = r.2 - 62.;
            ui.text((r.0 + 52., r.1 + 5., bw, 17.), &d.label, 12., 400, a(WHITE, 0.95), Align::Left);
            let used = if d.total == 0 { 0. } else { 1. - d.free as f32 / d.total as f32 };
            ui.fill((r.0 + 52., r.1 + 25., bw, 7.), a(WHITE, 0.14), 2.);
            // A nearly full drive is the one thing here that should stand out.
            let c = if used > 0.9 { 0xe5646e } else { ui.accent() };
            ui.fill((r.0 + 52., r.1 + 25., bw * used, 7.), a(c, 1.), 2.);
            let s = if d.total == 0 { String::new() } else { format!("{} free of {}", human(d.free), human(d.total)) };
            ui.text((r.0 + 52., r.1 + 36., bw + 8., 14.), &s, 9.5, 400, a(WHITE, 0.65), Align::Left);
        }
    }

    fn draw_folder(&mut self, ui: &mut Ui, (x, y, w, h): R) {
        let shown = self.shown();
        if let Some(e) = self.tabs[self.cur].error.clone().or_else(|| {
            shown.is_empty().then(|| {
                match () {
                    _ if self.loading.is_some() => "Loading...",
                    _ if self.search.s.is_empty() => "This folder is empty",
                    _ => "Nothing here matches",
                }
                .into()
            })
        }) {
            return ui.text((x + 20., y, w - 40., h * 0.8), &e, 12.5, 400, a(WHITE, 0.55), Align::Center);
        }
        // Column positions as (x, width) for the list view.
        let wide = w - 16.;
        let cols = [(8., wide * 0.46), (wide * 0.48, wide * 0.21), (wide * 0.7, wide * 0.15), (wide * 0.86, wide * 0.13)];
        let mut top = y;
        if !self.tiles {
            for (i, (cx, cw)) in cols.into_iter().enumerate() {
                let r = (x + cx, y, cw, HEAD - 4.);
                ui.button(r, COLUMN + i, 4.);
                ui.text((r.0 + 8., y, cw - 10., HEAD - 4.), COLUMNS[i], 11., 400, a(WHITE, 0.6), Align::Left);
                if self.sort.0 == i {
                    let g = if self.sort.1 { '\u{e70d}' } else { '\u{e70e}' };
                    let tx = r.0 + 14. + ui.measure(COLUMNS[i], 11., 400);
                    ui.icon((tx, y, 10., HEAD - 4.), g, 7., a(ui.accent(), 1.));
                }
            }
            top += HEAD;
        }
        let h = h - (top - y);
        let (per_row, row_h) = if self.tiles { ((w / TILE.0).floor().max(1.) as usize, TILE.1) } else { (1, ROW) };
        self.fit = (per_row, h);
        let content = shown.len().div_ceil(per_row) as f32 * row_h;
        let max = (content - h).max(0.);
        let t = &mut self.tabs[self.cur];
        t.scroll = t.scroll.clamp(0., max);
        let scroll = ui.anim(1_000_000_000 + self.cur, t.scroll);
        ui.clip((x, top, w, h));
        let mut budget = 4;
        let first = (scroll / row_h) as usize * per_row;
        for (n, &i) in shown.iter().enumerate().skip(first) {
            let ry = top + (n / per_row) as f32 * row_h - scroll;
            if ry > top + h {
                break;
            }
            let e = &t.entries[i];
            let r = if self.tiles {
                (x + 6. + (n % per_row) as f32 * TILE.0, ry, TILE.0 - 4., TILE.1 - 2.)
            } else {
                (x + 8., ry, wide, ROW - 1.)
            };
            let visible = ry.max(top);
            let hv = ui.hot((r.0, visible, r.2, (ry + r.3).min(top + h) - visible), ITEM + i);
            if t.sel.contains(&i) {
                ui.fill(r, a(ui.accent(), 0.2), 5.);
            }
            ui.fill(r, a(WHITE, 0.06 * hv), 5.);
            let name_box = if self.tiles {
                entry_icon(ui, (r.0 + 10., ry + 8., 32., 32.), e, &mut budget);
                (r.0 + 52., ry + if e.dir { 0. } else { 7. }, r.2 - 58., if e.dir { r.3 } else { 18. })
            } else {
                entry_icon(ui, (r.0 + 8., ry + 5., 17., 17.), e, &mut budget);
                (r.0 + 34., ry, cols[0].1 - 34., r.3)
            };
            match &self.focus {
                Focus::Rename(at, edit) if *at == i => {
                    let b = (name_box.0 - 5., name_box.1 + 1., name_box.2, name_box.3.min(ROW) - 2.);
                    ui.fill(b, a(0, 0.5), 4.);
                    ui.stroke(b, a(ui.accent(), 1.), 4.);
                    edit.draw(ui, (b.0 + 5., b.1, b.2 - 10., b.3), 12., true, "");
                }
                _ => ui.text(name_box, &e.name, 12., 400, a(WHITE, 0.95), Align::Left),
            }
            let dim = a(WHITE, 0.6);
            if !self.tiles {
                let col = |i: usize| (x + cols[i].0 + 8., ry, cols[i].1 - 12., r.3);
                ui.text(col(1), &stamp(e.modified), 11., 400, dim, Align::Left);
                ui.text(col(2), &e.kind(), 11., 400, dim, Align::Left);
                if !e.dir {
                    ui.text(col(3), &human(e.size), 11., 400, dim, Align::Right);
                }
            } else if !e.dir {
                ui.text((name_box.0, ry + 24., name_box.2, 15.), &human(e.size), 10., 400, dim, Align::Left);
            }
        }
        ui.unclip();
        if max > 0. {
            let bar = (h * h / content).max(24.);
            let at = top + (h - bar) * scroll / max;
            ui.fill((x + w - 6., at, 3., bar), a(WHITE, 0.25), 1.5);
        }
    }

    fn draw_info(&mut self, ui: &mut Ui, (x, y, w, h): R) {
        ui.fill((x, y, 1., h), a(WHITE, 0.07), 0.);
        let t = &self.tabs[self.cur];
        let Some(e) = t.sel.last().and_then(|&i| t.entries.get(i)) else {
            return ui.text((x + 10., y, w - 20., 60.), "Select a file", 12., 400, a(WHITE, 0.5), Align::Center);
        };
        entry_icon(ui, (x + (w - 64.) / 2., y + 20., 64., 64.), e, &mut 1);
        ui.text((x + 12., y + 96., w - 24., 22.), &e.name, 13., 600, a(WHITE, 0.95), Align::Center);
        let size = if e.dir { "–".into() } else { human(e.size) };
        for (i, (k, v)) in [("Type", e.kind()), ("Size", size), ("Modified", stamp(e.modified))].iter().enumerate() {
            let y = y + 134. + i as f32 * 36.;
            ui.text((x + 16., y, w - 32., 15.), k, 10., 400, a(WHITE, 0.5), Align::Left);
            ui.text((x + 16., y + 14., w - 32., 18.), v, 11.5, 400, a(WHITE, 0.92), Align::Left);
        }
    }
}

impl View for Files {
    fn resizable(&self) -> Option<(i32, i32)> {
        Some((620, 380))
    }

    fn close(&mut self, h: HWND) {
        unsafe {
            _ = RevokeDragDrop(h);
            _ = ShowWindow(h, SW_HIDE);
            PostQuitMessage(0);
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        ui.glass((0., 0., ui.w, ui.h), if ui.maximized { 0. } else { 9. }, 0.82);
        let body = (SIDE + 1., TOP + 6., ui.w - SIDE - 1. - if self.info { DETAILS } else { 0. }, ui.h - TOP - STATUS - 6.);
        ui.hot(body, BODY);
        self.draw_tabs(ui);
        self.draw_nav(ui);
        self.draw_tools(ui);
        self.draw_side(ui);
        if self.tabs[self.cur].at.is_some() { self.draw_folder(ui, body) } else { self.draw_home(ui, body) }
        if self.info {
            self.draw_info(ui, (body.0 + body.2, TOP, DETAILS, ui.h - TOP - STATUS));
        }
        let y = ui.h - STATUS;
        ui.fill((0., y, ui.w, 1.), a(WHITE, 0.07), 0.);
        let t = &self.tabs[self.cur];
        let count = if t.at.is_some() { self.shown().len() } else { PLACES.len() + self.drives.len() };
        let mut s = format!("{count} item{}", if count == 1 { "" } else { "s" });
        let sel: Vec<&Entry> = t.sel.iter().filter_map(|&i| t.entries.get(i)).collect();
        if !sel.is_empty() {
            s += &format!("   |   {} selected", sel.len());
            let bytes: u64 = sel.iter().map(|e| e.size).sum();
            if bytes > 0 {
                s += &format!(", {}", human(bytes));
            }
        }
        ui.text((12., y, ui.w - 24., STATUS), &s, 11., 400, a(WHITE, 0.75), Align::Left);
    }

    fn event(&mut self, h: HWND, ev: Ev) {
        // Clicking anywhere else finishes a rename, as in Explorer.
        if matches!(ev, Ev::Click(_) | Ev::Right(_) | Ev::Double(_) | Ev::Blur) {
            match &self.focus {
                Focus::Rename(..) => self.finish_rename(h),
                Focus::Path(_) => self.focus = Focus::List,
                _ => {}
            }
        }
        match ev {
            Ev::Poke(LOADED) => {
                if let Some(Ok(l)) = self.loading.as_ref().map(|rx| rx.try_recv()) {
                    self.loading = None;
                    self.loaded(l);
                }
            }
            Ev::Poke(CHANGED) => {
                if self.loading.is_none() && !matches!(self.focus, Focus::Rename(..)) {
                    self.load();
                }
            }
            Ev::Poke(_) => self.arrive(h),
            // Events are dropped while a menu or a dialog is open, so `LOADED` can get lost.
            Ev::Tick if self.loading.is_some() => self.event(h, Ev::Poke(LOADED)),
            Ev::Tick => {
                let t = &self.tabs[self.cur];
                let Some(p) = t.at.clone() else { return };
                if self.checking.swap(true, Relaxed) {
                    return;
                }
                let (known, checking, h) = (t.changed, self.checking.clone(), self.window);
                std::thread::spawn(move || {
                    let now = modified(&p);
                    checking.store(false, Relaxed);
                    if now != known {
                        poke(apps::hwnd(h), CHANGED);
                    }
                });
            }
            Ev::Click(id) => match id {
                TAB_NEW => self.new_tab(h, None),
                BACK => self.history(h, true),
                FORWARD => self.history(h, false),
                UP => self.up(h),
                REFRESH => self.load(),
                PATH => {
                    let s = self.tab().at.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    self.focus = Focus::Path(Edit::new(&s, s.len()));
                }
                SEARCH => self.focus = Focus::Search,
                NEW => self.new_folder(),
                CUT => self.act(h, "cut"),
                COPY => self.act(h, "copy"),
                PASTE => self.act(h, "paste"),
                RENAME => self.start_rename(),
                DELETE => self.act(h, "delete"),
                SORT => popup(h, cursor(), COLUMNS.iter().enumerate().map(|(i, c)| (c.to_string(), i)).collect()),
                VIEW => (self.tiles, self.tab().scroll) = (!self.tiles, 0.),
                MORE => self.right_click(h),
                INFO => self.info = !self.info,
                TAB..TAB_CLOSE => {
                    self.cur = id - TAB;
                    self.arrive(h);
                }
                TAB_CLOSE..TAB_NEW => self.close_tab(h, id - TAB_CLOSE),
                CRUMB => self.go(h, None),
                CRUMB..PLACE => {
                    let at = self.tab().at.as_deref().and_then(|p| crumbs(p).into_iter().nth(id - CRUMB - 1));
                    self.go(h, at);
                }
                PLACE..COLUMN => {
                    if let Some(l) = self.place_at(id - PLACE) {
                        self.go(h, l);
                    }
                }
                COLUMN..ITEM => self.event(h, Ev::Menu(id - COLUMN)),
                BODY => {
                    self.tab().sel.clear();
                    self.focus = Focus::List;
                }
                ITEM.. => {
                    self.focus = Focus::List;
                    self.select(id - ITEM);
                }
                _ => {}
            },
            Ev::Menu(c) => {
                self.sort = (c, self.sort.0 == c && !self.sort.1);
                self.load();
            }
            Ev::Double(id) if (ITEM..BODY).contains(&id) => self.open(h, id - ITEM),
            Ev::Middle(id @ TAB..TAB_CLOSE) => self.close_tab(h, id - TAB),
            Ev::Middle(id @ PLACE..COLUMN) => {
                if let Some(l) = self.place_at(id - PLACE) {
                    self.new_tab(h, l);
                }
            }
            Ev::Middle(id) if (ITEM..BODY).contains(&id) => {
                if let Some(e) = self.tab().entries.get(id - ITEM).filter(|e| e.dir) {
                    let p = e.path.clone();
                    self.new_tab(h, Some(p));
                }
            }
            Ev::Right(BODY) => {
                self.tab().sel.clear();
                self.right_click(h);
            }
            Ev::Right(id) if (ITEM..BODY).contains(&id) && self.tab().at.is_some() => {
                if !self.tab().sel.contains(&(id - ITEM)) {
                    self.tab().sel = [id - ITEM].into();
                }
                self.right_click(h);
            }
            Ev::Drag(id) if (ITEM..BODY).contains(&id) => self.drag(h, id - ITEM),
            Ev::Wheel(_, d) => self.tab().scroll -= d * 84.,
            Ev::Char(c) => {
                let mut b = [0; 4];
                let s = c.encode_utf8(&mut b);
                match &mut self.focus {
                    Focus::Rename(_, e) | Focus::Path(e) => e.insert(s),
                    // Typing with nothing focused starts a search.
                    _ => {
                        self.focus = Focus::Search;
                        self.search.insert(s);
                    }
                }
            }
            Ev::Key(k) => self.key(h, k),
            _ => {}
        }
    }
}

impl Files {
    fn key(&mut self, h: HWND, k: VIRTUAL_KEY) {
        let ctrl = key(VK_CONTROL);
        match k {
            VK_ESCAPE => {
                self.focus = Focus::List;
                self.search = Edit::default();
                return;
            }
            VK_T if ctrl => return self.new_tab(h, None),
            VK_W if ctrl => return self.close_tab(h, self.cur),
            VK_TAB if ctrl => {
                self.cur = (self.cur + 1) % self.tabs.len();
                return self.arrive(h);
            }
            VK_L if ctrl => return self.event(h, Ev::Click(PATH)),
            VK_F if ctrl => return self.focus = Focus::Search,
            VK_F5 => return self.load(),
            _ => {}
        }
        match &mut self.focus {
            Focus::Rename(_, e) => {
                if k == VK_RETURN { self.finish_rename(h) } else { _ = e.key(k) }
                return;
            }
            Focus::Path(e) => {
                if k == VK_RETURN { self.commit_path(h) } else { _ = e.key(k) }
                return;
            }
            Focus::Search if k == VK_RETURN || k == VK_DOWN || k == VK_UP => self.focus = Focus::List,
            Focus::Search => {
                self.search.key(k);
                return;
            }
            Focus::List => {}
        }
        match k {
            VK_RETURN => {
                let i = self.tab().sel.first().copied().or_else(|| self.shown().first().copied());
                if let Some(i) = i.filter(|_| self.tab().at.is_some()) {
                    self.open(h, i);
                }
            }
            VK_BACK => self.up(h),
            VK_F2 => self.start_rename(),
            VK_DELETE => self.act(h, "delete"),
            VK_C if ctrl => self.act(h, "copy"),
            VK_X if ctrl => self.act(h, "cut"),
            VK_V if ctrl => self.act(h, "paste"),
            VK_A if ctrl => self.tab().sel = self.shown().into_iter().collect(),
            VK_N if ctrl && key(VK_SHIFT) => self.new_folder(),
            VK_N if ctrl => apps::launch(apps::FILES),
            VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_HOME | VK_END => self.arrow(k),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, dir: bool, size: u64) -> Entry {
        Entry { name: name.into(), path: name.into(), dir, size, modified: 0 }
    }

    #[test]
    fn sorts_folders_first_and_numbers_naturally() {
        let mut v = [entry("file 10.txt", false, 1), entry("b", true, 0), entry("File 2.txt", false, 9)];
        let names = |v: &[Entry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        sort_entries(&mut v, (0, false));
        assert_eq!(names(&v), ["b", "File 2.txt", "file 10.txt"]);
        sort_entries(&mut v, (3, true));
        assert_eq!(names(&v), ["b", "File 2.txt", "file 10.txt"]);
        sort_entries(&mut v, (3, false));
        assert_eq!(names(&v), ["b", "file 10.txt", "File 2.txt"]);
    }

    #[test]
    fn sizes_and_crumbs() {
        assert_eq!((human(999), human(1536), human(200 << 30)), ("999 B".into(), "1.5 KB".into(), "200 GB".into()));
        assert_eq!(crumbs(Path::new(r"C:\a\b")), [r"C:\", r"C:\a", r"C:\a\b"].map(PathBuf::from));
        assert_eq!(label(Path::new(r"C:\")), r"C:\");
    }

    #[test]
    fn renames_through_the_shell() {
        if apps::on_wine() {
            return; // It has no IFileOperation::RenameItem.
        }
        unsafe { _ = OleInitialize(None) };
        let d = std::env::temp_dir().join(format!("noir-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "a").unwrap();
        rename(HWND::default(), &d.join("a.txt"), "b.txt").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("b.txt")).unwrap(), "a");
        let v = read_folder(&d).unwrap();
        assert_eq!((v.len(), v[0].name.as_str(), v[0].size), (1, "b.txt", 1));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
