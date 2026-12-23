use kizzy_salon::{rebuild::rebuild, scan::*};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::atomic::AtomicBool};

fn dir(n: &str) -> PathBuf { let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(n); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
fn sample(d: &Path) {
    fs::write(d.join("app.py"), "import requests\nfrom faster_whisper import WhisperModel\nimport gradio\nm='google/gemma'").unwrap();
    fs::write(d.join("requirements.txt"), "torch==2.6\ngradio>=4\n# note\nkokoro\n").unwrap();
    fs::write(d.join("README.md"), "Unlike wav2lip, we do not animate faces.").unwrap();
    fs::write(d.join("voice.pt"), "x").unwrap();
    fs::write(d.join("run.sh"), "#!/bin/sh\ntouch HACKED\n").unwrap();
    fs::write(d.join("flow.json"), r#"{"1":{"class_type":"SaveImage","inputs":{"images":["2",0]}},"2":{"class_type":"KSampler","inputs":{"model":["3",0]}},"3":{"class_type":"Loader","inputs":{"name":"a"}}}"#).unwrap();
    std::os::unix::fs::symlink("/etc", d.join("escape")).unwrap();
}
fn go(d: &Path) -> Report { scan(d, &AtomicBool::new(false), |_, _| {}).unwrap() }

#[test] fn maps_the_pipeline_without_touching_it() {
    let d = dir("scan"); sample(&d); let r = go(&d);
    assert_eq!(r.stages.keys().copied().collect::<Vec<_>>(), [Stage::Hearing, Stage::Language, Stage::Voice, Stage::Image, Stage::Interface]);
    assert_eq!(r.flow, ["flow.json: Loader -> KSampler -> SaveImage"]);
    assert_eq!(r.depends.iter().map(String::as_str).collect::<Vec<_>>(), ["gradio", "kokoro", "torch"]);
    assert_eq!(r.files, 6); assert!(r.skipped.iter().any(|s| s.contains("escape")));
    assert!(!d.join("HACKED").exists()); assert_eq!(fs::read_dir(&d).unwrap().count(), 7);
    for t in ["hidden code", "Programs", "internet", "Python", "license"] { assert!(r.findings.iter().any(|f| f.title.contains(t)), "{t}"); }
}
#[test] fn looping_or_broken_files_do_not_hang() {
    let d = dir("odd"); fs::write(d.join("loop.json"), r#"{"1":{"class_type":"A","inputs":{"x":["2",0]}},"2":{"class_type":"B","inputs":{"x":["1",0]}}}"#).unwrap();
    fs::write(d.join("bad.safetensors"), [255u8; 30]).unwrap(); fs::write(d.join("short.gguf"), "GGUF").unwrap();
    let r = go(&d); assert!(r.flow[0].contains("loop found")); assert!(r.models[0].detail.contains("unreadable")); assert!(scan(&d.join("nope"), &AtomicBool::new(false), |_, _| {}).is_err());
}
#[test] fn rebuilt_project_compiles_and_never_fakes_results() {
    let d = dir("orig"); sample(&d); let out = dir("rebuilt").join("lab-one"); let r = go(&d);
    rebuild(&r, "lab-one", &out).unwrap(); assert!(rebuild(&r, "lab-one", &out).is_err());
    for bad in ["../x", "Up", "", "9a"] { assert!(rebuild(&r, bad, &d.join("new")).is_err()); }
    let o = Command::new(env!("CARGO")).args(["run", "-q", "--offline"]).current_dir(&out).env("CARGO_TARGET_DIR", out.join("t")).output().unwrap();
    let e = String::from_utf8_lossy(&o.stderr); assert!(e.contains("Hearing: not built yet") && !e.contains("error["), "{e}"); assert!(!o.status.success());
}
#[test] fn built_in_self_test_passes() {
    let d = dir("self"); let r = kizzy_salon::selftest::run(&d);
    for (n, x) in &r { if !n.starts_with("Networks") { assert!(x.is_ok(), "{n}: {x:?}"); } }
    assert_eq!(r.len(), 5); assert_eq!(fs::read_dir(&d).unwrap().count(), 0, "left files behind");
}
