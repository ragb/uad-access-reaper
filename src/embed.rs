//! Sentence embeddings in plain Rust, with the model the plug-in itself ships for its preset
//! search: …\Resources\preset_metadata\embedding_model.gguf. Paradise Guitar Studio 2's is
//! all-MiniLM-L6-v2 (sentence-transformers, Apache-2.0); version 1's is UA's fine-tuned
//! "Finetuned Playground v1". Both are 6-layer, 384-wide BERT models, with their WordPiece
//! vocabulary inside the file, so nothing has to be downloaded and each plug-in's queries are
//! embedded with the same model as its index.
//!
//! Pipeline, as sentence-transformers runs it: BERT, mean pooling over the tokens
//! ("bert.pooling_type" 1), then L2 normalisation. Max sequence length 256.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const HIDDEN: usize = 384;
const HEADS: usize = 12;
const LAYERS: usize = 6;
const MAX_TOKENS: usize = 256;
const EPS: f32 = 1e-12;

/// The model file next to a plug-in's search index.
pub fn model_path(metadata_dir: &Path) -> PathBuf {
    metadata_dir.join("embedding_model.gguf")
}

struct Linear {
    w: Vec<f32>, // [out, in], row-major (PyTorch layout)
    b: Vec<f32>,
    inp: usize,
    out: usize,
}

impl Linear {
    fn forward(&self, x: &[f32], rows: usize) -> Vec<f32> {
        let mut y = vec![0f32; rows * self.out];
        for r in 0..rows {
            let xr = &x[r * self.inp..(r + 1) * self.inp];
            let yr = &mut y[r * self.out..(r + 1) * self.out];
            for (o, yo) in yr.iter_mut().enumerate() {
                let wr = &self.w[o * self.inp..(o + 1) * self.inp];
                *yo = self.b[o] + dot(wr, xr);
            }
        }
        y
    }
}

/// Dot product in 8 independent lanes, so the compiler can use vector instructions (a single
/// running sum can't be reordered, and was the bulk of the embedding time).
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0f32; 8];
    let (ac, bc) = (a.chunks_exact(8), b.chunks_exact(8));
    let tail: f32 = ac.remainder().iter().zip(bc.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in ac.zip(bc) {
        for l in 0..8 {
            acc[l] += x[l] * y[l];
        }
    }
    acc.iter().sum::<f32>() + tail
}

struct Norm {
    g: Vec<f32>,
    b: Vec<f32>,
}

impl Norm {
    fn apply(&self, x: &mut [f32]) {
        for row in x.chunks_mut(HIDDEN) {
            let mean = row.iter().sum::<f32>() / HIDDEN as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / HIDDEN as f32;
            let inv = 1.0 / (var + EPS).sqrt();
            for (i, v) in row.iter_mut().enumerate() {
                *v = (*v - mean) * inv * self.g[i] + self.b[i];
            }
        }
    }
}

struct Layer {
    q: Linear,
    k: Linear,
    v: Linear,
    attn_out: Linear,
    attn_norm: Norm,
    inter: Linear,
    out: Linear,
    out_norm: Norm,
}

pub struct Model {
    vocab: HashMap<String, u32>,
    word: Vec<f32>,
    pos: Vec<f32>,
    token_type: Vec<f32>,
    emb_norm: Norm,
    layers: Vec<Layer>,
}

// ------------------------------------------------------------------ GGUF reading
//
// GGUF (llama.cpp's format, version 2 or 3): "GGUF", version, tensor count, key/value count,
// the key/values, the tensor descriptions (name, dimensions, type, offset), then the tensor
// data from the next multiple of "general.alignment" (default 32). Little-endian throughout.
// Only the types these models use are read: F32 (0) and F16 (1).

enum Meta {
    Num(f64),
    Str(String),
    List(Vec<Meta>),
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.pos..self.pos + n).ok_or("model file is cut short")?;
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u64()? as usize;
        Ok(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }
    fn value(&mut self, ty: u32) -> Result<Meta, String> {
        let num = |b: &[u8]| -> f64 {
            match ty {
                0 => b[0] as f64,
                1 => b[0] as i8 as f64,
                2 => u16::from_le_bytes(b.try_into().unwrap()) as f64,
                3 => i16::from_le_bytes(b.try_into().unwrap()) as f64,
                4 => u32::from_le_bytes(b.try_into().unwrap()) as f64,
                5 => i32::from_le_bytes(b.try_into().unwrap()) as f64,
                6 => f32::from_le_bytes(b.try_into().unwrap()) as f64,
                7 => b[0] as f64,
                10 => u64::from_le_bytes(b.try_into().unwrap()) as f64,
                11 => i64::from_le_bytes(b.try_into().unwrap()) as f64,
                _ => f64::from_le_bytes(b.try_into().unwrap()),
            }
        };
        Ok(match ty {
            0 | 1 | 7 => Meta::Num(num(self.bytes(1)?)),
            2 | 3 => Meta::Num(num(self.bytes(2)?)),
            4 | 5 | 6 => Meta::Num(num(self.bytes(4)?)),
            10..=12 => Meta::Num(num(self.bytes(8)?)),
            8 => Meta::Str(self.string()?),
            9 => {
                let et = self.u32()?;
                let n = self.u64()? as usize;
                let mut v = Vec::with_capacity(n.min(1 << 20));
                for _ in 0..n {
                    v.push(self.value(et)?);
                }
                Meta::List(v)
            }
            _ => return Err(format!("unknown model metadata type {ty}")),
        })
    }
}

/// IEEE half precision to single.
fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, _) => {
            // Subnormal: normalise.
            let mut e = 127 - 15 + 1;
            let mut m = man;
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3ff) << 13)
        }
        (0x1f, _) => sign | 0x7f80_0000 | (man << 13),
        _ => sign | ((exp + 127 - 15) << 23) | (man << 13),
    };
    f32::from_bits(bits)
}

/// The metadata and tensors of a GGUF file.
fn read_gguf(path: &Path) -> Result<(HashMap<String, Meta>, HashMap<String, Vec<f32>>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut r = Reader { b: &bytes, pos: 0 };
    if r.bytes(4)? != b"GGUF" {
        return Err(format!("{} is not a GGUF model", path.display()));
    }
    let version = r.u32()?;
    if !(2..=3).contains(&version) {
        return Err(format!("unsupported GGUF version {version}"));
    }
    let (n_tensors, n_meta) = (r.u64()?, r.u64()?);
    let mut meta = HashMap::new();
    for _ in 0..n_meta {
        let key = r.string()?;
        let ty = r.u32()?;
        meta.insert(key, r.value(ty)?);
    }
    let mut infos = Vec::new();
    for _ in 0..n_tensors {
        let name = r.string()?;
        let dims = r.u32()?;
        let mut count = 1usize;
        for _ in 0..dims {
            count *= r.u64()? as usize;
        }
        let ty = r.u32()?;
        let offset = r.u64()? as usize;
        infos.push((name, count, ty, offset));
    }
    let align = match meta.get("general.alignment") {
        Some(Meta::Num(a)) if *a >= 1.0 => *a as usize,
        _ => 32,
    };
    let data = r.pos.div_ceil(align) * align;
    let mut tensors = HashMap::new();
    for (name, count, ty, offset) in infos {
        let start = data + offset;
        let v: Vec<f32> = match ty {
            0 => bytes
                .get(start..start + count * 4)
                .ok_or("tensor out of range")?
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
                .collect(),
            1 => bytes
                .get(start..start + count * 2)
                .ok_or("tensor out of range")?
                .chunks_exact(2)
                .map(|c| f16_to_f32(u16::from_le_bytes(c.try_into().unwrap())))
                .collect(),
            _ => return Err(format!("model tensor {name} has unsupported type {ty}")),
        };
        tensors.insert(name, v);
    }
    Ok((meta, tensors))
}

/// The WordPiece vocabulary from llama.cpp's conversion, which marks word starts with "▁"
/// and drops the "##" of continuations: "▁guitar" -> "guitar", "ing" -> "##ing"; control
/// tokens ("[CLS]", token type 3) stay as they are. Checked against the original vocab.txt
/// of all-MiniLM-L6-v2: all 30522 entries identical.
fn vocab_from(meta: &HashMap<String, Meta>) -> Result<HashMap<String, u32>, String> {
    let Some(Meta::List(tokens)) = meta.get("tokenizer.ggml.tokens") else {
        return Err("model has no vocabulary".into());
    };
    let types: Vec<f64> = match meta.get("tokenizer.ggml.token_type") {
        Some(Meta::List(t)) => t.iter().map(|m| if let Meta::Num(n) = m { *n } else { 1.0 }).collect(),
        _ => Vec::new(),
    };
    let mut vocab = HashMap::with_capacity(tokens.len());
    for (i, t) in tokens.iter().enumerate() {
        let Meta::Str(s) = t else { continue };
        let control = types.get(i) == Some(&3.0) || (s.starts_with('[') && s.ends_with(']'));
        let word = match s.strip_prefix('\u{2581}') {
            Some(w) => w.to_string(),
            None if control => s.clone(),
            None => format!("##{s}"),
        };
        vocab.entry(word).or_insert(i as u32);
    }
    Ok(vocab)
}

impl Model {
    /// Load a plug-in's embedding_model.gguf.
    pub fn load(path: &Path) -> Result<Model, String> {
        let (meta, mut t) = read_gguf(path)?;
        let num = |k: &str| match meta.get(k) {
            Some(Meta::Num(n)) => Some(*n as usize),
            _ => None,
        };
        if num("bert.embedding_length") != Some(HIDDEN)
            || num("bert.block_count") != Some(LAYERS)
            || num("bert.attention.head_count") != Some(HEADS)
            || num("bert.feed_forward_length") != Some(4 * HIDDEN)
        {
            return Err(format!("{} is not the expected 6-layer, 384-wide BERT model", path.display()));
        }
        if !matches!(meta.get("bert.pooling_type"), None | Some(Meta::Num(1.0))) {
            return Err("model does not use mean pooling".into());
        }
        let mut get = |name: &str| t.remove(name).ok_or_else(|| format!("model has no {name}"));
        let word = get("token_embd.weight")?;
        let pos = get("position_embd.weight")?;
        let token_type = get("token_types.weight")?;
        let emb_norm = Norm { g: get("token_embd_norm.weight")?, b: get("token_embd_norm.bias")? };
        let mut layers = Vec::new();
        for l in 0..LAYERS {
            let mut linear = |name: &str, inp: usize, out: usize| -> Result<Linear, String> {
                let (w, b) = (get(&format!("blk.{l}.{name}.weight"))?, get(&format!("blk.{l}.{name}.bias"))?);
                if w.len() != inp * out || b.len() != out {
                    return Err(format!("model tensor blk.{l}.{name} has the wrong size"));
                }
                Ok(Linear { w, b, inp, out })
            };
            let q = linear("attn_q", HIDDEN, HIDDEN)?;
            let k = linear("attn_k", HIDDEN, HIDDEN)?;
            let v = linear("attn_v", HIDDEN, HIDDEN)?;
            let attn_out = linear("attn_output", HIDDEN, HIDDEN)?;
            let inter = linear("ffn_up", HIDDEN, 4 * HIDDEN)?;
            let out = linear("ffn_down", 4 * HIDDEN, HIDDEN)?;
            let attn_norm = Norm {
                g: get(&format!("blk.{l}.attn_output_norm.weight"))?,
                b: get(&format!("blk.{l}.attn_output_norm.bias"))?,
            };
            let out_norm = Norm {
                g: get(&format!("blk.{l}.layer_output_norm.weight"))?,
                b: get(&format!("blk.{l}.layer_output_norm.bias"))?,
            };
            layers.push(Layer { q, k, v, attn_out, attn_norm, inter, out, out_norm });
        }
        let vocab = vocab_from(&meta)?;
        for special in ["[CLS]", "[SEP]", "[UNK]"] {
            if !vocab.contains_key(special) {
                return Err(format!("model vocabulary has no {special}"));
            }
        }
        if word.len() < vocab.len() * HIDDEN || pos.len() < MAX_TOKENS * HIDDEN {
            return Err("model embeddings have the wrong size".into());
        }
        Ok(Model { vocab, word, pos, token_type, emb_norm, layers })
    }

    fn id(&self, tok: &str) -> u32 {
        self.vocab.get(tok).copied().unwrap_or_else(|| self.vocab["[UNK]"])
    }

    /// BERT uncased tokenisation: clean, lowercase, strip accents, split on whitespace and
    /// punctuation, then WordPiece (greedy longest match, "##" continuations).
    pub fn tokenize(&self, text: &str) -> Vec<u32> {
        let lowered: String = text
            .chars()
            .filter(|c| !(*c == '\0' || *c == '\u{fffd}' || (c.is_control() && !c.is_whitespace())))
            .collect::<String>()
            .to_lowercase()
            .nfd()
            .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
            .collect();
        let mut words: Vec<String> = Vec::new();
        for chunk in lowered.split_whitespace() {
            let mut cur = String::new();
            for c in chunk.chars() {
                if is_punct(c) || is_cjk(c) {
                    if !cur.is_empty() {
                        words.push(std::mem::take(&mut cur));
                    }
                    words.push(c.to_string());
                } else {
                    cur.push(c);
                }
            }
            if !cur.is_empty() {
                words.push(cur);
            }
        }
        let mut ids = vec![self.id("[CLS]")];
        for w in words {
            if w.chars().count() > 100 {
                ids.push(self.id("[UNK]"));
                continue;
            }
            let chars: Vec<char> = w.chars().collect();
            let mut start = 0;
            let mut pieces = Vec::new();
            let mut bad = false;
            while start < chars.len() {
                let mut end = chars.len();
                let mut found = None;
                while start < end {
                    let mut s: String = chars[start..end].iter().collect();
                    if start > 0 {
                        s = format!("##{s}");
                    }
                    if let Some(&id) = self.vocab.get(&s) {
                        found = Some(id);
                        break;
                    }
                    end -= 1;
                }
                match found {
                    Some(id) => {
                        pieces.push(id);
                        start = end;
                    }
                    None => {
                        bad = true;
                        break;
                    }
                }
            }
            if bad {
                ids.push(self.id("[UNK]"));
            } else {
                ids.extend(pieces);
            }
        }
        ids.truncate(MAX_TOKENS - 1);
        ids.push(self.id("[SEP]"));
        ids
    }

    /// The normalised 384-number embedding of a text.
    pub fn embed(&self, text: &str) -> Vec<f32> {
        let ids = self.tokenize(text);
        let n = ids.len();
        let mut x = vec![0f32; n * HIDDEN];
        for (i, &id) in ids.iter().enumerate() {
            let row = &mut x[i * HIDDEN..(i + 1) * HIDDEN];
            let w = &self.word[id as usize * HIDDEN..(id as usize + 1) * HIDDEN];
            let p = &self.pos[i * HIDDEN..(i + 1) * HIDDEN];
            let t = &self.token_type[..HIDDEN];
            for j in 0..HIDDEN {
                row[j] = w[j] + p[j] + t[j];
            }
        }
        self.emb_norm.apply(&mut x);
        let dh = HIDDEN / HEADS;
        let scale = 1.0 / (dh as f32).sqrt();
        for l in &self.layers {
            let (q, k, v) = (l.q.forward(&x, n), l.k.forward(&x, n), l.v.forward(&x, n));
            let mut ctx = vec![0f32; n * HIDDEN];
            let mut scores = vec![0f32; n];
            for h in 0..HEADS {
                for i in 0..n {
                    let qi = &q[i * HIDDEN + h * dh..i * HIDDEN + (h + 1) * dh];
                    let mut max = f32::MIN;
                    for j in 0..n {
                        let kj = &k[j * HIDDEN + h * dh..j * HIDDEN + (h + 1) * dh];
                        let s = dot(qi, kj) * scale;
                        scores[j] = s;
                        max = max.max(s);
                    }
                    let mut sum = 0.0;
                    for s in scores.iter_mut() {
                        *s = (*s - max).exp();
                        sum += *s;
                    }
                    let out = &mut ctx[i * HIDDEN + h * dh..i * HIDDEN + (h + 1) * dh];
                    for j in 0..n {
                        let wgt = scores[j] / sum;
                        let vj = &v[j * HIDDEN + h * dh..j * HIDDEN + (h + 1) * dh];
                        for d in 0..dh {
                            out[d] += wgt * vj[d];
                        }
                    }
                }
            }
            let a = l.attn_out.forward(&ctx, n);
            for (xi, ai) in x.iter_mut().zip(&a) {
                *xi += ai;
            }
            l.attn_norm.apply(&mut x);
            let mut h = l.inter.forward(&x, n);
            for v in h.iter_mut() {
                *v = gelu(*v);
            }
            let o = l.out.forward(&h, n);
            for (xi, oi) in x.iter_mut().zip(&o) {
                *xi += oi;
            }
            l.out_norm.apply(&mut x);
        }
        // Mean pooling over all tokens, then L2 normalisation.
        let mut e = vec![0f32; HIDDEN];
        for row in x.chunks(HIDDEN) {
            for (a, b) in e.iter_mut().zip(row) {
                *a += b;
            }
        }
        let norm = e.iter().map(|v| (v / n as f32).powi(2)).sum::<f32>().sqrt().max(1e-12);
        e.iter().map(|v| v / n as f32 / norm).collect()
    }
}

fn is_punct(c: char) -> bool {
    let u = c as u32;
    (33..=47).contains(&u) || (58..=64).contains(&u) || (91..=96).contains(&u) || (123..=126).contains(&u)
        || (!c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace())
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x20000..=0x2A6DF | 0xF900..=0xFAFF)
}

/// Exact GELU, as BERT's "gelu" activation: x * 0.5 * (1 + erf(x / sqrt 2)).
fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x as f64 / std::f64::consts::SQRT_2) as f32)
}

/// erf from Numerical Recipes' erfc approximation (fractional error below 1.2e-7).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.5 * x.abs());
    let y = 1.0
        - t * (-x * x - 1.26551223
            + t * (1.00002368
                + t * (0.37409196
                    + t * (0.09678418
                        + t * (-0.18628806
                            + t * (0.27886807
                                + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277)))))))))
            .exp();
    if x >= 0.0 { y } else { -y }
}
