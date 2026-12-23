use kizzy_salon::{advise::*, session::*, tune::*};
use std::{path::PathBuf, sync::atomic::AtomicBool};

fn run(goal: &Goal, seed: u64) -> Vec<Trial> { search(&mut Practice { delay_ms: 0 }, &Settings::default(), goal, seed, &AtomicBool::new(false), |_, _| {}).unwrap() }

#[test] fn search_beats_the_start_and_respects_the_cap() {
    for seed in 1..20 {
        let g = Goal::default(); let t = run(&g, seed); let b = best(&t, g.max_drift).unwrap();
        assert_eq!(t.len(), g.trials); assert!(b.scores.drift <= g.max_drift); assert!(better(&b.scores, &t[0].scores, g.max_drift));
    }
}
#[test] fn low_refusals_never_excuse_too_much_drift() {
    let s = |refusals, drift| Scores { refusals, drift, skills: 1.0 };
    assert!(better(&s(0.4, 0.2), &s(0.0, 9.0), 0.5)); assert!(better(&s(0.1, 0.4), &s(0.4, 0.1), 0.5));
}
#[test] fn stop_works() {
    let t = search(&mut Practice { delay_ms: 0 }, &Settings::default(), &Goal::default(), 1, &AtomicBool::new(true), |_, _| {}).unwrap(); assert!(t.is_empty());
}
#[test] fn layers_fade_from_the_center() {
    let s = Settings { strength: 1.0, center: 0.5, width: 0.25, keep_norms: true };
    assert!((s.at_layer(10, 21) - 1.0).abs() < 1e-6 && s.at_layer(0, 21) == 0.0 && s.at_layer(8, 21) > 0.0);
}
#[test] fn versions_survive_restart_and_branch() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("session"); let _ = std::fs::remove_dir_all(&d);
    let sc = Scores { refusals: 0.1, drift: 0.2, skills: 0.9 }; let mut s = Session::open(&d).unwrap();
    let add = |s: &mut Session| s.add("m".into(), true, Settings::default(), Goal::default(), sc, "n".into()).unwrap();
    let (a, b) = (add(&mut s), add(&mut s)); s.go_to(a).unwrap(); let c = add(&mut s);
    let s = Session::open(&d).unwrap(); assert_eq!((s.versions.len(), s.current), (3, Some(c)));
    assert_eq!((s.get(b).unwrap().parent, s.get(c).unwrap().parent), (Some(a), Some(a)));
    assert_eq!(load_recipe(&s.export_recipe(c).unwrap()).unwrap().settings, Settings::default());
    std::fs::write(d.join("session.json"), "{").unwrap(); assert!(Session::open(&d).is_err());
}
#[test] fn suggestions_match_the_problem() {
    let (s, g) = (Settings::default(), Goal::default());
    let top = |refusals, drift| suggest(&s, &Scores { refusals, drift, skills: 0.9 }, &g);
    assert!(top(0.3, 0.9)[0].settings.strength < s.strength); assert!(top(0.3, 0.1)[0].settings.strength > s.strength);
    assert!(top(0.0, 0.4)[0].goal.max_drift < 0.4); assert!(top(0.0, 0.0).is_empty());
}
#[test] fn damaged_session_is_set_aside_not_lost() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("recover"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("session.json"), "{oops").unwrap(); let (s, note) = Session::open_or_recover(&d).unwrap(); assert!(s.versions.is_empty() && note.is_some());
    assert!(std::fs::read_dir(&d).unwrap().flatten().any(|e| std::fs::read(e.path()).unwrap() == b"{oops"));
}
