//! UAD Access for REAPER.
//! Screen reader access to complex Universal Audio plug-ins through OSARA: Paradise Guitar
//! Studio (1 and 2), Electra 88, Waterfall B3, Minimoog, Ravel, PolyMAX, Opal, Anthem and the Topline Vocal Suite and Tune.
//! Independent project, not affiliated with Universal Audio.
//!
//! Copyright (C) 2026 Rui Batista. Licensed under the GNU General Public License v2.

mod capture;
mod catalog;
mod dialog;
mod embed;
mod discovery;
mod host;
mod meters;
mod profile;
mod search;
mod session;
mod slider_a11y;
mod task;
mod uapw;

use reaper_low::{raw, PluginContext};
use reaper_macros::reaper_extension_plugin;
use std::error::Error;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicI32, Ordering};

/// REAPER's custom_action_register_t (reaper_plugin.h); not bound by reaper-low.
#[repr(C)]
struct CustomAction {
    unique_section_id: c_int,
    id_str: *const c_char,
    name: *const c_char,
    extra: *mut c_void,
}

struct Action {
    id_str: &'static CStr,
    name: &'static CStr,
    run: fn(),
    command: AtomicI32,
}

static ACTIONS: [Action; 5] = [
    Action {
        id_str: c"UAD_ACCESS_CONTROLS",
        name: c"UAD Access: Open controls of the supported UA plug-in in focus or on the selected track",
        run: dialog::open,
        command: AtomicI32::new(0),
    },
    Action {
        id_str: c"UAD_ACCESS_PRESETS",
        name: c"UAD Access: Presets of the supported UA plug-in in focus or on the selected track",
        run: dialog::open_presets,
        command: AtomicI32::new(0),
    },
    Action {
        id_str: c"UAD_ACCESS_CAPTURE",
        name: c"UAD Access: Save a diagnostic capture of the supported UA plug-in in focus or on the selected track",
        run: capture::run,
        command: AtomicI32::new(0),
    },
    Action {
        id_str: c"UAD_ACCESS_METER_OUTPUT",
        name: c"UAD Access: Speak the output meter of the UA plug-in in focus or on the selected track",
        run: meters::speak_output,
        command: AtomicI32::new(0),
    },
    Action {
        id_str: c"UAD_ACCESS_METERS_ALL",
        name: c"UAD Access: Speak all meters of the UA plug-in in focus or on the selected track",
        run: meters::speak_all,
        command: AtomicI32::new(0),
    },
];

/// "hookcommand2" callback. Actions registered with "custom_action" are only delivered here
/// (reaper_plugin.h: "the related callback should be registered with hookcommand2").
extern "C" fn hook_command2(
    _section: *mut c_void,
    command: c_int,
    _val: c_int,
    _valhw: c_int,
    _relmode: c_int,
    _hwnd: *mut c_void,
) -> bool {
    if command == 0 {
        return false;
    }
    for a in &ACTIONS {
        if a.command.load(Ordering::Relaxed) == command {
            host::log(&format!("action {:?}", a.id_str));
            // A panic must never cross into REAPER (it would abort the whole program).
            if let Err(p) = std::panic::catch_unwind(a.run) {
                let what = panic_text(&p);
                host::log(&format!("panic: {what}"));
                host::speak(&format!("UAD Access hit an internal error: {what}"));
            }
            return true;
        }
    }
    false
}

unsafe extern "C" fn translate_accel(msg: *mut raw::MSG, _ctx: *mut raw::accelerator_register_t) -> c_int {
    if msg.is_null() || !dialog::is_open() {
        return 0;
    }
    // reaper-low's MSG and the windows crate's MSG are the same Win32 struct.
    let msg = &*(msg as *const windows::Win32::UI::WindowsAndMessaging::MSG);
    dialog::translate_accel(msg)
}

extern "C" fn timer() {
    // A panic must never cross into REAPER.
    let r = std::panic::catch_unwind(|| {
        task::poll();
        if dialog::is_open() {
            dialog::on_timer();
        }
    });
    if let Err(p) = r {
        host::log(&format!("timer panic: {}", panic_text(&p)));
    }
}

pub(crate) fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

#[reaper_extension_plugin]
fn plugin_main(context: PluginContext) -> Result<(), Box<dyn Error>> {
    host::init(context);
    let r = host::reaper();
    unsafe {
        for a in &ACTIONS {
            let mut ca = CustomAction {
                unique_section_id: 0,
                id_str: a.id_str.as_ptr(),
                name: a.name.as_ptr(),
                extra: std::ptr::null_mut(),
            };
            let id = r.plugin_register(c"custom_action".as_ptr(), &mut ca as *mut _ as *mut c_void);
            a.command.store(id, Ordering::Relaxed);
            host::log(&format!("registered {:?} as command {id}", a.id_str));
        }
        r.plugin_register(c"hookcommand2".as_ptr(), hook_command2 as *mut c_void);
        // Must live for the whole session.
        let accel = Box::leak(Box::new(raw::accelerator_register_t {
            translateAccel: Some(translate_accel),
            isLocal: true,
            user: std::ptr::null_mut(),
        }));
        r.plugin_register(c"accelerator".as_ptr(), accel as *mut _ as *mut c_void);
        r.plugin_register(c"timer".as_ptr(), timer as *mut c_void);
    }
    Ok(())
}
