//! Directional editing: find what separates two sets of activations, then
//! remove (or strengthen) that direction in a weight matrix.

/// Unit vector pointing from the mean of `keep` to the mean of `change`.
pub fn direction(keep: &[Vec<f32>], change: &[Vec<f32>]) -> Result<Vec<f32>, String> {
    let dim = keep.first().ok_or("no 'keep' samples")?.len();
    if change.is_empty() { return Err("no 'change' samples".into()); }
    if keep.iter().chain(change).any(|v| v.len() != dim) {
        return Err("samples have different sizes".into());
    }
    let mean = |set: &[Vec<f32>], i: usize| set.iter().map(|v| v[i] as f64).sum::<f64>() / set.len() as f64;
    let diff: Vec<f64> = (0..dim).map(|i| mean(change, i) - mean(keep, i)).collect();
    normalize(&diff)
}

pub fn normalize(v: &[f64]) -> Result<Vec<f32>, String> {
    let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if !n.is_finite() || n < 1e-12 { return Err("the two sets do not differ".into()); }
    Ok(v.iter().map(|x| (x / n) as f32).collect())
}

/// W <- W - strength * d (d^T W) for a row-major [rows, cols] matrix that
/// writes into the space of `d` (len = rows). 1.0 removes, negative amplifies.
/// With `keep_norms`, each row is scaled back to its original length.
pub fn edit(w: &mut [f32], rows: usize, cols: usize, d: &[f32], strength: f32, keep_norms: bool) -> Result<(), String> {
    if d.len() != rows || w.len() != rows * cols { return Err("shape mismatch".into()); }
    let mut proj = vec![0f64; cols];
    for (row, &di) in w.chunks_exact(cols).zip(d) {
        for (p, &x) in proj.iter_mut().zip(row) { *p += di as f64 * x as f64; }
    }
    let norm = |r: &[f32]| r.iter().map(|&x| (x as f64).powi(2)).sum::<f64>().sqrt();
    for (row, &di) in w.chunks_exact_mut(cols).zip(d) {
        let before = norm(row);
        for (x, &p) in row.iter_mut().zip(&proj) { *x -= (strength as f64 * di as f64 * p) as f32; }
        let after = norm(row);
        if keep_norms && after > 1e-12 {
            let s = (before / after) as f32;
            row.iter_mut().for_each(|x| *x *= s);
        }
    }
    Ok(())
}

/// How far the edited model's next-word odds moved from the original (0 = same).
pub fn kl_divergence(original: &[f32], edited: &[f32]) -> f64 {
    let log_softmax = |l: &[f32]| {
        let m = l.iter().cloned().fold(f32::MIN, f32::max) as f64;
        let z = l.iter().map(|&x| (x as f64 - m).exp()).sum::<f64>().ln() + m;
        l.iter().map(|&x| x as f64 - z).collect::<Vec<_>>()
    };
    let (p, q) = (log_softmax(original), log_softmax(edited));
    p.iter().zip(&q).map(|(a, b)| a.exp() * (a - b)).sum()
}
