//! What the Controls tree shows. The extension supports Paradise Guitar Studio only (other
//! UA plug-ins are left to REAPER's and OSARA's own parameter access).
//!
//! Paradise Guitar Studio 1 and 2: only what is in use, in signal order (Input, Pre-FX, Amp, Cab,
//! Post-FX, Output, Tuner). Everything here comes from the control dump (captures/ws-002)
//! and the chain tests (captures/chain-tests-2026-12-09.txt):
//! - prefx_1..5 / postfx_1..5 choose the effect in each slot ("None" = empty), with
//!   prefx_N_power / postfx_N_power turning the slot on and off.
//! - Each effect has its own knobs per section, named "PreFX <effect> <knob>" /
//!   "PostFX <effect> <knob>" (Analog Memory Delay's are "... Memory Delay ...").
//! - Each amp has its own knobs, named after the amp's first word ("Dream '65" ->
//!   "Dream Volume").
//! Controls not listed here (unused effects and amps, "Control 01" to "Control 24", the GUI's
//! own page and window flags) are left out; the Filter still finds every control.

use crate::uapw::Control;
use std::collections::HashMap;

pub const PARADISE_2: &str = "uaudio_paradise_guitar_studio_v2";
/// Paradise Guitar Studio (version 1): its 499 controls are a subset of version 2's, with
/// the same ids and names and the same choice lists minus the newer amps, cabs and effects
/// (captures/ws-016.json), so it gets the same tree.
pub const PARADISE_1: &str = "uaudio_paradise_guitar_studio";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    Pre,
    Post,
}

impl Section {
    /// Prefix of the control ids ("prefx_3").
    pub fn id(self) -> &'static str {
        match self {
            Section::Pre => "prefx",
            Section::Post => "postfx",
        }
    }
    /// How the plug-in names the section in control names ("PreFX Gold Overdrive Drive").
    fn in_names(self) -> &'static str {
        match self {
            Section::Pre => "PreFX",
            Section::Post => "PostFX",
        }
    }
    /// How we say it.
    pub fn spoken(self) -> &'static str {
        match self {
            Section::Pre => "Pre-FX",
            Section::Post => "Post-FX",
        }
    }
}

pub const SLOTS: u8 = 5;

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub section: Section,
    pub n: u8,
    /// The slot's on/off control.
    pub power: Option<usize>,
}

/// One item of the Controls tree, in display order; `depth` places it in the tree
/// (0 = top level; an item's parent is the nearest earlier item with a smaller depth).
#[derive(Clone, Debug)]
pub struct Row {
    /// The control that Ctrl+Left/Right, the slider and "Type a value" act on (None for a
    /// plain heading such as "Input").
    pub control: Option<usize>,
    /// Shorter name to show instead of the control's own, or the heading's name.
    pub label: Option<String>,
    pub slot: Option<Slot>,
    pub depth: u8,
}

impl Row {
    fn plain(control: usize, depth: u8) -> Row {
        Row { control: Some(control), label: None, slot: None, depth }
    }
    fn heading(name: &str, control: Option<usize>) -> Row {
        Row { control, label: Some(name.to_string()), slot: None, depth: 0 }
    }
    /// Identifies the item across rebuilds (to keep the selection and what is expanded).
    pub fn key(&self, controls: &[Control]) -> String {
        match (self.control, &self.label) {
            (Some(c), _) => controls[c].id.clone(),
            (None, Some(l)) => format!("heading:{l}"),
            (None, None) => String::new(),
        }
    }
}

/// Whether this UA plug-in id is one we support (Paradise Guitar Studio, version 1 or 2).
pub fn is_supported(plugin_id: &str) -> bool {
    plugin_id == PARADISE_2 || plugin_id == PARADISE_1
}

/// The items to show: the Paradise tree, or with a filter a flat list of every control whose
/// name contains it.
pub fn rows(controls: &[Control], filter: &str) -> Vec<Row> {
    if !filter.is_empty() {
        return (0..controls.len())
            .filter(|&i| controls[i].name.to_lowercase().contains(filter))
            .map(|i| Row::plain(i, 0))
            .collect();
    }
    paradise_rows(controls)
}

/// Whether a change to this control changes which items are shown.
pub fn is_structural(id: &str) -> bool {
    id == "amp" || id == "tempo_source" || slot_of(id).is_some()
}

/// "prefx_3" -> (Pre, 3).
pub fn slot_of(id: &str) -> Option<(Section, u8)> {
    for s in [Section::Pre, Section::Post] {
        if let Some(n) = id.strip_prefix(s.id()).and_then(|r| r.strip_prefix('_')) {
            if let Ok(n) = n.parse::<u8>() {
                if (1..=SLOTS).contains(&n) {
                    return Some((s, n));
                }
            }
        }
    }
    None
}

fn index(controls: &[Control]) -> HashMap<&str, usize> {
    controls.iter().enumerate().map(|(i, c)| (c.id.as_str(), i)).collect()
}

/// The prefix an effect's knobs have in their names.
fn effect_name_prefix(section: Section, effect: &str) -> String {
    let effect = match effect {
        "Analog Memory Delay" => "Memory Delay",
        e => e,
    };
    format!("{} {} ", section.in_names(), effect)
}

/// Paradise as a tree, in signal order:
///   Input                    trim, mode
///   Gate, Off                (gate on/off) its knobs and position
///   Pre-FX, On               (section on/off) output, then Slot 1..5, each holding its knobs
///   Amp, Beast '83           amp power, amp output, the amp's knobs
///   Cab, 4x12 Stripped GB    room, room type
///   Post-FX, On              like Pre-FX
///   Output                   output, limiter, power
///   Tempo, DAW               (tempo source) manual tempo, only when the source is Manual
///   Tuner, Off               (tuner on/off) mode, reference, mute
fn paradise_rows(controls: &[Control]) -> Vec<Row> {
    let ix = index(controls);
    let id = |name: &str| ix.get(name).copied();
    let mut rows = Vec::new();
    let add = |rows: &mut Vec<Row>, ids: &[&str], depth: u8| {
        for name in ids {
            if let Some(&i) = ix.get(name) {
                rows.push(Row::plain(i, depth));
            }
        }
    };

    rows.push(Row::heading("Input", None));
    add(&mut rows, &["input_trim", "input_mode"], 1);

    rows.push(Row::heading("Gate", id("gate_enable")));
    add(&mut rows, &["gate_threshold", "gate_attack", "gate_release", "gate_attenuation", "gate_hold", "gate_position"], 1);

    section_rows(&mut rows, controls, &ix, Section::Pre);

    rows.push(Row::heading("Amp", id("amp")));
    add(&mut rows, &["amp_power", "amp_output"], 1);
    if let Some(a) = id("amp") {
        let first = controls[a].string_value.split_whitespace().next().unwrap_or("").to_lowercase();
        if !first.is_empty() {
            for (i, c) in controls.iter().enumerate() {
                let word = c.name.split_whitespace().next().unwrap_or("").to_lowercase();
                if word == first && !c.id.starts_with("amp") {
                    rows.push(Row::plain(i, 1));
                }
            }
        }
    }

    rows.push(Row::heading("Cab", id("cab_and_mic")));
    add(&mut rows, &["room", "room_type"], 1);

    section_rows(&mut rows, controls, &ix, Section::Post);

    rows.push(Row::heading("Output", None));
    add(&mut rows, &["output", "limiter_power", "power"], 1);

    // Tempo is a setting for the time-based effects, not part of the signal. The manual tempo
    // only matters when the source is Manual.
    rows.push(Row::heading("Tempo", id("tempo_source")));
    if id("tempo_source").is_some_and(|t| controls[t].string_value == "Manual") {
        add(&mut rows, &["tempo_manual"], 1);
    }

    rows.push(Row::heading("Tuner", id("tuner_power")));
    add(&mut rows, &["tuner_mode", "tuner_reference_a", "tuner_mute_output"], 1);
    rows
}

fn section_rows(rows: &mut Vec<Row>, controls: &[Control], ix: &HashMap<&str, usize>, s: Section) {
    rows.push(Row::heading(s.spoken(), ix.get(format!("{}_power", s.id()).as_str()).copied()));
    if let Some(&i) = ix.get(format!("{}_output", s.id()).as_str()) {
        rows.push(Row::plain(i, 1));
    }
    for n in 1..=SLOTS {
        let Some(&slot) = ix.get(format!("{}_{n}", s.id()).as_str()) else { continue };
        let power = ix.get(format!("{}_{n}_power", s.id()).as_str()).copied();
        rows.push(Row { control: Some(slot), label: None, slot: Some(Slot { section: s, n, power }), depth: 1 });
        let effect = &controls[slot].string_value;
        if effect == "None" || effect.is_empty() {
            continue;
        }
        let prefix = effect_name_prefix(s, effect);
        let strip = format!("{} ", s.in_names());
        for (i, c) in controls.iter().enumerate() {
            if c.name.starts_with(&prefix) {
                let label = c.name.strip_prefix(&strip).unwrap_or(&c.name).to_string();
                rows.push(Row { control: Some(i), label: Some(label), slot: None, depth: 2 });
            }
        }
    }
}

fn is_empty_slot(c: &Control) -> bool {
    c.string_value == "None" || c.string_value.is_empty()
}

fn is_off(c: &Control) -> bool {
    c.string_value == "Off"
}

/// What an item says: "Input Trim, 0.0 dB", "Slot 3, Gold Overdrive, off", "Amp, Beast '83",
/// or just "Input".
pub fn row_text(controls: &[Control], row: &Row) -> String {
    let Some(ci) = row.control else {
        return row.label.clone().unwrap_or_default();
    };
    let c = &controls[ci];
    match row.slot {
        Some(s) => {
            let head = format!("Slot {}", s.n);
            if is_empty_slot(c) {
                format!("{head}, empty")
            } else if s.power.is_some_and(|p| is_off(&controls[p])) {
                format!("{head}, {}, off", c.string_value)
            } else {
                format!("{head}, {}", c.string_value)
            }
        }
        None => format!("{}, {}", row.label.as_deref().unwrap_or(&c.name), c.string_value),
    }
}

/// The whole chain in one sentence, e.g.
/// "Pre-FX: TS Overdrive, Gold Overdrive off. Amp: Beast '83, 4x12 Stripped GB. Post-FX: ...".
pub fn chain_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let get = |id: &str| ix.get(id).map(|&i| &controls[i]);
    let section = |s: Section| {
        let mut parts = Vec::new();
        for n in 1..=SLOTS {
            let Some(c) = get(&format!("{}_{n}", s.id())) else { continue };
            if is_empty_slot(c) {
                continue;
            }
            let off = get(&format!("{}_{n}_power", s.id())).is_some_and(is_off);
            parts.push(if off { format!("{} off", c.string_value) } else { c.string_value.clone() });
        }
        let body = if parts.is_empty() { "empty".to_string() } else { parts.join(", ") };
        let off = get(&format!("{}_power", s.id())).is_some_and(is_off);
        format!("{}{}: {body}.", s.spoken(), if off { " (section off)" } else { "" })
    };
    let mut amp = String::from("Amp: ");
    if let Some(a) = get("amp") {
        amp.push_str(&a.string_value);
        if get("amp_power").is_some_and(is_off) {
            amp.push_str(" off");
        }
    }
    if let Some(cab) = get("cab_and_mic") {
        amp.push_str(", ");
        amp.push_str(&cab.string_value);
    }
    amp.push('.');
    format!("{} {} {}", section(Section::Pre), amp, section(Section::Post))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The Paradise 2 crawl from Phase 0 (captures/ws-002.json, one {path, data} per line).
    fn paradise_controls() -> Option<Vec<Control>> {
        crawl_controls("ws-002.json")
    }

    fn crawl_controls(file: &str) -> Option<Vec<Control>> {
        let path = format!("{}/captures/{file}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).ok()?;
        let mut out = Vec::new();
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            let Some(path) = v.get("path").and_then(Value::as_str) else { continue };
            let Some(id) = path.strip_prefix("/effect/controls/") else { continue };
            if id.contains('/') {
                continue;
            }
            if let Some(c) = v.get("data").and_then(|d| Control::from_node(id, d)) {
                out.push(c);
            }
        }
        Some(out)
    }

    #[test]
    fn paradise_layout() {
        let Some(controls) = paradise_controls() else { return };
        assert_eq!(controls.len(), 643);
        let rows = rows(&controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(&controls));
        // State in the dump: Pre-FX slot 3 Gold Overdrive (off), amp Beast '83.
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let slot3 = text.iter().position(|t| t.starts_with("Slot 3")).unwrap();
        assert_eq!(text[slot3], "Slot 3, Gold Overdrive, off");
        assert_eq!(rows[slot3].depth, 1);
        assert_eq!(rows[slot3 + 1].depth, 2);
        assert!(text[slot3 + 1].starts_with("Gold Overdrive "));
        assert!(text.iter().any(|t| t.starts_with("Beast ")));
        assert!(!text.iter().any(|t| t.starts_with("Dream ")));
        assert!(!text.iter().any(|t| t.starts_with("Control 01")));
        // Filter reaches everything.
        assert!(super::rows(&controls, "dream").len() >= 12);
    }

    /// Paradise Guitar Studio version 1 (captures/ws-016.json, crawled 2026-12-09 from the
    /// default preset): same tree, minus what only version 2 has.
    #[test]
    fn paradise_1_layout() {
        assert!(is_supported(PARADISE_1) && is_supported(PARADISE_2) && !is_supported("uaudio_176"));
        let Some(controls) = crawl_controls("ws-016.json") else { return };
        assert_eq!(controls.len(), 499);
        let rows = rows(&controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(&controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        for heading in ["Input", "Gate", "Pre-FX", "Amp", "Cab", "Post-FX", "Tuner"] {
            assert!(text.iter().any(|t| t.starts_with(heading)), "no {heading}");
        }
        assert!(!text.iter().any(|t| t.starts_with("Control 01")));
    }
}
