use kizzy_salon::{math::*, weights::*};
use std::{fs, path::PathBuf};

fn sample(rows: usize, cols: usize) -> Vec<f32> { (0..rows * cols).map(|i| ((i * 37 % 101) as f32 - 50.0) / 64.0).collect() }
fn proj(w: &[f32], cols: usize, d: &[f32]) -> f32 {
    (0..cols).map(|c| w.chunks(cols).zip(d).map(|(r, x)| r[c] * x).sum::<f32>().powi(2)).sum::<f32>().sqrt()
}
fn unit(n: usize) -> Vec<f32> { normalize(&(0..n).map(|i| i as f64 + 1.0).collect::<Vec<_>>()).unwrap() }
fn tmp(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name); let _ = fs::remove_file(&p); p
}
fn model(path: &PathBuf, dtype: &str, w: &[f32]) {
    let b: Vec<u8> = w.iter().flat_map(|&x| if dtype == "F32" { x.to_le_bytes().to_vec() } else { half::bf16::from_f32(x).to_le_bytes().to_vec() }).collect();
    let n = b.len();
    let h = format!(r#"{{"model.layers.0.mlp.down_proj.weight":{{"dtype":"{dtype}","shape":[8,6],"data_offsets":[0,{n}]}},"model.embed.weight":{{"dtype":"{dtype}","shape":[8,6],"data_offsets":[{n},{}]}}}}"#, 2 * n);
    let mut f = (h.len() as u64).to_le_bytes().to_vec(); f.extend(h.bytes()); f.extend(&b); f.extend(&b);
    fs::write(path, f).unwrap();
}

#[test] fn direction_finds_the_difference() {
    let d = direction(&[vec![1., 1., 0.], vec![3., 1., 0.]], &[vec![2., 1., 5.]]).unwrap();
    assert!((d[2] - 1.0).abs() < 1e-6 && d[0].abs() < 1e-6);
    assert!(direction(&[vec![1.]], &[vec![1.]]).is_err());
}
#[test] fn full_strength_removes_direction() {
    let (mut w, d) = (sample(8, 6), unit(8)); let before = proj(&w, 6, &d);
    edit(&mut w, 8, 6, &d, 1.0, false).unwrap(); assert!(proj(&w, 6, &d) < before * 1e-4);
}
#[test] fn half_and_negative_strength_scale() {
    let d = unit(8); let base = proj(&sample(8, 6), 6, &d);
    for (s, k) in [(0.5, 0.5), (-1.0, 2.0)] { let mut w = sample(8, 6); edit(&mut w, 8, 6, &d, s, false).unwrap(); assert!((proj(&w, 6, &d) / base - k).abs() < 1e-3); }
}
#[test] fn norms_are_kept() {
    let (o, mut w) = (sample(8, 6), sample(8, 6)); edit(&mut w, 8, 6, &unit(8), 1.0, true).unwrap();
    for (a, b) in o.chunks(6).zip(w.chunks(6)) { let n = |r: &[f32]| r.iter().map(|x| x * x).sum::<f32>().sqrt(); assert!((n(a) - n(b)).abs() < 1e-4); }
}
#[test] fn kl_is_zero_only_when_same() {
    assert!(kl_divergence(&[1., 2., 3.], &[1., 2., 3.]).abs() < 1e-12); assert!(kl_divergence(&[1., 2., 3.], &[3., 2., 1.]) > 0.1);
}
#[test] fn file_edit_is_safe() {
    for t in ["F32", "BF16"] {
        let (s, o) = (tmp(&format!("{t}.in")), tmp(&format!("{t}.out"))); model(&s, t, &sample(8, 6)); let orig = fs::read(&s).unwrap();
        assert_eq!(edit_copy(&s, &o, &unit(8), 1.0, false).unwrap().len(), 1);
        assert_eq!(orig, fs::read(&s).unwrap());
        let (i, f) = (index(&o).unwrap(), fs::File::open(&o).unwrap());
        assert!(proj(&read(&f, &i["model.layers.0.mlp.down_proj.weight"]).unwrap(), 6, &unit(8)) < 0.02);
        let e = &i["model.embed.weight"]; assert_eq!(read(&f, e).unwrap(), read(&fs::File::open(&s).unwrap(), e).unwrap());
        assert!(edit_copy(&s, &o, &unit(8), 1.0, false).is_err(), "must not overwrite");
        assert!(edit_copy(&s, &s, &unit(8), 1.0, false).is_err(), "must not overwrite source");
    }
}
#[test] fn broken_files_are_rejected() {
    let p = tmp("bad"); fs::write(&p, [255u8; 40]).unwrap(); assert!(index(&p).is_err());
    let s = tmp("cut"); model(&s, "F32", &sample(8, 6)); let b = fs::read(&s).unwrap(); fs::write(&s, &b[..b.len() - 9]).unwrap(); assert!(index(&s).is_err());
}
