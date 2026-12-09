//! Diagnostic capture: one action that writes everything the developer needs to a text file
//! (%TEMP%\uad-access\capture-NNN.txt) and says where it went.
//! Contents: REAPER's view of the target FX and its host parameters, every UA control server
//! found in this REAPER, how the port was chosen, and the plug-in's full control list.

use crate::discovery::{self, Report};
use crate::host;
use crate::task;
use crate::uapw;
use std::fmt::Write as _;
use std::path::PathBuf;

fn next_path() -> std::io::Result<(PathBuf, u32)> {
    let dir = std::env::temp_dir().join("uad-access");
    std::fs::create_dir_all(&dir)?;
    let mut n = 1;
    loop {
        let p = dir.join(format!("capture-{n:03}.txt"));
        if !p.exists() {
            return Ok((p, n));
        }
        n += 1;
    }
}

pub fn run() {
    // REAPER's side is read here on the main thread; the network part runs on a worker,
    // because the plug-in servers only answer while the main thread is free.
    let target = host::find_target().map(|t| (t.describe(), t.fx, t.wanted()));
    // The choice of plug-in was cancelled (several on the track): do nothing.
    if matches!(&target, Err(e) if e.is_empty()) {
        return;
    }
    host::speak("Saving capture...");
    task::spawn(
        move || {
            let out = collect(target);
            next_path().and_then(|(p, n)| std::fs::write(&p, out).map(|_| (p, n)))
        },
        |r| match r {
            Ok((p, n)) => host::speak(&format!("Capture {n} saved to {}", p.display())),
            Err(e) => host::speak(&format!("Could not save the capture: {e}")),
        },
    );
}

fn collect(target: Result<(String, i32, host::Wanted), String>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "UAD Access {} capture", env!("CARGO_PKG_VERSION"));

    let _ = writeln!(out, "
== UA control servers in this REAPER ==");
    let ports = discovery::own_listening_ports();
    let _ = writeln!(out, "REAPER listening ports: {ports:?}");
    for (port, info) in discovery::ua_servers() {
        let _ = writeln!(out, "port {port}: {} ({}), preset {:?}", info.name, info.plugin_id, info.preset_name);
    }

    match &target {
        Err(e) => {
            let _ = writeln!(out, "
No target plug-in: {e}");
        }
        Ok((describe, fx, t)) => {
            let _ = writeln!(
                out,
                "
== Target ==
{}
plugin_id={} fx={} guid={}",
                describe,
                t.plugin_id,
                fx,
                t.guid
            );
            let _ = writeln!(out, "
== REAPER host parameters ==");
            for (i, (name, v, f)) in t.host_params.iter().enumerate() {
                let _ = writeln!(out, "{i}. {name} = {f} (normalized {v:.4})");
            }
            let mut report = Report::default();
            let conn = discovery::connect(t, &mut report);
            let _ = writeln!(out, "\n== Port choice ==\n{report:#?}");
            match conn {
                Err(e) => {
                    let _ = writeln!(out, "Could not connect: {e}");
                }
                Ok((mut client, info)) => {
                    let _ = writeln!(out, "connected to port {}: {:?}", client.port, info);
                    match uapw::load_controls(&mut client) {
                        Err(e) => {
                            let _ = writeln!(out, "Could not load controls: {e}");
                        }
                        Ok(controls) => {
                            let _ = writeln!(out, "\n== Controls ({}) ==", controls.len());
                            for c in controls {
                                let _ = writeln!(
                                    out,
                                    "{} | {} = {} | normalized {:.4} | real {} | {}{}{}",
                                    c.id,
                                    c.name,
                                    c.string_value,
                                    c.normalized,
                                    c.real_value,
                                    if c.is_choice() {
                                        format!("choices: {}", c.string_values.join(", "))
                                    } else {
                                        "continuous".into()
                                    },
                                    if c.automatable { "" } else { " | not automatable" },
                                    if c.visibility == "public" { String::new() } else { format!(" | visibility {}", c.visibility) },
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    out
}
