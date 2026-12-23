//! Edits safetensors in a copy, one tensor at a time, so a model larger than
//! RAM still works and the original file is never modified.
use half::{bf16, f16};
use std::{collections::BTreeMap, fs::{File, OpenOptions}, io::Read, os::unix::fs::FileExt, path::Path};

#[derive(Debug, Clone)]
pub struct Tensor { pub dtype: String, pub shape: Vec<usize>, pub start: u64, pub len: usize }

pub fn index(path: &Path) -> Result<BTreeMap<String, Tensor>, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let mut n = [0u8; 8];
    f.read_exact(&mut n).map_err(|e| e.to_string())?;
    let n = u64::from_le_bytes(n);
    if n > 100_000_000 || n + 8 > size { return Err("not a valid safetensors file".into()); }
    let mut head = vec![0u8; n as usize];
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    let json: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&head).map_err(|e| e.to_string())?;
    let mut out = BTreeMap::new();
    for (name, t) in json.into_iter().filter(|(k, _)| k != "__metadata__") {
        let nums = |k: &str| -> Option<Vec<u64>> { t[k].as_array()?.iter().map(|x| x.as_u64()).collect() };
        let bad = || format!("bad entry for {name}");
        let shape: Vec<usize> = nums("shape").ok_or_else(bad)?.iter().map(|&x| x as usize).collect();
        let off = nums("data_offsets").filter(|o| o.len() == 2 && o[0] <= o[1]).ok_or_else(bad)?;
        let dtype = t["dtype"].as_str().ok_or_else(bad)?.to_string();
        if off[1].checked_add(8 + n).map_or(true, |end| end > size) { return Err(format!("{name} runs past the end of the file")); }
        let len = (off[1] - off[0]) as usize;
        if let Some(w) = width(&dtype) {
            let want = shape.iter().try_fold(w, |a, &b| a.checked_mul(b));
            if want != Some(len) { return Err(format!("{name} has the wrong size")); }
        }
        out.insert(name, Tensor { dtype, shape, start: 8 + n + off[0], len });
    }
    Ok(out)
}

fn width(dtype: &str) -> Option<usize> { match dtype { "F32" => Some(4), "F16" | "BF16" => Some(2), _ => None } }

pub fn read(f: &File, t: &Tensor) -> Result<Vec<f32>, String> {
    let mut b = vec![0u8; t.len];
    f.read_exact_at(&mut b, t.start).map_err(|e| e.to_string())?;
    Ok(match t.dtype.as_str() {
        "F32" => b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        "F16" => b.chunks_exact(2).map(|c| f16::from_le_bytes([c[0], c[1]]).to_f32()).collect(),
        "BF16" => b.chunks_exact(2).map(|c| bf16::from_le_bytes([c[0], c[1]]).to_f32()).collect(),
        d => return Err(format!("{d} weights cannot be edited; use the full-precision model")),
    })
}

fn write(f: &File, t: &Tensor, v: &[f32]) -> Result<(), String> {
    let b: Vec<u8> = match t.dtype.as_str() {
        "F32" => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        "F16" => v.iter().flat_map(|&x| f16::from_f32(x).to_le_bytes()).collect(),
        "BF16" => v.iter().flat_map(|&x| bf16::from_f32(x).to_le_bytes()).collect(),
        d => return Err(format!("cannot write {d}")),
    };
    f.write_all_at(&b, t.start).map_err(|e| e.to_string())
}

/// Matrices that write into the model's main stream of information.
pub fn is_target(name: &str) -> bool {
    name.ends_with("self_attn.o_proj.weight") || name.ends_with("mlp.down_proj.weight")
}

pub fn edit_copy(src: &Path, dst: &Path, d: &[f32], strength: f32, keep_norms: bool) -> Result<Vec<String>, String> {
    if dst.exists() { return Err(format!("{} already exists; choose a new name", dst.display())); }
    if !strength.is_finite() || d.iter().any(|x| !x.is_finite()) { return Err("strength and direction must be finite".into()); }
    let idx = index(src)?;
    let targets: Vec<_> = idx.iter().filter(|(n, t)| is_target(n) && t.shape.len() == 2 && t.shape[0] == d.len()).collect();
    if targets.is_empty() { return Err("no matching layers for this direction".into()); }
    let run = || -> Result<(), String> {
        std::fs::copy(src, dst).map_err(|e| e.to_string())?;
        let f = OpenOptions::new().read(true).write(true).open(dst).map_err(|e| e.to_string())?;
        for (_, t) in &targets {
            let mut w = read(&f, t)?;
            crate::math::edit(&mut w, t.shape[0], t.shape[1], d, strength, keep_norms)?;
            write(&f, t, &w)?;
        }
        f.sync_all().map_err(|e| e.to_string())
    };
    if let Err(e) = run() { let _ = std::fs::remove_file(dst); return Err(e); }
    Ok(targets.into_iter().map(|(n, _)| n.clone()).collect())
}
