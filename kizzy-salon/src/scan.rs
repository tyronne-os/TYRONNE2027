//! Reads a folder and maps the AI pipeline inside it. Read-only: nothing in the
//! folder is ever run, loaded as code, followed through a link, or changed.
use serde::Serialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Read, path::Path, sync::atomic::{AtomicBool, Ordering}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Stage { Hearing, Language, Memory, Voice, Image, Face, Video, Interface }
use Stage::*;
impl Stage {
    pub const ALL: [Stage; 8] = [Hearing, Language, Memory, Voice, Image, Face, Video, Interface];
    /// Words that point to a stage, and the Rust route to rebuild it.
    pub fn info(self) -> (&'static [&'static str], &'static str) {
        match self {
            Hearing => (&["whisper", "speech_to_text", "speech-to-text", "silero", "faster_whisper"], "whisper.cpp through whisper-rs"),
            Language => (&["causallm", "llama", "gemma", "qwen", "mistral", "smollm", "vllm"], "llama.cpp through llama-cpp-2, or Candle"),
            Memory => (&["chromadb", "faiss", "qdrant", "sentence_transformers", "sentence-transformers", "vector_store"], "SQLite with a small embedding model"),
            Voice => (&["text_to_speech", "text-to-speech", "kokoro", "pocket_tts", "pocket-tts", "chatterbox", "xtts", "vocoder"], "Pocket TTS on Candle"),
            Image => (&["diffusers", "stable-diffusion", "stable_diffusion", "ksampler", "unet2d", "flux", "z_image", "controlnet"], "stable-diffusion.cpp called from Rust"),
            Face => (&["wav2lip", "musetalk", "liveportrait", "live_portrait", "sadtalker", "talkinghead", "lip_sync", "lipsync", "facefusion"], "ONNX face model through ort"),
            Video => (&["animatediff", "ltx-video", "ltx_video", "ltxv", "wan2", "hunyuanvideo", "vhs_videocombine"], "stable-diffusion.cpp video models, run overnight"),
            Interface => (&["gradio", "streamlit", "electron", "fastapi", "next.js", "eframe"], "egui, as in Kizzy Salon"),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Model { pub path: String, pub format: String, pub bytes: u64, pub params: Option<u64>, pub detail: String }
#[derive(Clone, Debug, Serialize)]
pub struct Finding { pub level: Level, pub title: String, pub fix: String, pub evidence: Vec<String> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Level { Danger, Important, Idea }

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub root: String, pub files: usize, pub bytes: u64, pub kinds: BTreeMap<String, usize>,
    pub models: Vec<Model>, pub stages: BTreeMap<Stage, Vec<String>>, pub depends: BTreeSet<String>,
    pub flow: Vec<String>, pub findings: Vec<Finding>, pub skipped: Vec<String>,
}

const MAX_FILES: usize = 100_000;
const MAX_TEXT: u64 = 1 << 20;

fn kind(ext: &str, head: &[u8]) -> &'static str {
    if head.starts_with(b"GGUF") { return "model"; }
    if head.starts_with(b"\x7fELF") || head.starts_with(b"MZ") { return "program"; }
    match ext {
        "safetensors" | "gguf" | "onnx" | "pt" | "pth" | "ckpt" | "bin" | "pkl" | "pickle" => "model",
        "py" | "ipynb" => "python", "rs" => "rust", "js" | "ts" | "tsx" | "jsx" | "mjs" => "javascript",
        "c" | "cc" | "cpp" | "h" | "hpp" | "cu" => "c/c++", "sh" | "bat" | "ps1" => "script",
        "json" | "yaml" | "yml" | "toml" | "cfg" | "ini" => "settings", "md" | "txt" | "rst" => "text",
        "png" | "jpg" | "jpeg" | "webp" | "gif" => "image", "mp4" | "mov" | "mkv" | "webm" => "video",
        "wav" | "mp3" | "flac" | "ogg" => "audio", "zip" | "tar" | "gz" | "xz" | "7z" | "rar" => "archive", _ => "other",
    }
}

fn model(path: &Path, rel: &str, ext: &str, head: &[u8], bytes: u64) -> Model {
    let mut m = Model { path: rel.into(), format: ext.into(), bytes, params: None, detail: String::new() };
    if head.starts_with(b"GGUF") && head.len() >= 24 {
        m.format = "gguf".into();
        m.detail = format!("{} tensors", u64::from_le_bytes(head[8..16].try_into().unwrap()));
    } else if ext == "safetensors" {
        match crate::weights::index(path) {
            Ok(t) => {
                m.params = Some(t.values().map(|t| t.shape.iter().map(|&x| x as u64).fold(1, u64::saturating_mul)).fold(0, u64::saturating_add));
                let d: BTreeSet<_> = t.values().map(|t| t.dtype.as_str()).collect();
                m.detail = format!("{} tensors, {}", t.len(), d.into_iter().collect::<Vec<_>>().join("+"));
            }
            Err(e) => m.detail = format!("unreadable: {e}"),
        }
    }
    m
}

/// Follows the links in a ComfyUI workflow (API format) to list steps in order.
fn comfy(v: &serde_json::Value) -> Option<Vec<String>> {
    let nodes = v.as_object()?;
    if nodes.is_empty() || !nodes.values().all(|n| n["class_type"].is_string()) { return None; }
    let (mut done, mut out) = (BTreeSet::new(), Vec::new());
    while done.len() < nodes.len() {
        let before = done.len();
        for (id, n) in nodes {
            let ready = n["inputs"].as_object().map_or(true, |i| i.values().all(|x| match x.as_array().and_then(|a| a.first()).and_then(|a| a.as_str()) { Some(s) => done.contains(s) || !nodes.contains_key(s), None => true }));
            if !done.contains(id) && ready { done.insert(id.clone()); out.push(n["class_type"].as_str().unwrap().to_string()); }
        }
        if done.len() == before { out.push("(loop found; remaining order unknown)".into()); break; }
    }
    Some(out)
}

pub fn scan(root: &Path, stop: &AtomicBool, mut progress: impl FnMut(usize, &str)) -> Result<Report, String> {
    if !root.is_dir() { return Err("that folder does not exist".into()); }
    let mut r = Report { root: root.display().to_string(), ..Default::default() };
    let (mut todo, mut net, mut scripts, mut license) = (vec![root.to_path_buf()], vec![], vec![], false);
    while let Some(dir) = todo.pop() {
        let list = match fs::read_dir(&dir) { Ok(l) => l, Err(e) => { r.skipped.push(format!("{}: {e}", dir.display())); continue; } };
        let mut list: Vec<_> = list.flatten().collect();
        list.sort_by_key(|e| e.file_name());
        for e in list {
            if stop.load(Ordering::Relaxed) { r.skipped.push("Stopped early: this map is incomplete".into()); finish(&mut r, net, scripts, license); return Ok(r); }
            let (path, name) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
            let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() { r.skipped.push(format!("{rel}: link not followed")); continue; }
            if t.is_dir() {
                if ["node_modules", ".git", "__pycache__", "target", "venv", ".venv"].contains(&name.as_str()) { r.skipped.push(format!("{rel}: generated or downloaded files")); } else { todo.push(path); }
                continue;
            }
            if !t.is_file() { continue; }
            if r.files >= MAX_FILES { r.skipped.push(format!("Stopped at {MAX_FILES} files: this map is incomplete")); finish(&mut r, net, scripts, license); return Ok(r); }
            let bytes = e.metadata().map_or(0, |m| m.len());
            r.files += 1; r.bytes += bytes; progress(r.files, &rel);
            let mut head = Vec::new();
            if let Err(e) = fs::File::open(&path).and_then(|f| f.take(64).read_to_end(&mut head)) { r.skipped.push(format!("{rel}: {e}")); continue; }
            let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let k = kind(&ext, &head);
            *r.kinds.entry(k.into()).or_default() += 1;
            license |= name.starts_with("license") || name.starts_with("copying");
            let mut words = rel.to_lowercase();
            if k == "model" { r.models.push(model(&path, &rel, &ext, &head, bytes)); }
            if k == "script" || k == "program" { scripts.push(rel.clone()); }
            if ["python", "rust", "javascript", "settings", "text"].contains(&k) {
                if bytes > MAX_TEXT { r.skipped.push(format!("{rel}: text too large to read")); }
                else if let Ok(b) = fs::read(&path) {
                    let s = String::from_utf8_lossy(&b).to_lowercase();
                    if k != "text" && ["requests.", "import requests", "from requests", "urllib", "httpx", "api_key", "api.openai", "fetch(", "websocket", "from_pretrained("].iter().any(|w| s.contains(w)) { net.push(rel.clone()); }
                    if name.starts_with("requirements") && ext == "txt" { r.depends.extend(s.lines().map(|l| l.split(&['=', '<', '>', '~', '[', ';', '#', ' '][..]).next().unwrap_or("").trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('-'))); }
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
                        if name == "package.json" { for key in ["dependencies", "devDependencies"] { if let Some(o) = v[key].as_object() { r.depends.extend(o.keys().map(|k| format!("npm:{k}"))); } } }
                        if let Some(f) = comfy(&v) { r.flow.push(format!("{rel}: {}", f.join(" -> "))); }
                    }
                    // Prose mentions many tools it does not use, so only names count there.
                    if k != "text" || name.starts_with("requirements") { words.push_str(&s); }
                }
            }
            for st in Stage::ALL { if st.info().0.iter().any(|w| words.contains(w)) { r.stages.entry(st).or_default().push(rel.clone()); } }
        }
    }
    finish(&mut r, net, scripts, license);
    Ok(r)
}

fn finish(r: &mut Report, net: Vec<String>, scripts: Vec<String>, license: bool) {
    let mut add = |level, title: String, fix: &str, evidence: Vec<String>| if !evidence.is_empty() { r.findings.push(Finding { level, title, fix: fix.into(), evidence }) };
    let pick = |f: &dyn Fn(&Model) -> bool| r.models.iter().filter(|m| f(m)).map(|m| m.path.clone()).collect::<Vec<_>>();
    add(Level::Danger, "Model files that can run hidden code".into(), "Get a safetensors or GGUF version before using them.", pick(&|m| ["pt", "pth", "ckpt", "bin", "pkl", "pickle"].contains(&m.format.as_str())));
    add(Level::Danger, "Programs and scripts".into(), "Do not run them. Read them first, then rebuild what you need.", scripts);
    add(Level::Important, "Uses the internet or downloads models".into(), "Replace each one with a local file. It will not work offline.", net);
    add(Level::Important, "Needs Python or npm packages".into(), "Rebuild these parts in Rust.", r.depends.iter().cloned().collect());
    add(Level::Important, "Models larger than the P2000's 4 GB".into(), "Use a smaller quantized version, or run on the CPU.", pick(&|m| m.bytes > 3_800_000_000));
    add(Level::Idea, "Full-size 32-bit weights".into(), "Converting to 16-bit halves the size with almost no quality loss.", pick(&|m| m.detail.contains("F32")));
    if !license { r.findings.push(Finding { level: Level::Important, title: "No license file found".into(), fix: "Check the project's terms before reusing its code or models.".into(), evidence: vec![] }); }
    r.findings.sort_by_key(|f| f.level);
}

impl Report {
    pub fn markdown(&self) -> String {
        let mut s = format!("# Pipeline map\n\nFolder: {}\nFiles: {} ({:.2} GB)\n\n## Stages\n\n", self.root, self.files, self.bytes as f64 / 1e9);
        for (st, ev) in &self.stages { s += &format!("- **{st:?}**: seen in {} file(s), first in {}. Rust route: {}\n", ev.len(), ev[0], st.info().1); }
        s += "\n## Models\n\n";
        for m in &self.models { s += &format!("- {} ({}, {:.2} GB) {}\n", m.path, m.format, m.bytes as f64 / 1e9, m.detail); }
        for f in &self.flow { s += &format!("\n## Flow\n\n{f}\n"); }
        s += "\n## Improvements\n\n";
        for f in &self.findings { s += &format!("- **{:?}: {}** {} {}\n", f.level, f.title, f.fix, f.evidence.iter().take(20).cloned().collect::<Vec<_>>().join(", ")); }
        if !self.skipped.is_empty() { s += &format!("\n## Not read\n\n- {}\n", self.skipped.join("\n- ")); }
        s
    }
}
