//! Client for the local control server that every Universal Audio web-GUI plug-in runs
//! ("UAPW", the name its /status node reports).
//!
//! Learned from Phase 0 captures (captures/ws-001..008):
//! - Each plug-in instance listens on its own TCP port inside reaper.exe and speaks WebSocket.
//!   It answers whether or not the plug-in window is open (ws-008).
//! - Requests are text lines: "<action> <path>[?query] [data]", action = get/set/post/subscribe.
//!   Data is JSON-ish: strings quoted, numbers and booleans bare (GUI bundle.js, map `Ot`).
//! - Replies are JSON objects {"path", "data"} or {"path", "error"}. After a set the server
//!   pushes the changed properties, e.g. ".../string_value/value" (ws-005).
//! - "/effect" holds name, plugin_id, preset_name; "/effect/controls/<id>" one control each.

use serde_json::Value;
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(1500);
const POLL: Duration = Duration::from_millis(20);
/// The server closes a connection after 60 s without a request from the client; WebSocket
/// pings don't count (tested on Paradise 2, 2026-12-09). So send a small request this often.
const KEEP_ALIVE: Duration = Duration::from_secs(20);

pub struct Client {
    pub port: u16,
    ws: WebSocket<TcpStream>,
    /// Messages that arrived while waiting for something else (pushed changes).
    pending: VecDeque<Value>,
    last_sent: Instant,
}

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn err<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> Error + '_ {
    move |e| Error(format!("{what}: {e}"))
}

impl Client {
    /// Connect to 127.0.0.1:port. Only ever the local machine.
    pub fn connect(port: u16) -> Result<Client> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(err("connect"))?;
        stream.set_nodelay(true).ok();
        stream
            .set_read_timeout(Some(REPLY_TIMEOUT))
            .map_err(err("timeout"))?;
        let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream)
            .map_err(err("handshake"))?;
        ws.get_ref().set_read_timeout(Some(POLL)).map_err(err("timeout"))?;
        Ok(Client { port, ws, pending: VecDeque::new(), last_sent: Instant::now() })
    }

    fn send(&mut self, line: &str) -> Result<()> {
        self.last_sent = Instant::now();
        self.ws.send(Message::text(line)).map_err(err("send"))
    }

    /// Keep the connection open while nothing else is being sent. The reply arrives later as
    /// an ordinary message and is ignored.
    pub fn keep_alive(&mut self) -> Result<()> {
        if self.last_sent.elapsed() >= KEEP_ALIVE {
            self.send("get /effect/name")?;
        }
        Ok(())
    }

    /// Read one message, or None after the poll interval. Err if the connection died.
    fn read_one(&mut self) -> Result<Option<Value>> {
        match self.ws.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(&t).ok()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                Ok(None)
            }
            Err(e) => Err(Error(format!("read: {e}"))),
        }
    }

    /// Send "get <path>" for every path at once, then collect the replies.
    /// Returns one entry per path: the reply's "data", or an error.
    pub fn get_many(&mut self, paths: &[String]) -> Result<Vec<Result<Value>>> {
        for p in paths {
            self.send(&format!("get {p}"))?;
        }
        self.wait_replies(paths)
    }

    /// "post <path> <data>" (run a command) and wait for its reply.
    pub fn post(&mut self, path: &str, data: &Value) -> Result<Value> {
        self.send(&format!("post {path} {}", encode(data)))?;
        self.wait_replies(&[path.to_string()])?.pop().unwrap()
    }

    /// Collect one reply per path (replies carry the request's path).
    fn wait_replies(&mut self, paths: &[String]) -> Result<Vec<Result<Value>>> {
        let mut out: Vec<Option<Result<Value>>> = (0..paths.len()).map(|_| None).collect();
        let mut remaining = paths.len();
        let mut deadline = Instant::now() + REPLY_TIMEOUT;
        while remaining > 0 && Instant::now() < deadline {
            let Some(msg) = self.read_one()? else { continue };
            let path = msg.get("path").and_then(Value::as_str).unwrap_or("");
            let index = paths
                .iter()
                .enumerate()
                .position(|(i, p)| p == path && out[i].is_none());
            match index {
                Some(i) => {
                    out[i] = Some(match msg.get("error") {
                        Some(e) => Err(Error(e.to_string())),
                        None => Ok(msg.get("data").cloned().unwrap_or(Value::Null)),
                    });
                    remaining -= 1;
                    deadline = Instant::now() + REPLY_TIMEOUT;
                }
                None => self.pending.push_back(msg),
            }
        }
        Ok(out
            .into_iter()
            .map(|r| r.unwrap_or_else(|| Err(Error("no reply".into()))))
            .collect())
    }

    pub fn get(&mut self, path: &str) -> Result<Value> {
        self.get_many(&[path.to_string()])?.pop().unwrap()
    }

    /// "set <path> <data>". Does not wait; read the result back with get to verify.
    pub fn set(&mut self, path: &str, data: &Value) -> Result<()> {
        self.send(&format!("set {path} {}", encode(data)))
    }

    /// Return pushed messages that arrived so far, without blocking (called from REAPER's
    /// timer ~30 times a second, so it must never wait).
    pub fn drain(&mut self) -> Result<Vec<Value>> {
        let mut out: Vec<Value> = self.pending.drain(..).collect();
        self.ws.get_ref().set_nonblocking(true).map_err(err("nonblocking"))?;
        let result = (|| {
            while let Some(m) = self.read_one()? {
                out.push(m);
            }
            Ok(())
        })();
        self.ws.get_ref().set_nonblocking(false).map_err(err("blocking"))?;
        result.map(|_| out)
    }

    /// Forget queued pushed messages that match.
    pub fn discard_pending(&mut self, matches: impl Fn(&Value) -> bool) {
        self.pending.retain(|m| !matches(m));
    }

    /// Ask to be told when these properties change. Pushes arrive as
    /// {"path": "<path>/value", "data": ...}; nothing is pushed without subscribing
    /// (tested with two connections on the 176, 2026-12-08).
    pub fn subscribe_all(&mut self, paths: &[String]) -> Result<()> {
        for p in paths {
            self.send(&format!("subscribe {p}"))?;
        }
        Ok(())
    }
}

/// Encode data the way the GUI does: strings quoted, everything else as JSON.
pub fn encode(v: &Value) -> String {
    match v {
        Value::String(s) => format!("\"{s}\""),
        other => other.to_string(),
    }
}

/// What "/effect" says about the plug-in behind a port.
#[derive(Clone, Debug)]
pub struct EffectInfo {
    pub plugin_id: String,
    pub name: String,
    pub preset_name: String,
    pub preset_uid: String,
}

pub fn effect_info(client: &mut Client) -> Result<EffectInfo> {
    let data = client.get("/effect")?;
    let prop = |k: &str| {
        data.pointer(&format!("/properties/{k}/value"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let info = EffectInfo {
        plugin_id: prop("plugin_id"),
        name: prop("name"),
        preset_name: prop("preset_name"),
        preset_uid: prop("preset_uid"),
    };
    if info.plugin_id.is_empty() {
        return Err(Error("not a UA plug-in server".into()));
    }
    Ok(info)
}

/// One control, from "/effect/controls/<id>" (see captures/ws-002-summary.txt, ws-007.txt).
#[derive(Clone, Debug)]
pub struct Control {
    pub id: String,
    pub name: String,
    pub string_value: String,
    pub normalized: f64,
    pub real_value: Value,
    /// Choices for stepped controls ("2:1", "4:1"...), with their real values.
    pub string_values: Vec<String>,
    pub real_values: Vec<Value>,
    #[allow(dead_code)] // not used yet; kept for stepped controls without named steps
    pub discrete: bool,
    pub automatable: bool,
    pub visibility: String,
}

impl Control {
    pub fn path(&self, prop: &str) -> String {
        // A private-data entry shown as a choice control (see private_choice): every property
        // is its one value.
        if let Some(name) = self.id.strip_prefix(PRIVATE_PREFIX) {
            return format!("/effect/private_data/{name}/data");
        }
        format!("/effect/controls/{}/{prop}", self.id)
    }

    pub fn is_private(&self) -> bool {
        self.id.starts_with(PRIVATE_PREFIX)
    }

    pub fn is_choice(&self) -> bool {
        !self.string_values.is_empty() && self.string_values.len() == self.real_values.len()
    }

    /// Index of the current value in the choice list.
    pub fn choice_index(&self) -> Option<usize> {
        self.real_values
            .iter()
            .position(|v| values_equal(v, &self.real_value))
            .or_else(|| self.string_values.iter().position(|s| *s == self.string_value))
    }

    pub(crate) fn from_node(id: &str, data: &Value) -> Option<Control> {
        let p = |k: &str| data.pointer(&format!("/properties/{k}/value"));
        if p("type")?.as_str()? != "effect_control" {
            return None;
        }
        let strings = |k: &str| -> Vec<Value> {
            p(k).and_then(Value::as_array).cloned().unwrap_or_default()
        };
        Some(Control {
            id: id.to_string(),
            name: p("name").and_then(Value::as_str).unwrap_or(id).trim().to_string(),
            string_value: p("string_value").and_then(Value::as_str).unwrap_or("").to_string(),
            normalized: p("normalized_value").and_then(Value::as_f64).unwrap_or(0.0),
            real_value: p("real_value").cloned().unwrap_or(Value::Null),
            string_values: strings("string_values")
                .iter()
                .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                .collect(),
            real_values: strings("real_values"),
            discrete: p("discrete").and_then(Value::as_bool).unwrap_or(false),
            automatable: p("automatable").and_then(Value::as_bool).unwrap_or(false),
            visibility: p("visibility").and_then(Value::as_str).unwrap_or("").to_string(),
        })
    }
}

pub fn values_equal(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

/// Load every control of the plug-in, in the server's order.
pub fn load_controls(client: &mut Client) -> Result<Vec<Control>> {
    let folder = client.get("/effect/controls")?;
    let ids: Vec<String> = folder
        .get("children")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| c.get("path").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let paths: Vec<String> = ids.iter().map(|id| format!("/effect/controls/{id}")).collect();
    let mut controls = Vec::new();
    // Pipeline in batches so a big plug-in (Paradise has 643 controls) loads quickly.
    for (chunk_ids, chunk_paths) in ids.chunks(100).zip(paths.chunks(100)) {
        for (id, reply) in chunk_ids.iter().zip(client.get_many(chunk_paths)?) {
            if let Ok(data) = reply {
                if let Some(c) = Control::from_node(id, &data) {
                    controls.push(c);
                }
            }
        }
    }
    Ok(controls)
}

/// Re-read one control's value after a change; returns (string_value, normalized, real_value).
pub fn read_back(client: &mut Client, c: &Control) -> Result<(String, f64, Value)> {
    if c.is_private() {
        let v = client.get(&c.path("data"))?;
        let v = v.get("value").cloned().unwrap_or(v);
        return Ok(private_state(c, v));
    }
    let r = client.get_many(&[
        c.path("string_value"),
        c.path("normalized_value"),
        c.path("real_value"),
    ])?;
    let mut it = r.into_iter().map(|x| x.map(|d| d.get("value").cloned().unwrap_or(d)));
    let s = it.next().unwrap()?;
    let n = it.next().unwrap()?;
    let rv = it.next().unwrap()?;
    Ok((
        s.as_str().unwrap_or("").to_string(),
        n.as_f64().unwrap_or(c.normalized),
        rv,
    ))
}

// ------------------------------------------------------------------ private data as controls
//
// Some settings live in a plug-in's private data rather than in its controls (Topline Vocal
// Suite's custom scale: tune_custom, tune_c...tune_b, each a small number). They are shown as
// choice controls with the id "private:<name>": their choices are numbered 0, 1, 2..., set
// and read at /effect/private_data/<name>/data. They are not subscribed to (private data
// sends no changes); they are re-read after each change and after a preset loads.

pub const PRIVATE_PREFIX: &str = "private:";

/// (string_value, normalized, real_value) of a private choice for a stored value.
fn private_state(c: &Control, v: Value) -> (String, f64, Value) {
    let idx = v.as_f64().map(|f| f as usize).unwrap_or(0);
    let n = c.string_values.len().max(1);
    let s = c.string_values.get(idx).cloned().unwrap_or_else(|| v.to_string());
    let norm = if n > 1 { idx.min(n - 1) as f64 / (n - 1) as f64 } else { 0.0 };
    (s, norm, Value::from(idx as u64))
}

/// A private-data entry as a choice control, read now: `choices[i]` is stored as i.
pub fn private_choice(client: &mut Client, name: &str, label: &str, choices: &[&str]) -> Result<Control> {
    let mut c = Control {
        id: format!("{PRIVATE_PREFIX}{name}"),
        name: label.to_string(),
        string_value: String::new(),
        normalized: 0.0,
        real_value: Value::from(0u64),
        string_values: choices.iter().map(|s| s.to_string()).collect(),
        real_values: (0..choices.len()).map(|i| Value::from(i as u64)).collect(),
        discrete: true,
        automatable: false,
        visibility: "private".into(),
    };
    let (s, n, rv) = read_back(client, &c)?;
    c.string_value = s;
    c.normalized = n;
    c.real_value = rv;
    Ok(c)
}

/// A preset, from "/presets/plugins/<plugin_id>/presets/<uid>" (captures/ws-003).
#[derive(Clone, Debug)]
pub struct Preset {
    pub uid: String,
    pub name: String,
    pub description: String,
    pub user: bool,
}

pub fn presets_path(plugin_id: &str) -> String {
    format!("/presets/plugins/{plugin_id}")
}

/// Whether an error says the server has no such object (older servers, such as Electra
/// 88's, have no "/presets" at all).
pub fn is_missing(e: &Error) -> bool {
    e.0.contains("invalid_object")
}

/// Every preset of the plug-in, factory and user, in the server's order. A server without
/// presets (Electra 88) gets them from the preset files instead (file_presets).
pub fn load_presets(client: &mut Client, plugin_id: &str) -> Result<Vec<Preset>> {
    let base = format!("{}/presets", presets_path(plugin_id));
    let folder = match client.get(&base) {
        Err(e) if is_missing(&e) => return Ok(file_presets(plugin_id)),
        other => other?,
    };
    let uids: Vec<String> = folder
        .get("children")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| c.get("path").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for chunk in uids.chunks(100) {
        let paths: Vec<String> = chunk.iter().map(|u| format!("{base}/{u}")).collect();
        for (uid, reply) in chunk.iter().zip(client.get_many(&paths)?) {
            let Ok(data) = reply else { continue };
            let p = |k: &str| data.pointer(&format!("/properties/{k}/value")).cloned();
            out.push(Preset {
                uid: uid.clone(),
                name: p("preset_name").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| uid.clone()),
                description: p("description").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(),
                user: p("is_user").and_then(|v| v.as_bool()).unwrap_or(false),
            });
        }
    }
    // The server lists only the presets it found when it started: a preset saved since (by
    // UAD Access or the plug-in's window) is loadable by its uid but missing from the list.
    // Add the user preset files it doesn't list.
    let known: std::collections::HashSet<String> = out.iter().map(|p| p.uid.clone()).collect();
    out.extend(file_presets(plugin_id).into_iter().filter(|p| p.user && !known.contains(&p.uid)));
    Ok(out)
}

// ------------------------------------------------------------------ preset files
//
// Plug-ins whose server has no "/presets" (Electra 88) take a whole preset with the
// "/effect/commands/set_preset" command: "Pass in JSON object with preset data. Same format
// as a preset file." The files are JSON: {name, plugin_id, tags, uid, chunk: {controls}}.
// Factory presets: …\Plug-Ins\<id>.lunacomponent\algo.bundle\Contents\Resources\presets.
// User presets: Documents\Universal Audio\Presets\Plug-Ins\<id>.

pub const SET_PRESET: &str = "/effect/commands/set_preset";

/// The folders holding a plug-in's preset files: (folder, user presets?).
fn preset_dirs(plugin_id: &str) -> Vec<(std::path::PathBuf, bool)> {
    let mut out = Vec::new();
    if let Some(common) = std::env::var_os("CommonProgramFiles") {
        let p = std::path::PathBuf::from(common)
            .join("Universal Audio")
            .join("Plug-Ins")
            .join(format!("{plugin_id}.lunacomponent"))
            .join("algo.bundle")
            .join("Contents")
            .join("Resources")
            .join("presets");
        out.push((p, false));
    }
    if let Some(docs) = documents_dir() {
        out.push((docs.join("Universal Audio").join("Presets").join("Plug-Ins").join(plugin_id), true));
    }
    out
}

/// The user's Documents folder, wherever it really is (it can be moved, e.g. into OneDrive).
fn documents_dir() -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(std::path::PathBuf::from)
    }
}

/// Every preset file of the plug-in, parsed: (file contents, user preset?).
fn preset_files(plugin_id: &str) -> Vec<(Value, bool)> {
    let mut out = Vec::new();
    for (dir, user) in preset_dirs(plugin_id) {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| !x.eq_ignore_ascii_case("json")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
            if v.get("uid").and_then(Value::as_str).is_some() && v.get("chunk").is_some() {
                out.push((v, user));
            }
        }
    }
    out
}

/// The plug-in's presets from its preset files, factory then user, each sorted by name.
/// These files have no description; the tags stand in for one.
pub fn file_presets(plugin_id: &str) -> Vec<Preset> {
    let mut out: Vec<Preset> = preset_files(plugin_id)
        .into_iter()
        .map(|(v, user)| {
            let uid = v["uid"].as_str().unwrap_or_default().to_string();
            let tags: Vec<&str> = v["tags"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            Preset {
                name: v["name"].as_str().map(str::to_string).unwrap_or_else(|| uid.clone()),
                description: if tags.is_empty() { String::new() } else { format!("Tags: {}.", tags.join(", ")) },
                uid,
                user,
            }
        })
        .collect();
    out.sort_by(|a, b| a.user.cmp(&b.user).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// What a preset of this plug-in holds, from one of its factory preset files: the control ids
/// (sound settings, not setup such as master tuning or MIDI channels) and the private data
/// names. None when there are no factory files to learn it from.
pub fn preset_fields(plugin_id: &str) -> Option<(std::collections::HashSet<String>, Vec<String>)> {
    let (doc, _) = preset_files(plugin_id).into_iter().find(|(_, user)| !user)?;
    let controls = doc["chunk"]["controls"].as_object()?.keys().cloned().collect();
    let private = doc["chunk"]["private_data"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    Some((controls, private))
}

/// A new preset uid: 32 hex digits, as UA's.
fn new_uid() -> String {
    let g = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap_or_default();
    let mut s = format!("{:08x}{:04x}{:04x}", g.data1, g.data2, g.data3);
    for b in g.data4 {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// A file name for a preset name (Windows forbids <>:"/\|?* and trailing dots or spaces).
fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() { "Preset".into() } else { s }
}

/// Write a user preset file in UA's format (as the plug-ins' own Save writes it):
/// {plugin_id, version, uid, name, chunk: {controls: {id: {real_value}}, private_data,
/// ua_chunk_version}} into Documents\Universal Audio\Presets\Plug-Ins\<id>. Refuses to
/// replace an existing user preset of that name. Returns the new uid.
pub fn write_user_preset(
    plugin_id: &str,
    name: &str,
    controls: &[(String, Value)],
    private: serde_json::Map<String, Value>,
) -> std::result::Result<String, String> {
    let Some(dir) = documents_dir().map(|d| d.join("Universal Audio").join("Presets").join("Plug-Ins").join(plugin_id)) else {
        return Err("Could not find your Documents folder.".into());
    };
    if preset_files(plugin_id).iter().any(|(v, user)| *user && v["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))) {
        return Err(format!("A user preset called {name} already exists. Choose another name."));
    }
    let path = dir.join(format!("{}.json", file_name(name)));
    if path.exists() {
        return Err(format!("A preset file called {} already exists. Choose another name.", file_name(name)));
    }
    let uid = new_uid();
    let mut chunk = serde_json::Map::new();
    let ctl: serde_json::Map<String, Value> =
        controls.iter().map(|(id, v)| (id.clone(), serde_json::json!({ "real_value": v }))).collect();
    chunk.insert("controls".into(), Value::Object(ctl));
    if !private.is_empty() {
        chunk.insert("private_data".into(), Value::Object(private));
    }
    chunk.insert("ua_chunk_version".into(), Value::from(1));
    let doc = serde_json::json!({ "plugin_id": plugin_id, "version": 1, "uid": uid, "name": name, "chunk": chunk });
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the presets folder: {e}"))?;
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Could not write the preset file: {e}"))?;
    Ok(uid)
}

/// The contents of the preset file with this uid, to pass to SET_PRESET.
pub fn file_preset(plugin_id: &str, uid: &str) -> Option<Value> {
    preset_files(plugin_id).into_iter().map(|(v, _)| v).find(|v| v["uid"].as_str() == Some(uid))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electra 88's factory presets, from its install folder (skipped when not installed).
    #[test]
    fn electra_preset_files() {
        let presets = file_presets("uaudio_electra");
        if presets.is_empty() {
            eprintln!("Electra 88 not installed; skipped");
            return;
        }
        let factory = presets.iter().filter(|p| !p.user).count();
        println!("{} presets ({factory} factory); first: {} ({})", presets.len(), presets[0].name, presets[0].description);
        assert!(factory >= 100, "{factory} factory presets");
        let p = presets.iter().find(|p| p.name == "Bandpass Keys").expect("Bandpass Keys");
        let doc = file_preset("uaudio_electra", &p.uid).expect("file by uid");
        assert_eq!(doc["name"], "Bandpass Keys");
        assert!(doc["chunk"]["controls"].as_object().is_some_and(|c| c.contains_key("pedal_fx_1")));
    }
}
