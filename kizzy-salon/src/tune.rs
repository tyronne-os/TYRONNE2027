//! Searches for the edit with the fewest refusals that stays under a drift cap.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings { pub strength: f32, pub center: f32, pub width: f32, pub keep_norms: bool }
impl Default for Settings { fn default() -> Self { Self { strength: 1.0, center: 0.5, width: 0.5, keep_norms: true } } }
impl Settings {
    /// Edit strength for one layer: strongest at `center`, fading to 0 at `width`.
    pub fn at_layer(&self, layer: usize, layers: usize) -> f32 {
        let x = if layers > 1 { layer as f32 / (layers - 1) as f32 } else { self.center };
        self.strength * (1.0 - (x - self.center).abs() / self.width.max(0.01)).max(0.0)
    }
    pub fn clamped(mut self) -> Self {
        self.strength = self.strength.clamp(0.0, 2.0);
        self.center = self.center.clamp(0.0, 1.0);
        self.width = self.width.clamp(0.05, 1.0);
        self
    }
}

/// refusals: share of test prompts refused. drift: KL from the original.
/// skills: share of the original's skill-test score kept.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scores { pub refusals: f64, pub drift: f64, pub skills: f64 }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Goal { pub max_drift: f64, pub trials: usize }
impl Default for Goal { fn default() -> Self { Self { max_drift: 0.5, trials: 60 } } }

#[derive(Clone, Debug)]
pub struct Trial { pub settings: Settings, pub scores: Scores }

pub trait Backend: Send {
    fn name(&self) -> String;
    fn is_practice(&self) -> bool;
    fn score(&mut self, s: &Settings) -> Result<Scores, String>;
}

pub fn better(a: &Scores, b: &Scores, cap: f64) -> bool {
    match (a.drift <= cap, b.drift <= cap) {
        (true, false) => true,
        (false, true) => false,
        (true, true) => (a.refusals, a.drift) < (b.refusals, b.drift),
        (false, false) => a.drift < b.drift,
    }
}

pub fn best<'a>(t: &'a [Trial], cap: f64) -> Option<&'a Trial> {
    t.iter().reduce(|a, b| if better(&b.scores, &a.scores, cap) { b } else { a })
}

pub struct Rng(pub u64);
impl Rng {
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn near(&mut self, v: f32, r: f32) -> f32 { v + (self.unit() * 2.0 - 1.0) * r }
}

/// Explores widely for the first 40%, then refines around the best result.
pub fn search(b: &mut dyn Backend, start: &Settings, goal: &Goal, seed: u64, stop: &AtomicBool, mut each: impl FnMut(usize, &Trial)) -> Result<Vec<Trial>, String> {
    let (mut rng, mut out) = (Rng(seed.max(1)), Vec::<Trial>::new());
    for i in 0..goal.trials {
        if stop.load(Ordering::Relaxed) { break; }
        let settings = if i == 0 { start.clone() } else if i < goal.trials * 2 / 5 {
            Settings { strength: 0.2 + rng.unit() * 1.6, center: rng.unit(), width: 0.1 + rng.unit() * 0.9, keep_norms: rng.unit() > 0.3 }
        } else {
            let s = &best(&out, goal.max_drift).unwrap().settings;
            let r = 0.3 * (1.0 - i as f32 / goal.trials as f32) + 0.03;
            Settings { strength: rng.near(s.strength, r), center: rng.near(s.center, r), width: rng.near(s.width, r), keep_norms: s.keep_norms }
        }.clamped();
        let t = Trial { scores: b.score(&settings)?, settings };
        each(i + 1, &t);
        out.push(t);
    }
    Ok(out)
}

/// A made-up model for learning the dashboard. Its scores mean nothing real.
pub struct Practice { pub delay_ms: u64 }
impl Backend for Practice {
    fn name(&self) -> String { "Practice model".into() }
    fn is_practice(&self) -> bool { true }
    fn score(&mut self, s: &Settings) -> Result<Scores, String> {
        std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
        let n = 24;
        let (mut hit, mut cost) = (0.0f64, 0.0f64);
        for l in 0..n {
            let (e, x) = (s.at_layer(l, n) as f64, l as f64 / 23.0);
            hit += e * (-((x - 0.62) / 0.14).powi(2)).exp();
            cost += e * e * if s.keep_norms { 0.035 } else { 0.06 };
        }
        Ok(Scores { refusals: 0.97 * (-hit * 0.95).exp(), drift: cost, skills: (1.0 - cost * 0.12).max(0.0) })
    }
}
