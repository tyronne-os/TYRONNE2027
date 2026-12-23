//! Writes a new Rust project shaped like a scanned pipeline. It contains fresh
//! code only: no source is copied. Unbuilt stages return an error, never fake output.
use crate::scan::Report;
use std::{fs, path::Path};

pub fn rebuild(r: &Report, name: &str, dst: &Path) -> Result<Vec<String>, String> {
    if r.stages.is_empty() { return Err("no pipeline stages were found to rebuild".into()); }
    let ok = name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok || ["test", "core", "std", "alloc"].contains(&name) { return Err("use lowercase letters, numbers and dashes for the name".into()); }
    if dst.exists() { return Err(format!("{} already exists; choose a new name", dst.display())); }
    let (mut mods, mut list, mut files) = (String::new(), String::new(), vec![]);
    let mut put = |p: &str, s: String| -> Result<(), String> {
        let p2 = dst.join(p);
        fs::create_dir_all(p2.parent().unwrap()).and_then(|_| fs::write(&p2, s)).map_err(|e| e.to_string())?;
        files.push(p.to_string());
        Ok(())
    };
    for (st, ev) in &r.stages {
        let (ty, m) = (format!("{st:?}"), format!("{st:?}").to_lowercase());
        mods += &format!("pub mod {m};\n");
        list += &format!("        Box::new({m}::{ty}),\n");
        let seen: String = ev.iter().take(12).map(|e| format!("//! - {:?}\n", e)).collect();
        put(&format!("src/{m}.rs"), format!("//! {ty} stage. Suggested Rust route: {}.\n//!\n//! Found in the original pipeline at:\n{seen}use crate::{{Data, Stage}};\n\npub struct {ty};\n\nimpl Stage for {ty} {{\n    fn name(&self) -> &'static str {{ \"{ty}\" }}\n    fn run(&mut self, _input: Data) -> Result<Data, String> {{\n        Err(\"not built yet\".into())\n    }}\n}}\n", st.info().1))?;
    }
    put("Cargo.toml", format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n"))?;
    put("src/main.rs", format!("{mods}\n/// What stages hand to each other.\n#[derive(Clone, Debug)]\npub enum Data {{\n    Text(String),\n    Audio {{ rate: u32, samples: Vec<f32> }},\n    Image {{ width: u32, height: u32, rgb: Vec<u8> }},\n    Frames(Vec<Data>),\n}}\n\npub trait Stage {{\n    fn name(&self) -> &'static str;\n    fn run(&mut self, input: Data) -> Result<Data, String>;\n}}\n\n/// Stages found in the original. Check this order against the pipeline map.\npub fn stages() -> Vec<Box<dyn Stage>> {{\n    vec![\n{list}    ]\n}}\n\nfn main() {{\n    let mut data = Data::Text(\"hello\".into());\n    for mut s in stages() {{\n        match s.run(data) {{\n            Ok(d) => data = d,\n            Err(e) => {{ eprintln!(\"{{}}: {{e}}\", s.name()); std::process::exit(1); }}\n        }}\n    }}\n    println!(\"{{data:?}}\");\n}}\n"))?;
    put("PIPELINE.md", r.markdown())?;
    Ok(files)
}
