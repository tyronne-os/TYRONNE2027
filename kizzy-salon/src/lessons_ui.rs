use eframe::egui::{self, Color32, RichText};
use kizzy_salon::lessons::*;
use std::{path::{Path, PathBuf}, sync::mpsc};
use crate::{DIM, GOLD};

pub struct Lessons { dir: PathBuf, packs: Vec<Pack>, progress: Progress, pack: usize, at: usize, answer: Option<usize>, status: String, file: String, link: String, script: String, rx: Option<mpsc::Receiver<Result<Pack, String>>> }
impl Lessons {
    pub fn new(dir: PathBuf) -> Self {
        let (mut packs, mut status) = (vec![avatar_course()], String::new());
        let mut files: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json") && p.file_name().is_some_and(|n| n != "progress.json")).collect();
        files.sort();
        for f in files { match Pack::load(&f) { Ok(p) => packs.push(p), Err(e) => status = format!("{}: {e}", f.display()) } }
        Self { progress: load_progress(&dir), dir, packs, pack: 0, at: 0, answer: None, status, file: String::new(), link: String::new(), script: String::new(), rx: None }
    }
    fn add(&mut self, r: Result<Pack, String>) {
        self.status = match r.and_then(|p| p.save(&self.dir).map(|f| (p, f))) {
            Ok((p, f)) => { self.packs.push(p); (self.pack, self.at, self.answer) = (self.packs.len() - 1, 0, None); format!("Saved {}. Copy this file to your USB stick to use it on the Dell.", f.display()) }
            Err(e) => format!("No lesson made: {e}"),
        };
    }
    fn link_box(&mut self, ui: &mut egui::Ui) {
        if !cfg!(feature = "online") { return; }
        ui.horizontal(|ui| {
            ui.label("Link");
            ui.add(egui::TextEdit::singleline(&mut self.link).desired_width(360.0).hint_text("GitHub, Hugging Face, arXiv or YouTube"));
            ui.label("Transcript file (YouTube only)");
            ui.add(egui::TextEdit::singleline(&mut self.script).desired_width(200.0));
            if ui.add_enabled(self.rx.is_none() && !self.link.trim().is_empty(), egui::Button::new(RichText::new("MAKE A LESSON").strong().color(Color32::BLACK)).fill(GOLD)).clicked() { self.fetch(ui.ctx()); }
            if self.rx.is_some() { ui.spinner(); }
        });
    }
    #[cfg(feature = "online")]
    fn fetch(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel(); let (l, s, c) = (self.link.clone(), self.script.clone(), ctx.clone());
        self.rx = Some(rx); self.status = "Reading the link...".into();
        std::thread::spawn(move || { let _ = tx.send(online::make(&l, &s)); c.request_repaint(); });
    }
    #[cfg(not(feature = "online"))]
    fn fetch(&mut self, _: &egui::Context) {}
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(r) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) { self.rx = None; self.add(r); }
        self.link_box(ui);
        ui.horizontal(|ui| {
            ui.label("Lesson file"); ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(360.0).hint_text("from your USB stick"));
            if ui.add_enabled(!self.file.trim().is_empty(), egui::Button::new("Import")).clicked() { let p = Pack::load(Path::new(self.file.trim())); self.add(p); }
        });
        ui.label(RichText::new(&self.status).color(DIM));
        ui.separator();
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(300.0, h), egui::Layout::top_down(egui::Align::Min), |ui| { egui::ScrollArea::vertical().id_salt("c").auto_shrink([false, false]).show(ui, |ui| for (i, p) in self.packs.iter().enumerate() {
                let done = self.progress.get(&p.title).map_or(0, |d| d.len());
                if ui.add(egui::Button::new(RichText::new(format!("{}  ({done}/{})", p.title, p.lessons.len())).strong().color(if i == self.pack { GOLD } else { Color32::WHITE })).wrap()).clicked() { (self.pack, self.at, self.answer) = (i, 0, None); }
                if i == self.pack { for (n, l) in p.lessons.iter().enumerate() { let ok = self.progress.get(&p.title).is_some_and(|d| d.contains(&n)); if ui.selectable_label(self.at == n, format!("{} {}", if ok { "[done]" } else { "[    ]" }, l.title.chars().take(34).collect::<String>())).clicked() { (self.at, self.answer) = (n, None); } } }
            }); });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), h), egui::Layout::top_down(egui::Align::Min), |ui| { egui::ScrollArea::vertical().id_salt("l").auto_shrink([false, false]).show(ui, |ui| {
                let p = self.packs[self.pack].clone(); let l = &p.lessons[self.at];
                ui.label(RichText::new(&l.title).size(22.0).color(GOLD)); ui.label(RichText::new(format!("Source: {}", p.source)).small().color(DIM));
                ui.add_space(6.0); ui.label(RichText::new(&l.idea).size(15.0));
                for c in &l.code { ui.group(|ui| ui.label(RichText::new(c).monospace())); }
                ui.add_space(6.0); ui.label(RichText::new("Try it").strong().color(GOLD)); ui.label(&l.practice);
                if !l.terms.is_empty() { ui.add_space(6.0); ui.label(RichText::new("Words to know").strong().color(GOLD)); for t in &l.terms { if let Some(g) = GLOSSARY.iter().find(|g| g.0 == t) { ui.label(format!("{}: {}", if g.0 == "quantiz" { "quantization" } else { g.0 }, g.1)); } } }
                let mut passed = l.quiz.is_none();
                if let Some(q) = &l.quiz {
                    ui.add_space(6.0); ui.label(RichText::new("Check yourself").strong().color(GOLD)); ui.label(&q.ask);
                    for (i, a) in q.answers.iter().enumerate() { let m = match self.answer { Some(x) if x == i && i == q.right => "  (right)", Some(x) if x == i => "  (try again)", _ => "" }; if ui.button(format!("{a}{m}")).clicked() { self.answer = Some(i); } }
                    passed = self.answer == Some(q.right);
                }
                ui.add_space(8.0);
                if ui.add_enabled(passed, egui::Button::new(RichText::new("Done, next lesson").strong().color(Color32::BLACK)).fill(GOLD)).clicked() {
                    self.progress.entry(p.title.clone()).or_default().insert(self.at);
                    if let Err(e) = save_progress(&self.dir, &self.progress) { self.status = format!("Progress not saved: {e}"); }
                    if self.at + 1 < p.lessons.len() { self.at += 1; } self.answer = None;
                }
                if !p.next.is_empty() { ui.add_space(6.0); ui.label(RichText::new(format!("To learn more: {}", p.next.join(", "))).color(DIM)); }
            }); });
        });
    }
}
