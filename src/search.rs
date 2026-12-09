//! Preset search the way UA's "Describe your tone" search works, from the index files the
//! plug-in ships (…\<plugin>.lunacomponent\algo.bundle\Contents\Resources\preset_metadata):
//!
//! - embedding_model.gguf: the model that made the semantic index (see embed.rs); queries are
//!   embedded with it, so they always match the index (Paradise 2: all-MiniLM-L6-v2;
//!   Paradise 1: UA's own fine-tuned model);
//! - semantic_index_hybrid.faiss: a FAISS flat inner-product index of 384-number embeddings
//!   (normalised), several per preset (name and tags, descriptions);
//! - semantic_index_hybrid_mapping.json: which preset each vector belongs to, and
//!   "membership_semantic_floor";
//! - keyword_index_hybrid.json: a BM25 index (k1, b, idf, per-preset term counts, derived
//!   terms with their weight, bigrams). Its "internal_index" (base64 JSON) is the full one.
//!   Paradise 1's older index is plain BM25, without derived terms or bigrams.
//!
//! UA Assistant merges the two rankings with reciprocal rank fusion ("hybrid_rrf", with
//! keyword and semantic weights and a missing-rank penalty). Its weights are not in any file
//! we can read, so equal weights and the usual k = 60 are used here; the order of results can
//! differ slightly from UA's.

use crate::embed::Model;
use base64::Engine;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const RRF_K: f64 = 60.0;
const KEYWORD_WEIGHT: f64 = 1.0;
const SEMANTIC_WEIGHT: f64 = 1.0;
pub const MAX_RESULTS: usize = 25;

/// Where a plug-in's search index lives, from its factory preset folder
/// (…\Resources\presets -> …\Resources\preset_metadata).
pub fn metadata_dir(factory_root: &str) -> PathBuf {
    let p = Path::new(factory_root);
    p.parent().unwrap_or(p).join("preset_metadata")
}

struct Keyword {
    idf: HashMap<String, f64>,
    field_share: HashMap<String, f64>,
    doc_freqs: Vec<HashMap<String, f64>>,
    derived: Vec<HashMap<String, f64>>,
    bigrams: Vec<HashSet<String>>,
    lengths: Vec<f64>,
    avgdl: f64,
    k1: f64,
    b: f64,
    derived_weight: f64,
    phrase_only: HashSet<String>,
}

pub struct Index {
    /// Preset uid and name, in the keyword index's order (one per document).
    presets: Vec<(String, String)>,
    keyword: Keyword,
    /// Semantic vectors and the preset (uid) each belongs to.
    vectors: Vec<f32>,
    vector_uid: Vec<String>,
    floor: f32,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub uid: String,
    pub name: String,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn counts(v: &Value) -> HashMap<String, f64> {
    v.as_object()
        .map(|o| o.iter().map(|(k, n)| (k.clone(), n.as_f64().unwrap_or(0.0))).collect())
        .unwrap_or_default()
}

/// Read a FAISS IndexFlat file ("IxFI"/"IxFl"): header, then the raw vectors.
fn read_faiss_flat(path: &Path) -> Result<(usize, Vec<f32>), String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if b.len() < 41 || (&b[..4] != b"IxFI" && &b[..4] != b"IxF2" && &b[..4] != b"IxFl") {
        return Err("not a FAISS flat index".into());
    }
    let d = i32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let ntotal = i64::from_le_bytes(b[8..16].try_into().unwrap()) as usize;
    // dummy (i64), dummy (i64), is_trained (u8), metric_type (i32) [+ metric_arg f32 if > 1]
    let metric = i32::from_le_bytes(b[33..37].try_into().unwrap());
    let mut off = 37 + if metric > 1 { 4 } else { 0 };
    let n = u64::from_le_bytes(b[off..off + 8].try_into().unwrap()) as usize;
    off += 8;
    if n != ntotal * d || b.len() < off + n * 4 {
        return Err(format!("unexpected FAISS layout (d={d}, ntotal={ntotal}, n={n})"));
    }
    let v = b[off..off + n * 4].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    Ok((d, v))
}

impl Index {
    pub fn load(dir: &Path) -> Result<Index, String> {
        let kw = read_json(&dir.join("keyword_index_hybrid.json"))?;
        // The full index, when present, is base64 JSON with the same fields.
        let kw = match kw.get("internal_index").and_then(Value::as_str) {
            Some(b64) => base64::engine::general_purpose::STANDARD
                .decode(b64)
                .ok()
                .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
                .unwrap_or(kw),
            None => kw,
        };
        let names: Vec<String> = read_json(&dir.join("keyword_index_hybrid_mapping.json"))?["preset_names"]
            .as_array()
            .ok_or("no preset_names")?
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        let list = |k: &str| kw[k].as_array().cloned().unwrap_or_default();
        let keyword = Keyword {
            idf: counts(&kw["idf"]),
            field_share: counts(&kw["field_share"]),
            doc_freqs: list("doc_freqs").iter().map(counts).collect(),
            derived: list("doc_derived_freqs").iter().map(counts).collect(),
            bigrams: list("doc_bigrams")
                .iter()
                .map(|a| a.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default())
                .collect(),
            lengths: list("doc_lengths").iter().map(|v| v.as_f64().unwrap_or(0.0)).collect(),
            avgdl: kw["avgdl"].as_f64().unwrap_or(1.0),
            k1: kw["k1"].as_f64().unwrap_or(1.5),
            b: kw["b"].as_f64().unwrap_or(0.75),
            derived_weight: kw["derived_weight"].as_f64().unwrap_or(0.0),
            phrase_only: list("phrase_only_terms").iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        };

        let map = read_json(&dir.join("semantic_index_hybrid_mapping.json"))?;
        let vector_uid: Vec<String> = map["vector_mapping"]
            .as_array()
            .ok_or("no vector_mapping")?
            .iter()
            .map(|m| m["uuid"].as_str().unwrap_or("").to_string())
            .collect();
        let (d, vectors) = read_faiss_flat(&dir.join("semantic_index_hybrid.faiss"))?;
        if d != 384 || vectors.len() != vector_uid.len() * d {
            return Err(format!("semantic index has {} vectors of {d}, mapping has {}", vectors.len() / d.max(1), vector_uid.len()));
        }
        // Preset uids in keyword order: the first vector of each preset name gives its uid.
        let mut uid_by_name: HashMap<String, String> = HashMap::new();
        for m in map["vector_mapping"].as_array().unwrap() {
            if let (Some(n), Some(u)) = (m["preset_name"].as_str(), m["uuid"].as_str()) {
                uid_by_name.entry(n.to_string()).or_insert_with(|| u.to_string());
            }
        }
        let presets = names.into_iter().map(|n| (uid_by_name.get(&n).cloned().unwrap_or_default(), n)).collect();
        Ok(Index {
            presets,
            keyword,
            vectors,
            vector_uid,
            floor: map["membership_semantic_floor"].as_f64().unwrap_or(0.0) as f32,
        })
    }

    /// BM25 ranking of the presets: (preset index, score), best first, hits only.
    fn keyword_rank(&self, query: &str) -> Vec<(usize, f64)> {
        let k = &self.keyword;
        let terms = query_terms(query);
        let bigrams: Vec<String> = terms.windows(2).map(|w| format!("{} {}", w[0], w[1])).collect();
        let mut out = Vec::new();
        for d in 0..k.doc_freqs.len() {
            let norm = k.k1 * (1.0 - k.b + k.b * k.lengths.get(d).copied().unwrap_or(k.avgdl) / k.avgdl);
            let mut score = 0.0;
            let mut seen = HashSet::new();
            // Older indexes (Paradise version 1) have no bigrams.
            let has_pair = |p: &str| k.bigrams.get(d).is_some_and(|s| s.contains(p));
            for (i, t) in terms.iter().enumerate() {
                if !seen.insert(t) {
                    continue;
                }
                // Terms that only count next to a known partner (UA's "phrase_only_terms").
                if k.phrase_only.contains(t) {
                    let paired = (i > 0 && has_pair(&format!("{} {t}", terms[i - 1])))
                        || (i + 1 < terms.len() && has_pair(&format!("{t} {}", terms[i + 1])));
                    if !paired {
                        continue;
                    }
                }
                let Some(idf) = k.idf.get(t) else { continue };
                let tf = k.doc_freqs[d].get(t).copied().unwrap_or(0.0)
                    + k.derived_weight * k.derived.get(d).and_then(|m| m.get(t)).copied().unwrap_or(0.0);
                if tf > 0.0 {
                    let share = k.field_share.get(t).copied().unwrap_or(1.0);
                    score += idf * share * tf * (k.k1 + 1.0) / (tf + norm);
                }
            }
            // Phrase bonus: query word pairs that appear together in the preset's text.
            let pairs = bigrams.iter().filter(|b| has_pair(b)).count();
            score *= 1.0 + 0.5 * pairs as f64;
            if score > 0.0 {
                out.push((d, score));
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }

    /// Semantic ranking: each preset's best vector against the query, best first.
    fn semantic_rank(&self, q: &[f32]) -> Vec<(usize, f32)> {
        let mut best: HashMap<&str, f32> = HashMap::new();
        for (i, v) in self.vectors.chunks_exact(384).enumerate() {
            let s: f32 = v.iter().zip(q).map(|(a, b)| a * b).sum();
            let e = best.entry(self.vector_uid[i].as_str()).or_insert(f32::MIN);
            *e = e.max(s);
        }
        let mut out: Vec<(usize, f32)> = self
            .presets
            .iter()
            .enumerate()
            .filter_map(|(d, (uid, _))| best.get(uid.as_str()).map(|s| (d, *s)))
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }

    /// Hybrid search: reciprocal rank fusion of the keyword and semantic rankings. A preset
    /// with no keyword hit must reach the semantic floor (UA's "membership gate").
    pub fn search(&self, model: &Model, query: &str) -> Vec<Hit> {
        let kw = self.keyword_rank(query);
        let sem = self.semantic_rank(&model.embed(query));
        let kw_rank: HashMap<usize, usize> = kw.iter().enumerate().map(|(r, (d, _))| (*d, r + 1)).collect();
        let sem_rank: HashMap<usize, usize> = sem.iter().enumerate().map(|(r, (d, _))| (*d, r + 1)).collect();
        let sem_score: HashMap<usize, f32> = sem.iter().copied().collect();
        let missing_kw = kw.len() + 1;
        let mut fused: Vec<(usize, f64)> = (0..self.presets.len())
            .filter(|d| kw_rank.contains_key(d) || sem_score.get(d).is_some_and(|s| *s >= self.floor))
            .map(|d| {
                let rk = kw_rank.get(&d).copied().unwrap_or(missing_kw) as f64;
                let rs = sem_rank.get(&d).copied().unwrap_or(sem.len() + 1) as f64;
                let kpart = if kw.is_empty() { 0.0 } else { KEYWORD_WEIGHT / (RRF_K + rk) };
                (d, kpart + SEMANTIC_WEIGHT / (RRF_K + rs))
            })
            .collect();
        fused.sort_by(|a, b| b.1.total_cmp(&a.1));
        fused
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(d, _)| Hit { uid: self.presets[d].0.clone(), name: self.presets[d].1.clone() })
            .collect()
    }
}

/// Lowercase words, keeping inner hyphens and apostrophes ("ep-iii", "gov't").
fn query_terms(q: &str) -> Vec<String> {
    let lower = q.to_lowercase();
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = lower.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let inner = (c == '-' || c == '\'' || c == '’')
            && !cur.is_empty()
            && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
        if c.is_alphanumeric() || inner {
            cur.push(if c == '’' { '\'' } else { c });
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ------------------------------------------------------------------ shared, loaded once

static MODELS: OnceLock<Mutex<HashMap<PathBuf, Arc<Model>>>> = OnceLock::new();
static INDEXES: OnceLock<Mutex<HashMap<PathBuf, Arc<Index>>>> = OnceLock::new();

/// Whether a plug-in's preset_metadata folder has everything the search needs.
pub fn available(dir: &Path) -> bool {
    dir.join("semantic_index_hybrid.faiss").exists() && crate::embed::model_path(dir).exists()
}

/// The plug-in's own embedding model (embedding_model.gguf next to its index), loaded on
/// first use (on a worker thread; takes a moment) and kept.
pub fn model(dir: &Path) -> Result<Arc<Model>, String> {
    cached(&MODELS, dir, || Model::load(&crate::embed::model_path(dir)))
}

pub fn index(dir: &Path) -> Result<Arc<Index>, String> {
    cached(&INDEXES, dir, || Index::load(dir))
}

fn cached<T>(
    cache: &OnceLock<Mutex<HashMap<PathBuf, Arc<T>>>>,
    dir: &Path,
    load: impl FnOnce() -> Result<T, String>,
) -> Result<Arc<T>, String> {
    let cache = cache.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(dir) {
        return Ok(v.clone());
    }
    let v = Arc::new(load()?);
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(dir.to_path_buf(), v.clone());
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARADISE: &str = r"C:\Program Files\Common Files\Universal Audio\Plug-Ins\uaudio_paradise_guitar_studio_v2.lunacomponent\algo.bundle\Contents\Resources\preset_metadata";

    /// Version 1 has no search box in UA's own GUI, but ships the same kind of index.
    const PARADISE_1: &str = r"C:\Program Files\Common Files\Universal Audio\Plug-Ins\uaudio_paradise_guitar_studio.lunacomponent\algo.bundle\Contents\Resources\preset_metadata";

    /// Our embeddings must reproduce UA's stored vectors for the same texts (Paradise 2; its
    /// mapping stores the texts).
    #[test]
    fn embeddings_match_ua_index() {
        let dir = Path::new(PARADISE);
        let (Ok(model), Ok(map)) = (Model::load(&crate::embed::model_path(dir)), read_json(&dir.join("semantic_index_hybrid_mapping.json"))) else {
            eprintln!("model or Paradise not installed; skipped");
            return;
        };
        let raw = base64::engine::general_purpose::STANDARD
            .decode(map["vector_texts"]["data"].as_str().unwrap())
            .unwrap();
        let texts: Vec<String> = serde_json::from_slice(&raw).unwrap();
        let (_, vectors) = read_faiss_flat(&dir.join("semantic_index_hybrid.faiss")).unwrap();
        let mut worst = 1.0f32;
        for i in [0usize, 1, 2, 7, 100, 1000, 2500, 4696] {
            let e = model.embed(&texts[i]);
            let v = &vectors[i * 384..(i + 1) * 384];
            let cos: f32 = e.iter().zip(v).map(|(a, b)| a * b).sum();
            println!("{i}: cos {cos:.6}  {}", &texts[i].chars().take(70).collect::<String>());
            worst = worst.min(cos);
        }
        assert!(worst > 0.999, "worst cosine {worst}");
    }

    /// Paradise 1's mapping doesn't store its texts, but its first vectors are the first
    /// preset's description (description_1) and internal description (description_2).
    #[test]
    fn embeddings_match_ua_index_v1() {
        let dir = Path::new(PARADISE_1);
        let Ok(model) = Model::load(&crate::embed::model_path(dir)) else {
            eprintln!("Paradise 1 not installed; skipped");
            return;
        };
        let map = read_json(&dir.join("semantic_index_hybrid_mapping.json")).unwrap();
        let first = &map["vector_mapping"][0];
        let uid = first["uuid"].as_str().unwrap();
        let presets = dir.parent().unwrap().join("presets");
        let preset = std::fs::read_dir(&presets)
            .unwrap()
            .flatten()
            .filter_map(|e| read_json(&e.path()).ok())
            .find(|p| p["uid"].as_str() == Some(uid))
            .unwrap();
        let internal = String::from_utf8(
            base64::engine::general_purpose::STANDARD.decode(preset["internal_description"].as_str().unwrap()).unwrap(),
        )
        .unwrap();
        let (_, vectors) = read_faiss_flat(&dir.join("semantic_index_hybrid.faiss")).unwrap();
        for (i, text) in [preset["description"].as_str().unwrap(), internal.as_str()].into_iter().enumerate() {
            let e = model.embed(text);
            let cos: f32 = e.iter().zip(&vectors[i * 384..(i + 1) * 384]).map(|(a, b)| a * b).sum();
            println!("{i}: cos {cos:.6}  {}", text.chars().take(70).collect::<String>());
            assert!(cos > 0.999, "cosine {cos}");
        }
    }

    #[test]
    fn search_examples() {
        for d in [PARADISE, PARADISE_1] {
            search_in(Path::new(d));
        }
    }

    fn search_in(dir: &Path) {
        println!("== {}", dir.display());
        let Ok(model) = Model::load(&crate::embed::model_path(dir)) else { return };
        if !dir.exists() {
            return;
        }
        let t = std::time::Instant::now();
        let index = Index::load(dir).unwrap();
        println!("loaded in {:?}, {} presets, {} vectors", t.elapsed(), index.presets.len(), index.vector_uid.len());
        for q in ["crunchy and verby rhythm", "huge 90s high-gain solo", "clean with saturated tape echo", "funky auto-wah", "glassy sparkly clean"] {
            let hits = index.search(&model, q);
            println!("{q}: {}", hits.iter().take(6).map(|h| h.name.as_str()).collect::<Vec<_>>().join(" | "));
            assert!(!hits.is_empty());
        }
    }
}
