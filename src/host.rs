//! Everything that talks to REAPER (and to OSARA through REAPER): the global API handle,
//! speech, and working out which UA plug-in the user means.
//! All of it runs on REAPER's main thread.

use reaper_low::{raw, PluginContext, Reaper};
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::OnceLock;

struct Globals {
    reaper: Reaper,
    context: PluginContext,
}
// Only ever touched from REAPER's main thread.
unsafe impl Send for Globals {}
unsafe impl Sync for Globals {}

static GLOBALS: OnceLock<Globals> = OnceLock::new();

pub fn init(context: PluginContext) {
    let reaper = Reaper::load(context);
    let _ = GLOBALS.set(Globals { reaper, context });
}

pub fn reaper() -> &'static Reaper {
    &GLOBALS.get().expect("host not initialised").reaper
}

pub fn context() -> &'static PluginContext {
    &GLOBALS.get().expect("host not initialised").context
}

pub fn main_hwnd() -> raw::HWND {
    match context().type_specific() {
        reaper_low::TypeSpecificPluginContext::Extension(e) => e.hwnd_main(),
        _ => std::ptr::null_mut(),
    }
}

/// Read a string from a REAPER "buffer out" function.
pub fn read_buf(size: usize, f: impl FnOnce(*mut c_char, c_int) -> bool) -> Option<String> {
    let mut buf = vec![0u8; size];
    if !f(buf.as_mut_ptr() as *mut c_char, size as c_int) {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) };
    Some(s.to_string_lossy().into_owned())
}

// ------------------------------------------------------------------ log

/// Append a line to %TEMP%\uad-access\log.txt, so a failure that makes no sound can still
/// be diagnosed. Cleared each time REAPER starts.
pub fn log(line: &str) {
    use std::io::Write;
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let dir = std::env::temp_dir().join("uad-access");
    let _ = std::fs::create_dir_all(&dir);
    let fresh = !STARTED.swap(true, std::sync::atomic::Ordering::Relaxed);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!fresh)
        .truncate(fresh)
        .open(dir.join("log.txt"));
    if let Ok(mut f) = file {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() % 1_000_000)
            .unwrap_or(0);
        let _ = writeln!(f, "{t:>6} {line}");
    }
}

// ------------------------------------------------------------------ speech

type OutputMessage = unsafe extern "C" fn(*const c_char);

/// Speak (and braille) a message through OSARA. OSARA registers this API when it loads,
/// possibly after us, so look it up each time until found.
pub fn speak(text: &str) {
    static FUNC: OnceLock<OutputMessage> = OnceLock::new();
    let f = match FUNC.get() {
        Some(f) => *f,
        None => {
            let p = unsafe { context().GetFunc(c"osara_outputMessage".as_ptr()) };
            if p.is_null() {
                log(&format!("no OSARA, could not speak: {text}"));
                return; // OSARA not installed: nothing we can do.
            }
            let f: OutputMessage = unsafe { std::mem::transmute(p) };
            let _ = FUNC.set(f);
            f
        }
    };
    log(&format!("speak: {text}"));
    if let Ok(c) = CString::new(text.replace('\0', "")) {
        unsafe { f(c.as_ptr()) };
    }
}

// ------------------------------------------------------------------ target plug-in

/// REAPER's offset for a track's input FX (record FX; on the master track, monitoring FX) in
/// the TrackFX_ functions.
pub const INPUT_FX: c_int = 0x0100_0000;

/// A UA plug-in in the REAPER project, as REAPER sees it.
#[derive(Clone, Debug)]
pub struct TargetFx {
    pub track: *mut raw::MediaTrack,
    /// REAPER's FX index; input FX (record FX) have INPUT_FX added, as REAPER's API expects.
    pub fx: c_int,
    /// 0 = master, otherwise 1-based track number.
    pub track_number: i32,
    pub track_name: String,
    pub fx_name: String,
    /// The UA plug-in id, from the plug-in file name: uaudio_176.vst3 -> "uaudio_176".
    pub plugin_id: String,
    pub guid: String,
}

/// What a worker thread needs to know about the target FX (TargetFx holds REAPER pointers,
/// which must stay on the main thread).
#[derive(Clone, Debug)]
pub struct Wanted {
    pub plugin_id: String,
    pub guid: String,
    pub fx_name: String,
    /// REAPER's parameters: (name, normalized, formatted).
    pub host_params: Vec<(String, f64, String)>,
}

impl TargetFx {
    pub fn wanted(&self) -> Wanted {
        Wanted {
            plugin_id: self.plugin_id.clone(),
            guid: self.guid.clone(),
            fx_name: self.fx_name.clone(),
            host_params: host_params(self),
        }
    }

    pub fn describe(&self) -> String {
        let track = if self.track_number == 0 {
            "master track".to_string()
        } else if self.track_name.is_empty() {
            format!("track {}", self.track_number)
        } else {
            format!("track {} {}", self.track_number, self.track_name)
        };
        let chain = if self.track_number == 0 && self.fx & INPUT_FX != 0 {
            ", monitoring FX"
        } else if self.fx & INPUT_FX != 0 {
            ", input FX"
        } else {
            ""
        };
        format!("{}, {}{chain}", self.fx_name, track)
    }
}

/// UA plug-in id from REAPER's "fx_ident", e.g. "C:\...\VST3\uaudio_176.vst3" -> "uaudio_176".
/// All 79 installed UA VST3s follow this naming (checked against the VST3 folder).
pub fn plugin_id_from_ident(ident: &str) -> Option<String> {
    let file = ident.rsplit(['\\', '/']).next()?;
    let file = file.split('<').next()?; // shell plug-ins append "<id"
    let stem = file.strip_suffix(".vst3").or_else(|| file.strip_suffix(".dll"))?;
    stem.starts_with("uaudio_").then(|| stem.to_string())
}

/// A supported UA plug-in (Paradise Guitar Studio 1 or 2, Electra 88, Waterfall B3, Minimoog, Ravel, PolyMAX, Opal, Anthem, Topline Vocal Suite, Topline Vocal Tune) from "fx_ident"; others are not ours.
fn supported_id(ident: &str) -> Option<String> {
    plugin_id_from_ident(ident).filter(|id| crate::profile::is_supported(id))
}

fn describe_fx(track: *mut raw::MediaTrack, fx: c_int, any: bool) -> Option<TargetFx> {
    let r = reaper();
    unsafe {
        let ident = read_buf(4096, |b, n| {
            r.TrackFX_GetNamedConfigParm(track, fx, c"fx_ident".as_ptr(), b, n)
        })?;
        let plugin_id = if any { plugin_id_from_ident(&ident)? } else { supported_id(&ident)? };
        let fx_name = read_buf(512, |b, n| r.TrackFX_GetFXName(track, fx, b, n)).unwrap_or_default();
        let track_name = read_buf(512, |b, n| r.GetTrackName(track, b, n)).unwrap_or_default();
        let track_number = r.GetMediaTrackInfo_Value(track, c"IP_TRACKNUMBER".as_ptr()) as i32;
        let guid_ptr = r.TrackFX_GetFXGUID(track, fx);
        let mut g = [0u8; 64];
        if !guid_ptr.is_null() {
            r.guidToString(guid_ptr, g.as_mut_ptr() as *mut c_char);
        }
        let guid = CStr::from_ptr(g.as_ptr() as *const c_char).to_string_lossy().into_owned();
        Some(TargetFx {
            track,
            fx,
            track_number: track_number.max(0),
            // REAPER names unnamed tracks "Track N"; drop that so we don't say it twice.
            track_name: if track_name == format!("Track {track_number}") { String::new() } else { track_name },
            fx_name,
            plugin_id,
            guid,
        })
    }
}

/// Which supported UA plug-in the user means:
/// 1. the FX whose window has focus (or is still open), if it is supported;
/// 2. otherwise the first supported one on the first selected track: its FX, then its input FX.
pub fn find_target() -> Result<TargetFx, String> {
    find_ua(false)
}

/// The same for any UA plug-in, supported or not (the meter actions).
pub fn find_any_ua() -> Result<TargetFx, String> {
    find_ua(true)
}

fn find_ua(any: bool) -> Result<TargetFx, String> {
    let r = reaper();
    unsafe {
        let (mut tn, mut item, mut fx) = (0, 0, 0);
        let kind = r.GetFocusedFX2(&mut tn, &mut item, &mut fx);
        // kind & 1 = track FX (bit 4 means the window is open but not focused).
        if kind & 1 != 0 && item < 0 {
            let track = r.CSurf_TrackFromID(tn, false);
            if !track.is_null() {
                if let Some(t) = describe_fx(track, fx, any) {
                    return Ok(t);
                }
            }
        }
        let track = r.GetSelectedTrack(std::ptr::null_mut(), 0);
        if track.is_null() && any {
            return Err("No track selected, and no UA plug-in window in focus.".into());
        }
        if track.is_null() {
            return Err("No track selected, and no supported UA plug-in window in focus. Supported: Paradise Guitar Studio, Electra 88, Waterfall B3, Minimoog, Ravel, PolyMAX, Opal, Anthem, Topline Vocal Suite and Topline Vocal Tune.".into());
        }
        // The track's FX, then its input FX (where an amp sim often sits while recording).
        let fx = (0..r.TrackFX_GetCount(track)).chain((0..r.TrackFX_GetRecCount(track)).map(|i| i | INPUT_FX));
        let mut found: Vec<TargetFx> = fx.filter_map(|i| describe_fx(track, i, any)).collect();
        match found.len() {
            0 if any => Err("No UA plug-in on the selected track.".into()),
            0 => Err("No supported UA plug-in on the selected track. Supported: Paradise Guitar Studio, Electra 88, Waterfall B3, Minimoog, Ravel, PolyMAX, Opal, Anthem, Topline Vocal Suite and Topline Vocal Tune.".into()),
            1 => Ok(found.remove(0)),
            // Several: let the user choose, as OSARA's FX parameters dialog does.
            _ => choose_fx(found),
        }
    }
}

/// A popup menu of the supported plug-ins on the track (like OSARA's FX parameters command:
/// osara/src/paramsUi.cpp, fxParams_begin). Err("") when cancelled, so nothing is said.
fn choose_fx(mut found: Vec<TargetFx>) -> Result<TargetFx, String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, TrackPopupMenu, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD,
    };
    unsafe {
        let menu = CreatePopupMenu().map_err(|e| e.to_string())?;
        for (i, t) in found.iter().enumerate() {
            let label = if t.fx & INPUT_FX != 0 { format!("{} (input FX)", t.fx_name) } else { t.fx_name.clone() };
            let w: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            // Ids start at 1: 0 means cancelled.
            let _ = AppendMenuW(menu, MF_STRING, i + 1, windows::core::PCWSTR(w.as_ptr()));
        }
        let owner = windows::Win32::Foundation::HWND(main_hwnd() as *mut _);
        let choice = TrackPopupMenu(menu, TPM_NONOTIFY | TPM_RETURNCMD, 0, 0, 0, owner, None).0 as usize;
        let _ = DestroyMenu(menu);
        if choice == 0 || choice > found.len() {
            return Err(String::new());
        }
        Ok(found.swap_remove(choice - 1))
    }
}

/// REAPER's view of the plug-in's host parameters: (name, normalized, formatted).
pub fn host_params(t: &TargetFx) -> Vec<(String, f64, String)> {
    let r = reaper();
    let mut out = Vec::new();
    unsafe {
        for p in 0..r.TrackFX_GetNumParams(t.track, t.fx) {
            let name = read_buf(256, |b, n| r.TrackFX_GetParamName(t.track, t.fx, p, b, n)).unwrap_or_default();
            let val = r.TrackFX_GetParamNormalized(t.track, t.fx, p);
            let fmt = read_buf(256, |b, n| r.TrackFX_GetFormattedParamValue(t.track, t.fx, p, b, n))
                .unwrap_or_default();
            out.push((name, val, fmt));
        }
    }
    out
}
