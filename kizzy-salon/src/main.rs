use kizzy_salon::{math, weights};
use std::path::Path;

fn run(a: &[String]) -> Result<(), String> {
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inspect", file] => {
            for (n, t) in weights::index(Path::new(file))? {
                println!("{} {:5} {:?} {}", if weights::is_target(&n) { "*" } else { " " }, t.dtype, t.shape, n);
            }
        }
        // samples.json: {"keep": [[...]], "change": [[...]]}
        ["edit", src, samples, strength, dst] => {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(samples).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let set = |k: &str| serde_json::from_value::<Vec<Vec<f32>>>(v[k].clone()).map_err(|e| format!("{k}: {e}"));
            let d = math::direction(&set("keep")?, &set("change")?)?;
            let s = strength.parse().map_err(|_| "strength must be a number, such as 1.0")?;
            let done = weights::edit_copy(Path::new(src), Path::new(dst), &d, s, true)?;
            println!("Edited {} layers. Original unchanged. Saved to {dst}", done.len());
        }
        _ => return Err("usage: kizzy-salon inspect MODEL | edit MODEL SAMPLES.json STRENGTH NEW_MODEL".into()),
    }
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&a) { eprintln!("Error: {e}"); std::process::exit(1); }
}
