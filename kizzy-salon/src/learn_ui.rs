use eframe::egui::{self, Color32, RichText};
use kizzy_salon::learn::{open, quiz, Lesson, Program};
use std::{path::PathBuf, sync::mpsc};
use crate::{DIM, GOLD};

#[derive(Default)]
pub struct Learn { pub file: String, find: String, rx: Option<mpsc::Receiver<Result<Program, String>>>, pub program: Option<Program>, pub picked: Option<usize>, lesson: Option<Lesson>, status: String, quiz: usize, answer: Option<usize>, score: (u32, u32), tip: Option<usize> }

impl Learn {
    pub fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel(); let (p, c) = (PathBuf::from(self.file.trim()), ctx.clone());
        *self = Learn { file: self.file.clone(), rx: Some(rx), status: "Reading the program (not running it)...".into(), score: self.score, ..Default::default() };
        std::thread::spawn(move || { let _ = tx.send(open(&p)); c.request_repaint(); });
    }
    pub fn pick(&mut self, n: usize) {
        let Some(p) = &self.program else { return };
        (self.picked, self.tip, self.answer) = (Some(n), None, None);
        match p.lesson(&p.functions[n]) { Ok(l) => { self.lesson = Some(l); self.status = "Click any step to learn what it means.".into(); } Err(e) => { self.lesson = None; self.status = e; } }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(r) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) { self.rx = None; match r { Ok(p) => { self.status = format!("Found {} functions. Pick one on the left.", p.functions.len()); self.program = Some(p); } Err(e) => self.status = format!("Could not open it: {e}") } }
        ui.horizontal(|ui| {
            ui.heading("Take a program apart");
            ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(420.0).hint_text("path to a program"));
            if ui.add_enabled(self.rx.is_none() && !self.file.trim().is_empty(), egui::Button::new(RichText::new("OPEN").strong().color(Color32::BLACK)).fill(GOLD)).clicked() { let c = ui.ctx().clone(); self.start(&c); }
        });
        ui.label(RichText::new(&self.status).color(DIM));
        ui.separator();
        let mut pick = None;
        let Some(p) = &self.program else { ui.label("Learn shows how finished programs work, one step at a time. It never runs them."); return };
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(250.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.heading("Functions");
                ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("search"));
                let w = self.find.to_lowercase();
                let list: Vec<usize> = (0..p.functions.len()).filter(|&i| p.functions[i].name.to_lowercase().contains(&w)).collect();
                egui::ScrollArea::vertical().id_salt("f").auto_shrink([false, false]).show_rows(ui, 18.0, list.len(), |ui, r| for &i in &list[r] { if ui.add(egui::SelectableLabel::new(self.picked == Some(i), &p.functions[i].name)).clicked() { pick = Some(i); } });
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width() - 340.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                let Some(l) = &self.lesson else { ui.heading("Steps"); return };
                for s in &l.summary { ui.label(RichText::new(s).color(GOLD)); }
                egui::ScrollArea::both().id_salt("s").auto_shrink([false, false]).show_rows(ui, 18.0, l.lines.len(), |ui, r| for i in r {
                    let x = &l.lines[i];
                    let t = format!("{}{:<8x} {:<62} {}", if x.label { ">" } else { " " }, x.at, x.plain.chars().take(62).collect::<String>(), x.code);
                    if ui.add(egui::SelectableLabel::new(self.tip == Some(i), RichText::new(t).monospace().size(11.5))).clicked() { self.tip = Some(i); }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(310.0, h), egui::Layout::top_down(egui::Align::Min), |ui| { egui::ScrollArea::vertical().id_salt("r").auto_shrink([false, false]).show(ui, |ui| {
                if let (Some(l), Some(t)) = (&self.lesson, self.tip) { ui.heading("This step"); ui.label(RichText::new(&l.lines[t].plain).color(GOLD)); ui.label(l.lines[t].teach); ui.separator(); }
                if let Some((q, a, right, why)) = self.lesson.as_ref().and_then(|l| quiz(l, self.quiz)) {
                    ui.heading(format!("Quiz  {}/{}", self.score.0, self.score.1));
                    ui.label("What does this do?"); ui.label(RichText::new(q).monospace().color(GOLD));
                    for (i, t) in a.iter().enumerate() {
                        let mark = match self.answer { Some(_) if i == right => "  (right)", Some(x) if x == i => "  (not this one)", _ => "" };
                        if ui.add(egui::Button::new(format!("{t}{mark}")).wrap()).clicked() && self.answer.is_none() { self.answer = Some(i); self.score.1 += 1; if i == right { self.score.0 += 1; } }
                    }
                    if self.answer.is_some() { ui.label(why); if ui.button("Next question").clicked() { self.quiz += 1; self.answer = None; } }
                    ui.separator();
                }
                ui.heading("About this program");
                for o in &p.overview { ui.label(o); }
                ui.collapsing(format!("Outside functions ({})", p.imports.len()), |ui| for (n, t) in p.imports.iter().take(500) { ui.label(format!("{n}: {t}")); });
                ui.collapsing(format!("Text inside ({})", p.strings.len()), |ui| for s in p.strings.iter().take(500) { ui.label(s.chars().take(160).collect::<String>()); });
                ui.collapsing(format!("Parts of the file ({})", p.sections.len()), |ui| for (n, z, m) in &p.sections { ui.label(format!("{n}: {m} ({z} bytes)")); });
            }); });
        });
        if let Some(i) = pick { self.pick(i); }
    }
}
