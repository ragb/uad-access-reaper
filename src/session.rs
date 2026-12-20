//! The connection behind an open controls window, run on its own thread (see task.rs for why
//! nothing may wait for the server on REAPER's main thread).
//!
//! The worker owns the connection and its own copy of every control. The window sends it
//! requests (change this control) and receives events (the value the plug-in now reports,
//! changes made elsewhere, errors). Because the worker's copy is always current, several key
//! presses in a row each start from the previous result.

use crate::uapw::{self, Client, Control, Preset};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;

/// Small step for continuous controls, as a fraction of the range. The step is repeated until
/// the plug-in's displayed value actually changes (OSARA does the same).
const SMALL_STEP: f64 = 0.01;
const BIG_STEP: f64 = 0.1;

#[derive(Clone, Copy, Debug)]
pub enum Adjust {
    Step(i32),
    Big(i32),
    Min,
    Max,
    /// Two-choice controls (Off/On): the other choice.
    Toggle,
}

/// Where a request came from; decides how the result is spoken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Slider,
    List,
    Typed,
    /// The Multi-Seg editor: only the new value is spoken.
    Editor,
}

enum Request {
    Adjust { id: String, adj: Adjust, origin: Origin },
    Typed { id: String, text: String },
    /// Paradise: move the effect in slot `from` to slot `to` (same section), swapping.
    Move { from: String, to: String },
    /// Set several choice controls at once (a Waterfall drawbar registration); `label` names
    /// the group in what is said ("Upper").
    SetChoices { ids: Vec<String>, values: Vec<String>, label: String },
    /// Paradise: put a control in automation slot `n` (1-24), or empty it ("").
    AssignSlot { n: u8, target: String },
    /// Set many controls' real values in one command (Opal Multi-Seg templates, copy, "set
    /// for all"); `message` is said when done.
    SetReal { pairs: Vec<(String, Value)>, message: String },
    /// Write Topline Vocal Tune's note bitmasks (control id, value); `note` is the pitch class
    /// that was toggled (say its new state), or None (say the whole list).
    SetNotes { set: crate::profile::NoteSet, masks: Vec<(String, f64)>, note: Option<u8> },
    /// Load a preset; unless `force`, refuse with Event::Unsaved when the current settings
    /// have unsaved changes.
    LoadPreset { uid: String, force: bool },
    SavePreset { name: String },
    /// Speak the plug-in's meters: the output one, or all of them.
    Meters { all: bool },
}

pub enum Event {
    /// The result of a request: the control as the plug-in now reports it, and what to say.
    Result { control: Control, message: String, origin: Origin },
    /// The result of a move: the changed controls, what to say, and the slot to select.
    Moved { controls: Vec<Control>, message: String, follow: String },
    /// The plug-in's current preset, after loading or when it changed elsewhere.
    /// `message` is what to say (None when it changed elsewhere).
    Preset { uid: String, name: String, message: Option<String> },
    /// A preset load held back: the current preset (`current`, its name) has unsaved changes.
    /// `uid` is the preset that was asked for.
    Unsaved { uid: String, current: String },
    /// The preset list changed (after saving).
    Presets(Vec<Preset>),
    /// A control changed elsewhere (plug-in window, automation, preset).
    Updated(Control),
    /// Something to say (the tuner).
    Say(String),
    /// A request failed, but the connection is still there.
    Failed(String),
    /// The connection is gone.
    Lost(String),
}

pub struct Session {
    tx: Sender<Request>,
    rx: Receiver<Event>,
}

impl Session {
    /// Start the worker. It stops when the Session is dropped.
    pub fn start(client: Client, controls: Vec<Control>, plugin_id: String) -> Session {
        let (req_tx, req_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        std::thread::spawn(move || {
            Worker { client, controls, plugin_id, events: ev_tx, tuner: Tuner::default(), edited: false }.run(req_rx);
        });
        Session { tx: req_tx, rx: ev_rx }
    }

    pub fn adjust(&self, id: &str, adj: Adjust, origin: Origin) {
        let _ = self.tx.send(Request::Adjust { id: id.to_string(), adj, origin });
    }

    pub fn set_notes(&self, set: crate::profile::NoteSet, masks: Vec<(String, f64)>, note: Option<u8>) {
        let _ = self.tx.send(Request::SetNotes { set, masks, note });
    }

    pub fn set_real(&self, pairs: Vec<(String, Value)>, message: String) {
        let _ = self.tx.send(Request::SetReal { pairs, message });
    }

    pub fn assign_slot(&self, n: u8, target: String) {
        let _ = self.tx.send(Request::AssignSlot { n, target });
    }

    pub fn set_choices(&self, ids: Vec<String>, values: Vec<String>, label: String) {
        let _ = self.tx.send(Request::SetChoices { ids, values, label });
    }

    pub fn move_effect(&self, from: &str, to: &str) {
        let _ = self.tx.send(Request::Move { from: from.to_string(), to: to.to_string() });
    }

    /// Load a preset; unless `force`, only when there are no unsaved changes (else
    /// Event::Unsaved).
    pub fn load_preset(&self, uid: &str, force: bool) {
        let _ = self.tx.send(Request::LoadPreset { uid: uid.to_string(), force });
    }

    /// Speak the plug-in's output meter (Ctrl+J), or all its meters (Ctrl+Shift+J).
    pub fn meters(&self, all: bool) {
        let _ = self.tx.send(Request::Meters { all });
    }

    pub fn save_preset(&self, name: String) {
        let _ = self.tx.send(Request::SavePreset { name });
    }

    pub fn typed(&self, id: &str, text: String) {
        let _ = self.tx.send(Request::Typed { id: id.to_string(), text });
    }

    /// Events that have arrived, without waiting.
    pub fn events(&self) -> Vec<Event> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(e) => out.push(e),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    out.push(Event::Lost("the connection thread stopped".into()));
                    break;
                }
            }
        }
        out
    }
}

/// The number a displayed value stands for, "k" meaning thousands: "20.0 k" -> 20000,
/// "100%" -> 100, "289 Hz" -> 289.
fn display_number(text: &str) -> Option<f64> {
    let n = parse_number(text)?;
    let t = text.trim().to_lowercase();
    let kilo = t.ends_with('k') || t.ends_with("khz") || t.contains(" k");
    Some(if kilo { n * 1000.0 } else { n })
}

/// The number in what the user typed ("-6", "-6.5 dB", "-6,5": a decimal comma counts as
/// the point, as typed on Portuguese and other Windows).
fn parse_number(text: &str) -> Option<f64> {
    let number: String = text
        .chars()
        .map(|ch| if ch == ',' { '.' } else { ch })
        .skip_while(|ch| !(ch.is_ascii_digit() || *ch == '-' || *ch == '.'))
        .take_while(|ch| ch.is_ascii_digit() || *ch == '-' || *ch == '.')
        .collect();
    number.parse().ok()
}

/// Speaking the tuner. Paradise's tuner reports (captures/ws-002, /effect/meters):
/// tuner_show_display (1 while a note is detected), tuner_current_note_hz, tuner_cents
/// (relative to the detected note) and tuner_in_tune (1 when in tune). The GUI's
/// tuner_current_note is a picture-frame number, so the note name is worked out from the Hz
/// and the tuner's reference A instead.
#[derive(Default)]
struct Tuner {
    last_poll: Option<std::time::Instant>,
    last_said: Option<std::time::Instant>,
    last_text: String,
    last_note: String,
    /// When the signal went away (to start fresh on the next note).
    silent_since: Option<std::time::Instant>,
}

const TUNER_POLL: Duration = Duration::from_millis(140);
const TUNER_SPEAK_GAP: Duration = Duration::from_millis(500);

const NOTE_NAMES: [&str; 12] =
    ["C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B"];

/// "E 2", from a frequency and the reference A.
pub fn note_name(hz: f64, reference_a: f64) -> Option<String> {
    if hz <= 0.0 || reference_a <= 0.0 {
        return None;
    }
    let midi = (69.0 + 12.0 * (hz / reference_a).log2()).round() as i64;
    if !(0..128).contains(&midi) {
        return None;
    }
    Some(format!("{} {}", NOTE_NAMES[(midi % 12) as usize], midi / 12 - 1))
}

/// "E 2, in tune", "E 2, 12 cents flat", "A 2, 5 cents sharp".
pub fn tuner_text(note: &str, cents: f64, in_tune: bool) -> String {
    let c = cents.round() as i64;
    if in_tune || c == 0 {
        format!("{note}, in tune")
    } else if c < 0 {
        format!("{note}, {} cents flat", -c)
    } else {
        format!("{note}, {c} cents sharp")
    }
}

struct Worker {
    client: Client,
    controls: Vec<Control>,
    plugin_id: String,
    events: Sender<Event>,
    tuner: Tuner,
    /// A control was changed through UAD Access since the preset was loaded or saved (the
    /// plug-in's own preset_uid_dirty flag covers changes made elsewhere, when it works).
    edited: bool,
}

impl Worker {
    fn run(mut self, requests: Receiver<Request>) {
        loop {
            match requests.recv_timeout(Duration::from_millis(15)) {
                Ok(req) => {
                    let ev = self.handle(req);
                    if self.events.send(ev).is_err() {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return, // window closed
            }
            if let Err(e) = self.poll_tuner() {
                let _ = self.events.send(Event::Lost(e.to_string()));
                return;
            }
            if let Err(e) = self.client.keep_alive() {
                let _ = self.events.send(Event::Lost(e.to_string()));
                return;
            }
            match self.client.drain() {
                Ok(msgs) => {
                    for m in msgs {
                        if let Some(uid) = preset_push(&m) {
                            self.edited = false;
                            if self.resync().is_err() {
                                return;
                            }
                            let name = self.current_preset_name();
                            if self.events.send(Event::Preset { uid, name, message: None }).is_err() {
                                return;
                            }
                            continue;
                        }
                        if let Some(i) = self.apply_push(&m) {
                            if self.events.send(Event::Updated(self.controls[i].clone())).is_err() {
                                return;
                            }
                        }
                    }
                }
                Err(e) => {
                    let _ = self.events.send(Event::Lost(e.to_string()));
                    return;
                }
            }
        }
    }

    fn handle(&mut self, req: Request) -> Event {
        let changes_sound = !matches!(req, Request::LoadPreset { .. } | Request::SavePreset { .. } | Request::Meters { .. });
        let saving = matches!(req, Request::SavePreset { .. });
        let ev = self.handle_request(req);
        match &ev {
            Event::Failed(_) | Event::Unsaved { .. } => {}
            Event::Preset { .. } if saving => self.edited = false,
            _ if changes_sound => self.edited = true,
            _ => {}
        }
        ev
    }

    /// Unsaved changes: ours, or the plug-in's own flag.
    fn has_unsaved_changes(&mut self) -> bool {
        self.edited
            || self
                .client
                .get("/effect/preset_uid_dirty")
                .ok()
                .and_then(|d| d.get("value").and_then(Value::as_bool))
                .unwrap_or(false)
    }

    fn handle_request(&mut self, req: Request) -> Event {
        let (id, result, origin) = match req {
            Request::LoadPreset { uid, force } => {
                if !force && self.has_unsaved_changes() {
                    let current = self.current_preset_name();
                    return Event::Unsaved { uid, current };
                }
                return self.load_preset(&uid).unwrap_or_else(|e| Event::Failed(e.to_string()));
            }
            Request::SavePreset { name } => {
                return self.save_preset(&name).unwrap_or_else(|e| Event::Failed(e.to_string()));
            }
            Request::Meters { all } => {
                return self.read_meters(all).unwrap_or_else(|e| Event::Failed(e.to_string()));
            }
            Request::Move { from, to } => {
                let ev = match self.move_effect(&from, &to) {
                    Ok(ev) => ev,
                    Err(e) => Event::Failed(e.to_string()),
                };
                for id in [&from, &to] {
                    self.discard_pushes(id);
                    self.discard_pushes(&format!("{id}_power"));
                }
                return ev;
            }
            Request::SetNotes { set, masks, note } => {
                let ev = self.set_notes(set, &masks, note).unwrap_or_else(|e| Event::Failed(e.to_string()));
                for (id, _) in &masks {
                    self.discard_pushes(id);
                }
                return ev;
            }
            Request::SetReal { pairs, message } => {
                let ev = self.set_real(&pairs, message).unwrap_or_else(|e| Event::Failed(e.to_string()));
                for (id, _) in &pairs {
                    self.discard_pushes(id);
                }
                return ev;
            }
            Request::AssignSlot { n, target } => {
                let ev = self.assign_slot(n, &target).unwrap_or_else(|e| Event::Failed(e.to_string()));
                self.discard_pushes(&crate::profile::auto_slot_id(n));
                return ev;
            }
            Request::SetChoices { ids, values, label } => {
                let ev = self.set_choices(&ids, &values, &label).unwrap_or_else(|e| Event::Failed(e.to_string()));
                for id in &ids {
                    self.discard_pushes(id);
                }
                return ev;
            }
            Request::Adjust { id, adj, origin } => {
                let r = self.find(&id).and_then(|i| self.adjust(i, adj));
                (id, r, origin)
            }
            Request::Typed { id, text } => {
                let r = self.find(&id).and_then(|i| self.apply_typed(i, &text));
                (id, r, Origin::Typed)
            }
        };
        self.discard_pushes(&id);
        match (result, self.find(&id)) {
            (Ok(message), Ok(i)) => Event::Result { control: self.controls[i].clone(), message, origin },
            (Err(e), _) | (Ok(_), Err(e)) => Event::Failed(e.to_string()),
        }
    }

    /// Pushes for a control that arrived during a change are older than what we just read
    /// back; drop them so they can't briefly undo the result.
    fn discard_pushes(&mut self, id: &str) {
        let prefix = format!("/effect/controls/{id}/");
        self.client.discard_pending(|m| {
            m.get("path").and_then(Value::as_str).is_some_and(|p| p.starts_with(&prefix))
        });
    }

    fn refresh(&mut self, i: usize) -> uapw::Result<()> {
        let c = self.controls[i].clone();
        let (s, n, rv) = uapw::read_back(&mut self.client, &c)?;
        let c = &mut self.controls[i];
        c.string_value = s;
        c.normalized = n;
        c.real_value = rv;
        Ok(())
    }

    /// Move an effect to another slot of its section the way the plug-in's own drag and drop
    /// does (bundle.js pedalDragger): set effect_drag_active and the target slot in one
    /// set_effect_controls command. The plug-in swaps the two slots, and each effect keeps
    /// its on/off state (captures/chain-tests-2026-12-09.txt, test T2).
    fn move_effect(&mut self, from: &str, to: &str) -> uapw::Result<Event> {
        let (f, t) = (self.find(from)?, self.find(to)?);
        let slot_no = |id: &str| id.rsplit('_').next().unwrap_or("?").to_string();
        let (moving, displaced) = (self.controls[f].string_value.clone(), self.controls[t].string_value.clone());
        if moving == "None" || moving.is_empty() {
            return Ok(Event::Moved {
                controls: vec![],
                message: format!("Slot {} is empty, nothing to move.", slot_no(from)),
                follow: from.to_string(),
            });
        }
        let payload = serde_json::json!([
            {"control": "effect_drag_active", "data": 1, "property": "normalized_value"},
            {"control": to, "data": self.controls[f].real_value, "property": "real_value"},
        ]);
        self.client.post("/effect/commands/set_effect_controls", &payload)?;
        let mut changed = Vec::new();
        for id in [from.to_string(), to.to_string(), format!("{from}_power"), format!("{to}_power")] {
            if let Ok(i) = self.find(&id) {
                self.refresh(i)?;
                changed.push(self.controls[i].clone());
            }
        }
        // Say what actually happened, as read back.
        let now_to = self.controls[t].string_value.clone();
        let now_from = self.controls[f].string_value.clone();
        let (message, follow) = if now_to == moving {
            let mut m = format!("{moving}, slot {}", slot_no(to));
            if displaced != "None" && !displaced.is_empty() && now_from == displaced {
                m.push_str(&format!(", swapped with {displaced}"));
            }
            (m, to.to_string())
        } else {
            (format!("Did not move. Slot {} is {now_from}.", slot_no(from)), from.to_string())
        };
        Ok(Event::Moved { controls: changed, message, follow })
    }

    /// Re-read every control and report the ones that changed. Needed after a preset loads:
    /// the plug-in changes the values but pushes nothing to subscribers (tested 2026-12-09:
    /// loading "Punk Rock" changed 25 controls, 0 pushes).
    fn resync(&mut self) -> uapw::Result<()> {
        let props = ["string_value", "normalized_value", "real_value"];
        // Private-data choices (Vocal Suite's custom scale) are read on their own, below.
        let ids: Vec<usize> = (0..self.controls.len()).filter(|&i| !self.controls[i].is_private()).collect();
        let private: Vec<usize> = (0..self.controls.len()).filter(|&i| self.controls[i].is_private()).collect();
        for i in private {
            let (s, n, r) = uapw::read_back(&mut self.client, &self.controls[i])?;
            let c = &mut self.controls[i];
            if s != c.string_value {
                c.string_value = s;
                c.normalized = n;
                c.real_value = r;
                if self.events.send(Event::Updated(c.clone())).is_err() {
                    return Err(uapw::Error("window closed".into()));
                }
            }
        }
        for chunk in ids.chunks(60) {
            let paths: Vec<String> =
                chunk.iter().flat_map(|&i| props.iter().map(move |p| (i, *p))).map(|(i, p)| self.controls[i].path(p)).collect();
            let replies = self.client.get_many(&paths)?;
            for (k, &i) in chunk.iter().enumerate() {
                let val = |j: usize| -> Option<Value> {
                    replies[k * 3 + j].as_ref().ok().map(|d| d.get("value").cloned().unwrap_or_else(|| d.clone()))
                };
                let (Some(s), Some(n), Some(r)) = (val(0), val(1), val(2)) else { continue };
                let c = &mut self.controls[i];
                let s = s.as_str().unwrap_or("").to_string();
                if s != c.string_value || !uapw::values_equal(&r, &c.real_value) {
                    c.string_value = s;
                    c.normalized = n.as_f64().unwrap_or(c.normalized);
                    c.real_value = r;
                    if self.events.send(Event::Updated(c.clone())).is_err() {
                        return Err(uapw::Error("window closed".into()));
                    }
                }
            }
        }
        // Pushes queued meanwhile are older than what we just read.
        self.client.discard_pending(|m| {
            m.get("path").and_then(Value::as_str).is_some_and(|p| p.starts_with("/effect/controls/"))
        });
        Ok(())
    }

    fn current_preset_name(&mut self) -> String {
        self.client
            .get("/effect/preset_name")
            .ok()
            .and_then(|d| d.get("value").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    }

    fn current_preset_uid(&mut self) -> String {
        self.client
            .get("/effect/preset_uid")
            .ok()
            .and_then(|d| d.get("value").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    }

    /// Load a preset with the presets folder's "load" command (at <folder>/load, not <folder>/commands/load; checked with get 2026-12-09), then say which preset the
    /// plug-in reports afterwards.
    fn load_preset(&mut self, uid: &str) -> uapw::Result<Event> {
        let path = format!("{}/load", uapw::presets_path(&self.plugin_id));
        match self.client.post(&path, &serde_json::json!({ "uid": uid })) {
            // A server without presets (Electra 88) takes the preset file itself.
            Err(e) if uapw::is_missing(&e) => {
                let Some(doc) = uapw::file_preset(&self.plugin_id, uid) else {
                    return Ok(Event::Failed("Could not find that preset's file.".into()));
                };
                self.client.post(uapw::SET_PRESET, &doc)?;
            }
            other => {
                other?;
            }
        }
        self.resync()?;
        let (now, name) = (self.current_preset_uid(), self.current_preset_name());
        if now == uid {
            self.edited = false;
        }
        let message = if now == uid { format!("Loaded {name}") } else { format!("Did not load. The preset is still {name}.") };
        Ok(Event::Preset { uid: now, name, message: Some(message) })
    }

    /// Save the current settings as a new user preset ("save_as"), then re-read the list to
    /// check it is there.
    fn save_preset(&mut self, name: &str) -> uapw::Result<Event> {
        let path = format!("{}/save_as", uapw::presets_path(&self.plugin_id));
        if let Err(e) = self.client.post(&path, &serde_json::json!({ "name": name })) {
            if uapw::is_missing(&e) {
                // No preset area on this server (Electra, Waterfall, Opal, Anthem): write the
                // preset file ourselves, as the plug-in's own Save does.
                return self.save_preset_file(name);
            }
            return Err(e);
        }
        let presets = uapw::load_presets(&mut self.client, &self.plugin_id)?;
        let found = presets.iter().any(|p| p.user && p.name == name);
        let _ = self.events.send(Event::Presets(presets));
        let (uid, now) = (self.current_preset_uid(), self.current_preset_name());
        let message = if found { format!("Saved preset {name}") } else { format!("The preset list has no user preset called {name}; saving may have failed.") };
        Ok(Event::Preset { uid, name: now, message: Some(message) })
    }

    /// Speak the meters (crate::meters): the output one, or all of them.
    fn read_meters(&mut self, all: bool) -> uapw::Result<Event> {
        Ok(Event::Say(crate::meters::read(&mut self.client, &self.plugin_id, all)?))
    }

    /// Save a user preset file with what a preset of this plug-in holds (the controls and
    /// private data its factory presets have), read from the plug-in now.
    fn save_preset_file(&mut self, name: &str) -> uapw::Result<Event> {
        let Some((ids, private_names)) = uapw::preset_fields(&self.plugin_id) else {
            return Ok(Event::Failed(
                "Could not find this plug-in's factory presets to learn what a preset holds, so it can't save one.".into(),
            ));
        };
        let controls: Vec<(String, Value)> = self
            .controls
            .iter()
            .filter(|c| ids.contains(&c.id))
            .map(|c| (c.id.clone(), c.real_value.clone()))
            .collect();
        let mut private = serde_json::Map::new();
        for n in private_names {
            if let Ok(v) = self.client.get(&format!("/effect/private_data/{n}/data")) {
                private.insert(n, v.get("value").cloned().unwrap_or(v));
            }
        }
        let uid = match uapw::write_user_preset(&self.plugin_id, name, &controls, private) {
            Ok(uid) => uid,
            Err(e) => return Ok(Event::Failed(e)),
        };
        let presets = uapw::file_presets(&self.plugin_id);
        let found = presets.iter().any(|p| p.uid == uid);
        let _ = self.events.send(Event::Presets(presets));
        let (now_uid, now) = (self.current_preset_uid(), self.current_preset_name());
        let message = if found {
            format!("Saved preset {name}, {} settings", controls.len())
        } else {
            format!("Wrote preset {name}, but it is not in the preset list.")
        };
        Ok(Event::Preset { uid: now_uid, name: now, message: Some(message) })
    }

    fn control_value(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }

    /// While the tuner is on, read its meters a few times a second and say the note and how
    /// far off it is: on a new note right away, otherwise at most every TUNER_SPEAK_GAP and
    /// only when what would be said changed.
    fn poll_tuner(&mut self) -> uapw::Result<()> {
        let on = self.control_value("tuner_power").is_some_and(|c| c.string_value == "On");
        if !on {
            self.tuner = Tuner::default();
            return Ok(());
        }
        let now = std::time::Instant::now();
        if self.tuner.last_poll.is_some_and(|t| now - t < TUNER_POLL) {
            return Ok(());
        }
        self.tuner.last_poll = Some(now);
        let paths: Vec<String> = ["tuner_show_display", "tuner_current_note_hz", "tuner_cents", "tuner_in_tune"]
            .iter()
            .map(|m| format!("/effect/meters/{m}"))
            .collect();
        let r = self.client.get_many(&paths)?;
        let level = |i: usize| -> f64 {
            r[i].as_ref()
                .ok()
                .and_then(|d| d.pointer("/properties/level/value/0").and_then(Value::as_f64))
                .unwrap_or(0.0)
        };
        let (show, hz, cents, in_tune) = (level(0) >= 0.5, level(1), level(2), level(3) >= 0.5);
        if !show || hz <= 0.0 {
            if self.tuner.silent_since.is_none() {
                self.tuner.silent_since = Some(now);
            }
            // After a second of silence, the next note is spoken right away.
            if self.tuner.silent_since.is_some_and(|t| now - t > Duration::from_secs(1)) {
                self.tuner.last_note.clear();
                self.tuner.last_text.clear();
            }
            return Ok(());
        }
        self.tuner.silent_since = None;
        let reference = self
            .control_value("tuner_reference_a")
            .and_then(|c| c.real_value.as_f64())
            .filter(|v| *v > 0.0)
            .unwrap_or(440.0);
        let Some(note) = note_name(hz, reference) else { return Ok(()) };
        let text = tuner_text(&note, cents, in_tune);
        let new_note = note != self.tuner.last_note;
        let gap_ok = self.tuner.last_said.is_none_or(|t| now - t >= TUNER_SPEAK_GAP);
        if (new_note || gap_ok) && text != self.tuner.last_text {
            self.tuner.last_note = note;
            self.tuner.last_text = text.clone();
            self.tuner.last_said = Some(now);
            if self.events.send(Event::Say(text)).is_err() {
                return Err(uapw::Error("window closed".into()));
            }
        }
        Ok(())
    }

    fn find(&self, id: &str) -> uapw::Result<usize> {
        self.controls
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| uapw::Error(format!("unknown control {id}")))
    }

    /// Write note bitmasks that differ from the current ones, read them back, and say the
    /// result: "C#, allowed", or "Allowed notes: C, D, E, F, G, A, B".
    fn set_notes(&mut self, set: crate::profile::NoteSet, masks: &[(String, f64)], note: Option<u8>) -> uapw::Result<Event> {
        let mut changed = Vec::new();
        for (id, value) in masks {
            let Ok(i) = self.find(id) else { continue };
            if self.controls[i].real_value.as_f64() == Some(*value) {
                continue;
            }
            self.set(i, "real_value", &Value::from(*value))?;
            changed.push(self.controls[i].clone());
        }
        let message = match note {
            Some(pc) => crate::profile::row_text(
                &self.controls,
                &crate::profile::note_row(set, pc),
            ),
            None => format!("{}: {}", set.spoken(), crate::profile::note_set_text(&self.controls, set)),
        };
        let message = if changed.is_empty() { format!("No change, {message}") } else { message };
        Ok(Event::Moved { controls: changed, message, follow: String::new() })
    }

    /// Set many real values with one set_effect_controls command, as Opal's page does for its
    /// Multi-Seg templates and copy/paste; then read them back and report the changed ones.
    fn set_real(&mut self, pairs: &[(String, Value)], message: String) -> uapw::Result<Event> {
        let payload: Vec<Value> = pairs
            .iter()
            .filter(|(id, _)| self.find(id).is_ok())
            .map(|(id, v)| serde_json::json!({"control": id, "data": v, "property": "real_value"}))
            .collect();
        if payload.is_empty() {
            return Ok(Event::Failed("Nothing to set.".into()));
        }
        self.client.post("/effect/commands/set_effect_controls", &Value::Array(payload))?;
        let mut changed = Vec::new();
        for (id, _) in pairs {
            let Ok(i) = self.find(id) else { continue };
            let before = self.controls[i].string_value.clone();
            self.refresh(i)?;
            if self.controls[i].string_value != before {
                changed.push(self.controls[i].clone());
            }
        }
        let message = if changed.is_empty() { format!("{message}; nothing changed") } else { message };
        Ok(Event::Moved { controls: changed, message, follow: String::new() })
    }

    /// Write a slot's target (private data), then read the slot back: it takes the target's
    /// name (REAPER shows it too) and value. Tested live 2026-12-09 (captures/ws-041, ws-042).
    fn assign_slot(&mut self, n: u8, target: &str) -> uapw::Result<Event> {
        use crate::profile::{auto_slot_id, auto_slot_path};
        self.client.set(&auto_slot_path(n), &Value::from(target))?;
        let i = self.find(&auto_slot_id(n))?;
        let name = self
            .client
            .get(&self.controls[i].path("name"))?
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if !name.is_empty() {
            self.controls[i].name = name.clone();
        }
        self.refresh(i)?;
        let empty = crate::profile::auto_slot_is_empty(&self.controls[i]);
        let message = match (target.is_empty(), empty) {
            (true, true) => format!("Slot {n} cleared"),
            (false, false) => format!("Slot {n}: {name}"),
            (true, false) => format!("Slot {n} still holds {name}"),
            (false, true) => format!("Slot {n} is still empty; the plug-in didn't take that control."),
        };
        Ok(Event::Moved { controls: vec![self.controls[i].clone()], message, follow: String::new() })
    }

    /// Set each control to the choice named in `values`, read them all back, and say the
    /// result once: "Upper, 8 8, 8 0 0 0, 0 0 0" (or "No change, ...").
    fn set_choices(&mut self, ids: &[String], values: &[String], label: &str) -> uapw::Result<Event> {
        let mut idx = Vec::new();
        let mut changed = Vec::new();
        let mut any = false;
        for (id, value) in ids.iter().zip(values) {
            let i = self.find(id)?;
            idx.push(i);
            let c = self.controls[i].clone();
            let Some(k) = c.string_values.iter().position(|s| s == value) else {
                return Ok(Event::Failed(format!("{value} is not a setting of {}.", c.name)));
            };
            if c.string_value == *value {
                continue;
            }
            self.set(i, "real_value", &c.real_values[k].clone())?;
            any = true;
            changed.push(self.controls[i].clone());
        }
        let now = crate::profile::registration_text(&self.controls, &idx);
        let message = if any { format!("{label}, {now}") } else { format!("No change, {label}, {now}") };
        Ok(Event::Moved { controls: changed, message, follow: String::new() })
    }

    /// Send a value, read the control back, store what the plug-in reports.
    fn set(&mut self, i: usize, prop: &str, value: &Value) -> uapw::Result<()> {
        let path = self.controls[i].path(prop);
        self.client.set(&path, value)?;
        self.refresh(i)
    }

    fn outcome(&self, i: usize, before: &str) -> String {
        let after = &self.controls[i].string_value;
        if after == before {
            format!("No change, {after}")
        } else {
            after.clone()
        }
    }

    fn adjust(&mut self, i: usize, adj: Adjust) -> uapw::Result<String> {
        let c = self.controls[i].clone();
        let before = c.string_value.clone();
        // A text control has no steps: say how to change it.
        if c.real_value.is_string() {
            return Ok(format!("{before}. This is a name: type a new one in Type a value."));
        }
        if c.is_choice() {
            let n = c.string_values.len() as i32;
            let idx = c.choice_index().unwrap_or(0) as i32;
            let big = (n / 4).max(1);
            let new = match adj {
                Adjust::Step(d) => idx + d,
                Adjust::Big(d) => idx + d * big,
                Adjust::Min => 0,
                Adjust::Max => n - 1,
                Adjust::Toggle if n == 2 => 1 - idx,
                Adjust::Toggle => idx,
            }
            .clamp(0, n - 1);
            if new != idx {
                let v = c.real_values[new as usize].clone();
                self.set(i, "real_value", &v)?;
            }
        } else {
            let start = c.normalized;
            let (first, dir) = match adj {
                Adjust::Step(d) => (start + d as f64 * SMALL_STEP, d.signum()),
                Adjust::Big(d) => (start + d as f64 * BIG_STEP, d.signum()),
                Adjust::Min => (0.0, -1),
                Adjust::Max => (1.0, 1),
                Adjust::Toggle => return Ok(format!("No change, {before}")),
            };
            let mut target = first.clamp(0.0, 1.0);
            // Keep stepping until the plug-in's displayed value changes, or we hit the end.
            for _ in 0..200 {
                self.set(i, "normalized_value", &Value::from(target))?;
                let done = self.controls[i].string_value != before
                    || target <= 0.0
                    || target >= 1.0
                    || matches!(adj, Adjust::Min | Adjust::Max | Adjust::Toggle);
                if done {
                    break;
                }
                target = (target + dir as f64 * SMALL_STEP).clamp(0.0, 1.0);
            }
        }
        Ok(self.outcome(i, &before))
    }

    fn apply_typed(&mut self, i: usize, text: &str) -> uapw::Result<String> {
        let c = self.controls[i].clone();
        let before = c.string_value.clone();
        // A text control (Opal's macro and mod wheel names): its value is the text itself.
        if c.real_value.is_string() {
            if text.is_empty() {
                return Ok("Type the name first.".into());
            }
            self.set(i, "real_value", &Value::from(text))?;
            return Ok(self.outcome(i, &before));
        }
        if c.is_choice() {
            let lower = text.to_lowercase();
            let idx = c
                .string_values
                .iter()
                .position(|s| s.to_lowercase() == lower)
                .or_else(|| c.string_values.iter().position(|s| s.to_lowercase().starts_with(&lower)));
            let Some(idx) = idx else {
                return Ok(format!("{text} is not one of the choices: {}", c.string_values.join(", ")));
            };
            let v = c.real_values[idx].clone();
            self.set(i, "real_value", &v)?;
        } else {
            let Some(n) = parse_number(text) else {
                return Ok(format!("{text} is not a number"));
            };
            // Some controls display another scale than their real value (Anthem's Filter
            // Drive shows 0 to 100 for 0.75 up; percentages shown 0-100% for 0-1): aim for
            // the displayed number instead, as the user sees it.
            let real = c.real_value.as_f64();
            let shown = display_number(&c.string_value);
            let same_scale = matches!((real, shown), (Some(r), Some(d)) if (r - d).abs() <= 0.01 * r.abs().max(1.0) + 0.006);
            if same_scale && self.set(i, "real_value", &Value::from(n)).is_ok() {
                return Ok(self.outcome(i, &before));
            }
            let target = display_number(text).unwrap_or(n);
            self.seek_display(i, target)?;
        }
        Ok(self.outcome(i, &before))
    }

    /// Find the position whose displayed number is closest to `target`, by bisection on the
    /// normalized value (the display rises or falls steadily across the range).
    fn seek_display(&mut self, i: usize, target: f64) -> uapw::Result<()> {
        let at = |s: &mut Self, x: f64| -> uapw::Result<Option<f64>> {
            s.set(i, "normalized_value", &Value::from(x))?;
            Ok(display_number(&s.controls[i].string_value))
        };
        let (Some(lo_v), Some(hi_v)) = (at(self, 0.0)?, at(self, 1.0)?) else { return Ok(()) };
        let rising = hi_v >= lo_v;
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        let mut best = if (lo_v - target).abs() <= (hi_v - target).abs() { (0.0, lo_v) } else { (1.0, hi_v) };
        for _ in 0..20 {
            let mid = (lo + hi) / 2.0;
            let Some(v) = at(self, mid)? else { break };
            if (v - target).abs() < (best.1 - target).abs() {
                best = (mid, v);
            }
            if v == target {
                break;
            }
            if (v < target) == rising {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        at(self, best.0)?;
        Ok(())
    }

    /// Apply a pushed change to our copy. Returns the control's index if it really changed.
    fn apply_push(&mut self, m: &Value) -> Option<usize> {
        let path = m.get("path").and_then(Value::as_str)?;
        let rest = path.strip_prefix("/effect/controls/")?;
        let rest = rest.strip_suffix("/value").unwrap_or(rest);
        let mut parts = rest.split('/');
        let (id, prop) = (parts.next()?, parts.next()?);
        let data = m.get("data").cloned().unwrap_or(Value::Null);
        let value = data.get("value").cloned().unwrap_or(data);
        let i = self.controls.iter().position(|c| c.id == id)?;
        let c = &mut self.controls[i];
        match prop {
            // Subscription confirmations repeat the current value; those are not changes.
            "string_value" => {
                let s = value.as_str()?;
                if s == c.string_value {
                    return None;
                }
                c.string_value = s.to_string();
            }
            "normalized_value" => c.normalized = value.as_f64()?,
            "real_value" => c.real_value = value,
            _ => return None,
        }
        Some(i)
    }
}

/// A pushed change of the current preset: {"path": "/effect/preset_uid[/value]", "data": ...}.
fn preset_push(m: &Value) -> Option<String> {
    let path = m.get("path").and_then(Value::as_str)?;
    if path != "/effect/preset_uid" && path != "/effect/preset_uid/value" {
        return None;
    }
    let data = m.get("data")?;
    data.get("value").unwrap_or(data).as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers() {
        assert_eq!(parse_number("-6"), Some(-6.0));
        assert_eq!(parse_number("-6,5"), Some(-6.5));
        assert_eq!(parse_number("-6.5 dB"), Some(-6.5));
        assert_eq!(parse_number("4,25 k"), Some(4.25));
        assert_eq!(parse_number("loud"), None);
        assert_eq!(display_number("20.0 k"), Some(20000.0));
        assert_eq!(display_number("4,25 kHz"), Some(4250.0));
        assert_eq!(display_number("100%"), Some(100.0));
        assert_eq!(display_number("289 Hz"), Some(289.0));
    }

    #[test]
    fn tuner_notes() {
        assert_eq!(note_name(82.41, 440.0).as_deref(), Some("E 2"));
        assert_eq!(note_name(110.0, 440.0).as_deref(), Some("A 2"));
        assert_eq!(note_name(146.83, 440.0).as_deref(), Some("D 3"));
        assert_eq!(note_name(196.0, 440.0).as_deref(), Some("G 3"));
        assert_eq!(note_name(246.94, 440.0).as_deref(), Some("B 3"));
        assert_eq!(note_name(329.63, 440.0).as_deref(), Some("E 4"));
        assert_eq!(note_name(233.08, 440.0).as_deref(), Some("A sharp 3"));
        assert_eq!(tuner_text("E 2", -12.4, false), "E 2, 12 cents flat");
        assert_eq!(tuner_text("E 2", 0.3, false), "E 2, in tune");
        assert_eq!(tuner_text("E 2", 4.0, true), "E 2, in tune");
        assert_eq!(tuner_text("A 2", 5.0, false), "A 2, 5 cents sharp");
    }
}
