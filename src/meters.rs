//! Speaking a UA plug-in's meters, for any UA plug-in (supported or not), as OSARA's J/K
//! report a track's peak. Each meter is /effect/meters/<id>: {"level": [value]}.
//!
//! The supported plug-ins have their meters listed in profile::meter_groups, with their
//! scale. For any other UA plug-in (channel strips, the 1176...), the meters are found by
//! name. Their values drive the pictures of the hardware meters (film strips: the needle or LED
//! position, 0 to 1 on the meter's own scale), so without that scale they are said as a
//! position: "Compressor meter 40%".

use crate::profile::{self, MeterScale, Plugin};
use crate::uapw::{self, Client};
use serde_json::Value;
use std::time::Duration;

/// A meter as spoken.
#[derive(Clone, Debug)]
pub struct Group {
    pub label: String,
    pub ids: Vec<String>,
    pub scale: MeterScale,
}

/// Meters of other UA plug-ins that aren't about the sound level (voice counts, loading,
/// tuner, envelope and modulation displays, key masks...).
fn is_level_meter(id: &str) -> bool {
    const SKIP: [&str; 20] = [
        "polyphony", "dropouts", "stealing", "streaming", "loading", "mask", "angle", "step", "env", "mod_meter",
        "tuner", "light", "logo", "attack", "decay", "sustain", "release", "velocity", "set_state", "midi",
    ];
    !SKIP.iter().any(|s| id.contains(s))
}

/// "compress_meter" -> "Compress meter"; "gr" -> "Gain reduction"; "vu" -> "VU meter".
fn label_for(id: &str) -> String {
    let words: Vec<String> = id
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "gr" | "grmeter" => "gain reduction".to_string(),
            "vu" | "vumeter" => "VU meter".to_string(),
            "levmeter" => "level meter".to_string(),
            "l" => "left".to_string(),
            "r" => "right".to_string(),
            "o" => "output".to_string(),
            w => w.to_string(),
        })
        .collect();
    let s = words.join(" ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

/// The meters to speak for this plug-in, given the meters its server has.
pub fn groups(plugin_id: &str, available: &[String]) -> Vec<Group> {
    if let Some(plugin) = Plugin::from_id(plugin_id) {
        return profile::meter_groups(plugin)
            .iter()
            .filter(|g| g.ids.iter().any(|id| available.iter().any(|a| a == id)))
            .map(|g| Group { label: g.label.to_string(), ids: g.ids.iter().map(|s| s.to_string()).collect(), scale: g.scale })
            .collect();
    }
    // Another UA plug-in: its level-like meters, a left/right pair as one meter; clip and
    // overload lamps ("output_meter_clip", Century's "input_o_l") as lights.
    let mut out: Vec<Group> = Vec::new();
    for id in available.iter().filter(|id| is_level_meter(id)) {
        if let Some(base) = light_base(id) {
            let label = format!("{} {}", label_for(base), if id.ends_with("_clip") { "clip light" } else { "overload light" });
            match out.iter_mut().find(|g| g.label == label) {
                Some(g) => g.ids.push(id.clone()),
                None => out.push(Group { label, ids: vec![id.clone()], scale: MeterScale::Light }),
            }
            continue;
        }
        let pair = id.strip_suffix("_r").or_else(|| id.strip_suffix("_ch2"));
        if let Some(base) = pair {
            if let Some(g) = out.iter_mut().find(|g| g.ids.len() == 1 && (g.ids[0] == format!("{base}_l") || g.ids[0] == format!("{base}_ch1"))) {
                g.ids.push(id.clone());
                continue;
            }
        }
        let base = id.strip_suffix("_l").or_else(|| id.strip_suffix("_ch1")).unwrap_or(id);
        out.push(Group { label: label_for(base), ids: vec![id.clone()], scale: MeterScale::Position });
    }
    out
}

/// A clip or overload lamp's meter name without its suffix: "output_meter_clip" ->
/// "output_meter"; "input_o_l" -> "input".
fn light_base(id: &str) -> Option<&str> {
    let id = id.strip_suffix("_l").or_else(|| id.strip_suffix("_r")).filter(|b| b.ends_with("_o")).unwrap_or(id);
    id.strip_suffix("_clip").or_else(|| id.strip_suffix("_o")).or_else(|| id.strip_suffix("_ovl"))
}

/// The meter the output key reads: "Output", else one whose name has "output", "out" or
/// "level", else the last one (meters are listed in signal order).
/// Lights only when there is nothing else (Minimoog's overload light).
pub fn main_group(groups: &[Group]) -> Option<&Group> {
    let meters = || groups.iter().filter(|g| g.scale != MeterScale::Light);
    meters()
        .find(|g| g.label == "Output")
        .or_else(|| meters().rev().find(|g| g.ids.iter().any(|i| i.contains("output") || i.contains("out_"))))
        .or_else(|| meters().rev().find(|g| g.ids.iter().any(|i| i.contains("lev") || i.contains("vu"))))
        .or_else(|| meters().last())
        .or(groups.last())
}

/// The plug-in's meter ids, from its server.
fn available(client: &mut Client) -> uapw::Result<Vec<String>> {
    let node = client.get("/effect/meters")?;
    Ok(node
        .get("children")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|c| c.get("path").and_then(Value::as_str).map(str::to_string)).collect())
        .unwrap_or_default())
}

/// Read the meters a few times (the plug-in updates them about 25 times a second) and say
/// each one's strongest reading, so a short peak between two reads isn't missed: the output
/// meter, or all of them.
pub fn read(client: &mut Client, plugin_id: &str, all: bool) -> uapw::Result<String> {
    let groups = groups(plugin_id, &available(client)?);
    let chosen: Vec<&Group> = if all { groups.iter().collect() } else { main_group(&groups).into_iter().collect() };
    if chosen.is_empty() {
        return Ok("This plug-in has no level meters.".into());
    }
    let ids: Vec<(&str, MeterScale)> = chosen.iter().flat_map(|g| g.ids.iter().map(|i| (i.as_str(), g.scale))).collect();
    let paths: Vec<String> = ids.iter().map(|(id, _)| format!("/effect/meters/{id}")).collect();
    let mut best: Vec<Option<f64>> = vec![None; ids.len()];
    for round in 0..4 {
        if round > 0 {
            std::thread::sleep(Duration::from_millis(40));
        }
        for (i, r) in client.get_many(&paths)?.into_iter().enumerate() {
            let Some(v) = r.ok().and_then(|d| d.pointer("/properties/level/value/0").and_then(Value::as_f64)) else { continue };
            // A gain factor: the lowest is the strongest reduction; otherwise the highest.
            let lowest = ids[i].1 == MeterScale::Reduction;
            best[i] = Some(match best[i] {
                Some(b) if lowest => b.min(v),
                Some(b) => b.max(v),
                None => v,
            });
        }
    }
    let mut parts = Vec::new();
    let mut k = 0;
    for g in chosen {
        let values: Vec<f64> = best[k..k + g.ids.len()].iter().flatten().copied().collect();
        k += g.ids.len();
        if !values.is_empty() {
            parts.push(profile::meter_text(&g.label, g.scale, &values));
        }
    }
    Ok(if parts.is_empty() { "Could not read the meters.".into() } else { parts.join(". ") })
}

/// The actions: speak the meters of the UA plug-in in focus or on the selected track (any UA
/// plug-in), without opening a window.
pub fn speak_output() {
    speak(false)
}
pub fn speak_all() {
    speak(true)
}

fn speak(all: bool) {
    use crate::{discovery, host, task};
    let target = match host::find_any_ua() {
        Ok(t) => t,
        Err(e) => {
            if !e.is_empty() {
                host::speak(&e);
            }
            return;
        }
    };
    let wanted = target.wanted();
    task::spawn(
        move || -> Result<String, String> {
            let mut report = discovery::Report::default();
            let (mut client, info) = discovery::connect(&wanted, &mut report)?;
            read(&mut client, &info.plugin_id, all).map_err(|e| e.to_string())
        },
        |r| match r {
            Ok(text) => host::speak(&text),
            Err(e) => host::speak(&e),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_plugins_meters() {
        let ids = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // API Vision Channel Strip (captures/ws-091).
        let g = groups("uaudio_api_vision_channel_strip", &ids(&["input_meter", "output_meter", "compress_meter", "expand_meter"]));
        let labels: Vec<&str> = g.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(labels, ["Input meter", "Output meter", "Compress meter", "Expand meter"]);
        assert_eq!(main_group(&g).map(|g| g.label.as_str()), Some("Output meter"));
        // Century Tube Channel Strip (ws-092): "gr", "vu".
        let g = groups("uaudio_century_channel_strip", &ids(&["gr", "vu", "input_o_l", "level_o_l"]));
        assert_eq!(g[0].label, "Gain reduction");
        assert_eq!(g[1].label, "VU meter");
        assert_eq!(g[2].label, "Input overload light");
        assert_eq!(g[3].label, "Level overload light");
        assert_eq!(main_group(&g).map(|g| g.label.as_str()), Some("VU meter"));
        // Dream 65 Reverb Amp (ws-112): clip lamps beside the meters.
        let g = groups("uaudio_dream_amp", &ids(&["input_meter", "input_meter_clip", "output_meter", "output_meter_clip"]));
        let labels: Vec<&str> = g.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(labels, ["Input meter", "Input meter clip light", "Output meter", "Output meter clip light"]);
        assert_eq!(main_group(&g).map(|g| g.label.as_str()), Some("Output meter"));
        // Paradise keeps its own list and scale.
        let g = groups("uaudio_paradise_guitar_studio_v2", &ids(&["input_meter_l", "input_meter_r", "output_meter_l", "output_meter_r"]));
        assert_eq!(main_group(&g).map(|g| (g.label.as_str(), g.scale)), Some(("Output", MeterScale::Amplitude)));
        // Stereo pairs read as one meter; non-level meters are left out.
        let g = groups("uaudio_x", &ids(&["out_l", "out_r", "polyphony", "tuner_cents"]));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].ids.len(), 2);
    }
}
