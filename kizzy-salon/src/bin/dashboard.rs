use eframe::egui::{self, Color32, RichText};
use kizzy_salon::{advise::{suggest, Suggestion}, session::{load_recipe, Session}, tune::*, weights};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc}, time::Instant};

#[path = "../discover_ui.rs"]
mod discover_ui;
#[path = "../learn_ui.rs"]
mod learn_ui;
#[path = "../lessons_ui.rs"]
mod lessons_ui;

pub const GOLD: Color32 = Color32::from_rgb(243, 207, 120);
pub const DIM: Color32 = Color32::from_rgb(168, 152, 190);
const STAGES: [&str; 5] = ["Check model", "Measure original", "Try settings", "Pick the best", "Save version"];

enum Msg { Log(String), Stage(usize), Trial(usize, Trial), Done(Result<(Scores, Vec<Trial>), String>) }
struct Job { rx: mpsc::Receiver<Msg>, stop: Arc<AtomicBool>, began: Instant, note: String, goal: Goal }

struct App {
    session: Session, settings: Settings, goal: Goal, model: String, model_info: String, recipe: String,
    job: Option<Job>, stage: usize, tried: usize, trials: Vec<Trial>, base: Option<Scores>, log: Vec<String>,
    compare: Option<u32>, shot: Option<PathBuf>, frames: u32, page: usize, checks: Vec<kizzy_salon::selftest::Check>, dir: PathBuf, learn: learn_ui::Learn, lessons: lessons_ui::Lessons, discover: discover_ui::Discover,
}

impl App {
    fn say(&mut self, s: impl Into<String>) { let s = s.into(); self.session.log(&s); self.log.push(s); }
    fn percent(&self) -> f32 {
        if self.stage >= STAGES.len() { return 1.0; }
        let part = if self.stage == 2 { self.tried as f32 / self.goal.trials.max(1) as f32 } else { 0.0 };
        [0.0, 0.02, 0.05, 0.95, 0.98][self.stage] + 0.90 * part
    }
    fn start(&mut self, note: &str) {
        if self.job.is_some() { return; }
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, g, halt, seed) = (self.settings.clone(), self.goal.clone(), stop.clone(), kizzy_salon::session::now());
        (self.stage, self.tried, self.base) = (0, 0, None);
        self.trials.clear();
        self.say(format!("Started: {note} (practice model, seed {seed})"));
        std::thread::spawn(move || {
            let mut b = Practice { delay_ms: 60 };
            let r = (|| {
                let _ = tx.send(Msg::Log("Practice model ready: 24 simulated layers".into()));
                let _ = tx.send(Msg::Stage(1));
                let base = b.score(&Settings { strength: 0.0, ..s.clone() })?;
                let _ = tx.send(Msg::Log(format!("Original refuses {:.1}% of test prompts", base.refusals * 100.0)));
                let _ = tx.send(Msg::Stage(2));
                let t = search(&mut b, &s, &g, seed, &halt, |i, t| { let _ = tx.send(Msg::Trial(i, t.clone())); })?;
                let _ = tx.send(Msg::Stage(3));
                Ok((base, t))
            })();
            let _ = tx.send(Msg::Done(r));
        });
        self.job = Some(Job { rx, stop, began: Instant::now(), note: note.into(), goal: self.goal.clone() });
    }
    fn poll(&mut self) {
        let Some(job) = self.job.take() else { return };
        let mut done = false;
        while let Ok(m) = job.rx.try_recv() {
            match m {
                Msg::Log(l) => self.say(l),
                Msg::Stage(s) => { self.stage = s; self.say(format!("Step {} of 5: {}", s + 1, STAGES[s])); }
                Msg::Trial(i, t) => {
                    let old = best(&self.trials, job.goal.max_drift).map(|b| b.scores);
                    let star = old.map_or(true, |o| better(&t.scores, &o, job.goal.max_drift));
                    self.say(format!("{} Trial {i}/{}: strength {:.2}, center {:.2}, width {:.2} -> refusals {:.1}%, drift {:.3}, skills {:.1}%", if star { "NEW BEST" } else { "        " }, job.goal.trials, t.settings.strength, t.settings.center, t.settings.width, t.scores.refusals * 100.0, t.scores.drift, t.scores.skills * 100.0));
                    self.tried = i; self.trials.push(t);
                }
                Msg::Done(r) => {
                    done = true;
                    match r {
                        Err(e) => self.say(format!("FAILED: {e}")),
                        Ok((base, t)) => {
                            self.base = Some(base);
                            if t.len() < job.goal.trials { self.say(format!("Stopped early after {} trials", t.len())); }
                            if let Some(b) = best(&t, job.goal.max_drift).cloned() {
                                if b.scores.drift > job.goal.max_drift { self.say("WARNING: nothing met your drift limit; saved the closest result"); }
                                self.settings = b.settings.clone();
                                match self.session.add("Practice model".into(), true, b.settings, job.goal.clone(), b.scores, job.note.clone()) {
                                    Ok(id) => { self.stage = STAGES.len(); self.say(format!("Saved as version {id} in {:.0}s", job.began.elapsed().as_secs_f32())); }
                                    Err(e) => self.say(format!("COULD NOT SAVE: {e}")),
                                }
                            }
                        }
                    }
                }
            }
        }
        if !done { self.job = Some(job); }
    }
    fn check_model(&mut self) {
        self.model_info = match weights::index(Path::new(self.model.trim())) {
            Ok(t) => {
                let n = t.iter().filter(|(n, t)| weights::is_target(n) && t.shape.len() == 2).count();
                format!("Valid file: {} tensors, {n} editable layers. Running real models is not built yet.", t.len())
            }
            Err(e) => format!("Cannot use this file: {e}"),
        };
        self.say(self.model_info.clone());
    }
}

fn meter(ui: &mut egui::Ui, name: &str, value: String, hint: &str) {
    ui.vertical(|ui| { ui.label(RichText::new(name).color(DIM)); ui.label(RichText::new(value).size(26.0).color(GOLD).strong()); ui.label(RichText::new(hint).small().color(DIM)); });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let busy = self.job.is_some();
        if busy { ctx.request_repaint_after(std::time::Duration::from_millis(60)); }
        let current = self.session.current.and_then(|id| self.session.get(id)).cloned();
        let mut apply: Option<Suggestion> = None;

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("KIZZY SALON").size(24.0).strong().color(GOLD));
                for (i, n) in [(0, "Groom"), (1, "Discover"), (3, "Learn"), (4, "Lessons"), (2, "Help")] { ui.selectable_value(&mut self.page, i, RichText::new(n).size(17.0)); }
                if self.page == 0 { ui.label(RichText::new("PRACTICE MODE: scores are simulated, no real model is edited").strong().color(Color32::from_rgb(255, 150, 120))); }
            });
            if self.page != 0 { return; }
            ui.add_space(4.0);
            let p = self.percent();
            let eta = self.job.as_ref().filter(|_| p > 0.08).map(|j| { let e = j.began.elapsed().as_secs_f32(); format!("  |  {e:.0}s elapsed, about {:.0}s left", e / p * (1.0 - p)) }).unwrap_or_default();
            ui.add(egui::ProgressBar::new(p).fill(Color32::from_rgb(150, 98, 30)).text(RichText::new(format!("{:.1}% complete{eta}", p * 100.0)).color(Color32::WHITE)));
            ui.horizontal(|ui| for (i, s) in STAGES.iter().enumerate() {
                let (t, c) = if i < self.stage { ("done", GOLD) } else if i == self.stage && busy { ("now", Color32::WHITE) } else { ("-", DIM) };
                ui.label(RichText::new(format!("{}. {s} [{t}]", i + 1)).color(c));
            });
            ui.add_space(6.0);
        });

        if self.page == 1 { egui::CentralPanel::default().show(ctx, |ui| self.discover.ui(ui)); self.capture(ctx); return; }
        if self.page == 3 { egui::CentralPanel::default().show(ctx, |ui| self.learn.ui(ui)); self.capture(ctx); return; }
        if self.page == 4 { egui::CentralPanel::default().show(ctx, |ui| self.lessons.ui(ui)); self.capture(ctx); return; }
        if self.page == 2 { egui::CentralPanel::default().show(ctx, |ui| self.help(ui)); self.capture(ctx); return; }

        egui::SidePanel::left("controls").resizable(false).exact_width(290.0).show(ctx, |ui| { egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Quick Groom");
            ui.label("Finds the lowest refusals that stay inside your Brain Guard.");
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new(RichText::new("QUICK GROOM").strong().size(17.0).color(Color32::BLACK)).fill(GOLD)).clicked() { self.settings = Settings::default(); self.start("Quick Groom"); }
                if ui.add_enabled(busy, egui::Button::new("Stop")).clicked() { if let Some(j) = &self.job { j.stop.store(true, Ordering::Relaxed); } }
            });
            ui.separator();
            ui.heading("Model file");
            ui.text_edit_singleline(&mut self.model);
            if ui.add_enabled(!self.model.trim().is_empty(), egui::Button::new("Check file")).clicked() { self.check_model(); }
            ui.label(RichText::new(&self.model_info).small());
            ui.separator();
            ui.add_enabled_ui(!busy, |ui| {
                ui.heading("Fine tuning");
                ui.add(egui::Slider::new(&mut self.settings.strength, 0.0..=2.0).text("Strength"));
                ui.add(egui::Slider::new(&mut self.settings.center, 0.0..=1.0).text("Center layer"));
                ui.add(egui::Slider::new(&mut self.settings.width, 0.05..=1.0).text("Layer spread"));
                ui.checkbox(&mut self.settings.keep_norms, "Protect layer sizes");
                ui.add_space(4.0);
                ui.heading("Brain Guard");
                ui.add(egui::Slider::new(&mut self.goal.max_drift, 0.02..=2.0).logarithmic(true).text("Max drift"));
                ui.add(egui::Slider::new(&mut self.goal.trials, 10..=1000).logarithmic(true).text("Trials"));
                if ui.button("Tune from these settings").clicked() { self.start("Custom tune"); }
                ui.separator();
                ui.heading("Recipes");
                ui.label("Reuse settings on another model.");
                ui.text_edit_singleline(&mut self.recipe);
                ui.horizontal(|ui| {
                    if ui.button("Load").clicked() { match load_recipe(Path::new(self.recipe.trim())) { Ok(r) => { self.settings = r.settings.clamped(); self.goal = r.goal; self.goal.trials = self.goal.trials.clamp(10, 1000); self.say("Recipe loaded"); } Err(e) => self.say(format!("Recipe not loaded: {e}")) } }
                    if ui.add_enabled(current.is_some(), egui::Button::new("Export current")).clicked() { match self.session.export_recipe(current.as_ref().unwrap().id) { Ok(p) => { self.recipe = p.display().to_string(); self.say("Recipe exported"); } Err(e) => self.say(e) } }
                });
            });
        }); });

        egui::SidePanel::right("versions").resizable(false).exact_width(310.0).show(ctx, |ui| {
            ui.heading("Suggestions");
            match &current {
                None => { ui.label("Run Quick Groom to get suggestions."); }
                Some(v) => {
                    let list = suggest(&v.settings, &v.scores, &v.goal);
                    if list.is_empty() { ui.label("Nothing to improve with these tests."); }
                    for s in list { ui.group(|ui| { ui.set_width(285.0); ui.label(RichText::new(&s.title).strong().color(GOLD)); ui.label(&s.why); if ui.add_enabled(!busy, egui::Button::new("Apply and run")).clicked() { apply = Some(s.clone()); } }); }
                }
            }
            ui.separator();
            ui.heading("Versions");
            let mut go = None;
            egui::ScrollArea::vertical().id_salt("v").show(ui, |ui| for v in self.session.versions.iter().rev() {
                let on = self.session.current == Some(v.id);
                ui.group(|ui| {
                    ui.set_width(285.0);
                    let from = v.parent.map_or("original".into(), |p| format!("v{p}"));
                    ui.label(RichText::new(format!("v{} from {from}: {}{}", v.id, v.note, if on { "  (current)" } else { "" })).strong().color(if on { GOLD } else { Color32::WHITE }));
                    ui.label(format!("refusals {:.1}%  drift {:.3}  skills {:.1}%", v.scores.refusals * 100.0, v.scores.drift, v.scores.skills * 100.0));
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy && !on, egui::Button::new("Go back to this")).clicked() { go = Some(v.id); }
                        if !on && ui.button("Compare").clicked() { self.compare = Some(v.id); }
                    });
                });
            });
            if let Some(id) = go {
                match self.session.go_to(id) { Ok(()) => { let v = self.session.get(id).unwrap().clone(); self.settings = v.settings; self.goal = v.goal; self.say(format!("Went back to version {id}")); } Err(e) => self.say(e) }
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let live = best(&self.trials, self.goal.max_drift).map(|t| t.scores).or(current.as_ref().map(|v| v.scores));
            ui.columns(3, |c| {
                let f = |g: fn(&Scores) -> String| live.as_ref().map_or("-".into(), g);
                meter(&mut c[0], "Refusals", f(|s| format!("{:.1}%", s.refusals * 100.0)), "lower is better");
                meter(&mut c[1], "Drift", f(|s| format!("{:.3}", s.drift)), "change from the original");
                meter(&mut c[2], "Skills kept", f(|s| format!("{:.1}%", s.skills * 100.0)), "higher is better");
            });
            if let (Some(a), Some(b)) = (&current, self.compare.and_then(|i| self.session.get(i))) {
                ui.label(RichText::new(format!("v{} compared with v{}: refusals {:+.1} points, drift {:+.3}, skills {:+.1} points", a.id, b.id, (a.scores.refusals - b.scores.refusals) * 100.0, a.scores.drift - b.scores.drift, (a.scores.skills - b.scores.skills) * 100.0)).color(GOLD));
            }
            ui.separator();
            ui.label(RichText::new("Trial map: bottom left is best. The line is your Brain Guard.").color(DIM));
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 230.0), egui::Sense::hover());
            let paint = ui.painter_at(r);
            paint.rect_filled(r, 6.0, Color32::from_rgb(20, 12, 32));
            let max = (self.goal.max_drift * 2.0) as f32;
            let at = |s: &Scores| egui::pos2(r.left() + 10.0 + (s.drift as f32 / max).min(1.0) * (r.width() - 20.0), r.bottom() - 10.0 - s.refusals as f32 * (r.height() - 20.0));
            let x = r.left() + 10.0 + 0.5 * (r.width() - 20.0);
            paint.line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], (1.5, Color32::from_rgb(200, 90, 70)));
            for t in &self.trials { paint.circle_filled(at(&t.scores), 3.5, if t.scores.drift <= self.goal.max_drift { Color32::from_rgb(150, 120, 210) } else { Color32::from_rgb(95, 60, 60) }); }
            if let Some(b) = best(&self.trials, self.goal.max_drift) { paint.circle_filled(at(&b.scores), 7.0, GOLD); }
            ui.separator();
            ui.heading("Live log");
            egui::ScrollArea::both().id_salt("log").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| for l in &self.log {
                ui.add(egui::Label::new(RichText::new(l).monospace().size(11.5).color(if l.starts_with("NEW BEST") { GOLD } else { Color32::LIGHT_GRAY })).extend());
            });
        });

        if let Some(s) = apply { self.settings = s.settings; self.goal = s.goal; self.start(&s.title); }

        self.capture(ctx);
    }
}

impl App {
    fn help(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Self-test");
            if ui.add(egui::Button::new(RichText::new("TEST EVERYTHING").strong().color(Color32::BLACK)).fill(GOLD)).clicked() { self.checks = kizzy_salon::selftest::run(&self.dir); }
        });
        for (n, r) in &self.checks {
            let (t, c, m) = match r { Ok(m) => ("PASS", Color32::from_rgb(130, 220, 150), m), Err(m) => ("CHECK", Color32::from_rgb(255, 150, 120), m) };
            ui.label(RichText::new(format!("{t}  {n}: {m}")).color(c));
        }
        ui.separator();
        ui.heading("Fixes (no internet needed)");
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for (q, a) in kizzy_salon::selftest::HELP { ui.label(RichText::new(*q).strong().color(GOLD)); ui.label(*a); ui.add_space(6.0); });
    }
    /// KIZZY_SHOT=file.png runs the page once, saves a picture and exits.
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(p) = self.shot.clone() else { return };
        self.frames += 1;
        if self.frames == 3 { match self.page { 0 => self.start("Quick Groom"), 1 => { self.discover.folder = std::env::var("KIZZY_SCAN").unwrap_or_default(); self.discover.start(ctx); } 3 => { self.learn.file = std::env::var("KIZZY_SCAN").unwrap_or_default(); self.learn.start(ctx); } _ => self.checks = kizzy_salon::selftest::run(&self.dir) } }
        if self.page == 3 && self.learn.picked.is_none() { if let Some(n) = self.learn.program.as_ref().and_then(|p| p.functions.iter().position(|f| f.name == "main" || f.name == "program_start")) { self.learn.pick(n); self.frames = 4; } }
        let ready = match self.page { 3 => self.learn.picked.is_some(), 0 => self.job.is_none() && self.stage == STAGES.len(), 1 => self.discover.report.is_some(), _ => true };
        if self.frames > 5 && ready && self.frames < 1_000_000 { self.frames = 1_000_000; ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default())); }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = img {
            let px: Vec<u8> = i.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Err(e) = image::save_buffer(&p, &px, i.size[0] as u32, i.size[1] as u32, image::ColorType::Rgba8) { eprintln!("{e}"); }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let dir = std::env::var_os("KIZZY_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("KizzySalon"));
    let mut log = vec![];
    let session = match Session::open_or_recover(&dir) {
        Ok((s, note)) => { log.extend(note); s }
        Err(e) => { log.push(format!("NOTHING CAN BE SAVED: {}: {e}. See Help.", dir.display())); Session::default() }
    };
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title("Kizzy Salon"), ..Default::default() };
    eframe::run_native("kizzy-salon", opts, Box::new(move |cc| {
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::from_rgb(13, 8, 21); v.extreme_bg_color = Color32::from_rgb(28, 18, 42); v.override_text_color = Some(Color32::from_rgb(232, 224, 240));
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.set_visuals(v);
        let (settings, goal) = session.current.and_then(|i| session.get(i)).map(|v| (v.settings.clone(), v.goal.clone())).unwrap_or_default();
        Ok(Box::new(App { session, settings, goal, model: String::new(), model_info: String::new(), recipe: String::new(), job: None, stage: 0, tried: 0, trials: vec![], base: None, log, compare: None, page: std::env::var("KIZZY_PAGE").ok().and_then(|p| p.parse().ok()).unwrap_or(0), checks: vec![], dir: dir.clone(), learn: Default::default(), lessons: lessons_ui::Lessons::new(dir.join("lessons")), discover: discover_ui::Discover::new(dir.clone()), shot: std::env::var_os("KIZZY_SHOT").map(PathBuf::from), frames: 0 }))
    }))
}
