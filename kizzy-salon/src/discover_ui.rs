use eframe::egui::{self, Color32, RichText};
use kizzy_salon::{rebuild::rebuild, scan::{scan, Level, Report}, session::now};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc}};
use crate::{DIM, GOLD};

enum Msg { At(usize, String), Done(Box<Result<Report, String>>) }
pub struct Discover { pub folder: String, name: String, rx: Option<mpsc::Receiver<Msg>>, stop: Arc<AtomicBool>, status: String, pub report: Option<Report>, out: PathBuf }

impl Discover {
    pub fn new(out: PathBuf) -> Self { Self { folder: String::new(), name: "my-pipeline".into(), rx: None, stop: Default::default(), status: "Choose a folder on your USB stick.".into(), report: None, out } }
    pub fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        let (stop, dir, ctx) = (self.stop.clone(), PathBuf::from(self.folder.trim()), ctx.clone());
        self.report = None; self.rx = Some(rx);
        std::thread::spawn(move || {
            let r = scan(&dir, &stop, |n, p| if n % 25 == 1 { let _ = tx.send(Msg::At(n, p.into())); ctx.request_repaint(); });
            let _ = tx.send(Msg::Done(Box::new(r))); ctx.request_repaint();
        });
    }
    fn save(&self, r: &Report) -> Result<String, String> {
        let p = self.out.join(format!("pipeline-map-{}.md", now()));
        std::fs::write(&p, r.markdown()).map_err(|e| e.to_string())?;
        Ok(format!("Map saved to {}", p.display()))
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        while let Some(m) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match m {
                Msg::At(n, p) => self.status = format!("Reading file {n}: {p}"),
                Msg::Done(r) => { self.rx = None; match *r { Ok(r) => { self.status = format!("Read {} files, {:.2} GB. Nothing was run or changed.", r.files, r.bytes as f64 / 1e9); self.report = Some(r); } Err(e) => self.status = format!("Could not scan: {e}") } }
            }
        }
        let busy = self.rx.is_some();
        ui.heading("Discover a pipeline");
        ui.horizontal(|ui| {
            ui.label("Folder");
            ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(420.0).hint_text("/media/usb/pipeline"));
            if ui.add_enabled(!busy && !self.folder.trim().is_empty(), egui::Button::new(RichText::new("SCAN").strong().color(Color32::BLACK)).fill(GOLD)).clicked() { let c = ui.ctx().clone(); self.start(&c); }
            if ui.add_enabled(busy, egui::Button::new("Stop")).clicked() { self.stop.store(true, Ordering::Relaxed); }
            if busy { ui.spinner(); }
        });
        ui.label(RichText::new(&self.status).color(DIM));
        let Some(r) = self.report.clone() else { return };
        ui.horizontal(|ui| {
            ui.label("New project name");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(180.0));
            if ui.add(egui::Button::new(RichText::new("REBUILD IN RUST").strong().color(Color32::BLACK)).fill(GOLD)).clicked() {
                let dst = self.out.join("rebuilds").join(self.name.trim());
                self.status = match rebuild(&r, self.name.trim(), Path::new(&dst)) { Ok(f) => format!("Created {} files in {}. Each stage still needs its working code.", f.len(), dst.display()), Err(e) => format!("Not rebuilt: {e}") };
            }
            if ui.button("Save map").clicked() { self.status = self.save(&r).unwrap_or_else(|e| format!("Not saved: {e}")); }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| ui.columns(2, |c| {
            c[0].heading("Pipeline stages");
            if r.stages.is_empty() { c[0].label("No known AI stages found."); }
            for (st, ev) in &r.stages { c[0].group(|ui| { ui.set_width(ui.available_width()); ui.label(RichText::new(format!("{st:?}")).strong().color(GOLD)); ui.label(format!("Seen in {} file(s): {}", ev.len(), ev.iter().take(3).cloned().collect::<Vec<_>>().join(", "))); ui.label(RichText::new(format!("Rust route: {}", st.info().1)).color(DIM)); }); }
            for f in &r.flow { c[0].label(RichText::new("Workflow order").strong()); c[0].label(f); }
            c[0].add_space(6.0); c[0].heading("Models");
            for m in &r.models { c[0].label(format!("{}  ({}, {:.2} GB) {}{}", m.path, m.format, m.bytes as f64 / 1e9, m.detail, m.params.map_or(String::new(), |p| format!(", {:.2}M numbers", p as f64 / 1e6)))); }
            c[1].heading("How to make it better");
            for f in &r.findings { c[1].group(|ui| {
                ui.set_width(ui.available_width());
                let col = match f.level { Level::Danger => Color32::from_rgb(255, 120, 100), Level::Important => GOLD, Level::Idea => Color32::from_rgb(170, 150, 230) };
                ui.label(RichText::new(format!("{:?}: {}", f.level, f.title)).strong().color(col)); ui.label(&f.fix);
                if !f.evidence.is_empty() { let more = f.evidence.len().saturating_sub(4); ui.label(RichText::new(format!("{}{}", f.evidence.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })).small().color(DIM)); }
            }); }
            if !r.skipped.is_empty() { c[1].collapsing(format!("Not read ({})", r.skipped.len()), |ui| for s in r.skipped.iter().take(200) { ui.label(s); }); }
        }));
    }
}
