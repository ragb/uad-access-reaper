//! The controls dialog: a native, screen-reader-friendly window listing the controls of
//! a supported UA plug-in, modelled on OSARA's Parameters dialog (osara/src/paramsUi.cpp):
//!
//!   Controls (tree)   "Ratio, 2:1", "Input, -24 dB", ...   arrows move and open branches,
//!                     Ctrl+Left/Right change the value
//!   Value (slider)    speaks the plug-in's own value text  arrows, Page Up/Down, Home/End
//!   Type a value      Enter applies (number, or the name of a choice)
//!   Filter            narrows the list by name
//!   Presets... (Ctrl+P) / Close (Escape also closes)
//!
//! The Presets window (its own window, like the plug-in's preset browser):
//!   Search, describe your tone   Enter searches (UA's search, see search.rs); empty = all
//!   Presets            moving to one loads it after a short pause
//!   Description / Save preset as... / Close (Escape returns to the controls)
//!
//! Every change is sent to the plug-in, then read back, and what the plug-in reports is what
//! gets spoken. If the value did not change, it says so.
//!
//! The talking to the plug-in happens on worker threads (task.rs, session.rs): the plug-in's
//! server only answers while REAPER's main thread is free, so this window never waits for it.

use crate::host::{self, TargetFx};
use crate::profile::{self, Row};
use crate::session::{Adjust, Event, Origin, Session};
use crate::slider_a11y;
use crate::task;
use crate::uapw::{self, Client, Control, EffectInfo};
use std::cell::{Cell, RefCell};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, GetFocus, VK_CONTROL, VK_DELETE, VK_F2, VK_RETURN, VK_TAB, VK_DOWN, VK_END, VK_SPACE, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_LIST: i32 = 101;
const ID_SLIDER: i32 = 102;
const ID_VALUE_LABEL: i32 = 103;
const ID_VALUE_EDIT: i32 = 104;
const ID_FILTER: i32 = 105;
const ID_PRESET_LIST: i32 = 106;
const ID_PRESET_DESC: i32 = 107;
const ID_SAVE_PRESET: i32 = 108;
const ID_SEARCH: i32 = 109;
const ID_OPEN_PRESETS: i32 = 110;
const WM_APP_PRESETS: u32 = WM_APP + 2;
const WM_APP_CLOSE_PRESETS: u32 = WM_APP + 3;
const WM_APP_CLOSE_PICKER: u32 = WM_APP + 4;
const ID_PICK_TREE: i32 = 120;
const ID_PICK_DESC: i32 = 121;
/// The Automation slots window (Paradise's 24 assignable host parameters).
const ID_OPEN_SLOTS: i32 = 130;
const ID_SLOT_LIST: i32 = 131;
const ID_SLOT_FILTER: i32 = 132;
const ID_SLOT_CONTROLS: i32 = 133;
const ID_SLOT_ASSIGN: i32 = 134;
const ID_SLOT_CLEAR: i32 = 135;
const WM_APP_SLOTS: u32 = WM_APP + 5;
const WM_APP_CLOSE_SLOTS: u32 = WM_APP + 6;
/// The step grid editor window (Opal's Multi-Segs, Anthem's sequencer): a grid plus its settings.
const ID_MSEG_LIST: i32 = 140;
const ID_MSEG_SETTINGS: i32 = 141;
const ID_MSEG_VALUE: i32 = 142;
const ID_MSEG_ALL: i32 = 143;
const ID_MSEG_END: i32 = 144;
const ID_MSEG_COPY: i32 = 145;
const ID_MSEG_TEMPLATE: i32 = 146;
const ID_MSEG_SUMMARY: i32 = 147;
const ID_MSEG_COPY_ROW: i32 = 148;
const ID_MSEG_PASTE_ROW: i32 = 149;
/// wParam: the grid (profile::Grid::code) * 100 + row to select (0 = first).
const WM_APP_MSEG: u32 = WM_APP + 7;
const WM_APP_CLOSE_MSEG: u32 = WM_APP + 8;
/// Wait this long after the last preset selection before loading it.
const PRESET_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

const WM_APP_CLOSE: u32 = WM_APP + 1;
const SLIDER_MAX: i32 = 1000;

/// State of the step grid editor window.
#[derive(Default)]
struct Mseg {
    win: HWND,
    /// Segments: a one-column list view, one row per segment (list views can change a row's
    /// text without a selection event, so the screen reader doesn't re-read every row).
    list: HWND,
    /// The Multi-Seg's own settings, another list view.
    settings: HWND,
    value: HWND,
    /// What it edits.
    grid: profile::Grid,
    /// The current column (grid.cols()).
    col: usize,
    /// Whether the settings list, rather than the segments, was used last (for Type a value).
    in_settings: bool,
    /// The selected row of each list (to bring a row up to date when the selection moves).
    sel: Option<usize>,
    settings_sel: Option<usize>,
    /// A copied row (Ctrl+C, Copy step): its grid and each column's real value.
    clip: Option<(profile::Grid, Vec<serde_json::Value>)>,
}

struct Dialog {
    hwnd: HWND,
    list: HWND,
    slider: HWND,
    slider_a11y: Box<slider_a11y::Handle>,
    value_label: HWND,
    value_edit: HWND,
    filter_edit: HWND,
    prev_focus: HWND,
    session: Session,
    target: TargetFx,
    /// What the plug-in said it is; used by the Phase 2 profiles.
    #[allow(dead_code)]
    info: EffectInfo,
    controls: Vec<Control>,
    /// The Presets window and its parts (invalid handles while it is closed).
    presets_win: HWND,
    preset_list: HWND,
    preset_desc: HWND,
    presets: Vec<uapw::Preset>,
    search_edit: HWND,
    /// Where the plug-in's search index is (None: this plug-in has no preset search).
    search_dir: Option<std::path::PathBuf>,
    /// Preset uids in the Presets list, in order (all presets, or search results).
    preset_view: Vec<String>,
    /// Whether the list shows search results rather than all presets.
    searching: bool,
    /// The plug-in's current preset.
    current_preset: String,
    /// UA's descriptions of effects, amps and cabs, by label (catalog.rs).
    catalog: std::collections::HashMap<String, crate::catalog::Entry>,
    /// The open choice picker (Enter on a slot, the amp or the cab).
    picker: Option<Picker>,
    /// A preset chosen in the box, waiting for PRESET_DELAY before loading.
    preset_pending: Option<(String, std::time::Instant)>,
    /// The current preset has unsaved changes: moving in the list no longer loads presets,
    /// Enter does (issue #20). Cleared once a preset is loaded or saved.
    unsaved_hold: bool,
    /// The Automation slots window and its parts (invalid handles while it is closed).
    slots_win: HWND,
    slot_list: HWND,
    slot_filter: HWND,
    slot_controls: HWND,
    /// The controls in the Controls list of that window, in order (indexes into `controls`).
    slot_candidates: Vec<usize>,
    /// The Multi-Seg editor (Opal) and its parts (invalid handles while it is closed).
    mseg: Mseg,
    /// Which supported plug-in this is (which tree, summary and slot keys).
    plugin: profile::Plugin,
    /// A UA plug-in UAD Access has no tree for: only its Presets window is shown, and the
    /// controls window stays hidden behind it (closing the Presets window closes both).
    presets_only: bool,
    /// The lines of the list.
    shown: Vec<Row>,
    current: Option<usize>,
    /// Key of the selected item (profile::Row::key), to find it again after a rebuild.
    current_key: Option<String>,
    /// Tree item handle of each row in `shown`.
    items: Vec<HTREEITEM>,
}

thread_local! {
    static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    /// GUID of the FX whose window is being opened (the connection is made in the background).
    static OPENING: RefCell<Option<String>> = const { RefCell::new(None) };
    static OPEN_SEQ: Cell<u32> = const { Cell::new(0) };
}

/// Run `f` on the open dialog. Returns None if there is none, or if we are re-entered from
/// inside another call (notifications caused by our own updates; safe to ignore).
fn with_dialog<R>(f: impl FnOnce(&mut Dialog) -> R) -> Option<R> {
    DIALOG.with(|d| match d.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

pub fn is_open() -> bool {
    DIALOG.with(|d| d.try_borrow().map(|g| g.is_some()).unwrap_or(true))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn hwnd_of(raw: reaper_low::raw::HWND) -> HWND {
    HWND(raw as *mut _)
}

// ------------------------------------------------------------------ opening

/// Action: the controls window.
pub fn open() {
    open_with(false)
}

/// Action: the Presets window (opening the controls window behind it if needed).
pub fn open_presets() {
    open_with(true)
}

fn open_with(show_presets: bool) {
    let found = if show_presets { host::find_any_ua() } else { host::find_target() };
    let target = match found {
        Ok(t) => t,
        // An empty error: the choice of plug-in was cancelled; nothing to say.
        Err(e) => {
            if !e.is_empty() {
                host::speak(&e);
            }
            return;
        }
    };
    host::log(&format!("target: {} ({}, {})", target.describe(), target.plugin_id, target.guid));
    // Already open for this plug-in: just bring it back.
    let same = with_dialog(|d| {
        if d.target.guid == target.guid {
            unsafe {
                if show_presets {
                    let _ = PostMessageW(d.hwnd, WM_APP_PRESETS, WPARAM(0), LPARAM(0));
                } else {
                    let _ = SetForegroundWindow(d.hwnd);
                    SetFocus(d.list).ok();
                }
            }
            true
        } else {
            false
        }
    });
    match same {
        Some(true) => return,
        Some(false) => close(),
        None => {}
    }

    if OPENING.with(|o| o.borrow().as_deref() == Some(target.guid.as_str())) {
        return host::speak("Still connecting to the plug-in.");
    }
    OPENING.with(|o| *o.borrow_mut() = Some(target.guid.clone()));
    let seq = OPEN_SEQ.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    let wanted = target.wanted();
    task::spawn(
        move || connect_and_load(&wanted),
        move |result| {
            // A newer open request replaced this one.
            if OPEN_SEQ.with(|s| s.get()) != seq {
                return;
            }
            OPENING.with(|o| *o.borrow_mut() = None);
            match result {
                Ok(loaded) => {
                    host::log(&format!(
                        "{} controls, {} presets loaded, search index {:?}",
                        loaded.controls.len(),
                        loaded.presets.len(),
                        loaded.search_dir
                    ));
                    if let Err(e) = create(target, loaded) {
                        host::speak(&format!("Could not open the controls window: {e}"));
                    } else if show_presets {
                        if let Some(Err(e)) = with_dialog(|d| d.open_presets()) {
                            host::speak(&format!("Could not open the Presets window: {e}"));
                        }
                    }
                }
                Err(e) => host::speak(&e),
            }
        },
    );
}

struct Loaded {
    client: Client,
    info: EffectInfo,
    controls: Vec<Control>,
    presets: Vec<uapw::Preset>,
    search_dir: Option<std::path::PathBuf>,
    catalog: std::collections::HashMap<String, crate::catalog::Entry>,
}

/// Worker thread: find the plug-in's server, read every control and preset, and ask to be
/// told of changes.
fn connect_and_load(wanted: &host::Wanted) -> Result<Loaded, String> {
    let mut report = crate::discovery::Report::default();
    let result = crate::discovery::connect(wanted, &mut report);
    host::log(&format!("port choice: {report:?}"));
    let (mut client, info) = result?;
    let mut controls = match uapw::load_controls(&mut client) {
        Ok(c) if !c.is_empty() => c,
        Ok(_) => return Err(format!("{} reported no controls.", info.name)),
        Err(e) => return Err(format!("Could not read the controls: {e}")),
    };
    // Follow changes made elsewhere (plug-in window, automation, presets).
    let mut subs: Vec<String> = controls.iter().map(|c| c.path("string_value")).collect();
    subs.push("/effect/preset_uid".into());
    client
        .subscribe_all(&subs)
        .map_err(|e| format!("Could not follow the plug-in's changes: {e}"))?;
    // Settings kept in private data, shown as choice controls (Vocal Suite's custom scale).
    for (name, label, choices) in crate::profile::private_choices(&info.plugin_id) {
        match uapw::private_choice(&mut client, name, label, choices) {
            Ok(c) => controls.push(c),
            Err(e) => host::log(&format!("private data {name}: {e}")),
        }
    }
    // Presets are optional: a plug-in without them still gets its controls.
    let presets = uapw::load_presets(&mut client, &info.plugin_id).unwrap_or_else(|e| {
        host::log(&format!("presets: {e}"));
        Vec::new()
    });
    let factory_root = client
        .get(&uapw::presets_path(&info.plugin_id))
        .ok()
        .and_then(|d| d.pointer("/properties/factory_root/value").and_then(|v| v.as_str()).map(str::to_string));
    // UA's preset search index sits next to the factory presets, when the plug-in has one.
    let search_dir = factory_root
        .as_deref()
        .map(crate::search::metadata_dir)
        .filter(|d| crate::search::available(d));
    // UA's descriptions of the choices, from the plug-in's page code.
    let catalog = factory_root
        .as_deref()
        .and_then(crate::catalog::bundle_path)
        .map(|p| crate::catalog::load(&p))
        .unwrap_or_default();
    Ok(Loaded { client, info, controls, presets, search_dir, catalog })
}

fn register_class() -> windows::core::Result<PCWSTR> {
    static mut REGISTERED: bool = false;
    let name = w!("UadAccessControls");
    unsafe {
        if !REGISTERED {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: HINSTANCE(host::context().h_instance() as *mut _),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH((15 + 1) as *mut _), // COLOR_BTNFACE + 1,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                return Err(windows::core::Error::from_win32());
            }
            REGISTERED = true;
        }
    }
    Ok(name)
}

unsafe fn child(
    parent: HWND,
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    ex: WINDOW_EX_STYLE,
    id: i32,
    (x, y, w, h): (i32, i32, i32, i32),
) -> windows::core::Result<HWND> {
    let t = wide(text);
    let hwnd = CreateWindowExW(
        ex,
        class,
        PCWSTR(t.as_ptr()),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        HMENU(id as isize as *mut _),
        HINSTANCE(host::context().h_instance() as *mut _),
        None,
    )?;
    SendMessageW(hwnd, WM_SETFONT, WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize), LPARAM(1));
    Ok(hwnd)
}

fn create(target: TargetFx, loaded: Loaded) -> windows::core::Result<()> {
    let Loaded { client, info, controls, presets, search_dir, catalog } = loaded;
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
        });
        let class = register_class()?;
        let title = wide(&format!("{} - UAD Access", target.describe()));
        let owner = hwnd_of(host::main_hwnd());
        let prev_focus = GetFocus();
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
            class,
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            420,
            440,
            owner,
            None,
            HINSTANCE(host::context().h_instance() as *mut _),
            None,
        )?;
        let none = WINDOW_EX_STYLE::default();
        let ss = WINDOW_STYLE(0); // SS_LEFT
        child(hwnd, w!("STATIC"), "&Controls:", ss, none, -1, (10, 8, 380, 18))?;
        let list = child(
            hwnd,
            w!("SysTreeView32"),
            "",
            WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS),
            WS_EX_CLIENTEDGE,
            ID_LIST,
            (10, 28, 385, 230),
        )?;
        child(hwnd, w!("STATIC"), "&Value:", ss, none, -1, (10, 270, 60, 18))?;
        let slider = child(
            hwnd,
            w!("msctls_trackbar32"),
            "",
            WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS | TBS_HORZ),
            none,
            ID_SLIDER,
            (75, 266, 200, 28),
        )?;
        SendMessageW(slider, TBM_SETRANGEMIN, WPARAM(0), LPARAM(0));
        SendMessageW(slider, TBM_SETRANGEMAX, WPARAM(1), LPARAM(SLIDER_MAX as isize));
        let value_label = child(hwnd, w!("STATIC"), "", ss, none, ID_VALUE_LABEL, (285, 270, 110, 18))?;
        child(hwnd, w!("STATIC"), "&Type a value:", ss, none, -1, (10, 306, 95, 18))?;
        let value_edit = child(
            hwnd,
            w!("EDIT"),
            "",
            WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WS_EX_CLIENTEDGE,
            ID_VALUE_EDIT,
            (110, 303, 165, 22),
        )?;
        child(hwnd, w!("STATIC"), "&Filter:", ss, none, -1, (10, 340, 95, 18))?;
        let filter_edit = child(
            hwnd,
            w!("EDIT"),
            "",
            WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WS_EX_CLIENTEDGE,
            ID_FILTER,
            (110, 337, 165, 22),
        )?;
        child(
            hwnd,
            w!("BUTTON"),
            "&Presets...",
            WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
            none,
            ID_OPEN_PRESETS,
            (10, 372, 120, 26),
        )?;
        // Only plug-ins with assignable host parameters (Paradise) get this window.
        if controls.iter().any(|c| profile::auto_slot_of(&c.id).is_some()) {
            child(
                hwnd,
                w!("BUTTON"),
                "Auto&mation slots...",
                WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                none,
                ID_OPEN_SLOTS,
                (138, 372, 160, 26),
            )?;
        }
        child(
            hwnd,
            w!("BUTTON"),
            "Close",
            WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
            none,
            IDCANCEL.0,
            (305, 372, 90, 26),
        )?;
        let slider_a11y = slider_a11y::Handle::attach(slider);

        let mut d = Dialog {
            hwnd,
            list,
            slider,
            slider_a11y,
            value_label,
            value_edit,
            filter_edit,
            prev_focus,
            session: Session::start(client, controls.clone(), info.plugin_id.clone()),
            presets_win: HWND::default(),
            preset_list: HWND::default(),
            preset_desc: HWND::default(),
            presets,
            search_edit: HWND::default(),
            search_dir,
            preset_view: Vec::new(),
            searching: false,
            current_preset: String::new(),
            catalog,
            picker: None,
            preset_pending: None,
            unsaved_hold: false,
            slots_win: HWND::default(),
            slot_list: HWND::default(),
            slot_filter: HWND::default(),
            slot_controls: HWND::default(),
            slot_candidates: Vec::new(),
            mseg: Mseg::default(),
            target,
            plugin: profile::Plugin::from_id(&info.plugin_id).unwrap_or(profile::Plugin::Paradise),
            presets_only: profile::Plugin::from_id(&info.plugin_id).is_none(),
            info,
            controls,
            shown: Vec::new(),
            current: None,
            current_key: None,
            items: Vec::new(),
        };
        d.fill_list(Some(0));
        d.current_preset = d.info.preset_uid.clone();
        let presets_only = d.presets_only;
        DIALOG.with(|g| *g.borrow_mut() = Some(d));
        if presets_only {
            host::log("presets only: controls window stays hidden");
            return Ok(());
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(list);
        host::log(&format!("window shown, visible={}", IsWindowVisible(hwnd).as_bool()));
    }
    Ok(())
}

pub fn close() {
    let d = DIALOG.with(|g| g.borrow_mut().take());
    if let Some(d) = d {
        unsafe {
            let _ = DestroyWindow(d.hwnd);
            if !d.prev_focus.is_invalid() {
                let _ = SetFocus(d.prev_focus);
            }
        }
        // slider_a11y handle and the connection drop here, after the window is gone.
        drop(d);
    }
}

// ------------------------------------------------------------------ list and value display

impl Dialog {
    fn filter_text(&self) -> String {
        unsafe {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(self.filter_edit, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize]).to_lowercase()
        }
    }

    /// Rebuild the tree from the profile and the filter. Keeps the selected item and the
    /// expanded branches when they still exist; otherwise selects `select` (a position).
    fn fill_list(&mut self, select: Option<usize>) {
        if self.presets_only {
            return;
        }
        let filter = self.filter_text();
        // Remember which branches were open.
        let expanded: std::collections::HashSet<String> = self
            .shown
            .iter()
            .zip(&self.items)
            .filter(|(_, &h)| unsafe {
                SendMessageW(self.list, TVM_GETITEMSTATE, WPARAM(h.0 as usize), LPARAM(TVIS_EXPANDED.0 as isize)).0 as u32
                    & TVIS_EXPANDED.0
                    != 0
            })
            .map(|(r, _)| r.key(&self.controls))
            .collect();
        self.shown = profile::rows(self.plugin, &self.controls, &filter);
        self.items.clear();
        unsafe {
            SendMessageW(self.list, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            SendMessageW(self.list, TVM_DELETEITEM, WPARAM(0), LPARAM(TVI_ROOT.0 as isize));
            // parents[d] = the last item inserted at depth d.
            let mut parents: Vec<HTREEITEM> = Vec::new();
            for (pos, row) in self.shown.iter().enumerate() {
                let depth = row.depth as usize;
                parents.truncate(depth);
                let parent = parents.last().copied().unwrap_or(TVI_ROOT);
                let mut text = wide(&profile::row_text(&self.controls, row));
                let ins = TVINSERTSTRUCTW {
                    hParent: parent,
                    hInsertAfter: TVI_LAST,
                    Anonymous: TVINSERTSTRUCTW_0 {
                        itemex: TVITEMEXW {
                            mask: TVIF_TEXT | TVIF_PARAM,
                            pszText: windows::core::PWSTR(text.as_mut_ptr()),
                            lParam: LPARAM(pos as isize),
                            ..Default::default()
                        },
                    },
                };
                let h = HTREEITEM(SendMessageW(self.list, TVM_INSERTITEMW, WPARAM(0), LPARAM(&ins as *const _ as isize)).0);
                self.items.push(h);
                parents.push(h);
            }
            for (row, &h) in self.shown.iter().zip(&self.items) {
                if expanded.contains(&row.key(&self.controls)) {
                    SendMessageW(self.list, TVM_EXPAND, WPARAM(TVE_EXPAND.0 as usize), LPARAM(h.0));
                }
            }
            SendMessageW(self.list, WM_SETREDRAW, WPARAM(1), LPARAM(0));
        }
        let pos = self
            .current_key
            .as_ref()
            .and_then(|k| self.shown.iter().position(|r| &r.key(&self.controls) == k))
            .or(select.filter(|&p| p < self.shown.len()))
            .or(if self.shown.is_empty() { None } else { Some(0) });
        if let Some(p) = pos {
            unsafe {
                SendMessageW(self.list, TVM_SELECTITEM, WPARAM(TVGN_CARET as usize), LPARAM(self.items[p].0));
            }
        }
        self.on_select();
    }

    fn selected_pos(&self) -> Option<usize> {
        let h = unsafe { SendMessageW(self.list, TVM_GETNEXTITEM, WPARAM(TVGN_CARET as usize), LPARAM(0)).0 };
        if h == 0 {
            return None;
        }
        self.items.iter().position(|i| i.0 == h)
    }

    fn selected_row(&self) -> Option<&Row> {
        self.selected_pos().and_then(|p| self.shown.get(p))
    }

    fn on_select(&mut self) {
        let row = self.selected_row().cloned();
        self.current = row.as_ref().and_then(|r| r.control);
        if let Some(r) = &row {
            self.current_key = Some(r.key(&self.controls));
        }
        self.show_value(false);
        let text = self.current.map(|i| self.controls[i].string_value.clone()).unwrap_or_default();
        let t = wide(&text);
        unsafe {
            let _ = SetWindowTextW(self.value_edit, PCWSTR(t.as_ptr()));
        }
    }

    /// Put the current control's value into the slider, its label, and its list item.
    fn show_value(&mut self, announce: bool) {
        let Some(i) = self.current else {
            self.slider_a11y.set_value("", false);
            return;
        };
        let c = &self.controls[i];
        let pos = match (c.is_choice(), c.choice_index()) {
            (true, Some(idx)) if c.string_values.len() > 1 => {
                idx as f64 / (c.string_values.len() - 1) as f64
            }
            _ => c.normalized,
        };
        unsafe {
            SendMessageW(self.slider, TBM_SETPOS, WPARAM(1), LPARAM((pos * SLIDER_MAX as f64).round() as isize));
            let t = wide(&c.string_value);
            let _ = SetWindowTextW(self.value_label, PCWSTR(t.as_ptr()));
        }
        self.slider_a11y.set_value(&c.string_value, announce);
        self.refresh_item(i);
    }

    /// Update the tree items that show this control (as the item's control, or as a slot's
    /// on/off state).
    fn refresh_item(&mut self, control: usize) {
        let id = &self.controls[control].id;
        let note_mask = id.starts_with("note_allowed_") || id.starts_with("note_bypass_");
        for (pos, r) in self.shown.iter().enumerate() {
            if r.control == Some(control)
                || r.slot.is_some_and(|s| s.power == Some(control))
                || r.summary.contains(&control)
                || (note_mask && r.notes.is_some())
                || r.special.is_some_and(|s| profile::special_depends_on(s, id))
            {
                let mut text = wide(&profile::row_text(&self.controls, r));
                let item = TVITEMEXW {
                    mask: TVIF_TEXT,
                    hItem: self.items[pos],
                    pszText: windows::core::PWSTR(text.as_mut_ptr()),
                    ..Default::default()
                };
                unsafe {
                    SendMessageW(self.list, TVM_SETITEMW, WPARAM(0), LPARAM(&item as *const _ as isize));
                }
            }
        }
    }

    /// The slot line that shows this control (the slot's effect or its on/off state).
    fn slot_text_for(&self, control: usize) -> Option<String> {
        self.shown
            .iter()
            .find(|r| r.slot.is_some_and(|s| r.control == Some(control) || s.power == Some(control)))
            .map(|r| profile::row_text(&self.controls, r))
    }

    // -------------------------------------------------------------- changing values

    fn adjust(&mut self, adj: Adjust, origin: Origin) {
        if let Some(i) = self.current {
            self.session.adjust(&self.controls[i].id, adj, origin);
            return;
        }
        // A note of Vocal Tune's custom scale: up/next puts it in the set, down/previous
        // takes it out, Toggle flips it.
        let on = match adj {
            Adjust::Step(d) | Adjust::Big(d) => Some(d > 0),
            Adjust::Max => Some(true),
            Adjust::Min => Some(false),
            Adjust::Toggle => None,
        };
        self.set_note(on);
    }

    /// Whether the selection is one note of a custom-scale list (Ctrl+arrows and Space act on it).
    fn on_note_row(&self) -> bool {
        matches!(self.selected_row().and_then(|r| r.notes), Some((_, Some(_))))
    }

    /// Put the selected note of a custom-scale list in its set (Some(true)), take it out
    /// (Some(false)) or flip it (None), in every octave. False if no note is selected.
    fn set_note(&mut self, on: Option<bool>) -> bool {
        let Some((set, Some(pc))) = self.selected_row().and_then(|r| r.notes) else { return false };
        let pcs = profile::note_pcs(&self.controls, set);
        let bit = 1u16 << pc;
        let now = profile::note_state(&self.controls, set, pc) == Some(true);
        let want = on.unwrap_or(!now);
        let pcs = if want { pcs | bit } else { pcs & !bit };
        self.session.set_notes(set, profile::note_masks(set, pcs), Some(pc));
        true
    }

    fn apply_typed(&mut self) {
        let text = unsafe {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(self.value_edit, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
        };
        // A custom-scale note list (Vocal Tune): note names set the list, in every octave.
        if let Some((set, None)) = self.selected_row().and_then(|r| r.notes) {
            match profile::parse_notes(&text) {
                Some(pcs) => self.session.set_notes(set, profile::note_masks(set, pcs), None),
                None => host::speak("Type note names, for example C D E F G A B. Sharps and flats: C sharp, C#, D flat or Db. Or all, or none."),
            }
            return;
        }
        // A heading that sums up several controls (a Waterfall drawbar registration): the
        // digits set them all at once, e.g. "888000000".
        if let Some(row) = self.selected_row().filter(|r| r.control.is_none() && !r.summary.is_empty()).cloned() {
            let label = row.label.clone().unwrap_or_default();
            let n = row.summary.len();
            match profile::parse_registration(&text, n) {
                Some(digits) => {
                    let ids = row.summary.iter().map(|&i| self.controls[i].id.clone()).collect();
                    let values = digits.iter().map(|d| d.to_string()).collect();
                    self.session.set_choices(ids, values, label);
                }
                None => host::speak(&format!(
                    "Type {n} digits from 0 to 8, one for each {label} drawbar, for example {}.",
                    "8".repeat(n.min(3)) + &"0".repeat(n.saturating_sub(3))
                )),
            }
            return;
        }
        let Some(i) = self.current else { return };
        self.session.typed(&self.controls[i].id, text);
    }

    /// Slot keys. Returns something to say right away, if the key can't apply here.
    /// The slot the selection is in: the slot item itself, or the slot an effect knob
    /// belongs to.
    fn selected_slot_row(&self) -> Option<Row> {
        let pos = self.selected_pos()?;
        let row = &self.shown[pos];
        if row.slot.is_some() {
            return Some(row.clone());
        }
        self.shown[..pos]
            .iter()
            .rev()
            .take_while(|r| r.depth >= row.depth || r.slot.is_some())
            .find(|r| r.slot.is_some() && r.depth < row.depth)
            .cloned()
    }

    fn slot_key(&mut self, key: SlotKey) -> Option<String> {
        let row = self.selected_slot_row()?;
        let slot = row.slot?;
        let slot_ci = row.control?;
        let slot_id = self.controls[slot_ci].id.clone();
        // Emptying or moving removes the knobs; keep the selection on the slot.
        if matches!(key, SlotKey::Empty | SlotKey::Move(_)) {
            self.current = Some(slot_ci);
            self.current_key = Some(slot_id.clone());
        }
        match key {
            SlotKey::Power => match slot.power {
                Some(p) => self.session.adjust(&self.controls[p].id.clone(), Adjust::Toggle, Origin::List),
                None => return Some("This slot has no on/off switch.".into()),
            },
            SlotKey::Empty => self.session.adjust(&slot_id, Adjust::Min, Origin::List),
            SlotKey::Move(_) if !self.plugin.can_move_effects() => {
                return Some("This plug-in's pedals can't be moved between slots.".into());
            }
            SlotKey::Move(d) => {
                let to = slot.n as i32 + d;
                if !(1..=slot.section.slots() as i32).contains(&to) {
                    return Some(format!(
                        "Already the {} slot of {}.",
                        if d < 0 { "first" } else { "last" },
                        slot.section.spoken()
                    ));
                }
                self.session.move_effect(&slot_id, &format!("{}_{to}", slot.section.id()));
            }
        }
        None
    }

    /// Take in a control as the plug-in now reports it, and show it. Returns true if the
    /// list needs rebuilding (an effect, or the amp, changed).
    /// `announce`: raise the slider's value-change event so the screen reader speaks it.
    fn update_control(&mut self, control: Control, announce: bool) -> bool {
        let Some(i) = self.controls.iter().position(|c| c.id == control.id) else { return false };
        let structural = profile::is_structural(self.plugin, &control.id)
            && self.controls[i].string_value != control.string_value;
        let mseg = self.mseg_open() && self.mseg.grid.owns(&control.id);
        self.controls[i] = control;
        if mseg {
            self.mseg_refresh();
        }
        if Some(i) == self.current {
            self.show_value(announce);
        } else {
            self.refresh_item(i);
        }
        structural
    }

    /// Handle what the connection worker sent. Returns what to say, and whether the
    /// connection is gone.
    fn on_events(&mut self, events: Vec<Event>) -> (Vec<String>, bool) {
        let mut say = Vec::new();
        let mut rebuild = false;
        let mut lost = false;
        for e in events {
            match e {
                // A change to the open Multi-Seg (from the editor, or typed there): say only the
                // new value, as OSARA does for envelope points.
                Event::Result { control, message, origin }
                    if self.mseg_open()
                        && self.mseg.grid.owns(&control.id)
                        && (origin == Origin::Editor || origin == Origin::Typed) =>
                {
                    let id = control.id.clone();
                    rebuild |= self.update_control(control, false);
                    let value = self.mseg_speech(&id).unwrap_or_default();
                    say.push(if message.contains(" not ") || message.starts_with("The plug-in") {
                        message
                    } else if message.starts_with("No change") {
                        format!("No change, {value}")
                    } else {
                        value
                    });
                }
                Event::Result { control, message, origin } => {
                    let on_slider = origin == Origin::Slider;
                    let mine = self.current.is_some_and(|i| self.controls[i].id == control.id);
                    let id = control.id.clone();
                    // On the slider, the value-change event makes the screen reader speak the
                    // new value; otherwise (and for "no change" or a mistake) speak it here.
                    rebuild |= self.update_control(control, on_slider && mine);
                    let i = self.controls.iter().position(|c| c.id == id);
                    // Changes to a slot are spoken as the whole slot line.
                    let slot_text = i.and_then(|i| self.slot_text_for(i));
                    let no_change = message.starts_with("No change");
                    let message = match slot_text {
                        Some(t) if !message.contains(" not ") => {
                            if no_change { format!("No change, {t}") } else { t }
                        }
                        // A control other than the selected one (Ctrl+T): say which.
                        _ if !mine && !message.contains(" not ") => {
                            let name = i.map(|i| self.controls[i].name.clone()).unwrap_or_default();
                            format!("{name}, {message}")
                        }
                        _ => message,
                    };
                    if !on_slider || !mine || no_change || message.contains(" not ") {
                        say.push(message);
                    }
                }
                Event::Moved { controls, message, follow } => {
                    for c in controls {
                        self.update_control(c, false);
                    }
                    // An automation slot may have changed.
                    self.fill_slot_list(None);
                    // A template or copy changes the whole Multi-Seg: refresh every row.
                    self.mseg_refresh();
                    // Follow the effect to its new slot.
                    if let Some(i) = self.controls.iter().position(|c| c.id == follow) {
                        self.current = Some(i);
                        self.current_key = Some(follow.clone());
                    }
                    rebuild = true;
                    say.push(message);
                }
                Event::Updated(control) => rebuild |= self.update_control(control, false),
                Event::Unsaved { uid, current } => {
                    self.unsaved_hold = true;
                    let wanted = self.presets.iter().find(|p| p.uid == uid).map(|p| p.name.clone()).unwrap_or_default();
                    let current = if current.is_empty() { "The current sound".to_string() } else { current };
                    say.push(format!(
                        "{current} has unsaved changes. Press Enter to load {wanted} anyway, or use Save preset as first."
                    ));
                }
                Event::Preset { uid, name, message } => {
                    if message.is_some() {
                        self.unsaved_hold = false;
                    }
                    let changed = uid != self.current_preset;
                    self.on_current_preset(&uid);
                    host::log(&format!("preset now {name} ({uid})"));
                    match message {
                        Some(m) => say.push(m),
                        // Loaded elsewhere (the plug-in's own preset browser, its search, a
                        // MIDI program change): say which preset it is now.
                        None if changed && !name.is_empty() => say.push(format!("Preset {name}")),
                        None => {}
                    }
                }
                Event::Presets(list) => {
                    self.presets = list;
                    if self.presets_open() && !self.searching {
                        self.show_all_presets();
                    }
                }
                Event::Say(text) => say.push(text),
                Event::Failed(e) => say.push(if e.contains("no reply") {
                    "The plug-in did not answer.".to_string()
                } else {
                    format!("The plug-in refused the request: {}", e.trim_matches('"'))
                }),
                Event::Lost(e) => {
                    host::log(&format!("connection lost: {e}"));
                    lost = true;
                    break;
                }
            }
        }
        if rebuild && !lost {
            self.fill_list(None);
        }
        (say, lost)
    }

    // -------------------------------------------------------------- the Presets window

    fn presets_open(&self) -> bool {
        !self.presets_win.is_invalid() && unsafe { IsWindow(self.presets_win).as_bool() }
    }

    /// Open the Presets window (or bring it back), on the current preset.
    fn open_presets(&mut self) -> windows::core::Result<()> {
        if self.presets_open() {
            unsafe {
                let _ = SetForegroundWindow(self.presets_win);
                let _ = SetFocus(self.preset_list);
            }
            return Ok(());
        }
        unsafe {
            let class = register_class()?;
            let title = wide(&format!("Presets: {} - UAD Access", self.target.describe()));
            let win = CreateWindowExW(
                WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
                class,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                420,
                480,
                self.hwnd,
                None,
                HINSTANCE(host::context().h_instance() as *mut _),
                None,
            )?;
            let none = WINDOW_EX_STYLE::default();
            let ss = WINDOW_STYLE(0);
            let search_label = if self.search_dir.is_some() { "&Search, describe your tone:" } else { "&Search by name:" };
            child(win, w!("STATIC"), search_label, ss, none, -1, (10, 8, 385, 18))?;
            self.search_edit = child(
                win,
                w!("EDIT"),
                "",
                WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                WS_EX_CLIENTEDGE,
                ID_SEARCH,
                (10, 28, 385, 22),
            )?;
            child(win, w!("STATIC"), "&Presets:", ss, none, -1, (10, 60, 200, 18))?;
            self.preset_list = child(
                win,
                w!("LISTBOX"),
                "",
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE((LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32),
                WS_EX_CLIENTEDGE,
                ID_PRESET_LIST,
                (10, 80, 385, 240),
            )?;
            child(win, w!("STATIC"), "&Description:", ss, none, -1, (10, 330, 200, 18))?;
            self.preset_desc = child(
                win,
                w!("EDIT"),
                "",
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32),
                WS_EX_CLIENTEDGE,
                ID_PRESET_DESC,
                (10, 350, 385, 54),
            )?;
            child(
                win,
                w!("BUTTON"),
                "Save preset &as...",
                WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                none,
                ID_SAVE_PRESET,
                (10, 414, 150, 26),
            )?;
            child(
                win,
                w!("BUTTON"),
                "Close",
                WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                none,
                IDCANCEL.0,
                (305, 414, 90, 26),
            )?;
            self.presets_win = win;
            self.show_all_presets();
            let _ = ShowWindow(win, SW_SHOW);
            let _ = SetForegroundWindow(win);
            let _ = SetFocus(self.preset_list);
        }
        Ok(())
    }

    /// Enter in the preset list: load the selected preset now, unsaved changes or not.
    fn load_selected_preset(&mut self) {
        if let Some(uid) = self.selected_preset() {
            self.preset_pending = None;
            self.unsaved_hold = false;
            self.session.load_preset(&uid, true);
        }
    }

    fn close_presets(&mut self) {
        self.unsaved_hold = false;
        self.preset_pending = None;
        if self.presets_open() {
            unsafe {
                let _ = DestroyWindow(self.presets_win);
            }
        }
        self.presets_win = HWND::default();
        self.searching = false;
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.list);
        }
    }

    // -------------------------------------------------------------- the Automation slots window
    //
    // Paradise's 24 host parameters "Control 01" to "Control 24" can each carry one of its
    // private controls (profile::AUTO_SLOTS). This window lists the slots and the controls
    // that can go in them:
    //   Slots          "Slot 1, Dream Volume", "Slot 2, empty"     Delete clears a slot
    //   Filter         narrows the Controls list by name
    //   Controls       the assignable controls                     Enter assigns
    //   Assign, Clear, Close

    fn slots_open(&self) -> bool {
        !self.slots_win.is_invalid() && unsafe { IsWindow(self.slots_win).as_bool() }
    }

    fn open_slots(&mut self) -> windows::core::Result<()> {
        if self.slots_open() {
            unsafe {
                let _ = SetForegroundWindow(self.slots_win);
                let _ = SetFocus(self.slot_list);
            }
            return Ok(());
        }
        if !self.controls.iter().any(|c| profile::auto_slot_of(&c.id).is_some()) {
            host::speak("This plug-in has no automation slots.");
            return Ok(());
        }
        unsafe {
            let class = register_class()?;
            let title = wide(&format!("Automation slots: {} - UAD Access", self.target.describe()));
            let win = CreateWindowExW(
                WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
                class,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                420,
                520,
                self.hwnd,
                None,
                HINSTANCE(host::context().h_instance() as *mut _),
                None,
            )?;
            let none = WINDOW_EX_STYLE::default();
            let ss = WINDOW_STYLE(0);
            let list_style = WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE((LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32);
            child(win, w!("STATIC"), "&Slots (REAPER parameters Control 01 to 24):", ss, none, -1, (10, 8, 385, 18))?;
            self.slot_list = child(win, w!("LISTBOX"), "", list_style, WS_EX_CLIENTEDGE, ID_SLOT_LIST, (10, 28, 385, 170))?;
            child(win, w!("STATIC"), "&Filter controls:", ss, none, -1, (10, 208, 110, 18))?;
            self.slot_filter = child(
                win,
                w!("EDIT"),
                "",
                WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                WS_EX_CLIENTEDGE,
                ID_SLOT_FILTER,
                (125, 205, 270, 22),
            )?;
            child(win, w!("STATIC"), "C&ontrols that can go in a slot:", ss, none, -1, (10, 236, 385, 18))?;
            self.slot_controls =
                child(win, w!("LISTBOX"), "", list_style, WS_EX_CLIENTEDGE, ID_SLOT_CONTROLS, (10, 256, 385, 180))?;
            let button = WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32);
            child(win, w!("BUTTON"), "&Assign to slot", button, none, ID_SLOT_ASSIGN, (10, 450, 120, 26))?;
            child(win, w!("BUTTON"), "C&lear slot", button, none, ID_SLOT_CLEAR, (140, 450, 110, 26))?;
            child(win, w!("BUTTON"), "Close", button, none, IDCANCEL.0, (305, 450, 90, 26))?;
            self.slots_win = win;
            // Start on the first empty slot, ready to assign.
            let first_free = profile::first_free_auto_slot(&self.controls).map_or(0, |n| n as usize - 1);
            self.fill_slot_list(Some(first_free));
            self.fill_slot_controls();
            let _ = ShowWindow(win, SW_SHOW);
            let _ = SetForegroundWindow(win);
            let _ = SetFocus(self.slot_list);
        }
        Ok(())
    }

    fn close_slots(&mut self) {
        if self.slots_open() {
            unsafe {
                let _ = DestroyWindow(self.slots_win);
            }
        }
        self.slots_win = HWND::default();
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.list);
        }
    }

    /// The slot line: "Slot 3, Dream Volume, 3.5" or "Slot 3, empty".
    fn slot_text(&self, n: u8) -> String {
        let id = profile::auto_slot_id(n);
        match self.controls.iter().find(|c| c.id == id) {
            Some(c) if profile::auto_slot_is_empty(c) => format!("Slot {n}, empty"),
            Some(c) => format!("Slot {n}, {}, {}", c.name, c.string_value),
            None => format!("Slot {n}, unavailable"),
        }
    }

    /// Fill (or refresh) the Slots list, keeping the selection, or selecting `select`.
    fn fill_slot_list(&mut self, select: Option<usize>) {
        if !self.slots_open() {
            return;
        }
        unsafe {
            let keep = SendMessageW(self.slot_list, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
            SendMessageW(self.slot_list, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            SendMessageW(self.slot_list, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
            for n in 1..=profile::AUTO_SLOTS {
                let t = wide(&self.slot_text(n));
                SendMessageW(self.slot_list, LB_ADDSTRING, WPARAM(0), LPARAM(t.as_ptr() as isize));
            }
            let sel = select.map(|s| s as isize).unwrap_or(keep.max(0));
            SendMessageW(self.slot_list, LB_SETCURSEL, WPARAM(sel as usize), LPARAM(0));
            SendMessageW(self.slot_list, WM_SETREDRAW, WPARAM(1), LPARAM(0));
        }
    }

    /// Fill the Controls list: every assignable control whose name contains the filter.
    fn fill_slot_controls(&mut self) {
        if !self.slots_open() {
            return;
        }
        let filter = unsafe {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(self.slot_filter, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize]).trim().to_lowercase()
        };
        self.slot_candidates = (0..self.controls.len())
            .filter(|&i| profile::is_assignable(&self.controls[i]))
            .filter(|&i| filter.is_empty() || self.controls[i].name.to_lowercase().contains(&filter))
            .collect();
        unsafe {
            SendMessageW(self.slot_controls, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            SendMessageW(self.slot_controls, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
            for &i in &self.slot_candidates {
                let c = &self.controls[i];
                let t = wide(&format!("{}, {}", c.name, c.string_value));
                SendMessageW(self.slot_controls, LB_ADDSTRING, WPARAM(0), LPARAM(t.as_ptr() as isize));
            }
            SendMessageW(self.slot_controls, LB_SETCURSEL, WPARAM(0), LPARAM(0));
            SendMessageW(self.slot_controls, WM_SETREDRAW, WPARAM(1), LPARAM(0));
        }
    }

    /// The slot selected in the Slots list (1-based).
    fn selected_slot(&self) -> Option<u8> {
        let i = unsafe { SendMessageW(self.slot_list, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
        (0..profile::AUTO_SLOTS as isize).contains(&i).then(|| i as u8 + 1)
    }

    /// Put the control selected in the Controls list into the selected slot.
    fn assign_slot(&mut self) -> Option<String> {
        let Some(n) = self.selected_slot() else { return Some("Select a slot first.".into()) };
        let i = unsafe { SendMessageW(self.slot_controls, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
        let Some(&ci) = usize::try_from(i).ok().and_then(|i| self.slot_candidates.get(i)) else {
            return Some("Select a control first. Type in the filter to find it.".into());
        };
        let target = self.controls[ci].clone();
        if let Some(m) = profile::auto_slot_holding(&self.controls, &target) {
            if m != n {
                return Some(format!("{} is already in slot {m}.", target.name));
            }
        }
        self.session.assign_slot(n, target.id.clone());
        None
    }

    fn clear_slot(&mut self) -> Option<String> {
        let Some(n) = self.selected_slot() else { return Some("Select a slot first.".into()) };
        self.session.assign_slot(n, String::new());
        None
    }

    // -------------------------------------------------------------- the step grid editor
    //
    // Opal's Multi-Segs and Anthem's sequencer (profile::Grid):
    //   Settings        "Gate Source, FREE", ... (Ctrl+Up/Down change the selected one)
    //   Segments/Steps  a grid: rows are segments or steps, Left/Right choose the column; a row
    //                   reads the current column first. Ctrl+Up/Down change the current cell
    //                   (Shift: bigger steps), F2 types, Ctrl+C/Ctrl+V copy and paste a row,
    //                   Space switches a sequencer step on or off.
    //   Type a value    Enter applies it to the current cell (or setting)
    //   Set for all, End here / Length here, Copy to Multi-Seg 2 and Load template (Opal),
    //   Copy step and Paste step (Anthem), Summary, Close

    fn mseg_open(&self) -> bool {
        !self.mseg.win.is_invalid() && unsafe { IsWindow(self.mseg.win).as_bool() }
    }

    fn open_mseg(&mut self, grid: profile::Grid, select: usize) -> windows::core::Result<()> {
        if self.mseg_open() {
            if self.mseg.grid == grid {
                self.mseg_select(select);
                unsafe {
                    let _ = SetForegroundWindow(self.mseg.win);
                    let _ = SetFocus(self.mseg.list);
                }
                return Ok(());
            }
            self.close_mseg();
        }
        let item = grid.item();
        let seq = grid == profile::Grid::Seq;
        unsafe {
            let class = register_class()?;
            let title = wide(&format!("{} editor: {} - UAD Access", grid.title(), self.target.describe()));
            let win = CreateWindowExW(
                WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
                class,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                520,
                560,
                self.hwnd,
                None,
                HINSTANCE(host::context().h_instance() as *mut _),
                None,
            )?;
            let none = WINDOW_EX_STYLE::default();
            let ss = WINDOW_STYLE(0);
            let lv_style = WS_TABSTOP
                | WS_VSCROLL
                | WINDOW_STYLE(LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL | LVS_SHOWSELALWAYS);
            child(win, w!("STATIC"), "S&ettings:", ss, none, -1, (10, 8, 480, 18))?;
            self.mseg.settings = child(win, w!("SysListView32"), "", lv_style, WS_EX_CLIENTEDGE, ID_MSEG_SETTINGS, (10, 28, 485, 110))?;
            let label = if seq { "Ste&ps (Left and Right choose the column):" } else { "Se&gments (Left and Right choose the column):" };
            child(win, w!("STATIC"), label, ss, none, -1, (10, 146, 480, 18))?;
            self.mseg.list = child(win, w!("SysListView32"), "", lv_style, WS_EX_CLIENTEDGE, ID_MSEG_LIST, (10, 166, 485, 230))?;
            for lv in [self.mseg.settings, self.mseg.list] {
                let col = LVCOLUMNW { mask: LVCF_WIDTH, cx: 460, ..Default::default() };
                SendMessageW(lv, LVM_INSERTCOLUMNW, WPARAM(0), LPARAM(&col as *const _ as isize));
                SendMessageW(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, WPARAM(0), LPARAM(LVS_EX_FULLROWSELECT as isize));
            }
            child(win, w!("STATIC"), "&Type a value:", ss, none, -1, (10, 407, 95, 18))?;
            self.mseg.value = child(
                win,
                w!("EDIT"),
                "",
                WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                WS_EX_CLIENTEDGE,
                ID_MSEG_VALUE,
                (110, 404, 200, 22),
            )?;
            let button = WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32);
            let all = if seq { "Set for &all steps" } else { "Set for &all segments" };
            child(win, w!("BUTTON"), all, button, none, ID_MSEG_ALL, (10, 440, 155, 26))?;
            child(win, w!("BUTTON"), if seq { "Le&ngth here" } else { "E&nd here" }, button, none, ID_MSEG_END, (172, 440, 90, 26))?;
            match grid.other() {
                Some(other) => {
                    child(win, w!("BUTTON"), &format!("&Copy to {}", other.title()), button, none, ID_MSEG_COPY, (269, 440, 160, 26))?;
                    child(win, w!("BUTTON"), "&Load template...", button, none, ID_MSEG_TEMPLATE, (10, 476, 155, 26))?;
                }
                None => {
                    child(win, w!("BUTTON"), &format!("&Copy {}", item.to_lowercase()), button, none, ID_MSEG_COPY_ROW, (269, 440, 110, 26))?;
                    child(win, w!("BUTTON"), &format!("&Paste {}", item.to_lowercase()), button, none, ID_MSEG_PASTE_ROW, (10, 476, 155, 26))?;
                }
            }
            child(win, w!("BUTTON"), "S&ummary", button, none, ID_MSEG_SUMMARY, (172, 476, 90, 26))?;
            child(win, w!("BUTTON"), "Close", button, none, IDCANCEL.0, (405, 476, 90, 26))?;
            self.mseg.win = win;
            self.mseg.grid = grid;
            self.mseg.col = if seq { 1 } else { 0 }; // Anthem: Note first
            self.mseg.in_settings = false;
            self.mseg.sel = None;
            self.mseg.settings_sel = None;
            self.mseg_fill();
            self.mseg_select(select);
            let _ = ShowWindow(win, SW_SHOW);
            let _ = SetForegroundWindow(win);
            let _ = SetFocus(self.mseg.list);
        }
        Ok(())
    }

    fn close_mseg(&mut self) {
        if self.mseg_open() {
            unsafe {
                let _ = DestroyWindow(self.mseg.win);
            }
        }
        self.mseg.win = HWND::default();
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.list);
        }
    }

    fn lv_insert(lv: HWND, i: usize, text: &str) {
        let mut t = wide(text);
        let item = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, pszText: windows::core::PWSTR(t.as_mut_ptr()), ..Default::default() };
        unsafe {
            SendMessageW(lv, LVM_INSERTITEMW, WPARAM(0), LPARAM(&item as *const _ as isize));
        }
    }

    fn lv_set_text(lv: HWND, i: usize, text: &str) {
        let mut t = wide(text);
        let item = LVITEMW { iSubItem: 0, pszText: windows::core::PWSTR(t.as_mut_ptr()), ..Default::default() };
        unsafe {
            SendMessageW(lv, LVM_SETITEMTEXTW, WPARAM(i), LPARAM(&item as *const _ as isize));
        }
    }

    fn lv_selected(lv: HWND) -> Option<usize> {
        let i = unsafe { SendMessageW(lv, LVM_GETNEXTITEM, WPARAM(usize::MAX), LPARAM(LVNI_SELECTED as isize)).0 };
        usize::try_from(i).ok()
    }

    fn lv_select(lv: HWND, i: usize) {
        let state = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
        let item = LVITEMW { stateMask: LIST_VIEW_ITEM_STATE_FLAGS(state), state: LIST_VIEW_ITEM_STATE_FLAGS(state), ..Default::default() };
        unsafe {
            SendMessageW(lv, LVM_SETITEMSTATE, WPARAM(i), LPARAM(&item as *const _ as isize));
            SendMessageW(lv, LVM_ENSUREVISIBLE, WPARAM(i), LPARAM(0));
        }
    }

    /// Fill both lists from scratch.
    fn mseg_fill(&mut self) {
        let g = self.mseg.grid;
        unsafe {
            SendMessageW(self.mseg.settings, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
            SendMessageW(self.mseg.list, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
        }
        for (i, id) in g.settings().iter().enumerate() {
            Self::lv_insert(self.mseg.settings, i, &g.setting_text(&self.controls, id));
        }
        for r in 1..=g.rows() {
            Self::lv_insert(self.mseg.list, r as usize - 1, &g.row_text(&self.controls, r, self.mseg.col));
        }
    }

    fn mseg_select(&mut self, row: usize) {
        Self::lv_select(self.mseg.list, row);
        self.mseg.sel = Some(row);
        if Self::lv_selected(self.mseg.settings).is_none() {
            Self::lv_select(self.mseg.settings, 0);
            self.mseg.settings_sel = Some(0);
        }
    }

    /// Refresh every row's text, the current rows included, so the row you're on updates as
    /// soon as its value changes.
    fn mseg_refresh(&mut self) {
        if !self.mseg_open() {
            return;
        }
        let g = self.mseg.grid;
        for r in 1..=g.rows() {
            Self::lv_set_text(self.mseg.list, r as usize - 1, &g.row_text(&self.controls, r, self.mseg.col));
        }
        for (i, id) in g.settings().iter().enumerate() {
            Self::lv_set_text(self.mseg.settings, i, &g.setting_text(&self.controls, id));
        }
    }

    /// A list's selection moved: remember which list is in use.
    fn mseg_selection_changed(&mut self, settings: bool) {
        if settings {
            self.mseg.settings_sel = Self::lv_selected(self.mseg.settings);
            self.mseg.in_settings = true;
        } else {
            self.mseg.sel = Self::lv_selected(self.mseg.list);
            self.mseg.in_settings = false;
        }
    }

    /// The selected row's number (1-based).
    fn mseg_row(&self) -> Option<u8> {
        Self::lv_selected(self.mseg.list).map(|i| i as u8 + 1)
    }

    /// The control the keys act on: the current cell, or the selected setting.
    fn mseg_target(&self, settings: bool) -> Option<String> {
        let g = self.mseg.grid;
        if settings {
            let i = Self::lv_selected(self.mseg.settings)?;
            g.settings().get(i).cloned()
        } else {
            Some(g.cell_id(self.mseg_row()?, self.mseg.col))
        }
    }

    /// Left/Right in the grid: another column. Says the column and its value.
    fn mseg_column(&mut self, d: i32) -> String {
        let g = self.mseg.grid;
        let n = g.cols().len() as i32;
        self.mseg.col = (self.mseg.col as i32 + d).rem_euclid(n) as usize;
        // Every row now reads the new column first.
        self.mseg_refresh();
        let r = self.mseg_row().unwrap_or(1);
        format!("{}, {}", g.cols()[self.mseg.col].1, g.cell_text(&self.controls, r, self.mseg.col))
    }

    /// What to say for a changed control of this grid: the cell's value, or the setting.
    fn mseg_speech(&self, id: &str) -> Option<String> {
        let g = self.mseg.grid;
        for r in 1..=g.rows() {
            for col in 0..g.cols().len() {
                if g.cell_id(r, col) == id {
                    return Some(g.cell_text(&self.controls, r, col));
                }
            }
        }
        g.settings().iter().find(|s| *s == id).map(|s| g.setting_text(&self.controls, s))
    }

    /// Set the current column of every row in use to the current cell's value.
    fn mseg_set_all(&mut self) -> String {
        let g = self.mseg.grid;
        let item = g.item().to_lowercase();
        let Some(r) = self.mseg_row() else { return format!("Select a {item} first.") };
        let col = self.mseg.col;
        let Some(src) = self.controls.iter().find(|c| c.id == g.cell_id(r, col)) else { return String::new() };
        let value = src.real_value.clone();
        let end = g.length(&self.controls, col);
        let pairs = (1..=end).map(|t| (g.cell_id(t, col), value.clone())).collect();
        let what = format!("{} {}", g.cols()[col].1, g.cell_text(&self.controls, r, col));
        self.session.set_real(pairs, format!("{what} set on {item}s 1 to {end}"));
        String::new()
    }

    /// End here (Opal) / Length here (Anthem: the current column's lane, or all when linked).
    fn mseg_end_here(&mut self) -> String {
        let g = self.mseg.grid;
        let Some(r) = self.mseg_row() else { return format!("Select a {} first.", g.item().to_lowercase()) };
        let ids = g.length_ids(&self.controls, self.mseg.col);
        if let [id] = ids.as_slice() {
            self.session.typed(id, r.to_string());
        } else {
            let pairs = ids.into_iter().map(|id| (id, serde_json::Value::from(r))).collect();
            self.session.set_real(pairs, format!("Length {r} steps"));
        }
        String::new()
    }

    /// Copy this Multi-Seg (settings and all 32 segments) into the other one.
    fn mseg_copy(&mut self) -> String {
        let (profile::Grid::Mseg(e), Some(other)) = (self.mseg.grid, self.mseg.grid.other()) else { return String::new() };
        let profile::Grid::Mseg(o) = other else { return String::new() };
        let mut pairs = Vec::new();
        for c in &self.controls {
            if profile::mseg_of(&c.id) == Some(e) {
                let target = format!("multiseg{o}{}", &c.id[format!("multiseg{e}").len()..]);
                pairs.push((target, c.real_value.clone()));
            }
        }
        self.session.set_real(pairs, format!("Multi-Seg {e} copied to Multi-Seg {o}"));
        String::new()
    }

    /// Ctrl+C / Copy step: remember the selected row's values.
    fn mseg_copy_row(&mut self) -> String {
        let g = self.mseg.grid;
        let Some(r) = self.mseg_row() else { return String::new() };
        let values = (0..g.cols().len())
            .map(|c| self.controls.iter().find(|x| x.id == g.cell_id(r, c)).map(|x| x.real_value.clone()).unwrap_or_default())
            .collect();
        self.mseg.clip = Some((g, values));
        format!("{} {r} copied", g.item())
    }

    /// Ctrl+V / Paste step: give the selected row the copied values.
    fn mseg_paste_row(&mut self) -> String {
        let g = self.mseg.grid;
        let Some(r) = self.mseg_row() else { return String::new() };
        let Some((from, values)) = self.mseg.clip.clone() else { return format!("Nothing copied: copy a {} first.", g.item().to_lowercase()) };
        if from != g && std::mem::discriminant(&from) != std::mem::discriminant(&g) {
            return format!("Nothing copied: copy a {} first.", g.item().to_lowercase());
        }
        let pairs = values.into_iter().enumerate().filter(|(_, v)| !v.is_null()).map(|(c, v)| (g.cell_id(r, c), v)).collect();
        self.session.set_real(pairs, format!("Pasted into {} {r}", g.item().to_lowercase()));
        String::new()
    }

    /// Space on a sequencer step: switch it on or off.
    fn mseg_toggle_step(&mut self) {
        let g = self.mseg.grid;
        if g != profile::Grid::Seq {
            return;
        }
        let Some(r) = self.mseg_row() else { return };
        let id = g.cell_id(r, 0);
        let on = self.controls.iter().any(|c| c.id == id && c.string_value == "ON");
        self.session.typed(&id, if on { "OFF" } else { "ON" }.into());
    }

    /// The templates from Opal's page code, in a menu; load the chosen one.
    fn mseg_template(&mut self) -> String {
        let profile::Grid::Mseg(e) = self.mseg.grid else { return String::new() };
        let Some(bundle) = crate::catalog::bundle_for(&self.info.plugin_id) else {
            return "Could not find Opal's page code for the templates.".into();
        };
        let templates = crate::catalog::opal_mseg_templates(&bundle);
        if templates.is_empty() {
            return "No templates found in Opal's page code.".into();
        }
        let choice = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return String::new() };
            for (i, (name, _)) in templates.iter().enumerate() {
                let w = wide(name);
                let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(w.as_ptr()));
            }
            let c = TrackPopupMenu(menu, TPM_NONOTIFY | TPM_RETURNCMD, 0, 0, 0, self.mseg.win, None).0 as usize;
            let _ = DestroyMenu(menu);
            c
        };
        let Some((name, values)) = choice.checked_sub(1).and_then(|i| templates.get(i)) else { return String::new() };
        let pairs = values.iter().map(|(suffix, v)| (format!("multiseg{e}{suffix}"), v.clone())).collect();
        self.session.set_real(pairs, format!("Template {name} loaded into Multi-Seg {e}"));
        String::new()
    }

    /// Enter in Type a value: apply it to the current cell or setting.
    fn mseg_typed(&mut self) {
        let text = unsafe {
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(self.mseg.value, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
        };
        if let Some(id) = self.mseg_target(self.mseg.in_settings) {
            self.session.typed(&id, text);
        }
    }

    /// F2: Type a value, filled with the current value.
    fn mseg_edit(&mut self) {
        let Some(id) = self.mseg_target(self.mseg.in_settings) else { return };
        let v = self.controls.iter().find(|c| c.id == id).map(|c| c.string_value.clone()).unwrap_or_default();
        let w = wide(v.trim());
        unsafe {
            let _ = SetWindowTextW(self.mseg.value, PCWSTR(w.as_ptr()));
            let _ = SetFocus(self.mseg.value);
            SendMessageW(self.mseg.value, EM_SETSEL, WPARAM(0), LPARAM(-1));
        }
    }

    fn preset_label(&self, uid: &str) -> String {
        match self.presets.iter().find(|p| p.uid == uid) {
            Some(p) if p.user => format!("{} (user)", p.name),
            Some(p) => p.name.clone(),
            None => uid.to_string(),
        }
    }

    /// Fill the list with these presets and select `select` (a uid) without loading it.
    fn set_preset_view(&mut self, uids: Vec<String>, select: Option<&str>) {
        self.preset_view = uids;
        if !self.presets_open() {
            return;
        }
        let labels: Vec<String> = self.preset_view.iter().map(|u| self.preset_label(u)).collect();
        unsafe {
            SendMessageW(self.preset_list, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
            for l in &labels {
                let t = wide(l);
                SendMessageW(self.preset_list, LB_ADDSTRING, WPARAM(0), LPARAM(t.as_ptr() as isize));
            }
        }
        let pos = select.and_then(|u| self.preset_view.iter().position(|v| v == u)).or(if self.searching { Some(0) } else { None });
        self.select_preset_pos(pos);
    }

    fn select_preset_pos(&self, pos: Option<usize>) {
        unsafe {
            SendMessageW(self.preset_list, LB_SETCURSEL, WPARAM(pos.unwrap_or(usize::MAX)), LPARAM(0));
        }
        self.show_preset_description();
    }

    fn show_all_presets(&mut self) {
        self.searching = false;
        let all = self.presets.iter().map(|p| p.uid.clone()).collect();
        let current = self.current_preset.clone();
        self.set_preset_view(all, Some(&current));
    }

    fn selected_preset(&self) -> Option<String> {
        let sel = unsafe { SendMessageW(self.preset_list, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
        usize::try_from(sel).ok().and_then(|p| self.preset_view.get(p)).cloned()
    }

    fn show_preset_description(&self) {
        let text = self
            .selected_preset()
            .and_then(|u| self.presets.iter().find(|p| p.uid == u))
            .map(|p| p.description.clone())
            .unwrap_or_default();
        let t = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
        unsafe {
            let _ = SetWindowTextW(self.preset_desc, PCWSTR(t.as_ptr()));
        }
    }

    /// Moving in the list: describe the preset, and load it after a short pause (so arrowing
    /// through the list stays quick).
    fn on_preset_chosen(&mut self) {
        self.show_preset_description();
        if self.unsaved_hold {
            return;
        }
        if let Some(uid) = self.selected_preset() {
            self.preset_pending = Some((uid, std::time::Instant::now()));
        }
    }

    /// The plug-in reports its current preset (after loading, or changed elsewhere).
    fn on_current_preset(&mut self, uid: &str) {
        self.current_preset = uid.to_string();
        // Follow it in the list, unless the user is still choosing.
        if self.presets_open() && self.preset_pending.is_none() {
            if let Some(pos) = self.preset_view.iter().position(|u| u == uid) {
                self.select_preset_pos(Some(pos));
            }
        }
    }

    fn search_text(&self) -> String {
        unsafe {
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(self.search_edit, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
        }
    }

    /// Show search results in the list and move there.
    fn show_results(&mut self, hits: Vec<crate::search::Hit>) {
        self.searching = true;
        self.set_preset_view(hits.into_iter().map(|h| h.uid).collect(), None);
        unsafe {
            let _ = SetFocus(self.preset_list);
        }
    }

    /// Without a search index: presets whose name contains the text.
    fn filter_presets_by_name(&mut self, text: &str) -> usize {
        let t = text.to_lowercase();
        let uids: Vec<String> = self.presets.iter().filter(|p| p.name.to_lowercase().contains(&t)).map(|p| p.uid.clone()).collect();
        let n = uids.len();
        self.searching = true;
        self.set_preset_view(uids, None);
        if n > 0 {
            unsafe {
                let _ = SetFocus(self.preset_list);
            }
        }
        n
    }

    /// From the timer: load the chosen preset once the selection has settled.
    fn load_pending_preset(&mut self) {
        if let Some((uid, at)) = &self.preset_pending {
            if at.elapsed() >= PRESET_DELAY {
                self.session.load_preset(uid, false);
                self.preset_pending = None;
            }
        }
    }

    fn chain_summary(&self) -> String {
        if self.presets_only {
            return String::new();
        }
        profile::chain_summary(self.plugin, &self.controls)
    }
}

/// The choice picker: a window listing a control's choices grouped by UA's categories, with
/// UA's descriptions, like the gallery in the plug-in's window.
struct Picker {
    win: HWND,
    tree: HWND,
    desc: HWND,
    control: usize,
    /// Each tree item and the choice it stands for (None for a category).
    items: Vec<(HTREEITEM, Option<usize>)>,
}

impl Dialog {
    /// Which of our windows `hwnd` belongs to (for dialog keys).
    fn top_for(&self, hwnd: HWND) -> Option<HWND> {
        let within = |w: HWND| !w.is_invalid() && (hwnd == w || unsafe { IsChild(w, hwnd).as_bool() });
        if let Some(p) = &self.picker {
            if within(p.win) {
                return Some(p.win);
            }
        }
        if self.presets_open() && within(self.presets_win) {
            return Some(self.presets_win);
        }
        if self.slots_open() && within(self.slots_win) {
            return Some(self.slots_win);
        }
        if self.mseg_open() && within(self.mseg.win) {
            return Some(self.mseg.win);
        }
        within(self.hwnd).then_some(self.hwnd)
    }

    /// Enter on an item: open the picker on a slot, on a top-level choice with several
    /// options (amp, cab), or on any choice UA describes. Returns false if there is nothing to pick here.
    fn open_picker(&mut self) -> windows::core::Result<bool> {
        let Some(row) = self.selected_row().cloned() else { return Ok(false) };
        // Enter on Opal's "Multi-Seg 1/2" or Anthem's "Sequencer" opens the step grid editor.
        let grid = match row.special {
            Some(profile::Special::Mseg(e)) => Some(profile::Grid::Mseg(e)),
            Some(profile::Special::Seq) => Some(profile::Grid::Seq),
            _ => None,
        };
        if let Some(grid) = grid {
            unsafe {
                let _ = PostMessageW(self.hwnd, WM_APP_MSEG, WPARAM(grid.code() * 100), LPARAM(0));
            }
            return Ok(true);
        }
        let Some(ci) = row.control else { return Ok(false) };
        let c = self.controls[ci].clone();
        // UA describes Paradise's effects, amps and cabs; Electra's page has no descriptions,
        // so its slots and amp model get a plain list of the choices.
        let described = c.string_values.iter().any(|v| self.catalog.contains_key(v));
        let plain = row.slot.is_some() || (row.depth == 0 && c.string_values.len() > 2);
        if !c.is_choice() || !(described || plain) {
            return Ok(false);
        }
        // Which slot holds each effect, for "in slot N".
        let mut used_in: std::collections::HashMap<String, u8> = std::collections::HashMap::new();
        if let Some(slot) = row.slot {
            for n in 1..=slot.section.slots() {
                if n == slot.n {
                    continue;
                }
                let id = format!("{}_{n}", slot.section.id());
                if let Some(o) = self.controls.iter().find(|x| x.id == id) {
                    used_in.insert(o.string_value.clone(), n);
                }
            }
        }
        let what = match row.slot {
            Some(s) => format!("{} slot {}", s.section.spoken(), s.n),
            None => row.label.clone().unwrap_or_else(|| c.name.clone()),
        };
        // Categories in order of first appearance; a choice can be in several. Choices
        // without a category ("None") go at the top level.
        let mut cats: Vec<(String, Vec<usize>)> = Vec::new();
        let mut loose: Vec<usize> = Vec::new();
        for (i, v) in c.string_values.iter().enumerate() {
            match self.catalog.get(v).map(|e| e.categories.clone()).filter(|c| !c.is_empty()) {
                None => loose.push(i),
                Some(names) => {
                    for cat in names {
                        match cats.iter_mut().find(|(n, _)| *n == cat) {
                            Some((_, list)) => list.push(i),
                            None => cats.push((cat, vec![i])),
                        }
                    }
                }
            }
        }
        let current = c.choice_index();
        unsafe {
            let class = register_class()?;
            let title = wide(&format!("Choose for {what} - UAD Access"));
            let win = CreateWindowExW(
                WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
                class,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                420,
                480,
                self.hwnd,
                None,
                HINSTANCE(host::context().h_instance() as *mut _),
                None,
            )?;
            let none = WINDOW_EX_STYLE::default();
            let ss = WINDOW_STYLE(0);
            child(win, w!("STATIC"), "&Choices:", ss, none, -1, (10, 8, 385, 18))?;
            let tree = child(
                win,
                w!("SysTreeView32"),
                "",
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS),
                WS_EX_CLIENTEDGE,
                ID_PICK_TREE,
                (10, 28, 385, 270),
            )?;
            child(win, w!("STATIC"), "&Description:", ss, none, -1, (10, 306, 200, 18))?;
            let desc = child(
                win,
                w!("EDIT"),
                "",
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32),
                WS_EX_CLIENTEDGE,
                ID_PICK_DESC,
                (10, 326, 385, 80),
            )?;
            child(win, w!("BUTTON"), "C&hoose", WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32), none, IDOK.0, (10, 414, 90, 26))?;
            child(win, w!("BUTTON"), "Cancel", WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32), none, IDCANCEL.0, (305, 414, 90, 26))?;

            let mut items = Vec::new();
            let mut select: Option<(HTREEITEM, HTREEITEM)> = None;
            let insert = |parent: HTREEITEM, text: &str| -> HTREEITEM {
                let mut t = wide(text);
                let ins = TVINSERTSTRUCTW {
                    hParent: parent,
                    hInsertAfter: TVI_LAST,
                    Anonymous: TVINSERTSTRUCTW_0 {
                        itemex: TVITEMEXW { mask: TVIF_TEXT, pszText: windows::core::PWSTR(t.as_mut_ptr()), ..Default::default() },
                    },
                };
                HTREEITEM(SendMessageW(tree, TVM_INSERTITEMW, WPARAM(0), LPARAM(&ins as *const _ as isize)).0)
            };
            let groups = std::iter::once((None, &loose)).chain(cats.iter().map(|(n, l)| (Some(n), l)));
            for (cat, list) in groups {
                let h = match cat {
                    Some(cat) => {
                        let h = insert(TVI_ROOT, &format!("{cat}, {}", list.len()));
                        items.push((h, None));
                        h
                    }
                    None => TVI_ROOT,
                };
                for &i in list {
                    let label = &c.string_values[i];
                    let mut text = label.clone();
                    if Some(i) == current {
                        text.push_str(", current");
                    } else if let Some(n) = used_in.get(label).filter(|_| label != "None") {
                        text.push_str(&format!(", in slot {n}"));
                    }
                    let item = insert(h, &text);
                    items.push((item, Some(i)));
                    if Some(i) == current && select.is_none() {
                        select = Some((h, item));
                    }
                }
            }
            let picker = Picker { win, tree, desc, control: ci, items };
            if let Some((cat, item)) = select {
                if cat != TVI_ROOT {
                    SendMessageW(tree, TVM_EXPAND, WPARAM(TVE_EXPAND.0 as usize), LPARAM(cat.0));
                }
                SendMessageW(tree, TVM_SELECTITEM, WPARAM(TVGN_CARET as usize), LPARAM(item.0));
            }
            self.picker = Some(picker);
            self.picker_describe();
            let _ = ShowWindow(win, SW_SHOW);
            let _ = SetForegroundWindow(win);
            let _ = SetFocus(tree);
        }
        Ok(true)
    }

    /// The picker's selected choice (None on a category).
    fn picker_choice(&self) -> Option<usize> {
        let p = self.picker.as_ref()?;
        let h = unsafe { SendMessageW(p.tree, TVM_GETNEXTITEM, WPARAM(TVGN_CARET as usize), LPARAM(0)).0 };
        p.items.iter().find(|(i, _)| i.0 == h).and_then(|(_, c)| *c)
    }

    fn picker_describe(&self) {
        let Some(p) = &self.picker else { return };
        let label = self.picker_choice().map(|i| self.controls[p.control].string_values[i].clone());
        let text = label
            .as_deref()
            .and_then(|l| self.catalog.get(l).map(|e| (l, e)))
            .map(|(l, e)| {
                // UA's text for "None" is mouse help for their gallery.
                if l == "None" {
                    return "Empties the slot.".to_string();
                }
                let mut t = e.description.clone();
                if !e.tags.trim().is_empty() {
                    t.push_str(&format!("\r\nTags: {}", e.tags.trim()));
                }
                t
            })
            .unwrap_or_default();
        let w = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
        unsafe {
            let _ = SetWindowTextW(p.desc, PCWSTR(w.as_ptr()));
        }
    }

    /// Choose: set the control to the picked choice (by name, read back and spoken like
    /// "Type a value"). On a category, Enter opens or closes it instead.
    fn picker_choose(&mut self) {
        let Some(p) = &self.picker else { return };
        let (tree, control) = (p.tree, p.control);
        match self.picker_choice() {
            Some(i) => {
                let label = self.controls[control].string_values[i].clone();
                let id = self.controls[control].id.clone();
                self.close_picker();
                self.session.typed(&id, label);
            }
            None => unsafe {
                let h = SendMessageW(tree, TVM_GETNEXTITEM, WPARAM(TVGN_CARET as usize), LPARAM(0)).0;
                SendMessageW(tree, TVM_EXPAND, WPARAM(TVE_TOGGLE.0 as usize), LPARAM(h));
            },
        }
    }

    fn close_picker(&mut self) {
        if let Some(p) = self.picker.take() {
            unsafe {
                let _ = DestroyWindow(p.win);
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(self.list);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum SlotKey {
    Power,
    Empty,
    Move(i32),
}

/// Called from REAPER's timer: results of changes, and changes made elsewhere.
pub fn on_timer() {
    let Some((say, lost)) = with_dialog(|d| {
        d.load_pending_preset();
        let events = d.session.events();
        if events.is_empty() {
            (Vec::new(), false)
        } else {
            d.on_events(events)
        }
    }) else {
        return;
    };
    for s in say {
        host::speak(&s);
    }
    if lost {
        close();
        host::speak("Lost the connection to the plug-in. Closed its controls window.");
    }
}

// ------------------------------------------------------------------ messages and keys

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            match (id, code) {
                (ID_FILTER, EN_CHANGE) => {
                    with_dialog(|d| d.fill_list(Some(0)));
                }
                (ID_PRESET_LIST, LBN_SELCHANGE) => {
                    with_dialog(|d| d.on_preset_chosen());
                }
                (ID_OPEN_PRESETS, BN_CLICKED) => {
                    let _ = PostMessageW(hwnd, WM_APP_PRESETS, WPARAM(0), LPARAM(0));
                }
                (ID_OPEN_SLOTS, BN_CLICKED) => {
                    let _ = PostMessageW(hwnd, WM_APP_SLOTS, WPARAM(0), LPARAM(0));
                }
                (ID_SLOT_FILTER, EN_CHANGE) => {
                    with_dialog(|d| d.fill_slot_controls());
                }
                (ID_SLOT_ASSIGN, BN_CLICKED) => {
                    if let Some(Some(say)) = with_dialog(|d| d.assign_slot()) {
                        host::speak(&say);
                    }
                }
                (ID_SLOT_CLEAR, BN_CLICKED) => {
                    if let Some(Some(say)) = with_dialog(|d| d.clear_slot()) {
                        host::speak(&say);
                    }
                }
                (ID_MSEG_ALL | ID_MSEG_END | ID_MSEG_COPY | ID_MSEG_TEMPLATE | ID_MSEG_SUMMARY | ID_MSEG_COPY_ROW | ID_MSEG_PASTE_ROW, BN_CLICKED) => {
                    let say = with_dialog(|d| match id {
                        ID_MSEG_ALL => d.mseg_set_all(),
                        ID_MSEG_END => d.mseg_end_here(),
                        ID_MSEG_COPY => d.mseg_copy(),
                        ID_MSEG_TEMPLATE => d.mseg_template(),
                        ID_MSEG_COPY_ROW => d.mseg_copy_row(),
                        ID_MSEG_PASTE_ROW => d.mseg_paste_row(),
                        _ => d.mseg.grid.summary(&d.controls),
                    });
                    if let Some(say) = say.filter(|s| !s.is_empty()) {
                        host::speak(&say);
                    }
                }
                // Enter in the Multi-Seg editor: Type a value applies; elsewhere nothing.
                (x, _) if x == IDOK.0 && with_dialog(|d| d.mseg.win == hwnd).unwrap_or(false) => {
                    with_dialog(|d| {
                        if GetFocus() == d.mseg.value {
                            d.mseg_typed();
                            unsafe { SendMessageW(d.mseg.value, EM_SETSEL, WPARAM(0), LPARAM(-1)) };
                        }
                    });
                }
                // Enter in the Automation slots window (list or filter): assign.
                (x, _) if x == IDOK.0 && with_dialog(|d| d.slots_win == hwnd).unwrap_or(false) => {
                    if let Some(Some(say)) = with_dialog(|d| d.assign_slot()) {
                        host::speak(&say);
                    }
                }
                (ID_SAVE_PRESET, BN_CLICKED) => {
                    // REAPER's own input box; modal, so outside any borrow.
                    if let Some(name) = ask_preset_name() {
                        with_dialog(|d| d.session.save_preset(name));
                    }
                }
                (x, _) if x == IDOK.0 && with_dialog(|d| d.picker.as_ref().is_some_and(|p| p.win == hwnd)).unwrap_or(false) => {
                    with_dialog(|d| d.picker_choose());
                }
                (x, _) if x == IDOK.0 => {
                    let search = with_dialog(|d| {
                        if GetFocus() == d.value_edit {
                            d.apply_typed();
                            unsafe { SendMessageW(d.value_edit, EM_SETSEL, WPARAM(0), LPARAM(-1)) };
                            None
                        } else if GetFocus() == d.search_edit {
                            let query = d.search_text();
                            if query.is_empty() {
                                d.show_all_presets();
                                unsafe {
                                    let _ = SetFocus(d.preset_list);
                                }
                                Some(Err(format!("All {} presets.", d.presets.len())))
                            } else if let Some(dir) = d.search_dir.clone() {
                                Some(Ok((query, dir)))
                            } else {
                                let n = d.filter_presets_by_name(&query);
                                Some(Err(if n == 0 { "No presets found.".into() } else { format!("{n} presets.") }))
                            }
                        } else {
                            None
                        }
                    });
                    match search {
                        Some(Some(Ok((query, dir)))) => start_search(query, dir),
                        Some(Some(Err(say))) => host::speak(&say),
                        _ => {}
                    }
                }
                (x, _) if x == IDCANCEL.0 => {
                    let _ = PostMessageW(hwnd, close_message(hwnd), WPARAM(0), LPARAM(0));
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_LIST as usize && hdr.code == TVN_SELCHANGEDW {
                with_dialog(|d| d.on_select());
            }
            if hdr.idFrom == ID_PICK_TREE as usize && hdr.code == TVN_SELCHANGEDW {
                with_dialog(|d| d.picker_describe());
            }
            if hdr.code == LVN_ITEMCHANGED && (hdr.idFrom == ID_MSEG_LIST as usize || hdr.idFrom == ID_MSEG_SETTINGS as usize) {
                let settings = hdr.idFrom == ID_MSEG_SETTINGS as usize;
                with_dialog(|d| d.mseg_selection_changed(settings));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = PostMessageW(hwnd, close_message(hwnd), WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_APP_PRESETS => {
            if let Some(Err(e)) = with_dialog(|d| d.open_presets()) {
                host::speak(&format!("Could not open the Presets window: {e}"));
            }
            LRESULT(0)
        }
        WM_APP_CLOSE_PICKER => {
            with_dialog(|d| d.close_picker());
            LRESULT(0)
        }
        WM_APP_CLOSE_PRESETS => {
            // Without a controls window to go back to, close everything.
            if with_dialog(|d| d.presets_only).unwrap_or(false) {
                close();
                return LRESULT(0);
            }
            with_dialog(|d| d.close_presets());
            LRESULT(0)
        }
        WM_APP_SLOTS => {
            if let Some(Err(e)) = with_dialog(|d| d.open_slots()) {
                host::speak(&format!("Could not open the Automation slots window: {e}"));
            }
            LRESULT(0)
        }
        WM_APP_CLOSE_SLOTS => {
            with_dialog(|d| d.close_slots());
            LRESULT(0)
        }
        WM_APP_MSEG => {
            let (grid, select) = (profile::Grid::from_code(wparam.0 / 100), wparam.0 % 100);
            if let Some(grid) = grid {
                if let Some(Err(err)) = with_dialog(|d| d.open_mseg(grid, select)) {
                    host::speak(&format!("Could not open the {} editor: {err}", grid.title()));
                }
            }
            LRESULT(0)
        }
        WM_APP_CLOSE_MSEG => {
            with_dialog(|d| d.close_mseg());
            LRESULT(0)
        }
        // Closing is deferred to here so it never happens while the dialog is in use.
        WM_APP_CLOSE => {
            close();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Escape or Close in the Presets window closes only that window.
fn close_message(hwnd: HWND) -> u32 {
    if with_dialog(|d| d.picker.as_ref().is_some_and(|p| p.win == hwnd)).unwrap_or(false) {
        WM_APP_CLOSE_PICKER
    } else if with_dialog(|d| d.presets_win == hwnd).unwrap_or(false) {
        WM_APP_CLOSE_PRESETS
    } else if with_dialog(|d| d.slots_win == hwnd).unwrap_or(false) {
        WM_APP_CLOSE_SLOTS
    } else if with_dialog(|d| d.mseg.win == hwnd).unwrap_or(false) {
        WM_APP_CLOSE_MSEG
    } else {
        WM_APP_CLOSE
    }
}

thread_local! {
    static SAY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Queue text to speak once the key has been handled.
fn push_say(text: String) -> i32 {
    SAY.with(|s| s.borrow_mut().push(text));
    0
}

/// Run a preset search on a worker thread (the first search loads the plug-in's model, ~45 MB).
fn start_search(query: String, dir: std::path::PathBuf) {
    if query.is_empty() {
        return host::speak("Type a description first.");
    }
    host::speak("Searching");
    task::spawn(
        move || -> Result<Vec<crate::search::Hit>, String> {
            let model = crate::search::model(&dir).map_err(|e| format!("The plug-in's search model could not be read: {e}"))?;
            let index = crate::search::index(&dir)?;
            Ok(index.search(&model, &query))
        },
        |result| {
            let say = with_dialog(|d| match result {
                Ok(hits) if hits.is_empty() => "No presets found.".to_string(),
                Ok(hits) => {
                    let n = hits.len();
                    let first = hits[0].name.clone();
                    d.show_results(hits);
                    format!("{n} results. {first}")
                }
                Err(e) => e,
            });
            if let Some(text) = say {
                host::speak(&text);
            }
        },
    );
}

/// Ask for a new preset's name with REAPER's standard input box.
fn ask_preset_name() -> Option<String> {
    let mut buf = vec![0u8; 512];
    let ok = unsafe {
        host::reaper().GetUserInputs(
            c"Save preset as".as_ptr(),
            1,
            c"Preset name:,extrawidth=150".as_ptr(),
            buf.as_mut_ptr() as *mut std::ffi::c_char,
            buf.len() as i32,
        )
    };
    if !ok {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

fn key_down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

/// REAPER's accelerator hook. REAPER sees keystrokes before our window does, so this is
/// where our keys are handled (OSARA's Parameters dialog does the same).
/// Returns 0 = not ours, 1 = handled, -1 = let the window have it.
pub fn translate_accel(msg: &MSG) -> i32 {
    let r = with_dialog(|d| {
        let Some(top) = d.top_for(msg.hwnd) else { return 0 };
        let in_presets = top == d.presets_win;
        if msg.message == WM_KEYDOWN {
            let vk = msg.wParam.0 as u16;
            let ctrl = key_down(VK_CONTROL.0);
            let alt = key_down(VK_MENU.0);
            let modified = ctrl || alt;
            let shift = key_down(VK_SHIFT.0);
            // A multi-line edit box keeps Tab for itself; in the read-only description, Tab and
            // Shift+Tab move on like everywhere else.
            let in_desc = msg.hwnd == d.preset_desc || d.picker.as_ref().is_some_and(|p| p.desc == msg.hwnd);
            if vk == VK_TAB.0 && !ctrl && !alt && in_desc {
                unsafe {
                    if let Ok(next) = GetNextDlgTabItem(top, msg.hwnd, shift) {
                        let _ = SetFocus(next);
                    }
                }
                return 1;
            }
            // Enter in the preset list: load that preset now (past an unsaved-changes warning).
            if vk == VK_RETURN.0 && !modified && !shift && msg.hwnd == d.preset_list {
                d.load_selected_preset();
                return 1;
            }
            // Enter on a slot, the amp or the cab: the choice picker.
            if vk == VK_RETURN.0 && !modified && !shift && msg.hwnd == d.list {
                match d.open_picker() {
                    Ok(true) => return 1,
                    Ok(false) => {}
                    Err(e) => return 3_000 + push_say(format!("Could not open the picker: {e}")),
                }
            }
            // Ctrl+T anywhere in the controls window: tuner on/off.
            if ctrl && !shift && !alt && vk == b'T' as u16 && top == d.hwnd {
                if let Some(id) = d.controls.iter().find(|c| c.id == "tuner_power").map(|c| c.id.clone()) {
                    d.session.adjust(&id, Adjust::Toggle, Origin::List);
                    return 1;
                }
            }
            // Ctrl+P in the controls window: the Presets window.
            if ctrl && !shift && !alt && vk == b'P' as u16 && !in_presets {
                unsafe {
                    let _ = PostMessageW(d.hwnd, WM_APP_PRESETS, WPARAM(0), LPARAM(0));
                }
                return 1;
            }
            // The Multi-Seg editor's lists.
            if d.mseg_open() && (msg.hwnd == d.mseg.list || msg.hwnd == d.mseg.settings) && !alt {
                let settings = msg.hwnd == d.mseg.settings;
                let step = |up: bool| if shift { Adjust::Big(if up { 1 } else { -1 }) } else { Adjust::Step(if up { 1 } else { -1 }) };
                let adj = match vk {
                    x if ctrl && (x == VK_UP.0 || x == VK_RIGHT.0) => Some(step(true)),
                    x if ctrl && (x == VK_DOWN.0 || x == VK_LEFT.0) => Some(step(false)),
                    _ => None,
                };
                if let Some(adj) = adj {
                    if let Some(id) = d.mseg_target(settings) {
                        d.session.adjust(&id, adj, Origin::Editor);
                    }
                    return 1;
                }
                // Left/Right in the segments: the column.
                if !ctrl && !shift && !settings && (vk == VK_LEFT.0 || vk == VK_RIGHT.0) {
                    let say = d.mseg_column(if vk == VK_RIGHT.0 { 1 } else { -1 });
                    return 3_000 + push_say(say);
                }
                if !ctrl && !shift && vk == VK_F2.0 {
                    d.mseg_edit();
                    return 1;
                }
                // Ctrl+C / Ctrl+V in the grid: copy and paste a row.
                if ctrl && !shift && !settings && (vk == b'C' as u16 || vk == b'V' as u16) {
                    let say = if vk == b'C' as u16 { d.mseg_copy_row() } else { d.mseg_paste_row() };
                    return if say.is_empty() { 1 } else { 3_000 + push_say(say) };
                }
                // Space on a sequencer step: on or off.
                if !ctrl && !shift && !settings && vk == VK_SPACE.0 && d.mseg.grid == profile::Grid::Seq {
                    d.mseg_toggle_step();
                    return 1;
                }
            }
            // Ctrl+Shift+C in the Multi-Seg editor: its summary.
            if ctrl && shift && !alt && vk == b'C' as u16 && d.mseg_open() && top == d.mseg.win {
                return 3_000 + push_say(d.mseg.grid.summary(&d.controls));
            }
            // Ctrl+M in the controls window: the Automation slots window.
            if ctrl && !shift && !alt && vk == b'M' as u16 && top == d.hwnd {
                unsafe {
                    let _ = PostMessageW(d.hwnd, WM_APP_SLOTS, WPARAM(0), LPARAM(0));
                }
                return 1;
            }
            // Delete on a slot of the Automation slots window: clear it.
            if vk == VK_DELETE.0 && !modified && !shift && msg.hwnd == d.slot_list && d.slots_open() {
                if let Some(say) = d.clear_slot() {
                    return 3_000 + push_say(say);
                }
                return 1;
            }
            // Ctrl+J: the output meter; Ctrl+Shift+J: all the plug-in's meters (as OSARA's J).
            if ctrl && !alt && vk == b'J' as u16 {
                d.session.meters(shift);
                return 1;
            }
            // Ctrl+Shift+C anywhere in the window: the whole chain.
            if ctrl && shift && !alt && vk == b'C' as u16 {
                return 3_000 + push_say(d.chain_summary());
            }
            // Space on a note of Vocal Tune's custom scale: toggle it.
            if msg.hwnd == d.list && !alt && !ctrl && !shift && vk == VK_SPACE.0 && d.set_note(None) {
                return 1;
            }
            // Slot keys, in the list.
            if msg.hwnd == d.list && !alt {
                let key = match vk {
                    x if x == VK_SPACE.0 && !ctrl && !shift => Some(SlotKey::Power),
                    x if x == VK_DELETE.0 && !ctrl && !shift => Some(SlotKey::Empty),
                    x if x == VK_UP.0 && ctrl && !shift => Some(SlotKey::Move(-1)),
                    x if x == VK_DOWN.0 && ctrl && !shift => Some(SlotKey::Move(1)),
                    _ => None,
                };
                let on_slot = d.selected_slot_row().is_some();
                if let (Some(key), true) = (key, on_slot) {
                    if let Some(text) = d.slot_key(key) {
                        return 3_000 + push_say(text);
                    }
                    return 1;
                }
            }
            let adj = if msg.hwnd == d.slider && !modified {
                match vk {
                    x if x == VK_UP.0 || x == VK_RIGHT.0 => Some(Adjust::Step(1)),
                    x if x == VK_DOWN.0 || x == VK_LEFT.0 => Some(Adjust::Step(-1)),
                    x if x == VK_PRIOR.0 => Some(Adjust::Big(1)),
                    x if x == VK_NEXT.0 => Some(Adjust::Big(-1)),
                    x if x == VK_HOME.0 => Some(Adjust::Min),
                    x if x == VK_END.0 => Some(Adjust::Max),
                    _ => None,
                }
            } else if msg.hwnd == d.list && ctrl && !alt {
                // In the tree, Left/Right open and close branches; Ctrl+Left/Right change the
                // selected item's value. Shift = big step.
                match vk {
                    x if x == VK_RIGHT.0 => Some(if shift { Adjust::Big(1) } else { Adjust::Step(1) }),
                    x if x == VK_LEFT.0 => Some(if shift { Adjust::Big(-1) } else { Adjust::Step(-1) }),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(adj) = adj {
                let origin = if msg.hwnd == d.slider { Origin::Slider } else { Origin::List };
                if d.current.is_none() && !d.on_note_row() {
                    // A custom-scale list heading: say how to edit it.
                    let list = matches!(d.selected_row().and_then(|r| r.notes), Some((_, None)));
                    let hint = if list {
                        "Open the list with Right arrow to change single notes, or type note names in Type a value."
                    } else {
                        "This item has no value."
                    };
                    return 3_000 + push_say(hint.into());
                }
                // The result is spoken when it comes back (on_timer).
                d.adjust(adj, origin);
                return 1;
            }
        }
        2 // Tab, Enter, Escape, typing: dialog navigation, done below outside the borrow.
    });
    match r {
        // Something to say right away; spoken outside the borrow.
        Some(x) if x >= 3_000 => {
            for text in SAY.with(|s| std::mem::take(&mut *s.borrow_mut())) {
                host::speak(&text);
            }
            1
        }
        Some(2) => {
            // IsDialogMessage may call back into wnd_proc (Enter, Escape, list selection),
            // which needs the dialog, so it must run after with_dialog has returned.
            let hwnd = DIALOG.with(|g| {
                g.try_borrow().ok().and_then(|g| {
                    g.as_ref().map(|d| {
                        d.top_for(msg.hwnd).unwrap_or(d.hwnd)
                    })
                })
            });
            match hwnd {
                Some(h) if unsafe { IsDialogMessageW(h, msg).as_bool() } => 1,
                Some(_) => -1,
                None => 0,
            }
        }
        Some(x) => x,
        None => 0,
    }
}
