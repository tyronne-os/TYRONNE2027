//! The live canvas: shows the project's newest work and refreshes by itself while it is being built.
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
pub struct Canvas { files: Vec<(SystemTime, PathBuf)>, shown: Option<PathBuf>, pinned: bool, text: String, picture: Option<egui::TextureHandle>, stamp: Option<(PathBuf, SystemTime)>, looked: Option<Instant> }

fn walk(d: &Path, out: &mut Vec<(SystemTime, PathBuf)>, depth: u8) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let n = e.file_name(); let n = n.to_string_lossy(); if out.len() >= 3000 || n.starts_with('.') || ["target", "node_modules", "pylibs-qwen", "vendor"].contains(&&*n) { continue; }
        match e.file_type() { Ok(t) if t.is_dir() && depth < 6 => walk(&e.path(), out, depth + 1), Ok(t) if t.is_file() => { if let Ok(m) = e.metadata().and_then(|m| m.modified()) { out.push((m, e.path())); } } _ => {} }
    }
}
fn picture(p: &Path) -> Option<egui::ColorImage> {
    let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).ok()?)); d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?; if r.info().width > 4096 || r.info().height > 4096 { return None; }
    let mut b = vec![0; r.output_buffer_size()?]; let i = r.next_frame(&mut b).ok()?;
    if i.color_type != png::ColorType::Rgba { return None; }
    Some(egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &b[..i.buffer_size()]))
}
impl Canvas {
    fn refresh(&mut self, ctx: &egui::Context, root: &Path) {
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) { return; } self.looked = Some(Instant::now());
        self.files.clear(); walk(root, &mut self.files, 0); self.files.sort_by(|a, b| b.0.cmp(&a.0)); self.files.truncate(30);
        if !self.pinned || self.shown.as_ref().is_some_and(|p| !p.starts_with(root)) { self.shown = self.files.first().map(|f| f.1.clone()); self.pinned = false; }
        let Some(p) = self.shown.clone() else { self.text.clear(); self.picture = None; return };
        // A link could point outside the project, so only real files are read
        let Ok(m) = std::fs::symlink_metadata(&p) else { return }; if !m.is_file() { return; }
        let now = (p.clone(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)); if self.stamp.as_ref() == Some(&now) { return; } self.stamp = Some(now);
        self.picture = None; self.text.clear();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) { self.picture = picture(&p).map(|i| ctx.load_texture("canvas", i, egui::TextureOptions::LINEAR)); }
        else if m.len() < 300_000 { self.text = std::fs::read_to_string(&p).unwrap_or("(not a text file)".into()); }
        else { self.text = "(too large to show)".into(); }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, root: &Path) {
        self.refresh(ui.ctx(), root); ui.ctx().request_repaint_after(Duration::from_secs(1));
        ui.horizontal(|ui| { ui.label(RichText::new("Live canvas").strong().color(Color32::from_rgb(243, 207, 120))); if ui.checkbox(&mut self.pinned, "Stay on this file").changed() { self.looked = None; } });
        let name = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
        let mut pick = None;
        egui::ComboBox::from_id_salt("recent").width(ui.available_width() - 8.0).selected_text(self.shown.as_deref().map(name).unwrap_or("Nothing yet".into())).show_ui(ui, |ui| for (_, p) in &self.files { if ui.selectable_label(self.shown.as_ref() == Some(p), name(p)).clicked() { pick = Some(p.clone()); } });
        if let Some(p) = pick { self.shown = Some(p); self.pinned = true; self.looked = None; }
        ui.separator();
        egui::ScrollArea::both().id_salt("canvas").auto_shrink(false).show(ui, |ui| match &self.picture {
            Some(t) => { ui.add(egui::Image::new(t).max_width(ui.available_width())); }
            None => { ui.add(egui::Label::new(RichText::new(&self.text).monospace()).extend()); }
        });
    }
}
