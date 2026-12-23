//! Exercises the real engines on small files it makes itself. Needs no network.
use crate::{math, rebuild::rebuild, scan::{scan, Stage}, session::{load_recipe, Session}, tune::*, weights};
use std::{fs, path::Path, sync::atomic::AtomicBool};

pub type Check = (&'static str, Result<String, String>);

pub fn run(work: &Path) -> Vec<Check> {
    let dir = work.join(format!("selftest-{}", std::process::id()));
    if dir.exists() { return vec![("Make a test folder", Err(format!("{} is in the way", dir.display())))]; }
    if let Err(e) = fs::create_dir_all(&dir) { return vec![("Make a test folder", Err(e.to_string()))]; }
    let out = vec![
        ("Edit a model file", edit(&dir)), ("Search within Brain Guard", tune()), ("Save and restore versions", versions(&dir)),
        ("Map a pipeline", map(&dir)), ("Networks on this computer", network()),
    ];
    let _ = fs::remove_dir_all(&dir);
    out
}
fn need(ok: bool, why: &str) -> Result<(), String> { if ok { Ok(()) } else { Err(why.into()) } }

fn edit(d: &Path) -> Result<String, String> {
    let w: Vec<f32> = (0..32).map(|i| (i * 7 % 13) as f32 - 6.0).collect();
    let h = r#"{"m.0.mlp.down_proj.weight":{"dtype":"F32","shape":[4,8],"data_offsets":[0,128]}}"#;
    let mut b = (h.len() as u64).to_le_bytes().to_vec(); b.extend(h.bytes()); b.extend(w.iter().flat_map(|x| x.to_le_bytes()));
    let (src, dst) = (d.join("a.safetensors"), d.join("b.safetensors"));
    fs::write(&src, &b).map_err(|e| e.to_string())?;
    let dir = math::normalize(&[1.0, 2.0, 3.0, 4.0])?;
    weights::edit_copy(&src, &dst, &dir, 1.0, false)?;
    let t = weights::index(&dst)?;
    let v = weights::read(&fs::File::open(&dst).map_err(|e| e.to_string())?, t.values().next().ok_or("empty file")?)?;
    let left = (0..8).map(|c| (0..4).map(|r| v[r * 8 + c] * dir[r]).sum::<f32>().abs()).fold(0.0, f32::max);
    need(left < 1e-4, "the edit did not take effect")?;
    need(fs::read(&src).map_err(|e| e.to_string())? == b, "the original file changed")?;
    Ok("edit applied, original untouched".into())
}
fn tune() -> Result<String, String> {
    let g = Goal::default();
    let t = search(&mut Practice { delay_ms: 0 }, &Settings::default(), &g, 7, &AtomicBool::new(false), |_, _| {})?;
    let b = best(&t, g.max_drift).ok_or("no result")?;
    need(b.scores.drift <= g.max_drift, "went past the drift limit")?;
    Ok(format!("{} trials, limit respected (practice model)", t.len()))
}
fn versions(d: &Path) -> Result<String, String> {
    let d = d.join("s"); let mut s = Session::open(&d)?;
    let id = s.add("test".into(), true, Settings::default(), Goal::default(), Scores { refusals: 0.0, drift: 0.0, skills: 1.0 }, "test".into())?;
    need(Session::open(&d)?.current == Some(id), "version was not saved")?;
    load_recipe(&s.export_recipe(id)?)?;
    Ok("saved, reopened and exported".into())
}
fn map(d: &Path) -> Result<String, String> {
    let p = d.join("pipe"); fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    fs::write(p.join("a.py"), "import faster_whisper").map_err(|e| e.to_string())?;
    let r = scan(&p, &AtomicBool::new(false), |_, _| {})?;
    need(r.stages.contains_key(&Stage::Hearing), "missed a known stage")?;
    let n = rebuild(&r, "self-check", &d.join("new"))?.len();
    Ok(format!("stage found, {n} project files written"))
}
fn network() -> Result<String, String> {
    let extra: Vec<String> = fs::read_dir("/sys/class/net").map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "lo").collect();
    need(extra.is_empty(), &format!("found {}. Expected on the HP, never on Tyronne OS.", extra.join(", ")))?;
    Ok("only the internal loopback exists".into())
}

/// Problem, cause and fix, readable with no internet.
pub const HELP: &[(&str, &str)] = &[
    ("The model file is not accepted", "Kizzy Salon edits safetensors only. If it says a tensor runs past the end, the copy is incomplete: copy the file again and compare its size with the original. GGUF files are for chatting, not editing."),
    ("\"weights cannot be edited\"", "The model is compressed. Use the full-size F16, BF16 or F32 version."),
    ("\"already exists\"", "Nothing is ever overwritten. Choose a new file or project name."),
    ("Refusals will not go down", "Use Apply and run on the top suggestion. Then try more trials, a center layer between 0.4 and 0.8, or a slightly higher Max drift."),
    ("The model became dull or confused", "It drifted too far. Go back to an earlier version, lower Max drift by a third and run again. Turn on Protect layer sizes."),
    ("\"nothing met your drift limit\"", "The limit is too tight for these settings. Lower Strength or raise Max drift a little, then run again."),
    ("The session file is damaged", "Kizzy Salon keeps the damaged copy, starts a new session and tells you in the live log. session.log still lists the settings of every trial."),
    ("Discover found no stages", "Pick the folder that holds the code or settings, not one with only model files. Unzip archives first; they are not opened."),
    ("A file was not read", "Open the Not read list. Links are skipped for safety, and text files over 1 MB are not searched."),
    ("A rebuilt stage says \"not built yet\"", "Rebuild writes the project's structure, not each stage's working code. Open that stage's file; it lists where the original did the job and the Rust route to use."),
    ("Not saved / no space left", "The drive is full or read-only. Free some space, or move old models to another drive."),
    ("The USB folder does not open", "Check the path, unplug the stick and plug it straight into the laptop, not through a hub."),
];
