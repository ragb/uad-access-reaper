//! What the Controls tree shows, per supported plug-in (other UA plug-ins are left to
//! REAPER's and OSARA's own parameter access): Paradise Guitar Studio 1 and 2, and
//! Electra 88 Vintage Keys (see electra_rows).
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
/// Electra 88 Vintage Keys (captures/ws-018.json).
pub const ELECTRA: &str = "uaudio_electra";
/// Waterfall B3 Organ (captures/ws-023.json).
pub const WATERFALL: &str = "uaudio_waterfall_b3";
/// Minimoog (captures/ws-027.json).
pub const MINIMOOG: &str = "uaudio_minimoog";
/// Topline Vocal Suite (captures/ws-034.json).
pub const VOCAL_SUITE: &str = "uaudio_topline_vocal_suite";
/// Topline Vocal Tune (captures/ws-030.json).
pub const VOCAL_TUNE: &str = "uaudio_topline_vocal_tune";
/// Ravel Grand Piano (captures/ws-052.json).
pub const RAVEL: &str = "uaudio_ravel";
/// PolyMAX Synth (captures/ws-051.json).
pub const POLYMAX: &str = "uaudio_polymax";
/// Opal Morphing Synth (captures/ws-050.json).
pub const OPAL: &str = "uaudio_opal";
/// Anthem Analog Synthesizer (captures/ws-053.json).
pub const ANTHEM: &str = "uaudio_anthem";

/// The supported plug-ins, each with its own tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plugin {
    Paradise,
    Electra,
    Waterfall,
    Minimoog,
    VocalSuite,
    VocalTune,
    Ravel,
    PolyMax,
    Opal,
    Anthem,
}

impl Plugin {
    pub fn from_id(plugin_id: &str) -> Option<Plugin> {
        match plugin_id {
            PARADISE_1 | PARADISE_2 => Some(Plugin::Paradise),
            ELECTRA => Some(Plugin::Electra),
            WATERFALL => Some(Plugin::Waterfall),
            MINIMOOG => Some(Plugin::Minimoog),
            VOCAL_SUITE => Some(Plugin::VocalSuite),
            VOCAL_TUNE => Some(Plugin::VocalTune),
            RAVEL => Some(Plugin::Ravel),
            POLYMAX => Some(Plugin::PolyMax),
            OPAL => Some(Plugin::Opal),
            ANTHEM => Some(Plugin::Anthem),
            _ => None,
        }
    }

    /// Whether effects can be moved between slots (Ctrl+Up/Down). Electra's page has no
    /// way to drag pedals, and its first slot takes different effects from the others.
    pub fn can_move_effects(self) -> bool {
        self == Plugin::Paradise
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    Pre,
    Post,
    /// Electra's three pedal slots.
    Pedals,
}

impl Section {
    /// Prefix of the control ids ("prefx_3").
    pub fn id(self) -> &'static str {
        match self {
            Section::Pre => "prefx",
            Section::Post => "postfx",
            Section::Pedals => "pedal_fx",
        }
    }
    /// How Paradise names the section in control names ("PreFX Gold Overdrive Drive").
    fn in_names(self) -> &'static str {
        match self {
            Section::Pre => "PreFX",
            Section::Post => "PostFX",
            Section::Pedals => "",
        }
    }
    /// How we say it.
    pub fn spoken(self) -> &'static str {
        match self {
            Section::Pre => "Pre-FX",
            Section::Post => "Post-FX",
            Section::Pedals => "Pedals",
        }
    }
    /// How many slots it has.
    pub fn slots(self) -> u8 {
        match self {
            Section::Pre | Section::Post => 5,
            Section::Pedals => 3,
        }
    }
}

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
    /// Controls a heading sums up in its text, in order (Waterfall's drawbar registrations:
    /// "Upper, 888 000 000"). Typing digits on such a heading sets them all.
    pub summary: Vec<usize>,
    /// Topline Vocal Tune's custom scale: a note list (None) or one of its notes (Some(pitch
    /// class, 0 = C)). These rows have no control; their state is in the note bitmasks.
    pub notes: Option<(NoteSet, Option<u8>)>,
    /// A row that reads several controls into one line (Opal's modulation slots and
    /// envelope segments).
    pub special: Option<Special>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    /// Opal modulation slot n (1-16): "Mod 3, LFO 1 to FILTER1 CUTOFF, 25.0".
    ModSlot(u8),
    /// Opal Multi-Seg e (1-2) as one line, its summary; Enter opens the step grid editor.
    Mseg(u8),
    /// Anthem's step sequencer as one line; Enter opens the step grid editor.
    Seq,
}

/// Topline Vocal Tune keeps its custom scale in two sets of bitmask controls, one per MIDI
/// octave (note_allowed_00 to _10, note_bypass_00 to _10): bit n of octave k is MIDI note
/// 12k + n, C being bit 0 (its page code: getCustomBit). Allowed notes are the ones the
/// correction may use; ignored notes are left uncorrected ("Ignore Note" keyboard mode).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteSet {
    Allowed,
    Ignored,
}

impl NoteSet {
    fn prefix(self) -> &'static str {
        match self {
            NoteSet::Allowed => "note_allowed_",
            NoteSet::Ignored => "note_bypass_",
        }
    }
    pub fn spoken(self) -> &'static str {
        match self {
            NoteSet::Allowed => "Allowed notes",
            NoteSet::Ignored => "Ignored notes",
        }
    }
    fn on_word(self, on: bool) -> &'static str {
        match (self, on) {
            (NoteSet::Allowed, true) => "allowed",
            (NoteSet::Allowed, false) => "not allowed",
            (NoteSet::Ignored, true) => "ignored",
            (NoteSet::Ignored, false) => "corrected",
        }
    }
}

impl Row {
    fn plain(control: usize, depth: u8) -> Row {
        Row { control: Some(control), label: None, slot: None, depth, summary: Vec::new(), notes: None, special: None }
    }
    fn heading(name: &str, control: Option<usize>) -> Row {
        Row { control, label: Some(name.to_string()), slot: None, depth: 0, summary: Vec::new(), notes: None, special: None }
    }
    /// Identifies the item across rebuilds (to keep the selection and what is expanded).
    pub fn key(&self, controls: &[Control]) -> String {
        match (self.control, &self.label, self.notes) {
            (_, _, Some((set, Some(pc)))) => format!("note:{set:?}:{pc}"),
            (Some(c), _, _) => controls[c].id.clone(),
            (None, Some(l), _) => format!("heading:{l}"),
            (None, None, _) => String::new(),
        }
    }
}

/// Whether this UA plug-in id is one we support.
pub fn is_supported(plugin_id: &str) -> bool {
    Plugin::from_id(plugin_id).is_some()
}

/// The items to show: the plug-in's tree, or with a filter a flat list of every control whose
/// name contains it.
pub fn rows(plugin: Plugin, controls: &[Control], filter: &str) -> Vec<Row> {
    if !filter.is_empty() {
        return (0..controls.len())
            .filter(|&i| controls[i].name.to_lowercase().contains(filter))
            .map(|i| Row::plain(i, 0))
            .collect();
    }
    match plugin {
        Plugin::Paradise => paradise_rows(controls),
        Plugin::Electra => electra_rows(controls),
        Plugin::Waterfall => waterfall_rows(controls),
        Plugin::Minimoog => minimoog_rows(controls),
        Plugin::VocalSuite => vocal_suite_rows(controls),
        Plugin::VocalTune => vocal_tune_rows(controls),
        Plugin::Ravel => ravel_rows(controls),
        Plugin::PolyMax => polymax_rows(controls),
        Plugin::Opal => opal_rows(controls),
        Plugin::Anthem => anthem_rows(controls),
    }
}

/// Whether a change to this control changes which items are shown.
pub fn is_structural(plugin: Plugin, id: &str) -> bool {
    match plugin {
        Plugin::Paradise => id == "amp" || id == "tempo_source" || slot_of(id).is_some(),
        Plugin::Electra => {
            matches!(id, "amp_model" | "tape_echo_sync" | "studio_delay_sync" | "studio_eq_post_comp") || slot_of(id).is_some()
        }
        Plugin::Waterfall => matches!(id, "rotary_enable" | "split_enable"),
        Plugin::Minimoog => false,
        Plugin::VocalSuite => id == "eq_dyn_swap",
        Plugin::VocalTune => false,
        Plugin::Ravel | Plugin::PolyMax => false,
        Plugin::Opal => false,
        // Space FX's second parameter is Feedback with Echo, Tone with the reverbs.
        Plugin::Anthem => id == "space_fx_mode",
    }
}

/// The whole chain in one sentence (Ctrl+Shift+C).
pub fn chain_summary(plugin: Plugin, controls: &[Control]) -> String {
    match plugin {
        Plugin::Paradise => paradise_summary(controls),
        Plugin::Electra => electra_summary(controls),
        Plugin::Waterfall => waterfall_summary(controls),
        Plugin::Minimoog => minimoog_summary(controls),
        Plugin::VocalSuite => vocal_suite_summary(controls),
        Plugin::VocalTune => vocal_tune_summary(controls),
        Plugin::Ravel => ravel_summary(controls),
        Plugin::PolyMax => polymax_summary(controls),
        Plugin::Opal => opal_summary(controls),
        Plugin::Anthem => anthem_summary(controls),
    }
}

/// "prefx_3" -> (Pre, 3); "pedal_fx_2" -> (Pedals, 2).
pub fn slot_of(id: &str) -> Option<(Section, u8)> {
    for s in [Section::Pre, Section::Post, Section::Pedals] {
        if let Some(n) = id.strip_prefix(s.id()).and_then(|r| r.strip_prefix('_')) {
            if let Ok(n) = n.parse::<u8>() {
                if (1..=s.slots()).contains(&n) {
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

// ------------------------------------------------------------------ automation slots
//
// Paradise exposes only about 50 of its controls to the host; the other 544 automatable ones
// (every amp and pedal knob) are "private". Its 24 host parameters "Control 01" to
// "Control 24" (controls control_01..24) can each carry one of them: the slot's target is
// the private data "/effect/private_data/control_NN" (data = the control id; "" = empty),
// as its page's AutomationAssign dialog sets it. The slot then takes the target's name
// (REAPER shows it too) and value. Tested live 2026-12-09 (captures/ws-041, ws-042).

pub const AUTO_SLOTS: u8 = 24;

pub fn auto_slot_id(n: u8) -> String {
    format!("control_{n:02}")
}

/// "control_07" -> 7.
pub fn auto_slot_of(id: &str) -> Option<u8> {
    id.strip_prefix("control_").and_then(|n| n.parse().ok()).filter(|n| (1..=AUTO_SLOTS).contains(n))
}

/// The private-data path holding a slot's target.
pub fn auto_slot_path(n: u8) -> String {
    format!("/effect/private_data/{}/data", auto_slot_id(n))
}

/// Whether a slot is empty: it keeps its own name ("Control 07") until assigned.
pub fn auto_slot_is_empty(c: &Control) -> bool {
    c.name.starts_with("Control ")
}

/// Whether a control can go in a slot (what the plug-in's own dialog offers): automatable but
/// not already a host parameter.
pub fn is_assignable(c: &Control) -> bool {
    c.visibility == "private" && c.automatable && auto_slot_of(&c.id).is_none()
}

/// The slot already carrying this control (by its name), if any.
pub fn auto_slot_holding(controls: &[Control], target: &Control) -> Option<u8> {
    controls.iter().find(|c| auto_slot_of(&c.id).is_some() && c.name == target.name).and_then(|c| auto_slot_of(&c.id))
}

/// The first empty slot.
pub fn first_free_auto_slot(controls: &[Control]) -> Option<u8> {
    (1..=AUTO_SLOTS).find(|&n| controls.iter().any(|c| c.id == auto_slot_id(n) && auto_slot_is_empty(c)))
}

fn section_rows(rows: &mut Vec<Row>, controls: &[Control], ix: &HashMap<&str, usize>, s: Section) {
    rows.push(Row::heading(s.spoken(), ix.get(format!("{}_power", s.id()).as_str()).copied()));
    if let Some(&i) = ix.get(format!("{}_output", s.id()).as_str()) {
        rows.push(Row::plain(i, 1));
    }
    for n in 1..=s.slots() {
        let Some(&slot) = ix.get(format!("{}_{n}", s.id()).as_str()) else { continue };
        let power = ix.get(format!("{}_{n}_power", s.id()).as_str()).copied();
        rows.push(Row { control: Some(slot), label: None, slot: Some(Slot { section: s, n, power }), depth: 1, summary: Vec::new(), notes: None, special: None });
        let effect = &controls[slot].string_value;
        if effect == "None" || effect.is_empty() {
            continue;
        }
        let prefix = effect_name_prefix(s, effect);
        let strip = format!("{} ", s.in_names());
        for (i, c) in controls.iter().enumerate() {
            if c.name.starts_with(&prefix) {
                let label = c.name.strip_prefix(&strip).unwrap_or(&c.name).to_string();
                rows.push(Row { control: Some(i), label: Some(label), slot: None, depth: 2, summary: Vec::new(), notes: None, special: None });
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
    match row.special {
        Some(Special::ModSlot(n)) => return opal_mod_text(controls, n),
        Some(Special::Mseg(e)) => return mseg_line(controls, e),
        Some(Special::Seq) => return seq_line(controls),
        None => {}
    }
    match row.notes {
        Some((set, Some(pc))) => {
            let state = match note_state(controls, set, pc) {
                Some(on) => set.on_word(on),
                None => "in some octaves",
            };
            return format!("{}, {state}", NOTE_NAMES[pc as usize]);
        }
        Some((set, None)) => return format!("{}: {}", set.spoken(), note_set_text(controls, set)),
        None => {}
    }
    let Some(ci) = row.control else {
        let label = row.label.clone().unwrap_or_default();
        if row.summary.is_empty() {
            return label;
        }
        return format!("{label}, {}", registration_text(controls, &row.summary));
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

// ------------------------------------------------------------------ note sets (Vocal Tune)

/// Pitch classes as Vocal Tune shows them, two characters at most (UA writes "C#/Db").
pub const NOTE_NAMES: [&str; 12] =
    ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// The octaves the plug-in's keyboard shows and edits (MIDI notes 36 to 95): a note's state
/// is read from these.
const NOTE_OCTAVES_SHOWN: std::ops::RangeInclusive<usize> = 3..=7;
/// Every octave with a bitmask; the last holds only MIDI notes 120 to 127 (8 bits).
const NOTE_OCTAVES: std::ops::RangeInclusive<usize> = 0..=10;

fn note_mask(controls: &[Control], set: NoteSet, octave: usize) -> Option<u32> {
    let id = format!("{}{octave:02}", set.prefix());
    controls.iter().find(|c| c.id == id).and_then(|c| c.real_value.as_f64()).map(|v| v as u32)
}

/// Whether a pitch class is in the set across the shown octaves: Some(true/false), or None
/// when it differs between octaves.
pub fn note_state(controls: &[Control], set: NoteSet, pc: u8) -> Option<bool> {
    let states: Vec<bool> =
        NOTE_OCTAVES_SHOWN.filter_map(|k| note_mask(controls, set, k)).map(|m| m & (1 << pc) != 0).collect();
    if states.is_empty() {
        return Some(false);
    }
    let first = states[0];
    states.iter().all(|&s| s == first).then_some(first)
}

/// The set's notes, e.g. "C, D, E, F, G, A, B", "all 12" or "none" (notes that differ between
/// octaves are named with "in some octaves").
pub fn note_set_text(controls: &[Control], set: NoteSet) -> String {
    let mut on = Vec::new();
    let mut some = Vec::new();
    for pc in 0..12u8 {
        match note_state(controls, set, pc) {
            Some(true) => on.push(NOTE_NAMES[pc as usize]),
            Some(false) => {}
            None => some.push(NOTE_NAMES[pc as usize]),
        }
    }
    let mut text = match on.len() {
        12 => "all 12".to_string(),
        0 => "none".to_string(),
        _ => on.join(", "),
    };
    if !some.is_empty() {
        text.push_str(&format!("; in some octaves: {}", some.join(", ")));
    }
    text
}

/// The tree row of one note of a set (for saying its state).
pub fn note_row(set: NoteSet, pc: u8) -> Row {
    Row { depth: 2, notes: Some((set, Some(pc))), ..Row::heading(NOTE_NAMES[pc as usize], None) }
}

/// The bitmask control values that put exactly these pitch classes (bit n = pitch class n)
/// in the set, in every octave: (control id, value).
pub fn note_masks(set: NoteSet, pcs: u16) -> Vec<(String, f64)> {
    NOTE_OCTAVES
        .map(|k| {
            let bits = if k == 10 { pcs & 0xFF } else { pcs & 0xFFF };
            (format!("{}{k:02}", set.prefix()), bits as f64)
        })
        .collect()
}

/// The set's pitch classes now, as a 12-bit mask (from the shown octaves; a note counts when
/// it's in the set in any of them).
pub fn note_pcs(controls: &[Control], set: NoteSet) -> u16 {
    NOTE_OCTAVES_SHOWN.filter_map(|k| note_mask(controls, set, k)).fold(0u16, |acc, m| acc | (m as u16 & 0xFFF))
}

/// Note names typed by the user ("C D E F G A B", "C#, Eb", "all", "none") as a 12-bit mask.
pub fn parse_notes(text: &str) -> Option<u16> {
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "all" => return Some(0xFFF),
        "none" => return Some(0),
        _ => {}
    }
    let mut mask = 0u16;
    let mut any = false;
    // The last note named, so a following "sharp" or "flat" word can change it: "C sharp"
    // (as the tree says it), "D flat".
    // (pitch class, whether that word added it: "C C sharp" keeps the first C).
    let mut last: Option<(i32, bool)> = None;
    for word in t.split(|c: char| c.is_whitespace() || c == ',' || c == '/').filter(|w| !w.is_empty()) {
        if let ("sharp" | "flat", Some((pc, added))) = (word, last) {
            if added {
                mask &= !(1 << pc);
            }
            let pc = (pc + if word == "sharp" { 1 } else { -1 }).rem_euclid(12);
            mask |= 1 << pc;
            last = None;
            continue;
        }
        let mut chars = word.chars();
        let base: i32 = match chars.next()? {
            'c' => 0,
            'd' => 2,
            'e' => 4,
            'f' => 5,
            'g' => 7,
            'a' => 9,
            'b' => 11,
            _ => return None,
        };
        let shift: i32 = match chars.as_str() {
            "" => 0,
            "#" | "sharp" | "s" => 1,
            "b" | "flat" => -1,
            _ => return None,
        };
        let pc = (base + shift).rem_euclid(12);
        let added = mask & (1 << pc) == 0;
        mask |= 1 << pc;
        // Only a plain note can take a following "sharp" or "flat".
        last = (shift == 0).then_some((pc, added));
        any = true;
    }
    any.then_some(mask)
}

/// A drawbar registration as organists write it, grouped like the drawbars' colours (nine
/// drawbars: 2 brown, 4 white and black, 3 more; "88 8000 000"), with each digit apart so
/// a screen reader says the digits, not one big number: "8 8, 8 0 0 0, 0 0 0".
pub fn registration_text(controls: &[Control], bars: &[usize]) -> String {
    let digits: Vec<&str> = bars.iter().map(|&i| controls[i].string_value.as_str()).collect();
    let groups: Vec<&[&str]> = if digits.len() == 9 {
        vec![&digits[..2], &digits[2..6], &digits[6..]]
    } else {
        vec![&digits[..]]
    };
    groups.iter().map(|g| g.join(" ")).collect::<Vec<_>>().join(", ")
}

/// The digits of a typed registration ("888000000", "88 8000 000", "8,8,8"): one per
/// drawbar, 0 to 8. None unless there is exactly one digit per drawbar.
pub fn parse_registration(text: &str, bars: usize) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.chars().filter(|c| !c.is_whitespace() && *c != ',' && *c != '-').map(|c| c.to_digit(10).map(|d| d as u8)).collect::<Option<_>>()?;
    (digits.len() == bars && digits.iter().all(|&d| d <= 8)).then_some(digits)
}

/// Paradise's chain, e.g.
/// "Pre-FX: TS Overdrive, Gold Overdrive off. Amp: Beast '83, 4x12 Stripped GB. Post-FX: ...".
fn paradise_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let get = |id: &str| ix.get(id).map(|&i| &controls[i]);
    let section = |s: Section| {
        let mut parts = Vec::new();
        for n in 1..=s.slots() {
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

// ------------------------------------------------------------------ Electra 88

/// The id prefix of each pedal effect's knobs ("Wah" -> wah_cutoff, wah_speed...).
fn electra_pedal_prefix(effect: &str) -> Option<&'static str> {
    Some(match effect {
        "Wah" => "wah_",
        "Fil-Tron" => "filtron_",
        "Compressor" => "compressor_",
        "Phaser" => "phaser_",
        "Chorus" => "chorus_",
        "Spring Verb" => "spring_",
        "Tape Echo" => "tape_echo_",
        "Flanger" => "flanger_",
        _ => return None,
    })
}

/// The id prefix of each amp model's own controls (Direct has none).
fn electra_amp_prefix(model: &str) -> Option<&'static str> {
    Some(match model {
        "Suitcase" => "suitcase_",
        "Rotary Speaker" => "rotary_",
        "Silver Double" => "double_",
        _ => return None,
    })
}

/// The studio rack in signal order, as UA's manual lists it: "The five studio effects (EQ,
/// Compression, Modulation, Delay, and Reverb) are fixed, but you can swap the locations of
/// the EQ and Compressor" (studio_eq_post_comp On = Compressor first). (spoken name, id
/// prefix); each unit's on/off is <prefix>power.
const ELECTRA_STUDIO: [(&str, &str); 5] = [
    ("EQ", "studio_eq_"),
    ("Compressor", "studio_comp_"),
    ("Modulation", "studio_mod_"),
    ("Delay", "studio_delay_"),
    ("Reverb", "studio_reverb_"),
];

/// The studio units in their current order: EQ and Compressor swap when EQ Post Comp is On.
fn electra_studio_order(controls: &[Control], ix: &HashMap<&str, usize>) -> Vec<(&'static str, &'static str)> {
    let mut units = ELECTRA_STUDIO.to_vec();
    if ix.get("studio_eq_post_comp").is_some_and(|&i| controls[i].string_value == "On") {
        units.swap(0, 1);
    }
    units
}

/// Controls never shown in the tree (the Filter still finds them): the on-screen keyboard's
/// note trigger and the rotary speaker's animation angles.
const ELECTRA_HIDDEN: [&str; 3] = ["ui_keyboard_trigger", "rotary_horn_angle", "rotary_drum_angle"];

/// Of a delay's two time controls, the one in use: the note value when synced, else ms.
fn electra_unused_time(controls: &[Control], ix: &HashMap<&str, usize>, id: &str) -> bool {
    let synced = |sync: &str| ix.get(sync).is_some_and(|&i| controls[i].string_value == "On");
    match id {
        "tape_echo_time_ms" => synced("tape_echo_sync"),
        "tape_echo_time_sync" => !synced("tape_echo_sync"),
        "studio_delay_time" => synced("studio_delay_sync"),
        "studio_delay_time_sync" => !synced("studio_delay_sync"),
        _ => false,
    }
}

/// Electra 88 as a tree, in signal order (from its page code: preamp and vibrato are shown
/// with every amp model; each model adds its own panel):
///   Piano                    response, tuning, sustain pedal and noises
///   Pedals                   Slot 1..3 (slot 1: filters; 2 and 3: the others), each
///                            holding its effect's knobs
///   Preamp                   volume, treble, bass, vibrato
///   Amp, Suitcase            (amp model) room level, then the model's own controls
///   Studio                   EQ, Compressor, Modulation, Delay, Reverb (EQ and Compressor swap with EQ Post Comp), each with its on/off
///                            and its knobs
///   Output
/// The tape echo and studio delay show only the time control in use (synced or ms).
fn electra_rows(controls: &[Control]) -> Vec<Row> {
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
    // Every control whose id starts with `prefix`, in the plug-in's order, except `skip`.
    let with_prefix = |rows: &mut Vec<Row>, prefix: &str, skip: &[&str], depth: u8, strip: &str| {
        for (i, c) in controls.iter().enumerate() {
            if c.id.starts_with(prefix)
                && !skip.contains(&c.id.as_str())
                && !ELECTRA_HIDDEN.contains(&c.id.as_str())
                && !electra_unused_time(controls, &ix, &c.id)
            {
                let label = c.name.strip_prefix(strip).map(str::to_string);
                rows.push(Row { control: Some(i), label, slot: None, depth, summary: Vec::new(), notes: None, special: None });
            }
        }
    };

    rows.push(Row::heading("Piano", None));
    add(
        &mut rows,
        &[
            "sensitivity",
            "dynamics",
            "velocity_shape",
            "velocity_s_curve",
            "release_level",
            "tuning_condition",
            "tuning_stretch",
            "tuning",
            "ua_standard_master_tuning_offset",
            "keyboard_noise_floor",
            "sustain_pedal_type",
            "sustain_pedal_noise_velocity",
            "sustain_pedal_noise_volume",
            "modwheel_destination",
        ],
        1,
    );

    rows.push(Row::heading("Pedals", None));
    let s = Section::Pedals;
    for n in 1..=s.slots() {
        let Some(slot) = id(&format!("{}_{n}", s.id())) else { continue };
        let power = id(&format!("{}_{n}_power", s.id()));
        rows.push(Row { control: Some(slot), label: None, slot: Some(Slot { section: s, n, power }), depth: 1, summary: Vec::new(), notes: None, special: None });
        if let Some(prefix) = electra_pedal_prefix(&controls[slot].string_value) {
            with_prefix(&mut rows, prefix, &[], 2, "");
        }
    }

    rows.push(Row::heading("Preamp", None));
    add(
        &mut rows,
        &["preamp_volume", "preamp_treble", "preamp_bass", "vibrato_enable", "vibrato_speed", "vibrato_intensity"],
        1,
    );

    rows.push(Row::heading("Amp", id("amp_model")));
    add(&mut rows, &["room_level"], 1);
    if let Some(prefix) = id("amp_model").and_then(|a| electra_amp_prefix(&controls[a].string_value)) {
        with_prefix(&mut rows, prefix, &[], 1, "");
    }

    rows.push(Row::heading("Studio", None));
    for (name, prefix) in electra_studio_order(controls, &ix) {
        let power_id = format!("{prefix}power");
        rows.push(Row { control: id(&power_id), label: Some(name.to_string()), slot: None, depth: 1, summary: Vec::new(), notes: None, special: None });
        with_prefix(&mut rows, prefix, &[power_id.as_str()], 2, "Studio ");
    }

    rows.push(Row::heading("Output", None));
    add(&mut rows, &["output"], 1);
    rows
}

/// Electra's chain, e.g. "Pedals: Wah, Phaser off. Amp: Suitcase. Studio: EQ, Compressor."
fn electra_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let get = |id: &str| ix.get(id).map(|&i| &controls[i]);
    let s = Section::Pedals;
    let mut pedals = Vec::new();
    for n in 1..=s.slots() {
        let Some(c) = get(&format!("{}_{n}", s.id())) else { continue };
        if is_empty_slot(c) {
            continue;
        }
        let off = get(&format!("{}_{n}_power", s.id())).is_some_and(is_off);
        pedals.push(if off { format!("{} off", c.string_value) } else { c.string_value.clone() });
    }
    let pedals = if pedals.is_empty() { "none".to_string() } else { pedals.join(", ") };
    let amp = get("amp_model").map(|a| a.string_value.clone()).unwrap_or_default();
    let studio: Vec<&str> = electra_studio_order(controls, &ix)
        .iter()
        .filter(|(_, p)| get(&format!("{p}power")).is_some_and(|c| !is_off(c)))
        .map(|(n, _)| *n)
        .collect();
    let studio = if studio.is_empty() { "all off".to_string() } else { studio.join(", ") };
    format!("Pedals: {pedals}. Amp: {amp}. Studio: {studio}.")
}

// ------------------------------------------------------------------ Topline Vocal Suite

/// A module of the chain: (spoken name, on/off control, its own controls, parts). A part is
/// a sub-module with its own on/off (Analog's Color and Saturate, the Dynamics' Gate,
/// De-Esser and Compression, the EQ's Air).
type VsPart = (&'static str, &'static str, &'static [&'static str]);
type VsModule = (&'static str, &'static str, &'static [&'static str], &'static [VsPart]);

const VS_TUNE: VsModule = ("Tune", "tune_power", &["tune_key", "tune_scale", "tune_speed", "tune_depth", "tune_reference"], &[]);
const VS_SHIFT: VsModule =
    ("Shift", "shift_power", &["shift_pitch", "shift_formant", "shift_link", "shift_mix", "shift_mode"], &[]);
const VS_ANALOG: VsModule = (
    "Analog",
    "analog_power",
    &["analog_circuit", "analog_tone"],
    &[("Color", "color_power", &["color"]), ("Saturate", "saturate_power", &["saturate"])],
);
const VS_DYNAMICS: VsModule = (
    "Dynamics",
    "dynamics_power",
    &[],
    &[
        ("Compression", "compression_power", &["compression_amount", "compression_style"]),
        ("Gate", "gate_power", &["gate_threshold"]),
        ("De-Esser", "de_esser_power", &["de_esser_amount", "de_esser_solo"]),
    ],
);
const VS_EQ: VsModule = (
    "EQ",
    "eq_power",
    &[
        "eq_curve",
        "eq_scale",
        "eq_lows",
        "eq_highs",
        "eq_low_filter",
        "eq_high_filter",
        "eq_low_boost",
        "eq_low_cut",
        "eq_low_mid_boost",
        "eq_low_mid_cut",
        "eq_high_mid_boost",
        "eq_high_mid_cut",
        "eq_high_boost",
        "eq_high_cut",
        "eq_output_gain",
        "eq_dyn_swap",
    ],
    &[("Air", "eq_air_power", &["eq_air"])],
);
const VS_EFFECTS: [VsModule; 4] = [
    ("Modulation", "modulation_power", &["modulation_style", "modulation_intensity", "modulation_blend"], &[]),
    (
        "Delay",
        "delay_power",
        &[
            "delay_style",
            "delay_time",
            "delay_mix",
            "delay_feedback",
            "delay_width",
            "delay_modulation",
            "delay_hpf",
            "delay_lpf",
            "delay_to_reverb",
        ],
        &[],
    ),
    (
        "Reverb",
        "reverb_power",
        &["reverb_type", "reverb_mix", "reverb_length", "reverb_predelay", "reverb_hpf", "reverb_lpf", "reverb_modulation"],
        &[],
    ),
    ("FX Duck", "fx_duck_power", &["fx_duck_amount"], &[]),
];

/// The modules in processing order, from the plug-in's page (its on/off buttons, in order):
/// Tune, Shift, Analog, then Dynamics and EQ, then the effects. UA's manual: "switchable
/// Comp/EQ order"; the swap button's icon is "icon_swap_dyn_eq": with EQ-Dyn Swap On, EQ
/// comes before Dynamics.
fn vocal_suite_modules(controls: &[Control], ix: &HashMap<&str, usize>) -> Vec<VsModule> {
    let swapped = ix.get("eq_dyn_swap").is_some_and(|&i| controls[i].string_value == "On");
    let mut out = vec![VS_TUNE, VS_SHIFT, VS_ANALOG];
    if swapped {
        out.extend([VS_EQ, VS_DYNAMICS]);
    } else {
        out.extend([VS_DYNAMICS, VS_EQ]);
    }
    out.extend(VS_EFFECTS);
    out
}

/// Topline Vocal Suite as a tree. REAPER can't switch most of its modules on or off, nor
/// choose any style or type; here each module says whether it's on ("Reverb, On"), switches
/// with Ctrl+Left/Right, and holds its controls and its parts:
///   Input                     input trim
///   Tune, Shift, Analog (Color, Saturate), Dynamics (Compression, Gate, De-Esser), EQ (Air),
///   Modulation, Delay, Reverb, FX Duck    in processing order (EQ-Dyn Swap reorders)
///   Output                    output trim, power, tuning offset
/// Hidden: Tool Tips (the plug-in window's own setting).
fn vocal_suite_rows(controls: &[Control]) -> Vec<Row> {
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
    add(&mut rows, &["input_trim"], 1);
    for (name, power, ids, parts) in vocal_suite_modules(controls, &ix) {
        rows.push(Row::heading(name, id(power)));
        add(&mut rows, ids, 1);
        for (part, part_power, part_ids) in parts {
            rows.push(Row { depth: 1, ..Row::heading(part, id(part_power)) });
            add(&mut rows, part_ids, 2);
        }
        // Tune's custom scale (private data, see private_choices): "Custom Scale, On",
        // holding the 12 notes, each Allowed, Removed or Ignored.
        if name == "Tune" {
            if let Some(custom) = id(&format!("{PRIVATE}tune_custom")) {
                rows.push(Row { depth: 1, label: Some("Custom Scale".into()), ..Row::plain(custom, 1) });
                for (note_id, _) in VS_NOTES {
                    if let Some(i) = id(&format!("{PRIVATE}{note_id}")) {
                        rows.push(Row::plain(i, 2));
                    }
                }
            }
        }
    }
    rows.push(Row::heading("Output", None));
    add(&mut rows, &["output_trim", "power", "ua_standard_master_tuning_offset"], 1);
    rows
}

const PRIVATE: &str = crate::uapw::PRIVATE_PREFIX;

/// Vocal Suite's custom scale notes: private data id and name (its page: tuneIDs, noteNames).
const VS_NOTES: [(&str, &str); 12] = [
    ("tune_c", "C"),
    ("tune_c_sharp", "C#"),
    ("tune_d", "D"),
    ("tune_d_sharp", "D#"),
    ("tune_e", "E"),
    ("tune_f", "F"),
    ("tune_f_sharp", "F#"),
    ("tune_g", "G"),
    ("tune_g_sharp", "G#"),
    ("tune_a", "A"),
    ("tune_a_sharp", "A#"),
    ("tune_b", "B"),
];

/// Settings a plug-in keeps in private data, to show as choice controls: (private data name,
/// label, choices stored as 0, 1, 2...). Vocal Suite's custom scale, from its page code:
/// tune_custom 0/1 (the custom scale is used), and per note 0 = Allow, 1 = Disallow,
/// 2 = Ignore (its enum Allow/Disallow/Ignore/Current).
pub fn private_choices(plugin_id: &str) -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    if plugin_id != VOCAL_SUITE {
        return Vec::new();
    }
    let mut out: Vec<(&'static str, &'static str, &'static [&'static str])> =
        vec![("tune_custom", "Custom Scale", &["Off", "On"])];
    for (note_id, name) in VS_NOTES {
        out.push((note_id, name, &["Allowed", "Removed", "Ignored"]));
    }
    out
}

/// The chain in one sentence: the modules that are on, in order, with their key setting,
/// e.g. "Tune C Chromatic. Shift. Analog Solid State, Flat. Compression Focused. Gate.
/// De-Esser. EQ Full Range. Modulation Chorus. Delay Studio Tape, 1/4. Reverb Plate. FX Duck."
fn vocal_suite_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let val = |id: &str| ix.get(id).map(|&i| controls[i].string_value.clone()).unwrap_or_default();
    let on = |id: &str| ix.get(id).is_some_and(|&i| controls[i].string_value == "On");
    let detail = |name: &str| -> String {
        match name {
            "Tune" => format!(" {} {}", val("tune_key"), val("tune_scale")),
            "Analog" => format!(" {}, {}", val("analog_circuit"), val("analog_tone")),
            "Compression" => format!(" {}", val("compression_style")),
            "EQ" => format!(" {}", val("eq_curve")),
            "Modulation" => format!(" {}", val("modulation_style")),
            "Delay" => format!(" {}, {}", val("delay_style"), val("delay_time")),
            "Reverb" => format!(" {}", val("reverb_type")),
            _ => String::new(),
        }
    };
    let mut parts = Vec::new();
    for (name, power, _, subs) in vocal_suite_modules(controls, &ix) {
        if !on(power) {
            continue;
        }
        match name {
            // Dynamics has no setting of its own: name the parts that are on.
            "Dynamics" => {
                for (sub, sub_power, _) in subs {
                    if on(sub_power) {
                        parts.push(format!("{sub}{}", detail(sub)));
                    }
                }
            }
            "EQ" if on("eq_air_power") => parts.push(format!("EQ{}, with Air", detail("EQ"))),
            _ => parts.push(format!("{name}{}", detail(name))),
        }
    }
    if parts.is_empty() {
        return "Everything is off.".to_string();
    }
    parts.join(". ") + "."
}

// ------------------------------------------------------------------ Topline Vocal Tune

/// Topline Vocal Tune as a tree. REAPER has the main correction controls; not the custom
/// scale (bitmasks, see NoteSet), the MIDI settings or Live/Mixing mode.
///   Correction              key, scale, speed, sustain, natural mode and amount
///   Shift, On               (shift on/off) mix, pitch, formant, link
///   Custom Scale, Off       (custom on/off) keyboard mode, then the two note lists:
///     Allowed notes: C, D, E...   its 12 notes, "C, allowed" (Space toggles)
///     Ignored notes: none         likewise
///   MIDI                    input, latch, pitch wheel depth, octaves
///   Settings                mode, key finder, reference pitch, power, tuning offset
fn vocal_tune_rows(controls: &[Control]) -> Vec<Row> {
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
    rows.push(Row::heading("Correction", None));
    add(&mut rows, &["key", "scale", "speed", "sustain", "natural_mode", "natural"], 1);

    rows.push(Row::heading("Shift", id("shift_enable")));
    add(&mut rows, &["shift_mix", "pitch_shift", "formant_shift", "formant_link"], 1);

    rows.push(Row::heading("Custom Scale", id("custom")));
    add(&mut rows, &["kb_mode"], 1);
    for set in [NoteSet::Allowed, NoteSet::Ignored] {
        if (0..=10).all(|k| id(&format!("{}{k:02}", set.prefix())).is_none()) {
            continue;
        }
        rows.push(Row { depth: 1, notes: Some((set, None)), ..Row::heading(set.spoken(), None) });
        for pc in 0..12u8 {
            rows.push(Row { depth: 2, notes: Some((set, Some(pc))), ..Row::heading(NOTE_NAMES[pc as usize], None) });
        }
    }

    rows.push(Row::heading("MIDI", None));
    add(&mut rows, &["midi_input", "midi_latch", "pitch_wheel_depth", "octaves"], 1);

    rows.push(Row::heading("Settings", None));
    add(
        &mut rows,
        &["mode", "key_finder", "ref_pitch_in_hz", "ref_pitch", "power", "ua_standard_master_tuning_offset"],
        1,
    );
    rows
}

/// E.g. "Key C, Chromatic, speed 40. Shift on. Custom scale off; allowed notes: all 12."
fn vocal_tune_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let val = |id: &str| ix.get(id).map(|&i| controls[i].string_value.clone()).unwrap_or_default();
    format!(
        "Key {}, {}, speed {}. Shift {}. Custom scale {}; allowed notes: {}.",
        val("key"),
        val("scale"),
        val("speed"),
        val("shift_enable").to_lowercase(),
        val("custom").to_lowercase(),
        note_set_text(controls, NoteSet::Allowed)
    )
}

// ------------------------------------------------------------------ simple grouped panels

/// A tree of plain groups: (heading, its on/off control or "", its controls). Controls not
/// in the plug-in are skipped, and so are empty groups.
fn grouped_rows(controls: &[Control], groups: &[(&str, &str, &[&str])]) -> Vec<Row> {
    let ix = index(controls);
    let mut rows = Vec::new();
    for (name, power, ids) in groups {
        let power = (!power.is_empty()).then(|| ix.get(power).copied()).flatten();
        let members: Vec<usize> = ids.iter().filter_map(|id| ix.get(id).copied()).collect();
        if members.is_empty() && power.is_none() {
            continue;
        }
        rows.push(Row::heading(name, power));
        rows.extend(members.into_iter().map(|i| Row::plain(i, 1)));
    }
    rows
}

fn value_of(controls: &[Control], id: &str) -> String {
    controls.iter().find(|c| c.id == id).map(|c| c.string_value.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ Ravel Grand Piano

/// Ravel: REAPER has volume, tone, mics and reverse mix; the rest of the piano's character
/// (dynamics, polyphony, pedal, noises, reverb, tuning) is only reachable here.
fn ravel_rows(controls: &[Control]) -> Vec<Row> {
    grouped_rows(
        controls,
        &[
            ("Sound", "", &["volume", "tone", "mics", "dynamics", "highest_dynamic", "reverse_mix"]),
            ("Reverb", "", &["rev_length", "res_to_rev"]),
            ("Pedal and Noises", "", &["pedal_type", "pedal_sound_volume", "key_noise_volume", "silent_note_vel"]),
            ("Settings", "", &["polyphony", "tuning", "ua_standard_master_tuning_offset"]),
        ],
    )
}

/// E.g. "Volume 0.0 dB, tone 0.0, dynamics 0.0, highest dynamic LIMIT. Pedal Off. Polyphony Medium."
fn ravel_summary(controls: &[Control]) -> String {
    let v = |id: &str| value_of(controls, id);
    format!(
        "Volume {}, tone {}, dynamics {}, highest dynamic {}. Pedal {}. Polyphony {}.",
        v("volume"),
        v("tone"),
        v("dynamics"),
        v("highest_dynamic"),
        v("pedal_type"),
        v("polyphony")
    )
}

// ------------------------------------------------------------------ PolyMAX

/// PolyMAX: a flat panel; REAPER can't reach the arpeggiator, the modulation sources, the
/// LFO shape and sync, the effect types, noise colour, voice panning or the playing setup.
fn polymax_rows(controls: &[Control]) -> Vec<Row> {
    grouped_rows(
        controls,
        &[
            (
                "Voice",
                "",
                &[
                    "polyphony",
                    "unison",
                    "note_trigger_mode",
                    "glide_rate",
                    "voice_panning",
                    "pitch_bend_range",
                    "tuning",
                    "ua_standard_master_tuning_offset",
                ],
            ),
            ("Arpeggiator", "arp_enable", &["arp_mode", "arp_rate", "arp_range"]),
            ("Oscillator 1", "", &["osc1_shape", "osc1_coarse_tune", "osc1_fine_tune", "osc1_fm_amount"]),
            ("Oscillator 2", "", &["osc2_shape", "osc2_coarse_tune", "osc2_fine_tune", "osc2_sync"]),
            ("Mixer", "", &["osc1_volume", "osc2_volume", "noise_volume", "noise_color"]),
            (
                "Filter",
                "",
                &["filter_mode", "filter_slope", "filter_cutoff_freq", "filter_resonance", "filter_env_amt", "filter_key_follow", "filter_lfo_amt"],
            ),
            (
                "Filter Envelope",
                "",
                &["filter_env_attack", "filter_env_decay", "filter_env_sustain", "filter_env_release", "filter_env_velocity"],
            ),
            (
                "Amp Envelope",
                "",
                &["amp_env_attack", "amp_env_decay", "amp_env_sustain", "amp_env_release", "amp_env_velocity"],
            ),
            (
                "Modulation",
                "",
                &[
                    "pitch_mod",
                    "pitch_mod_source",
                    "osc1_shape_mod",
                    "osc1_shape_mod_source",
                    "osc2_shape_mod",
                    "osc2_shape_mod_source",
                    "osc1_fm_mod",
                    "osc1_fm_mod_source",
                    "osc2_sync_mod",
                    "osc2_sync_mod_source",
                    "mod_wheel",
                    "mod_wheel_amt",
                    "mod_wheel_dest",
                ],
            ),
            ("LFO", "", &["lfo_rate", "lfo_shape", "lfo_sync"]),
            ("Mod FX", "mod_fx_enable", &["mod_fx_type", "mod_fx_rate", "mod_fx_depth"]),
            ("Space FX", "", &["space_fx_type", "space_fx_amount", "space_fx_param1", "space_fx_param2"]),
            ("Output", "", &["master_volume"]),
        ],
    )
}

/// E.g. "Osc 1 SAWTOOTH, osc 2 SAWTOOTH -12. Filter LP 4P, cutoff 30.0 k. Arpeggiator OUT.
/// Mod FX OFF. Space FX HALL, amount 0."
fn polymax_summary(controls: &[Control]) -> String {
    let v = |id: &str| value_of(controls, id);
    format!(
        "Osc 1 {}, osc 2 {} {}. Filter {} {}, cutoff {}. Arpeggiator {}. Mod FX {}. Space FX {}, amount {}.",
        v("osc1_shape"),
        v("osc2_shape"),
        v("osc2_coarse_tune"),
        v("filter_mode"),
        v("filter_slope"),
        v("filter_cutoff_freq"),
        v("arp_enable"),
        v("mod_fx_enable"),
        v("space_fx_type"),
        v("space_fx_amount")
    )
}

// ------------------------------------------------------------------ Opal

/// Opal's modulation matrix: 16 slots, each mod<N>_<field>. None of these are REAPER
/// parameters (nor the multi-segment envelopes); 453 of Opal's 534 controls are hidden.
pub const OPAL_MOD_SLOTS: u8 = 16;
/// The slot's fields, as in its Matrix row (UA's manual: Source, Amount, Offset, Mod Via, its Amount,
/// Destination); Mute is the slot's own switch (the slot line), Enable and Order are kept inside.
const OPAL_MOD_FIELDS: [&str; 7] = ["source", "amt", "offset", "via", "via_amt", "dest", "enable"];
/// Each multi-segment envelope's own settings, then its segments up to End.
pub const OPAL_MSEG_SETTINGS: [&str; 6] = ["gate_source", "sync", "speed", "loop", "end", "release"];
const OPAL_MAX_SEGMENTS: u8 = 32;

fn opal_val(controls: &[Control], id: &str) -> String {
    value_of(controls, id)
}

/// "Mod 3, LFO 1 to FILTER1 CUTOFF, 25.0, via VELOCITY 10.0, muted" or "Mod 3, empty"; "off"
/// when the slot is switched off.
fn opal_mod_text(controls: &[Control], n: u8) -> String {
    let v = |f: &str| opal_val(controls, &format!("mod{n}_{f}"));
    let (source, dest) = (v("source"), v("dest"));
    if source == "NONE" && dest == "NONE" {
        return format!("Mod {n}, empty");
    }
    let mut t = format!("Mod {n}, {source} to {dest}, {}", v("amt"));
    let via = v("via");
    if via != "NONE" && !via.is_empty() {
        t.push_str(&format!(", via {via} {}", v("via_amt")));
    }
    if v("enable") == "OFF" {
        t.push_str(", off");
    }
    if v("mute") == "ON" {
        t.push_str(", muted");
    }
    t
}

/// Whether a special row's text depends on this control (so it must be refreshed when the
/// control changes).
pub fn special_depends_on(special: Special, id: &str) -> bool {
    match special {
        Special::ModSlot(n) => id.strip_prefix(&format!("mod{n}_")).is_some(),
        Special::Mseg(e) => mseg_of(id) == Some(e),
        Special::Seq => id.starts_with("seq_"),
    }
}

/// A Multi-Seg as one tree line: "Multi-Seg 1, 4 segments, loop on, sync on. Enter to edit".
/// Its settings and segments are edited in the Multi-Seg editor.
fn mseg_line(controls: &[Control], e: u8) -> String {
    let on = |f: &str| {
        let v = opal_val(controls, &mseg_setting_id(e, f));
        if v == "true" || v == "ON" { "on" } else { "off" }
    };
    let n = opal_segments_used(controls, e);
    format!("Multi-Seg {e}, {n} segments, loop {}, sync {}. Enter to edit", on("loop"), on("sync"))
}

/// How many segments a multi-segment envelope uses (its End), 1 to 32.
pub fn opal_segments_used(controls: &[Control], e: u8) -> u8 {
    opal_val(controls, &format!("multiseg{e}_end"))
        .trim()
        .parse::<f64>()
        .map(|n| (n.round() as i64).clamp(1, OPAL_MAX_SEGMENTS as i64) as u8)
        .unwrap_or(OPAL_MAX_SEGMENTS)
}

/// Opal as a tree, following its panel:
///   Voice, Macros, Oscillator 1-3, Mixer, Filters (Filter 1, Filter 2), Amp/Filter/Aux
///   Envelope, LFO 1-2, Multi-Seg 1-2 (settings, then Segment 1..End, each holding its rate,
///   level, curve and gate), Sample and Hold, Modulation (Mod 1-16: each slot one line, its
///   on/off on Ctrl+Left/Right, its fields inside), Insert FX, Output FX, Output.
fn opal_rows(controls: &[Control]) -> Vec<Row> {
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
    let sub = |name: &str, control: Option<usize>| Row { depth: 1, ..Row::heading(name, control) };

    rows.push(Row::heading("Voice", None));
    add(
        &mut rows,
        &[
            "polyphony",
            "priority",
            "note_trigger_mode",
            "glide_rate",
            "glide_mode",
            "glide_trigger_mode",
            "pitch_bend_range",
            "vibrato_range",
            "tuning",
            "ua_standard_master_tuning_offset",
        ],
        1,
    );

    rows.push(Row::heading("Macros", None));
    for n in 1..=4 {
        add(&mut rows, &[&format!("macro{n}"), &format!("macro_name{n}")], 1);
    }
    add(&mut rows, &["mod_wheel", "mod_wheel_name"], 1);

    for n in 1..=3 {
        let p = format!("osc{n}_");
        rows.push(Row::heading(&format!("Oscillator {n}"), None));
        let own: Vec<String> = [
            "wavenum", "shape", "coarse_tune", "fine_tune", "keytrack", "ensemble", "fm_amount", "am_amount", "sync", "sub_level",
            "sub_octave",
        ]
        .iter()
        .map(|f| format!("{p}{f}"))
        .collect();
        add(&mut rows, &own.iter().map(String::as_str).collect::<Vec<_>>(), 1);
    }

    rows.push(Row::heading("Mixer", None));
    for n in 1..=3 {
        add(&mut rows, &[&format!("osc{n}_volume"), &format!("osc{n}_filter")], 1);
    }
    add(&mut rows, &["noise_volume", "noise_color", "noise_filter"], 1);

    rows.push(Row::heading("Filters", None));
    add(&mut rows, &["filter_routing"], 1);
    for n in 1..=2 {
        rows.push(sub(&format!("Filter {n}"), None));
        let ids: Vec<String> = ["mode", "slope", "cutoff_freq", "resonance", "env_amt", "lfo2_amt", "key_follow", "vel_amt"]
            .iter()
            .map(|f| format!("filter{n}_{f}"))
            .collect();
        add(&mut rows, &ids.iter().map(String::as_str).collect::<Vec<_>>(), 2);
    }

    for (name, p) in [("Amp Envelope", "amp_env_"), ("Filter Envelope", "filter_env_"), ("Aux Envelope", "aux_env_")] {
        rows.push(Row::heading(name, None));
        let ids: Vec<String> =
            ["attack", "decay", "sustain", "release", "velocity", "gate_source"].iter().map(|f| format!("{p}{f}")).collect();
        add(&mut rows, &ids.iter().map(String::as_str).collect::<Vec<_>>(), 1);
    }

    for n in 1..=2 {
        rows.push(Row::heading(&format!("LFO {n}"), None));
        let ids: Vec<String> =
            ["shape", "rate", "sync", "trigger", "phase", "tilt", "randomness"].iter().map(|f| format!("lfo{n}_{f}")).collect();
        add(&mut rows, &ids.iter().map(String::as_str).collect::<Vec<_>>(), 1);
    }

    for e in 1..=2u8 {
        if id(&format!("multiseg{e}_end")).is_none() {
            continue;
        }
        // One line; its settings and segments are in the Multi-Seg editor (Enter).
        rows.push(Row { special: Some(Special::Mseg(e)), ..Row::heading(&format!("Multi-Seg {e}"), None) });
    }

    rows.push(Row::heading("Sample and Hold", None));
    add(&mut rows, &["s_and_h_trigger", "s_and_h_source1", "s_and_h_source2", "s_and_h_source_mix"], 1);

    rows.push(Row::heading("Modulation", None));
    for n in 1..=OPAL_MOD_SLOTS {
        // The slot line switches Mute, as the Matrix row's Mute button does (manual).
        let Some(mute) = id(&format!("mod{n}_mute")) else { continue };
        rows.push(Row { special: Some(Special::ModSlot(n)), ..sub(&format!("Mod {n}"), Some(mute)) });
        let ids: Vec<String> = OPAL_MOD_FIELDS.iter().map(|f| format!("mod{n}_{f}")).collect();
        add(&mut rows, &ids.iter().map(String::as_str).collect::<Vec<_>>(), 2);
        add(&mut rows, &[&format!("mod{n}_order")], 2);
    }

    rows.push(Row::heading("Insert FX", None));
    add(&mut rows, &["insert_fx_type", "insert_fx_param1", "insert_fx_param2", "insert_fx_param3"], 1);

    rows.push(Row::heading("Output FX", None));
    add(&mut rows, &["output_fx_routing"], 1);
    for n in 1..=2 {
        rows.push(sub(&format!("Output FX {n}"), None));
        let ids: Vec<String> =
            ["type", "amount", "param1", "param2", "param3"].iter().map(|f| format!("output_fx{n}_{f}")).collect();
        add(&mut rows, &ids.iter().map(String::as_str).collect::<Vec<_>>(), 2);
    }

    rows.push(Row::heading("Output", None));
    add(&mut rows, &["master_volume", "pan"], 1);
    rows
}

/// E.g. "Oscillators: 1 Analog SAWTOOTH, 2 ..., 3 .... Filters SERIES: 1 LP 40.0 k, 2 LP 40.0 k.
/// 2 modulation slots in use. Insert FX BYPASS. Output FX DELAY M BPM, ALIENVERB."
fn opal_summary(controls: &[Control]) -> String {
    let v = |id: &str| opal_val(controls, id);
    let oscs: Vec<String> =
        (1..=3).map(|n| format!("{n} {} {}", v(&format!("osc{n}_wavenum")), v(&format!("osc{n}_shape")))).collect();
    let filters: Vec<String> =
        (1..=2).map(|n| format!("{n} {} {}", v(&format!("filter{n}_mode")), v(&format!("filter{n}_cutoff_freq")))).collect();
    let used = (1..=OPAL_MOD_SLOTS)
        .filter(|n| v(&format!("mod{n}_source")) != "NONE" || v(&format!("mod{n}_dest")) != "NONE")
        .count();
    format!(
        "Oscillators: {}. Filters {}: {}. {used} modulation slots in use. Insert FX {}. Output FX {}, {}.",
        oscs.join(", "),
        v("filter_routing"),
        filters.join(", "),
        v("insert_fx_type"),
        v("output_fx1_type"),
        v("output_fx2_type")
    )
}

// ------------------------------------------------------------------ Step grid editors
//
// One editor window for Opal's Multi-Segs and Anthem's step sequencer: a grid whose rows are
// segments or steps and whose columns are their values, modelled on OSARA's envelope point
// readouts, Ableton Live 12's breakpoint editing and the W3C grid pattern.

pub const OPAL_MAX_SEGS: u8 = OPAL_MAX_SEGMENTS;

/// Opal's Multi-Seg columns: (field in the control ids, spoken name). UA's manual calls the
/// curve the segment's shape and the gate its gate out.
pub const MSEG_COLS: [(&str, &str); 4] = [("rate", "Rate"), ("level", "Level"), ("curve", "Shape"), ("gate", "Gate")];

/// Anthem's sequencer columns. Note and Octave are the Pitch lane (UA's manual: semitones,
/// and an octave shift of up to three octaves).
pub const SEQ_COLS: [(&str, &str); 5] =
    [("step_on", "On"), ("semitones", "Note"), ("octaves", "Octave"), ("gate", "Gate"), ("velocity", "Velocity")];
pub const SEQ_STEPS: u8 = 16;
/// Anthem's sequencer settings (its Global panel, and the lane lengths with their link).
pub const SEQ_SETTINGS: [&str; 10] = [
    "seq_enable",
    "seq_rate",
    "seq_direction",
    "seq_swing",
    "seq_gate_scale",
    "seq_retrigger",
    "seq_lane_length_link",
    "seq_pitch_length",
    "seq_gate_length",
    "seq_velocity_length",
];

/// What a step grid editor edits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grid {
    /// Opal's Multi-Seg 1 or 2.
    Mseg(u8),
    /// Anthem's step sequencer.
    Seq,
}

impl Default for Grid {
    fn default() -> Grid {
        Grid::Mseg(1)
    }
}

impl Grid {
    /// For window messages: 1 and 2 are the Multi-Segs, 9 the sequencer.
    pub fn code(self) -> usize {
        match self {
            Grid::Mseg(e) => e as usize,
            Grid::Seq => 9,
        }
    }
    pub fn from_code(code: usize) -> Option<Grid> {
        match code {
            1 | 2 => Some(Grid::Mseg(code as u8)),
            9 => Some(Grid::Seq),
            _ => None,
        }
    }
    pub fn title(self) -> String {
        match self {
            Grid::Mseg(e) => format!("Multi-Seg {e}"),
            Grid::Seq => "Sequencer".into(),
        }
    }
    /// "Segment" or "Step".
    pub fn item(self) -> &'static str {
        match self {
            Grid::Mseg(_) => "Segment",
            Grid::Seq => "Step",
        }
    }
    pub fn rows(self) -> u8 {
        match self {
            Grid::Mseg(_) => OPAL_MAX_SEGS,
            Grid::Seq => SEQ_STEPS,
        }
    }
    pub fn cols(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Grid::Mseg(_) => &MSEG_COLS,
            Grid::Seq => &SEQ_COLS,
        }
    }
    pub fn cell_id(self, row: u8, col: usize) -> String {
        match self {
            Grid::Mseg(e) => format!("multiseg{e}_s{row}_{}", MSEG_COLS[col].0),
            Grid::Seq => format!("seq_{}_{row}", SEQ_COLS[col].0),
        }
    }
    /// The settings list's controls.
    pub fn settings(self) -> Vec<String> {
        match self {
            Grid::Mseg(e) => OPAL_MSEG_SETTINGS.iter().map(|f| mseg_setting_id(e, f)).collect(),
            Grid::Seq => SEQ_SETTINGS.iter().map(|s| s.to_string()).collect(),
        }
    }
    /// Whether a control belongs to this grid (its cells or settings).
    pub fn owns(self, id: &str) -> bool {
        match self {
            Grid::Mseg(e) => mseg_of(id) == Some(e),
            Grid::Seq => id.starts_with("seq_"),
        }
    }
    /// The other grid of the same kind, to copy into (Opal's other Multi-Seg).
    pub fn other(self) -> Option<Grid> {
        match self {
            Grid::Mseg(e) => Some(Grid::Mseg(3 - e)),
            Grid::Seq => None,
        }
    }

    /// How many rows play in this column's lane (Opal: End; Anthem: the lane's length).
    pub fn length(self, controls: &[Control], col: usize) -> u8 {
        match self {
            Grid::Mseg(e) => opal_segments_used(controls, e),
            Grid::Seq => seq_lane_length(controls, SEQ_COLS[col].0),
        }
    }
    /// The controls "End here" / "Length here" sets for this column: Opal's End; the lane's
    /// length (all three when linked, or on the On column).
    pub fn length_ids(self, controls: &[Control], col: usize) -> Vec<String> {
        match self {
            Grid::Mseg(e) => vec![mseg_setting_id(e, "end")],
            Grid::Seq => match seq_lane(SEQ_COLS[col].0) {
                Some(lane) if !seq_linked(controls) => vec![format!("seq_{lane}_length")],
                _ => ["pitch", "gate", "velocity"].iter().map(|l| format!("seq_{l}_length")).collect(),
            },
        }
    }

    /// A cell's value as spoken: "1/8"; "7 semitones, fifth"; "0, linear"; "on"; "legato".
    pub fn cell_text(self, controls: &[Control], row: u8, col: usize) -> String {
        let v = value_of(controls, &self.cell_id(row, col));
        let num = v.trim().parse::<f64>().ok();
        match (self, self.cols()[col].0) {
            (Grid::Mseg(_), "level") => match num {
                Some(f) if (f - f.round()).abs() < 0.01 => {
                    let n = f.round() as i64;
                    let name = interval_name(n);
                    if name.is_empty() { format!("{n} semitones") } else { format!("{n} semitones, {name}") }
                }
                Some(f) => format!("{f:.2} semitones"),
                None => v,
            },
            (Grid::Mseg(_), "curve") => match num {
                Some(f) if f <= -99.5 => format!("{v}, steps at the start"),
                Some(f) if f >= 99.5 => format!("{v}, steps at the end"),
                Some(f) if f.abs() < 0.5 => format!("{v}, linear"),
                _ => v,
            },
            (Grid::Seq, "step_on") => if v == "ON" { "on".into() } else { "off".into() },
            (Grid::Seq, "semitones") => match num {
                Some(f) => {
                    let n = f.round() as i64;
                    let name = interval_name(n.abs());
                    match n {
                        0 => "0, unison".into(),
                        n if n > 0 => format!("+{n}, {name}"),
                        n => format!("{n}, {name} down"),
                    }
                }
                None => v,
            },
            (Grid::Seq, "octaves") => match num {
                Some(f) if f > 0.0 => format!("+{}", f.round() as i64),
                _ => v,
            },
            (Grid::Seq, "gate") => v.to_lowercase(),
            _ => v,
        }
    }

    /// A grid row, the current column first: "Segment 2 of 4, level 24 semitones, two octaves;
    /// rate 1/8, shape 50, gate 50%" (", end" on the last one, "not played" past it); "Step 5
    /// of 16, note +7, fifth; on, octave 0, gate 50%, velocity 96" ("off" after the number
    /// when the step is off; a value whose lane is shorter says "not played").
    pub fn row_text(self, controls: &[Control], row: u8, col: usize) -> String {
        let cols = self.cols();
        let cell = |c: usize| {
            let name = cols[c].1.to_lowercase();
            let text = self.cell_text(controls, row, c);
            let played = row <= self.length(controls, c);
            match (self, played) {
                (Grid::Seq, false) if c != 0 => format!("{name} {text}, not played"),
                (Grid::Seq, _) if c == 0 => text,
                _ => format!("{name} {text}"),
            }
        };
        let item = self.item();
        let length = self.length(controls, col);
        let mut head = match self {
            Grid::Mseg(_) if row > length => format!("{item} {row}, not played"),
            Grid::Seq if !seq_linked(controls) => format!("{item} {row}"),
            _ => format!("{item} {row} of {length}"),
        };
        let mut skip = col;
        if self == Grid::Seq && col != 0 && value_of(controls, &self.cell_id(row, 0)) != "ON" {
            head.push_str(", off");
            skip = usize::MAX; // "on" need not be said again
        }
        let rest: Vec<String> = (0..cols.len()).filter(|&c| c != col && !(c == 0 && skip == usize::MAX)).map(cell).collect();
        let mut t = format!("{head}, {}; {}", cell(col), rest.join(", "));
        if matches!(self, Grid::Mseg(_)) && row == length {
            t.push_str(", end");
        }
        t
    }

    /// A settings row: "Gate Source, FREE"; "Direction, FORWARD".
    pub fn setting_text(self, controls: &[Control], id: &str) -> String {
        match controls.iter().find(|c| c.id == id) {
            Some(c) => {
                let name = c.name.split_once(' ').map(|(_, n)| n).unwrap_or(&c.name);
                format!("{name}, {}", c.string_value)
            }
            None => id.to_string(),
        }
    }

    /// "Multi-Seg 1: 4 segments, loop on, ... Levels 12, 24, 12, 0."; "Sequencer on: 16
    /// steps, 1/16 NOTE, FORWARD, swing 0%. Steps on: 1, 3, 5. Notes 0, +7, ..."
    pub fn summary(self, controls: &[Control]) -> String {
        match self {
            Grid::Mseg(e) => {
                let v = |f: &str| value_of(controls, &mseg_setting_id(e, f));
                let on = |f: &str| if v(f) == "true" || v(f) == "ON" { "on" } else { "off" };
                let end = opal_segments_used(controls, e);
                let levels: Vec<String> =
                    (1..=end).map(|s| value_of(controls, &self.cell_id(s, 1)).trim().trim_end_matches(".00").to_string()).collect();
                format!(
                    "Multi-Seg {e}: {end} segments, loop {}, sync {}, speed {}, trigger {}. Levels {}.",
                    on("loop"),
                    on("sync"),
                    v("speed"),
                    v("gate_source"),
                    levels.join(", ")
                )
            }
            Grid::Seq => {
                let v = |id: &str| value_of(controls, id);
                let pitch = seq_lane_length(controls, "semitones");
                let on: Vec<String> = (1..=SEQ_STEPS)
                    .filter(|&s| v(&self.cell_id(s, 0)) == "ON")
                    .map(|s| s.to_string())
                    .collect();
                let on = if on.len() == SEQ_STEPS as usize { "all".to_string() } else if on.is_empty() { "none".into() } else { on.join(", ") };
                let notes: Vec<String> = (1..=pitch)
                    .map(|s| {
                        let n = v(&self.cell_id(s, 1)).trim().parse::<f64>().map(|f| f.round() as i64).unwrap_or(0);
                        let o = v(&self.cell_id(s, 2)).trim().parse::<f64>().map(|f| f.round() as i64).unwrap_or(0);
                        let n = n + 12 * o;
                        if n > 0 { format!("+{n}") } else { n.to_string() }
                    })
                    .collect();
                let lengths = if seq_linked(controls) {
                    format!("{pitch} steps")
                } else {
                    format!(
                        "pitch {pitch}, gate {}, velocity {} steps",
                        seq_lane_length(controls, "gate"),
                        seq_lane_length(controls, "velocity")
                    )
                };
                let state = if v("seq_enable") == "ON" { "on" } else { "off" };
                format!(
                    "Sequencer {state}: {lengths}, {}, {}, swing {}. Steps on: {on}. Notes {}.",
                    v("seq_rate").to_lowercase(),
                    v("seq_direction").to_lowercase(),
                    v("seq_swing"),
                    notes.join(", ")
                )
            }
        }
    }
}

pub fn mseg_setting_id(e: u8, field: &str) -> String {
    format!("multiseg{e}_{field}")
}

/// Which Multi-Seg (1 or 2) a control belongs to, if any.
pub fn mseg_of(id: &str) -> Option<u8> {
    id.strip_prefix("multiseg").and_then(|r| r.chars().next()).and_then(|c| c.to_digit(10)).map(|d| d as u8)
}

/// Anthem's lane for a sequencer column (the On switch belongs to none).
fn seq_lane(field: &str) -> Option<&'static str> {
    match field {
        "semitones" | "octaves" => Some("pitch"),
        "gate" => Some("gate"),
        "velocity" => Some("velocity"),
        _ => None,
    }
}

fn seq_linked(controls: &[Control]) -> bool {
    value_of(controls, "seq_lane_length_link") != "false"
}

/// How many steps a column's lane plays (the longest lane for the On column).
fn seq_lane_length(controls: &[Control], field: &str) -> u8 {
    let len = |lane: &str| {
        value_of(controls, &format!("seq_{lane}_length"))
            .trim()
            .parse::<f64>()
            .map(|n| (n.round() as i64).clamp(1, SEQ_STEPS as i64) as u8)
            .unwrap_or(SEQ_STEPS)
    };
    match seq_lane(field) {
        Some(lane) => len(lane),
        None => ["pitch", "gate", "velocity"].iter().map(|l| len(l)).max().unwrap_or(SEQ_STEPS),
    }
}

/// Musical name of an interval in semitones (0-24).
fn interval_name(semis: i64) -> &'static str {
    match semis {
        0 => "unison",
        1 => "minor second",
        2 => "major second",
        3 => "minor third",
        4 => "major third",
        5 => "fourth",
        6 => "tritone",
        7 => "fifth",
        8 => "minor sixth",
        9 => "major sixth",
        10 => "minor seventh",
        11 => "major seventh",
        12 => "octave",
        13 => "octave and minor second",
        14 => "ninth",
        15 => "octave and minor third",
        16 => "octave and major third",
        17 => "eleventh",
        18 => "octave and tritone",
        19 => "octave and fifth",
        20 => "octave and minor sixth",
        21 => "thirteenth",
        22 => "octave and minor seventh",
        23 => "octave and major seventh",
        24 => "two octaves",
        _ => "",
    }
}

// ------------------------------------------------------------------ Anthem

/// Anthem: its panel as a tree, in the order and groups of UA's manual (Oscillators, Pitch
/// Mod, Mixer, Filter and its mods, Envelopes, LFO, Voice and Wheels, Effects, Sequencer).
/// The effect parameters the plug-in calls "Param 1/2" get the manual's names (Space FX's
/// second is Feedback with Echo, Tone with the reverbs). The step sequencer is one line
/// ("Sequencer, off, 16 steps, 1/16 note, forward. Enter to edit") whose switch is the
/// sequencer's on/off, and is edited in the step grid editor.
fn anthem_rows(controls: &[Control]) -> Vec<Row> {
    let ix = index(controls);
    let mut rows = Vec::new();
    let group = |rows: &mut Vec<Row>, name: &str, power: &str, items: &[(&str, &str)]| {
        let power = ix.get(power).copied();
        let members: Vec<Row> = items
            .iter()
            .filter_map(|(id, label)| {
                let i = *ix.get(id)?;
                Some(Row { label: (!label.is_empty()).then(|| label.to_string()), ..Row::plain(i, 1) })
            })
            .collect();
        if members.is_empty() && power.is_none() {
            return;
        }
        rows.push(Row::heading(name, power));
        rows.extend(members);
    };
    let plain = |ids: &[&'static str]| ids.iter().map(|id| (*id, "")).collect::<Vec<_>>();

    group(
        &mut rows,
        "Oscillator 1",
        "",
        &plain(&[
            "osc1_octave",
            "osc1_coarse_tune",
            "osc1_fine_tune",
            "osc1_shape",
            "osc1_shape_mod",
            "osc1_shape_mod_source",
            "osc1_sub_level",
            "osc1_sub_octave",
        ]),
    );
    group(
        &mut rows,
        "Oscillator 2",
        "",
        &plain(&[
            "osc2_octave",
            "osc2_coarse_tune",
            "osc2_fine_tune",
            "osc2_shape",
            "osc2_shape_mod",
            "osc2_shape_mod_source",
            "osc2_warp_mode",
            "osc2_warp",
            "osc2_warp_mod",
            "osc2_warp_mod_source",
        ]),
    );
    group(&mut rows, "Pitch Mod", "", &plain(&["pitch_mod", "pitch_mod_source"]));
    group(&mut rows, "Mixer", "", &plain(&["osc1_volume", "osc2_volume", "noise_volume", "noise_color"]));
    group(
        &mut rows,
        "Filter",
        "",
        &plain(&[
            "filter_drive",
            "filter_cutoff_freq",
            "filter_resonance",
            "filter_growl",
            "filter_env_amt",
            "filter_lfo_amt",
            "filter_key_follow",
            "hp_cutoff",
            "mod_to_hp",
        ]),
    );
    group(
        &mut rows,
        "Filter Envelope",
        "",
        &plain(&["filter_env_attack", "filter_env_decay", "filter_env_sustain", "filter_env_release", "filter_env_velocity"]),
    );
    group(
        &mut rows,
        "Amp Envelope",
        "",
        &plain(&["amp_env_attack", "amp_env_decay", "amp_env_sustain", "amp_env_release", "amp_env_velocity"]),
    );
    group(&mut rows, "LFO", "", &plain(&["lfo_shape", "lfo_rate", "lfo_sync", "lfo_retrigger", "lfo_tilt"]));
    group(
        &mut rows,
        "Voice",
        "",
        &plain(&["voice_mode", "legato", "unison_detune", "glide_rate", "tuning", "ua_standard_master_tuning_offset", "master_volume"]),
    );
    group(&mut rows, "Wheels", "", &plain(&["mod_wheel", "mod_wheel_dest", "mod_wheel_amt", "pitch_bend_range"]));
    group(&mut rows, "Chorus", "chorus_enable", &[("chorus_mode", ""), ("chorus_param1", "Chorus Intensity")]);
    group(
        &mut rows,
        "Mod FX",
        "mod_fx_enable",
        &[("mod_fx_mode", ""), ("mod_fx_param1", "Mod FX Rate"), ("mod_fx_param2", "Mod FX Intensity")],
    );
    let second = if value_of(controls, "space_fx_mode") == "ECHO" { "Space FX Feedback" } else { "Space FX Tone" };
    group(
        &mut rows,
        "Space FX",
        "",
        &[
            ("space_fx_mode", ""),
            ("space_fx_amount", ""),
            ("space_fx_param1", "Space FX Time"),
            ("space_fx_param2", second),
            ("space_fx_echo_tempo_sync", ""),
        ],
    );
    if let Some(&enable) = ix.get("seq_enable") {
        rows.push(Row { special: Some(Special::Seq), ..Row::heading("Sequencer", Some(enable)) });
    }
    rows
}

/// The sequencer as one tree line.
fn seq_line(controls: &[Control]) -> String {
    let state = if value_of(controls, "seq_enable") == "ON" { "on" } else { "off" };
    format!(
        "Sequencer, {state}, {} steps, {}, {}. Enter to edit",
        seq_lane_length(controls, "step_on"),
        value_of(controls, "seq_rate").to_lowercase(),
        value_of(controls, "seq_direction").to_lowercase()
    )
}

/// E.g. "Osc 1 shape 0.0, osc 2 shape 0.0. Filter cutoff 20.0 k, resonance 0.0. Sequencer off.
/// Chorus OFF, mod FX OFF, space FX HALL."
fn anthem_summary(controls: &[Control]) -> String {
    let v = |id: &str| value_of(controls, id);
    format!(
        "Voice {}. Osc 1 shape {}, osc 2 shape {}. Filter cutoff {}, resonance {}. Sequencer {}. Chorus {}, mod FX {} {}, space FX {}.",
        v("voice_mode"),
        v("osc1_shape"),
        v("osc2_shape"),
        v("filter_cutoff_freq"),
        v("filter_resonance"),
        if v("seq_enable") == "ON" { "on" } else { "off" },
        v("chorus_enable"),
        v("mod_fx_enable"),
        v("mod_fx_mode"),
        v("space_fx_mode")
    )
}

// ------------------------------------------------------------------ Meters
//
// Ctrl+J speaks the plug-in's output level, Ctrl+Shift+J all its level and gain-reduction
// meters, as OSARA's J/K report a track's peak. The values come from the plug-in's own meters
// (/effect/meters/<id>: {"level": [value]}), read a few times and the highest kept.

/// How a meter's value reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeterScale {
    /// Linear amplitude, 1.0 = 0 dBFS (Paradise's page: clip at 1, 20·log10 for dB).
    Amplitude,
    /// A gain factor applied by a gate or compressor (Paradise's gate: -20·log10 = dB reduced).
    Reduction,
    /// A lamp: on at 0.5 or more (Minimoog's overload light).
    Light,
    /// A hardware meter's needle or LED position, 0 to 1 on its own scale (another UA
    /// plug-in's meter, whose scale we don't know): said as a percentage.
    Position,
}

/// A meter as spoken: its label and its channels (one or two ids).
pub struct MeterGroup {
    pub label: &'static str,
    pub ids: &'static [&'static str],
    pub scale: MeterScale,
}

const fn level(label: &'static str, ids: &'static [&'static str]) -> MeterGroup {
    MeterGroup { label, ids, scale: MeterScale::Amplitude }
}
const fn reduction(label: &'static str, id: &'static [&'static str]) -> MeterGroup {
    MeterGroup { label, ids: id, scale: MeterScale::Reduction }
}

const PARADISE_METERS: [MeterGroup; 7] = [
    level("Input", &["input_meter_l", "input_meter_r"]),
    reduction("Gate", &["gate_gr"]),
    level("Pre-FX out", &["prefx_output_meter_l", "prefx_output_meter_r"]),
    level("Amp out", &["amp_output_meter_l", "amp_output_meter_r"]),
    reduction("Pre-FX gate pedal", &["prefx_gate_pedal_gr"]),
    reduction("Post-FX gate pedal", &["postfx_gate_pedal_gr"]),
    level("Output", &["output_meter_l", "output_meter_r"]),
];
const ELECTRA_METERS: [MeterGroup; 2] =
    [level("Amp", &["meter_amp_level_ch1", "meter_amp_level_ch2"]), level("Output", &["meter_master_output_ch1", "meter_master_output_ch2"])];
const WATERFALL_METERS: [MeterGroup; 3] = [
    level("Rotary in", &["rotary_input_meter"]),
    level("Rotary out", &["rotary_output_meter_ch1", "rotary_output_meter_ch2"]),
    level("Output", &["output_meter_ch1", "output_meter_ch2"]),
];
const MINIMOOG_METERS: [MeterGroup; 1] = [MeterGroup { label: "Overload light", ids: &["ovl"], scale: MeterScale::Light }];
const VOCAL_SUITE_METERS: [MeterGroup; 2] = [level("Input", &["meter_input_level"]), level("Output", &["meter_output_level"])];
const OPAL_METERS: [MeterGroup; 3] = [
    level("Insert FX in", &["insert_fx_input_meter"]),
    level("Insert FX out", &["insert_fx_output_meter"]),
    level("Output", &["output_meter_l", "output_meter_r"]),
];
const POLYMAX_METERS: [MeterGroup; 1] = [level("Output", &["output_meter_l", "output_meter_r"])];
const ANTHEM_METERS: [MeterGroup; 2] =
    [level("Filter in", &["filter_input_meter"]), level("Output", &["output_meter_l", "output_meter_r"])];

/// The plug-in's meters, in signal order (the output one is labelled "Output", or is the
/// only one).
pub fn meter_groups(plugin: Plugin) -> &'static [MeterGroup] {
    match plugin {
        Plugin::Paradise => &PARADISE_METERS,
        Plugin::Electra => &ELECTRA_METERS,
        Plugin::Waterfall => &WATERFALL_METERS,
        Plugin::Minimoog => &MINIMOOG_METERS,
        Plugin::VocalSuite => &VOCAL_SUITE_METERS,
        Plugin::Opal => &OPAL_METERS,
        Plugin::PolyMax => &POLYMAX_METERS,
        Plugin::Anthem => &ANTHEM_METERS,
        Plugin::Ravel | Plugin::VocalTune => &[],
    }
}

fn db_text(db: f64) -> String {
    let r = (db * 10.0).round() / 10.0;
    if r > 0.0 { format!("+{r:.1}") } else if r == 0.0 { "0.0".into() } else { format!("{r:.1}") }
}

/// One meter as spoken, from its channels' values: "Output -12.3 dB"; "Output -12.3, -11.8 dB";
/// "Output silent"; "Output +0.4 dB, clipping"; "Gate reducing 6.0 dB"; "Gate no reduction";
/// "Overload light on".
pub fn meter_text(label: &str, scale: MeterScale, values: &[f64]) -> String {
    match scale {
        MeterScale::Light => format!("{label} {}", if values.iter().any(|v| *v >= 0.5) { "on" } else { "off" }),
        MeterScale::Position => {
            let p: Vec<String> = values.iter().map(|v| format!("{:.0}%", (v * 100.0).clamp(0.0, 100.0))).collect();
            if p.windows(2).all(|w| w[0] == w[1]) { format!("{label} {}", p[0]) } else { format!("{label} {}", p.join(", ")) }
        }
        MeterScale::Reduction => {
            // The strongest reduction (lowest gain) of its channels.
            let gain = values.iter().copied().fold(1.0f64, f64::min).max(1e-7);
            let db = -20.0 * gain.log10();
            if db < 0.05 { format!("{label} no reduction") } else { format!("{label} reducing {db:.1} dB") }
        }
        MeterScale::Amplitude => {
            // Below -60 dB (where UA's meters stop) is silence.
            let dbs: Vec<Option<f64>> = values.iter().map(|v| (*v >= 0.001).then(|| 20.0 * v.log10())).collect();
            if dbs.iter().all(Option::is_none) {
                return format!("{label} silent");
            }
            let clip = if values.iter().any(|v| *v >= 1.0) { ", clipping" } else { "" };
            let text: Vec<String> = dbs.iter().map(|d| d.map_or("silent".into(), db_text)).collect();
            let same = text.windows(2).all(|w| w[0] == w[1]);
            if same || text.len() == 1 {
                format!("{label} {} dB{clip}", text[0])
            } else {
                format!("{label} {} dB{clip}", text.join(", "))
            }
        }
    }
}

// ------------------------------------------------------------------ Minimoog

/// Minimoog as a tree, in the order of its front panel. A flat panel (no slots or models);
/// REAPER exposes 40 of its 54 controls, but not OSC Mod, OSC-3 keyboard control, the
/// modulation sources, the feedback input, velocity or the playing setup.
///   Controllers           tune, glide, modulation mix, sources and amount, OSC Mod
///   Oscillators           Oscillator 1, 2, 3, each holding octave, wave (and tune)
///   Mixer                 each source with its on/off ("Oscillator 1, ON"), holding its level
///   Filter                cutoff, emphasis, contour, its envelope, keyboard tracking, modulation
///   Loudness              the amp envelope and the Decay switch
///   LFO
///   Keyboard and Velocity
///   Output                volume, power
fn minimoog_rows(controls: &[Control]) -> Vec<Row> {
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
    let sub = |name: &str, control: Option<usize>| Row { depth: 1, ..Row::heading(name, control) };

    rows.push(Row::heading("Controllers", None));
    add(&mut rows, &["tune", "glide", "glideon", "modmix", "modsrc1", "modsrc2", "modamt", "oscmod"], 1);

    rows.push(Row::heading("Oscillators", None));
    for (name, ids) in [
        ("Oscillator 1", &["osc1oct", "osc1type"][..]),
        ("Oscillator 2", &["osc2oct", "osc2type", "osc2tune"][..]),
        ("Oscillator 3", &["osc3oct", "osc3type", "osc3tune", "osc3ctrlon"][..]),
    ] {
        rows.push(sub(name, None));
        add(&mut rows, ids, 2);
    }

    rows.push(Row::heading("Mixer", None));
    for (name, on, ids) in [
        ("Oscillator 1", "osc1on", &["osc1mix"][..]),
        ("Oscillator 2", "osc2on", &["osc2mix"][..]),
        ("Oscillator 3", "osc3on", &["osc3mix"][..]),
        ("External", "exton", &["extmix", "extfbonoff"][..]),
        ("Noise", "noiseon", &["noisemix", "noisepink"][..]),
    ] {
        rows.push(sub(name, id(on)));
        add(&mut rows, ids, 2);
    }

    rows.push(Row::heading("Filter", None));
    add(
        &mut rows,
        &["filtcutoff", "filtres", "filtcontamt", "fenvattack", "fenvdecay", "fenvsustain", "filtkbd13", "filtkbd23", "filtmod"],
        1,
    );

    rows.push(Row::heading("Loudness", None));
    add(&mut rows, &["aenvattack", "aenvdecay", "aenvsustain", "decayon"], 1);

    rows.push(Row::heading("LFO", None));
    add(&mut rows, &["lfofreq", "lfoshape", "lfosync"], 1);

    rows.push(Row::heading("Keyboard and Velocity", None));
    add(
        &mut rows,
        &["monopriority", "trigmode", "pbrange", "velcutoff", "velfenv", "velaenv", "ua_standard_master_tuning_offset"],
        1,
    );

    rows.push(Row::heading("Output", None));
    add(&mut rows, &["volume", "power"], 1);
    rows
}

/// The patch in one sentence, e.g. "Oscillators: 1 16' Saw, 2 32' Saw, 3 off. Mixer:
/// Oscillator 1 10, Oscillator 2 10, External 0 feedback. Filter cutoff 5, emphasis 0.9305."
fn minimoog_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let val = |id: &str| ix.get(id).map(|&i| controls[i].string_value.clone()).unwrap_or_default();
    let on = |id: &str| val(id) == "ON";
    let oscs: Vec<String> = (1..=3)
        .map(|n| {
            if on(&format!("osc{n}on")) {
                format!("{n} {} {}", val(&format!("osc{n}oct")), val(&format!("osc{n}type")))
            } else {
                format!("{n} off")
            }
        })
        .collect();
    let mut mix: Vec<String> = Vec::new();
    for (name, on_id, level) in [
        ("Oscillator 1", "osc1on", "osc1mix"),
        ("Oscillator 2", "osc2on", "osc2mix"),
        ("Oscillator 3", "osc3on", "osc3mix"),
        ("External", "exton", "extmix"),
        ("Noise", "noiseon", "noisemix"),
    ] {
        if on(on_id) {
            let mut s = format!("{name} {}", val(level));
            if name == "External" {
                s.push(' ');
                s.push_str(&val("extfbonoff").to_lowercase());
            }
            mix.push(s);
        }
    }
    let mix = if mix.is_empty() { "nothing on".to_string() } else { mix.join(", ") };
    format!(
        "Oscillators: {}. Mixer: {mix}. Filter cutoff {}, emphasis {}.",
        oscs.join(", "),
        val("filtcutoff"),
        val("filtres")
    )
}

// ------------------------------------------------------------------ Waterfall B3

/// The drawbars of each manual, in the order they stand on the organ (16' to 1').
const WATERFALL_UPPER: [&str; 9] = [
    "drawbar_u_16", "drawbar_u_513", "drawbar_u_8", "drawbar_u_4", "drawbar_u_223", "drawbar_u_2", "drawbar_u_135",
    "drawbar_u_113", "drawbar_u_1",
];
const WATERFALL_LOWER: [&str; 9] = [
    "drawbar_l_16", "drawbar_l_513", "drawbar_l_8", "drawbar_l_4", "drawbar_l_223", "drawbar_l_2", "drawbar_l_135",
    "drawbar_l_113", "drawbar_l_1",
];
const WATERFALL_PEDAL: [&str; 2] = ["drawbar_p_16", "drawbar_p_8"];

/// Waterfall B3 as a tree. Only the playing controls are REAPER parameters; the setup
/// (split, transpose, MIDI channels, mics, preamp tone, tuning, noises) is reachable only
/// here. Hidden: the on-screen keyboard's trigger and the rotary start angles.
///   Upper, 8 8, 8 0 0 0, 0 0 0   (registration; typing 9 digits sets them) the 9 drawbars
///   Lower, ...                    likewise
///   Pedal, 8 4                    the 2 pedal drawbars
///   Vibrato and Percussion
///   Tone                          volume switch, preamp tone, swell pedal, reverb
///   Rotary, ROTARY                (rotary_enable) its controls and mics, unless DIRECT
///   Keyboard                      split (key and swap only when on), transpose, MIDI channels,
///                                 sustain pedal function
///   Tuning and Noises
///   Output
fn waterfall_rows(controls: &[Control]) -> Vec<Row> {
    let ix = index(controls);
    let id = |name: &str| ix.get(name).copied();
    let is = |name: &str, value: &str| id(name).is_some_and(|i| controls[i].string_value == value);
    let mut rows = Vec::new();
    let add = |rows: &mut Vec<Row>, ids: &[&str], depth: u8| {
        for name in ids {
            if let Some(&i) = ix.get(name) {
                rows.push(Row::plain(i, depth));
            }
        }
    };
    for (name, bars) in [("Upper", &WATERFALL_UPPER[..]), ("Lower", &WATERFALL_LOWER[..]), ("Pedal", &WATERFALL_PEDAL[..])] {
        let summary: Vec<usize> = bars.iter().filter_map(|b| id(b)).collect();
        let complete = summary.len() == bars.len();
        rows.push(Row { summary: if complete { summary } else { Vec::new() }, ..Row::heading(name, None) });
        add(&mut rows, bars, 1);
    }

    rows.push(Row::heading("Vibrato and Percussion", None));
    add(
        &mut rows,
        &["vib_upper", "vib_lower", "vib_chor_select", "perc_enable", "perc_volume", "perc_decay", "perc_harmonic"],
        1,
    );

    rows.push(Row::heading("Tone", None));
    add(&mut rows, &["vol_switch", "preamp_tone", "swell_pedal", "reverb"], 1);

    rows.push(Row::heading("Rotary", id("rotary_enable")));
    if !is("rotary_enable", "DIRECT") {
        add(
            &mut rows,
            &[
                "rotary_speed",
                "rotary_volume",
                "rotary_drive",
                "rotary_mic_level",
                "mic_balance",
                "horn_mic",
                "horn_position",
                "drum_mic",
                "drum_position",
                "pulley_position",
                "belt_tension_horn",
                "belt_tension_drum",
                "rotary_mechanicals",
            ],
            1,
        );
    }

    rows.push(Row::heading("Keyboard", None));
    add(&mut rows, &["split_enable"], 1);
    if is("split_enable", "On") {
        add(&mut rows, &["split_key", "split_swap"], 1);
    }
    add(
        &mut rows,
        &["transpose_upper", "transpose_lower", "upper_midi_ch", "lower_midi_ch", "pedals_midi_ch", "cc64_function"],
        1,
    );

    rows.push(Row::heading("Tuning and Noises", None));
    add(
        &mut rows,
        &["master_tune", "ua_standard_master_tuning_offset", "organ_noise_floor_enable", "organ_mechanicals", "organ_key_thuds"],
        1,
    );

    rows.push(Row::heading("Output", None));
    add(&mut rows, &["master_output"], 1);
    rows
}

/// Waterfall's sound in one sentence, e.g. "Upper 8 8, 8 0 0 0, 0 0 0. Lower ... Pedal 8 4.
/// Vibrato C-3, upper. Percussion 3rd, soft, fast. Rotary slow."
fn waterfall_summary(controls: &[Control]) -> String {
    let ix = index(controls);
    let get = |id: &str| ix.get(id).map(|&i| &controls[i]);
    let val = |id: &str| get(id).map(|c| c.string_value.clone()).unwrap_or_default();
    let on = |id: &str| get(id).is_some_and(|c| c.string_value == "On");
    let mut parts = Vec::new();
    for (name, bars) in [("Upper", &WATERFALL_UPPER[..]), ("Lower", &WATERFALL_LOWER[..]), ("Pedal", &WATERFALL_PEDAL[..])] {
        let idx: Vec<usize> = bars.iter().filter_map(|b| ix.get(b).copied()).collect();
        if idx.len() == bars.len() {
            parts.push(format!("{name} {}", registration_text(controls, &idx)));
        }
    }
    let manuals: Vec<&str> = [("vib_upper", "upper"), ("vib_lower", "lower")].iter().filter(|(id, _)| on(id)).map(|(_, m)| *m).collect();
    parts.push(if manuals.is_empty() {
        "Vibrato off".to_string()
    } else {
        format!("Vibrato {}, {}", val("vib_chor_select"), manuals.join(" and "))
    });
    parts.push(if on("perc_enable") {
        format!("Percussion {}, {}, {}", val("perc_harmonic"), val("perc_volume").to_lowercase(), val("perc_decay").to_lowercase())
    } else {
        "Percussion off".to_string()
    });
    parts.push(if val("rotary_enable") == "DIRECT" {
        "Rotary off, direct".to_string()
    } else {
        format!("Rotary {}", val("rotary_speed").to_lowercase())
    });
    if on("split_enable") {
        parts.push(format!("Split at {}", val("split_key")));
    }
    parts.join(". ") + "."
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
        let rows = rows(Plugin::Paradise, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Paradise, &controls));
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
        assert!(super::rows(Plugin::Paradise, &controls, "dream").len() >= 12);
    }

    /// Paradise Guitar Studio version 1 (captures/ws-016.json, crawled 2026-12-09 from the
    /// default preset): same tree, minus what only version 2 has.
    #[test]
    fn paradise_1_layout() {
        assert!(is_supported(PARADISE_1) && is_supported(PARADISE_2) && is_supported(ELECTRA) && !is_supported("uaudio_176"));
        let Some(controls) = crawl_controls("ws-016.json") else { return };
        assert_eq!(controls.len(), 499);
        let rows = rows(Plugin::Paradise, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Paradise, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        for heading in ["Input", "Gate", "Pre-FX", "Amp", "Cab", "Post-FX", "Tuner"] {
            assert!(text.iter().any(|t| t.starts_with(heading)), "no {heading}");
        }
        assert!(!text.iter().any(|t| t.starts_with("Control 01")));
    }

    /// Electra 88 (captures/ws-018.json, crawled 2026-12-09). State in the crawl: pedals Wah,
    /// Phaser, Compressor (all off); amp Suitcase; studio EQ and Compressor on; both delays
    /// synced.
    #[test]
    fn electra_layout() {
        assert_eq!(Plugin::from_id(ELECTRA), Some(Plugin::Electra));
        let Some(controls) = crawl_controls("ws-018.json") else { return };
        let rows = rows(Plugin::Electra, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Electra, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let pos = |s: &str| text.iter().position(|t| t.starts_with(s)).unwrap_or_else(|| panic!("no {s}"));
        // Top level, in order.
        let tops: Vec<&str> = rows.iter().zip(&text).filter(|(r, _)| r.depth == 0).map(|(_, t)| t.as_str()).collect();
        assert_eq!(tops, ["Piano", "Pedals", "Preamp", "Amp, Suitcase", "Studio", "Output"]);
        // Pedal slots hold their effect's knobs.
        let s1 = pos("Slot 1");
        assert_eq!(text[s1], "Slot 1, Wah, off");
        assert_eq!(rows[s1].depth, 1);
        assert!(text[s1 + 1].starts_with("Wah ") && rows[s1 + 1].depth == 2);
        assert_eq!(text[pos("Slot 3")], "Slot 3, Compressor, off");
        // Only the chosen amp model's controls.
        assert!(text.iter().any(|t| t.starts_with("Suitcase Mic Width")));
        assert!(!text.iter().any(|t| t.starts_with("Rotary ") || t.starts_with("Double ")));
        // Studio units say on/off and drop "Studio " from their knobs.
        assert_eq!(text[pos("EQ, ")], "EQ, On");
        assert!(text.iter().any(|t| t.starts_with("EQ Low Gain, ")));
        assert_eq!(text[pos("Delay, ")], "Delay, Off");
        // The manual's order (EQ Post Comp is Off in the crawl, so EQ comes first).
        let studio = pos("Studio");
        let units: Vec<&str> = rows[studio + 1..]
            .iter()
            .zip(&text[studio + 1..])
            .take_while(|(r, _)| r.depth > 0)
            .filter(|(r, _)| r.depth == 1)
            .map(|(_, t)| t.split(',').next().unwrap())
            .collect();
        assert_eq!(units, ["EQ", "Compressor", "Modulation", "Delay", "Reverb"]);
        // Synced delays show the note value, not the ms time.
        assert!(text.iter().any(|t| t.starts_with("Delay Time Sync, ")));
        assert!(!text.iter().any(|t| t.starts_with("Delay Time, ")));
        // Hidden controls.
        assert!(!text.iter().any(|t| t.starts_with("UI Keyboard Trigger") || t.contains("Angle")));
        assert_eq!(
            chain_summary(Plugin::Electra, &controls),
            "Pedals: Wah off, Phaser off, Compressor off. Amp: Suitcase. Studio: EQ, Compressor."
        );
        // Every control is still reachable with the filter.
        assert_eq!(super::rows(Plugin::Electra, &controls, "angle").len(), 2);
    }

    /// Waterfall B3 (captures/ws-023.json, crawled 2026-12-09). State in the crawl: upper
    /// 888000000, lower 848000000, pedal 8 4; rotary on (slow); split off.
    #[test]
    fn waterfall_layout() {
        assert_eq!(Plugin::from_id(WATERFALL), Some(Plugin::Waterfall));
        let Some(controls) = crawl_controls("ws-023.json") else { return };
        let rows = rows(Plugin::Waterfall, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Waterfall, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let tops: Vec<&str> = rows.iter().zip(&text).filter(|(r, _)| r.depth == 0).map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            tops,
            [
                "Upper, 8 8, 8 0 0 0, 0 0 0",
                "Lower, 8 4, 8 0 0 0, 0 0 0",
                "Pedal, 8 4",
                "Vibrato and Percussion",
                "Tone",
                "Rotary, ROTARY",
                "Keyboard",
                "Tuning and Noises",
                "Output"
            ]
        );
        let upper = rows.iter().position(|r| r.label.as_deref() == Some("Upper")).unwrap();
        assert_eq!(rows[upper].summary.len(), 9);
        assert!(text[upper + 1].starts_with("Upper 16, 8"));
        // Rotary mics show while the rotary is on; split key only when the split is on.
        assert!(text.iter().any(|t| t.starts_with("Horn Mic, ")));
        assert!(text.iter().any(|t| t.starts_with("Split, Off")));
        assert!(!text.iter().any(|t| t.starts_with("Split Key")));
        // Hidden: the on-screen keyboard trigger and the rotary start angles.
        assert!(!text.iter().any(|t| t.starts_with("UI Keyboard") || t.starts_with("Initial Angle")));
        assert_eq!(
            chain_summary(Plugin::Waterfall, &controls),
            "Upper 8 8, 8 0 0 0, 0 0 0. Lower 8 4, 8 0 0 0, 0 0 0. Pedal 8 4. Vibrato C-3, upper. \
             Percussion 3rd, soft, fast. Rotary slow."
        );
    }

    #[test]
    fn registrations_typed() {
        assert_eq!(parse_registration("888000000", 9), Some(vec![8, 8, 8, 0, 0, 0, 0, 0, 0]));
        assert_eq!(parse_registration("88 8000 000", 9), Some(vec![8, 8, 8, 0, 0, 0, 0, 0, 0]));
        assert_eq!(parse_registration("8,4", 2), Some(vec![8, 4]));
        assert_eq!(parse_registration("88800000", 9), None); // eight digits
        assert_eq!(parse_registration("888000009", 9), None); // 9 is not a drawbar setting
        assert_eq!(parse_registration("loud", 9), None);
    }

    /// Minimoog (captures/ws-027.json, crawled 2026-12-09): oscillators 1 and 2 on, 3 off,
    /// external on in feedback mode.
    #[test]
    fn minimoog_layout() {
        assert_eq!(Plugin::from_id(MINIMOOG), Some(Plugin::Minimoog));
        let Some(controls) = crawl_controls("ws-027.json") else { return };
        let rows = rows(Plugin::Minimoog, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Minimoog, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let tops: Vec<&str> = rows.iter().zip(&text).filter(|(r, _)| r.depth == 0).map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            tops,
            ["Controllers", "Oscillators", "Mixer", "Filter", "Loudness", "LFO", "Keyboard and Velocity", "Output"]
        );
        // Every control appears once in the tree.
        let shown: std::collections::HashSet<usize> = rows.iter().filter_map(|r| r.control).collect();
        assert_eq!(shown.len(), controls.len(), "controls left out of the tree");
        assert!(text.iter().any(|t| t == "Oscillator 1, ON"));
        assert!(text.iter().any(|t| t == "Input Source, FEEDBACK"));
        assert_eq!(
            chain_summary(Plugin::Minimoog, &controls),
            "Oscillators: 1 16' Saw, 2 32' Saw, 3 off. Mixer: Oscillator 1 10, Oscillator 2 10, External 0 feedback. \
             Filter cutoff 5, emphasis 0.9305."
        );
    }

    /// Topline Vocal Suite (captures/ws-034.json, crawled 2026-12-09): every module on,
    /// EQ-Dyn Swap off.
    #[test]
    fn vocal_suite_layout() {
        assert_eq!(Plugin::from_id(VOCAL_SUITE), Some(Plugin::VocalSuite));
        let Some(controls) = crawl_controls("ws-034.json") else { return };
        let rows = rows(Plugin::VocalSuite, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows
{}", rows.len(), chain_summary(Plugin::VocalSuite, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let tops: Vec<&str> = rows.iter().zip(&text).filter(|(r, _)| r.depth == 0).map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            tops,
            [
                "Input", "Tune, On", "Shift, On", "Analog, On", "Dynamics, On", "EQ, On", "Modulation, On",
                "Delay, On", "Reverb, On", "FX Duck, On", "Output"
            ]
        );
        assert!(text.iter().any(|t| t == "Compression, On"));
        assert!(text.iter().any(|t| t == "Air, On"));
        // Every control is in the tree except the window's Tool Tips setting.
        let shown: std::collections::HashSet<usize> = rows.iter().filter_map(|r| r.control).collect();
        assert_eq!(shown.len(), controls.len() - 1);
        assert!(!text.iter().any(|t| t.starts_with("Tool Tips")));
        assert_eq!(
            chain_summary(Plugin::VocalSuite, &controls),
            "Tune C Chromatic. Shift. Analog Solid State, Flat. Compression Focused. Gate. De-Esser. EQ Full Range, with Air. Modulation Chorus. Delay Studio Tape, 1/4. Reverb Plate. FX Duck."
        );
    }

    /// Topline Vocal Tune (captures/ws-030.json, crawled 2026-12-09): custom scale off, all
    /// notes allowed (masks 4095), none ignored.
    #[test]
    fn vocal_tune_layout() {
        assert_eq!(Plugin::from_id(VOCAL_TUNE), Some(Plugin::VocalTune));
        let Some(controls) = crawl_controls("ws-030.json") else { return };
        let rows = rows(Plugin::VocalTune, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::VocalTune, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let tops: Vec<&str> = rows.iter().zip(&text).filter(|(r, _)| r.depth == 0).map(|(_, t)| t.as_str()).collect();
        assert_eq!(tops, ["Correction", "Shift, On", "Custom Scale, Off", "MIDI", "Settings"]);
        assert!(text.iter().any(|t| t == "Allowed notes: all 12"));
        assert!(text.iter().any(|t| t == "Ignored notes: none"));
        assert!(text.iter().any(|t| t == "C#, allowed"));
        assert!(text.iter().any(|t| t == "C#, corrected"));
        // The bitmasks themselves are not shown.
        assert!(!text.iter().any(|t| t.starts_with("NoteAllowed") || t.starts_with("NoteBypass")));
        // Every other control is in the tree.
        let shown: std::collections::HashSet<usize> = rows.iter().filter_map(|r| r.control).collect();
        assert_eq!(shown.len(), controls.len() - 22);
        assert_eq!(
            chain_summary(Plugin::VocalTune, &controls),
            "Key C, Chromatic, speed 40. Shift on. Custom scale off; allowed notes: all 12."
        );
    }

    #[test]
    fn note_names_and_masks() {
        // C major: C D E F G A B = bits 0 2 4 5 7 9 11.
        let major = 0b1010_1011_0101;
        assert_eq!(parse_notes("C D E F G A B"), Some(major));
        assert_eq!(parse_notes("c, d, e, f, g, a, b"), Some(major));
        assert_eq!(parse_notes("C# Eb"), Some(0b1010));
        assert_eq!(parse_notes("all"), Some(0xFFF));
        assert_eq!(parse_notes("none"), Some(0));
        assert_eq!(parse_notes("H"), None);
        // As the tree says them.
        assert_eq!(parse_notes("C sharp"), Some(0b10));
        assert_eq!(parse_notes("D flat"), Some(0b10));
        assert_eq!(parse_notes("C, C sharp, E"), Some(0b1_0011));
        assert_eq!(parse_notes("sharp"), None);
        let masks = note_masks(NoteSet::Allowed, major);
        assert_eq!(masks.len(), 11);
        assert_eq!(masks[3], ("note_allowed_03".to_string(), major as f64));
        // The top octave holds only MIDI notes 120-127: 8 bits.
        assert_eq!(masks[10], ("note_allowed_10".to_string(), (major & 0xFF) as f64));
    }

    /// Paradise's automation slots (captures/ws-002.json: all 24 empty).
    #[test]
    fn automation_slots() {
        assert_eq!(auto_slot_of("control_07"), Some(7));
        assert_eq!(auto_slot_of("control_25"), None);
        assert_eq!(auto_slot_path(3), "/effect/private_data/control_03/data");
        let Some(mut controls) = paradise_controls() else { return };
        // What the plug-in's own dialog offers: 544 private, automatable controls.
        assert_eq!(controls.iter().filter(|c| is_assignable(c)).count(), 544);
        let dream = controls.iter().find(|c| c.id == "dream_volume").unwrap().clone();
        assert!(is_assignable(&dream));
        assert!(!is_assignable(controls.iter().find(|c| c.id == "amp_output").unwrap()));
        assert_eq!(first_free_auto_slot(&controls), Some(1));
        // Assigned: the slot takes the control's name, as the plug-in does.
        controls.iter_mut().find(|c| c.id == "control_01").unwrap().name = dream.name.clone();
        assert_eq!(auto_slot_holding(&controls, &dream), Some(1));
        assert_eq!(first_free_auto_slot(&controls), Some(2));
    }

    /// Every control of a grouped panel appears exactly once in its tree.
    fn check_grouped(plugin: Plugin, file: &str, tops: &[&str]) -> Option<Vec<String>> {
        let controls = crawl_controls(file)?;
        let rows = rows(plugin, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{}", chain_summary(plugin, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        let shown: Vec<usize> = rows.iter().filter_map(|r| r.control).collect();
        let unique: std::collections::HashSet<usize> = shown.iter().copied().collect();
        assert_eq!(unique.len(), shown.len(), "a control appears twice");
        let missing: Vec<&str> =
            (0..controls.len()).filter(|i| !unique.contains(i)).map(|i| controls[i].id.as_str()).collect();
        assert!(missing.is_empty(), "left out of the tree: {missing:?}");
        let got: Vec<String> = rows.iter().filter(|r| r.depth == 0).map(|r| r.label.clone().unwrap_or_default()).collect();
        assert_eq!(got, tops);
        Some(text)
    }

    /// Ravel (captures/ws-052.json, crawled 2026-12-09).
    #[test]
    fn ravel_layout() {
        assert_eq!(Plugin::from_id(RAVEL), Some(Plugin::Ravel));
        check_grouped(Plugin::Ravel, "ws-052.json", &["Sound", "Reverb", "Pedal and Noises", "Settings"]);
    }

    /// PolyMAX (captures/ws-051.json, crawled 2026-12-09).
    #[test]
    fn polymax_layout() {
        assert_eq!(Plugin::from_id(POLYMAX), Some(Plugin::PolyMax));
        let Some(text) = check_grouped(
            Plugin::PolyMax,
            "ws-051.json",
            &[
                "Voice",
                "Arpeggiator",
                "Oscillator 1",
                "Oscillator 2",
                "Mixer",
                "Filter",
                "Filter Envelope",
                "Amp Envelope",
                "Modulation",
                "LFO",
                "Mod FX",
                "Space FX",
                "Output",
            ],
        ) else {
            return;
        };
        assert!(text.iter().any(|t| t == "Arpeggiator, OUT"));
        assert!(text.iter().any(|t| t == "Mod FX, OFF"));
    }

    /// Vocal Suite's custom scale entries, as choice controls.
    #[test]
    fn vocal_suite_private_choices() {
        let p = private_choices(VOCAL_SUITE);
        assert_eq!(p.len(), 13);
        assert_eq!(p[0], ("tune_custom", "Custom Scale", &["Off", "On"][..]));
        assert_eq!(p[2], ("tune_c_sharp", "C#", &["Allowed", "Removed", "Ignored"][..]));
        assert!(private_choices(ELECTRA).is_empty());
    }

    /// Opal (captures/ws-050.json, crawled 2026-12-09).
    #[test]
    fn opal_layout() {
        assert_eq!(Plugin::from_id(OPAL), Some(Plugin::Opal));
        let Some(controls) = crawl_controls("ws-050.json") else { return };
        let rows = rows(Plugin::Opal, &controls, "");
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        println!("{} rows\n{}", rows.len(), chain_summary(Plugin::Opal, &controls));
        for (r, t) in rows.iter().zip(&text) {
            println!("{}{t}", "    ".repeat(r.depth as usize));
        }
        // Every control appears once, except the Multi-Segs' (edited in the Multi-Seg editor).
        let shown: Vec<usize> = rows.iter().filter_map(|r| r.control).collect();
        let unique: std::collections::HashSet<usize> = shown.iter().copied().collect();
        assert_eq!(unique.len(), shown.len(), "a control appears twice");
        let missing: Vec<&str> = (0..controls.len())
            .filter(|i| !unique.contains(i) && mseg_of(&controls[*i].id).is_none())
            .map(|i| controls[i].id.as_str())
            .collect();
        assert!(missing.is_empty(), "left out of the tree: {missing:?}");
        assert!(text.iter().any(|t| t.starts_with("Mod 1, ")));
        // Each Multi-Seg is one line, with nothing inside.
        let m = text.iter().position(|t| t.starts_with("Multi-Seg 1,")).expect("Multi-Seg 1 line");
        assert_eq!(text[m], "Multi-Seg 1, 4 segments, loop on, sync on. Enter to edit");
        assert_eq!(rows[m].depth, 0);
        assert_eq!(rows[m + 1].depth, 0);
        assert!(!text.iter().any(|t| t.starts_with("Segment ")));
    }

    /// The Multi-Seg editor's readouts (captures/ws-050.json: Multi-Seg 1 has 4 segments,
    /// levels 12, 24, 12, 0, shapes -50/50, gate 50%).
    #[test]
    fn opal_mseg_editor_text() {
        let Some(controls) = crawl_controls("ws-050.json") else { return };
        // Level column first after the segment number, with the interval's name.
        let g = Grid::Mseg(1);
        let row = g.row_text(&controls, 2, 1);
        println!("{row}");
        assert!(row.starts_with("Segment 2 of 4, level 24 semitones, two octaves; rate "), "{row}");
        assert!(g.row_text(&controls, 4, 0).ends_with(", end"));
        assert!(g.row_text(&controls, 5, 0).starts_with("Segment 5, not played"));
        assert_eq!(g.cell_text(&controls, 1, 1), "12 semitones, octave");
        let summary = g.summary(&controls);
        println!("{summary}");
        assert!(summary.starts_with("Multi-Seg 1: 4 segments, loop on, sync on"), "{summary}");
        assert!(summary.ends_with("Levels 12, 24, 12, 0."), "{summary}");
        assert_eq!(mseg_of("multiseg2_s7_gate"), Some(2));
        assert_eq!(mseg_of("lfo1_rate"), None);
    }

    /// Anthem (captures/ws-053.json): every control in the tree once, except the sequencer's
    /// steps and settings (in the step grid editor); the sequencer is one line.
    #[test]
    fn anthem_layout() {
        let Some(controls) = crawl_controls("ws-053.json") else { return };
        assert_eq!(Plugin::from_id(ANTHEM), Some(Plugin::Anthem));
        let rows = rows(Plugin::Anthem, &controls, "");
        let shown: Vec<usize> = rows.iter().filter_map(|r| r.control).collect();
        let unique: std::collections::HashSet<usize> = shown.iter().copied().collect();
        assert_eq!(unique.len(), shown.len(), "a control appears twice");
        let missing: Vec<&str> = (0..controls.len())
            .filter(|i| !unique.contains(i) && !controls[*i].id.starts_with("seq_"))
            .map(|i| controls[i].id.as_str())
            .collect();
        assert!(missing.is_empty(), "left out of the tree: {missing:?}");
        let seq = rows.iter().find(|r| r.special == Some(Special::Seq)).expect("sequencer line");
        assert_eq!(row_text(&controls, seq), "Sequencer, off, 16 steps, 1/16 note, forward. Enter to edit");
        // The manual's names for the effect parameters (the capture's Space FX is Echo).
        let text: Vec<String> = rows.iter().map(|r| row_text(&controls, r)).collect();
        assert!(text.contains(&"Space FX Feedback, 50".to_string()), "{text:?}");
        assert!(text.contains(&"Mod FX Rate, 0.15 Hz".to_string()));
        assert!(text.contains(&"Chorus Intensity, 51".to_string()));
        println!("{}", anthem_summary(&controls));
    }

    /// The sequencer grid's readouts (the capture: 16 linked steps, all on, note 0, octave 0,
    /// gate 50%, velocity 96).
    #[test]
    fn anthem_seq_text() {
        let Some(controls) = crawl_controls("ws-053.json") else { return };
        let g = Grid::Seq;
        let row = g.row_text(&controls, 5, 1);
        println!("{row}");
        assert_eq!(row, "Step 5 of 16, note 0, unison; on, octave 0, gate 50%, velocity 96");
        assert_eq!(g.cell_id(3, 0), "seq_step_on_3");
        assert_eq!(g.length_ids(&controls, 3).len(), 3, "linked lanes: all three lengths");
        let summary = g.summary(&controls);
        println!("{summary}");
        assert!(summary.starts_with("Sequencer off: 16 steps, 1/16 note, forward, swing 0%. Steps on: all."), "{summary}");
        assert!(g.owns("seq_swing") && !g.owns("lfo_rate"));
        assert_eq!(Grid::from_code(Grid::Seq.code()), Some(Grid::Seq));
        assert_eq!(Grid::from_code(Grid::Mseg(2).code()), Some(Grid::Mseg(2)));
    }

    /// How meter readings are spoken.
    #[test]
    fn meter_readouts() {
        let a = MeterScale::Amplitude;
        assert_eq!(meter_text("Output", a, &[0.25, 0.25]), "Output -12.0 dB");
        assert_eq!(meter_text("Output", a, &[0.25, 0.5]), "Output -12.0, -6.0 dB");
        assert_eq!(meter_text("Output", a, &[0.0, 0.0]), "Output silent");
        assert_eq!(meter_text("Output", a, &[1.05, 0.9]), "Output +0.4, -0.9 dB, clipping");
        assert_eq!(meter_text("Gate", MeterScale::Reduction, &[0.5]), "Gate reducing 6.0 dB");
        assert_eq!(meter_text("Gate", MeterScale::Reduction, &[1.0]), "Gate no reduction");
        assert_eq!(meter_text("Overload light", MeterScale::Light, &[1.0]), "Overload light on");
        assert_eq!(meter_text("Compress meter", MeterScale::Position, &[0.4]), "Compress meter 40%");
        assert!(meter_groups(Plugin::Ravel).is_empty());
    }
}
