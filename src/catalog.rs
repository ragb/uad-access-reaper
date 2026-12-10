//! UA's own descriptions of the choices in a plug-in (effects, amps, cabs), read from the
//! plug-in's web page code (gui.bundle\Contents\Resources\html\bundle.js). The gallery in the
//! plug-in's window shows them; entries look like
//!   {image:"shared/effects/pedals/tsoverdrive",label:"TS Overdrive",description:"The green
//!    pedalboard staple for...",categories:"Distortion",tags:"Ibanez TS808, ..."}

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub description: String,
    pub categories: Vec<String>,
    pub tags: String,
}

/// bundle.js of a plug-in, from its factory preset folder
/// (…\<id>.lunacomponent\algo.bundle\Contents\Resources\presets).
pub fn bundle_path(factory_root: &str) -> Option<PathBuf> {
    let root = Path::new(factory_root).ancestors().nth(4)?;
    let p = root.join("gui.bundle").join("Contents").join("Resources").join("html").join("bundle.js");
    p.exists().then_some(p)
}

/// The page code of an installed plug-in, by plug-in id (for plug-ins whose server has no
/// preset area, so no factory folder is reported).
pub fn bundle_for(plugin_id: &str) -> Option<PathBuf> {
    let common = std::env::var_os("CommonProgramFiles")?;
    let p = PathBuf::from(common)
        .join("Universal Audio")
        .join("Plug-Ins")
        .join(format!("{plugin_id}.lunacomponent"))
        .join("gui.bundle")
        .join("Contents")
        .join("Resources")
        .join("html")
        .join("bundle.js");
    p.exists().then_some(p)
}

/// Opal's Multi-Seg templates, read from its page code (they are not ours to copy): the page
/// lists them as "./ENV-ADSR.json":312, ... and embeds each, in that module order, as
/// e.exports=JSON.parse('{... "data":{"controls":{"multiseg1_end":...}}}'). Returns (name,
/// [(suffix after "multiseg1", real value)]) in the page's menu order (multisegTemplateFilenames
/// order is not kept; module order is alphabetical).
pub fn opal_mseg_templates(bundle: &Path) -> Vec<(String, Vec<(String, serde_json::Value)>)> {
    let Ok(bytes) = std::fs::read(bundle) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    // The file names with their module ids, sorted by id.
    let mut names: Vec<(u32, String)> = Vec::new();
    let mut rest: &str = &text;
    while let Some(i) = rest.find("\"./") {
        let after = &rest[i + 3..];
        if let Some(end) = after.find(".json\":") {
            let name = &after[..end];
            let id: String = after[end + 7..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !name.contains('/') && name.len() < 40 && name.chars().all(|c| c.is_ascii_uppercase() || c == '-' || c.is_ascii_digit()) {
                if let Ok(id) = id.parse() {
                    if !names.iter().any(|(_, n)| n == name) {
                        names.push((id, name.to_string()));
                    }
                }
            }
        }
        rest = &rest[i + 3..];
    }
    names.sort();
    // The embedded templates, in file order: JSON.parse('...') strings holding multiseg1_end.
    let mut templates: Vec<serde_json::Value> = Vec::new();
    let needle = b"e.exports=JSON.parse(";
    let mut pos = 0;
    while let Some(off) = bytes[pos..].windows(needle.len()).position(|w| w == needle) {
        let start = pos + off + needle.len();
        pos = start;
        let Some((json, end)) = js_string(&bytes, start) else { continue };
        pos = end;
        if !json.contains("\"multiseg1_end\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            templates.push(v);
        }
    }
    if names.len() != templates.len() {
        return Vec::new();
    }
    names
        .into_iter()
        .zip(templates)
        .map(|((_, file), v)| {
            let mut values = Vec::new();
            if let Some(controls) = v.pointer("/data/controls").and_then(|c| c.as_object()) {
                for (id, c) in controls {
                    if let (Some(suffix), Some(real)) = (id.strip_prefix("multiseg1"), c.pointer("/properties/real_value")) {
                        values.push((suffix.to_string(), real.clone()));
                    }
                }
            }
            (template_name(&file), values)
        })
        .collect()
}

/// "SEQ-STEPPED-MINOR" -> "Sequence Stepped Minor", "ENV-ADSR" -> "Envelope ADSR".
fn template_name(file: &str) -> String {
    file.split('-')
        .map(|w| match w {
            "ENV" => "Envelope".to_string(),
            "SEQ" => "Sequence".to_string(),
            "LFO" | "ADSR" => w.to_string(),
            "TRI" => "Triangle".to_string(),
            _ => {
                let mut c = w.chars();
                c.next().map(|f| f.to_string() + &c.as_str().to_lowercase()).unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Read a JavaScript string literal (double or single quotes; the minifier uses single
/// quotes when the text contains double quotes) starting at `s[i]`. Returns the text and the
/// index after the closing quote.
fn js_string(s: &[u8], mut i: usize) -> Option<(String, usize)> {
    let quote = *s.get(i)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    i += 1;
    let mut out: Vec<u8> = Vec::new();
    while i < s.len() {
        match s[i] {
            b if b == quote => return Some((String::from_utf8_lossy(&out).into_owned(), i + 1)),
            b'\\' => {
                let c = *s.get(i + 1)?;
                i += 2;
                match c {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => {}
                    b'u' => {
                        let hex = std::str::from_utf8(s.get(i..i + 4)?).ok()?;
                        let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?).unwrap_or('?');
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        i += 4;
                    }
                    other => out.push(other),
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    None
}

/// Every {image:...,label:...,description:...} entry in the file, by label.
pub fn load(bundle: &Path) -> HashMap<String, Entry> {
    let Ok(bytes) = std::fs::read(bundle) else { return HashMap::new() };
    let mut out = HashMap::new();
    let needle = b"{image:\"";
    let mut pos = 0;
    while let Some(off) = bytes[pos..].windows(needle.len()).position(|w| w == needle) {
        let mut i = pos + off + 1; // at "image"
        let mut fields: HashMap<String, String> = HashMap::new();
        // key:"value" pairs separated by commas, until '}' or something else.
        loop {
            let key_end = match bytes[i..].iter().position(|&b| b == b':') {
                Some(k) if k < 20 => i + k,
                _ => break,
            };
            let key = String::from_utf8_lossy(&bytes[i..key_end]).into_owned();
            let Some((val, next)) = js_string(&bytes, key_end + 1) else { break };
            fields.insert(key, val);
            i = next;
            if bytes.get(i) == Some(&b',') {
                i += 1;
            } else {
                break;
            }
        }
        pos = i.max(pos + off + 1);
        let Some(label) = fields.get("label").cloned() else { continue };
        if !fields.contains_key("description") {
            continue;
        }
        let categories = fields
            .get("categories")
            .map(|c| c.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default();
        out.entry(label).or_insert(Entry {
            description: fields.get("description").cloned().unwrap_or_default(),
            categories,
            tags: fields.get("tags").cloned().unwrap_or_default(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paradise_catalog() {
        let p = Path::new(r"C:\Program Files\Common Files\Universal Audio\Plug-Ins\uaudio_paradise_guitar_studio_v2.lunacomponent\gui.bundle\Contents\Resources\html\bundle.js");
        if !p.exists() {
            return;
        }
        let cat = load(p);
        println!("{} entries", cat.len());
        // captures/ is not in the repository (it holds data dumped from UA's plug-in).
        let Ok(summary) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/captures/ws-002-summary.txt")) else {
            return;
        };
        for id in ["prefx_1", "amp", "cab_and_mic", "room_type"] {
            let line = summary.lines().find(|l| l.starts_with(&format!("{id} |"))).unwrap();
            let opts: Vec<&str> = line.split("options: ").nth(1).unwrap().split(" | ").next().unwrap().split(", ").collect();
            let missing: Vec<&&str> = opts.iter().filter(|o| !cat.contains_key(**o)).collect();
            println!("{id}: {} options, {} without entry: {:?}", opts.len(), missing.len(), missing);
        }
        let ts = &cat["TS Overdrive"];
        println!("{:?}
None: {:?}", ts, cat.get("None"));
        assert!(ts.description.starts_with("The green"));
    }

    /// Opal's 13 Multi-Seg templates, from its installed page code (skipped when not installed).
    #[test]
    fn opal_templates() {
        let Some(b) = bundle_for("uaudio_opal") else { return };
        let t = opal_mseg_templates(&b);
        for (name, values) in &t {
            let end = values.iter().find(|(k, _)| k == "_end").map(|(_, v)| v.to_string()).unwrap_or_default();
            println!("{name}: {} values, end {end}", values.len());
        }
        assert_eq!(t.len(), 13);
        assert_eq!(t[0].0, "Envelope ADSR");
        assert!(t.iter().any(|(n, _)| n == "Sequence Stepped Minor"));
        // Each has the settings and all 32 segments' four values.
        assert!(t.iter().all(|(_, v)| v.len() >= 6 + 32 * 4));
    }
}
