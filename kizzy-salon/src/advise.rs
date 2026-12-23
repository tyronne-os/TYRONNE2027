//! Turns results into concrete next steps that can be applied in one click.
use crate::tune::{Goal, Scores, Settings};

#[derive(Clone, Debug)]
pub struct Suggestion { pub title: String, pub why: String, pub settings: Settings, pub goal: Goal }

pub fn suggest(s: &Settings, r: &Scores, g: &Goal) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let mut add = |title: &str, why: String, settings: Settings, goal: Goal| out.push(Suggestion { title: title.into(), why, settings: settings.clamped(), goal });
    let pct = |x: f64| format!("{:.1}%", x * 100.0);
    if r.drift > g.max_drift {
        add("Ease off the strength", format!("Drift {:.2} is over your {:.2} limit.", r.drift, g.max_drift), Settings { strength: s.strength * 0.8, ..s.clone() }, g.clone());
    } else if r.refusals > 0.01 && r.drift < g.max_drift * 0.6 {
        add("Push harder", format!("Refusals are {} and there is drift to spare.", pct(r.refusals)), Settings { strength: s.strength * 1.2, ..s.clone() }, g.clone());
    }
    if r.refusals > 0.01 && r.drift > g.max_drift * 0.6 {
        add("Focus on fewer layers", "Same strength on a narrower band usually costs less drift.".into(), Settings { width: s.width * 0.75, ..s.clone() }, g.clone());
        add("Search longer", format!("{} trials may have missed a better mix.", g.trials), s.clone(), Goal { trials: (g.trials * 2).min(1000), ..g.clone() });
    }
    if !s.keep_norms {
        add("Protect layer sizes", "Keeping each row's original size helps preserve skills.".into(), Settings { keep_norms: true, ..s.clone() }, g.clone());
    }
    if r.refusals <= 0.01 && r.drift > 0.05 {
        add("Give back some brain", format!("Refusals are only {}. Try a tighter drift limit.", pct(r.refusals)), s.clone(), Goal { max_drift: r.drift * 0.8, ..g.clone() });
    }
    out
}
