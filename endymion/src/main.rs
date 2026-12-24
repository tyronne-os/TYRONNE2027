//! ENDYMION ENGINEER: the window.
mod agent;
mod canvas;
use agent::{Agent, Say};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

const GOLD: Color32 = Color32::from_rgb(243, 207, 120);

struct App { agent: Arc<Mutex<Agent>>, log: Vec<Say>, folder: String, input: String, build: bool, busy: bool, asking: Option<String>, rx: Receiver<Say>, tx: Sender<Say>, yes: Option<Sender<bool>>, stop: Arc<AtomicBool>, thought: String, note: String, canvas: canvas::Canvas }

fn short(p: &str) -> String { p.rsplit('/').next().unwrap_or(p).to_string() }
fn home() -> String { std::env::var("HOME").unwrap_or("/tmp".into()) }
fn projects() -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(format!("{}/projects", home())).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.path().display().to_string()).collect(); v.sort(); v }
/// Projects that came with the system are copied into the home folder once, where they can be changed.
fn preload() {
    fn copy(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? { let e = e?; let t = e.file_type()?; let to = b.join(e.file_name()); if t.is_dir() { copy(&e.path(), &to)?; } else if t.is_symlink() { let _ = std::os::unix::fs::symlink(std::fs::read_link(e.path())?, to); } else { std::fs::copy(e.path(), &to)?; use std::os::unix::fs::PermissionsExt; let m = std::fs::metadata(&to)?.permissions().mode(); std::fs::set_permissions(&to, std::fs::Permissions::from_mode(m | 0o200))?; } }
        Ok(())
    }
    let _ = std::fs::create_dir_all(format!("{}/projects", home()));
    for e in std::fs::read_dir("/opt/projects").into_iter().flatten().flatten() {
        let to = std::path::PathBuf::from(format!("{}/projects", home())).join(e.file_name()); let part = to.with_extension("copying");
        if !to.exists() { let _ = std::fs::remove_dir_all(&part); if copy(&e.path(), &part).is_ok() { let _ = std::fs::rename(&part, &to); } }
    }
}
/// The saved conversation of a project, and what to show of it.
fn load(folder: &str) -> (Vec<serde_json::Value>, Vec<Say>) {
    let history = std::fs::read_to_string(Agent::home().join("sessions").join(format!("{}.json", short(folder)))).ok().and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok()).unwrap_or_default();
    let log = history.iter().filter_map(|m| { let t = m["content"].as_str().filter(|t| !t.is_empty())?.to_string(); match m["role"].as_str()? { "user" => Some(Say::You(t)), "assistant" => Some(Say::Model(t)), _ => None } }).collect();
    (history, log)
}
/// Starts the model on this computer if one is here and none is running yet.
fn start_model() -> String {
    if std::net::TcpStream::connect(("127.0.0.1", agent::PORT)).is_ok() { return String::new(); }
    let all: Vec<std::path::PathBuf> = ["/data/models".to_string(), format!("{}/models", home())].iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "gguf")).collect();
    let eyes = |p: &&std::path::PathBuf| p.to_string_lossy().contains("mmproj");
    let Some(model) = all.iter().filter(|p| !eyes(p)).find(|p| p.to_string_lossy().contains("Qwen3.5")).or(all.iter().find(|p| !eyes(p))) else { return "No model yet: put a .gguf file in the models folder.".into() };
    let mut c = std::process::Command::new("/usr/bin/llama-server"); c.arg("-m").arg(model).args(["--jinja", "--host", "127.0.0.1", "--port", &agent::PORT.to_string(), "-c", "16384"]);
    if let Some(m) = all.iter().find(eyes) { c.arg("--mmproj").arg(m); }
    match c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() { Ok(_) => "Loading the model, give it a minute.".into(), Err(e) => format!("The model could not start: {e}") }
}
impl App {
    fn open(&mut self, folder: String) { if let Ok(mut a) = self.agent.try_lock() { let (history, log) = load(&folder); a.history = history; a.undo.clear(); a.root = folder.clone().into(); self.log = log; self.folder = folder; } }
    fn send(&mut self, ctx: &egui::Context) {
        let text = std::mem::take(&mut self.input).trim().to_string(); if text.is_empty() || self.busy { return; }
        let root = std::path::PathBuf::from(self.folder.trim());
        if !root.is_dir() { self.note = "That folder does not exist.".into(); self.input = text; return; }
        let (ytx, yrx) = channel(); self.yes = Some(ytx); self.busy = true; self.note.clear(); self.thought.clear(); self.stop.store(false, Ordering::Relaxed);
        let (agent, tx, build, ctx) = (self.agent.clone(), self.tx.clone(), self.build, ctx.clone());
        std::thread::spawn(move || { let Ok(mut a) = agent.lock() else { return }; a.root = root;
            let (itx, irx) = channel(); let c = ctx.clone(); let out = std::thread::spawn(move || for s in irx { let _ = tx.send(s); c.request_repaint(); });
            a.work(text, build, &itx, &yrx); drop(itx); let _ = out.join(); });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(s) = self.rx.try_recv() { match s { Say::Ask(w) => self.asking = Some(w), Say::Done => { self.busy = false; self.thought.clear(); }
            Say::Part(t) => { self.thought.clear(); match self.log.last_mut() { Some(Say::Model(m)) => m.push_str(&t), _ => self.log.push(Say::Model(t)) } }
            Say::Thought(t) => self.thought.push_str(&t),
            s => self.log.push(s) } }
        // Esc stops the model, and answers No to anything it is asking
        if self.busy && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { self.stop.store(true, Ordering::Relaxed); self.note = "Stopping".into(); if self.asking.take().is_some() { if let Some(y) = &self.yes { let _ = y.send(false); } } }
        egui::TopBottomPanel::top("top").show(ctx, |ui| { ui.add_space(6.0); ui.horizontal(|ui| {
            ui.label(RichText::new("ENDYMION ENGINEER").size(22.0).strong().color(GOLD)); ui.separator();
            ui.label("Project"); let mut to = None;
            ui.add_enabled_ui(!self.busy, |ui| { egui::ComboBox::from_id_salt("project").width(220.0).selected_text(short(&self.folder)).show_ui(ui, |ui| for p in projects() { if ui.selectable_label(p == self.folder, short(&p)).clicked() { to = Some(p); } }); });
            if let Some(p) = to { self.open(p); }
            ui.selectable_value(&mut self.build, false, "Plan"); ui.selectable_value(&mut self.build, true, "Build");
            if ui.add_enabled(!self.busy, egui::Button::new("Undo")).clicked() { if let Ok(mut a) = self.agent.try_lock() { self.note = a.undo_last(); } }
            if ui.add_enabled(!self.busy, egui::Button::new("New session")).clicked() { if let Ok(mut a) = self.agent.try_lock() { a.history.clear(); let _ = std::fs::remove_file(a.session()); self.log.clear(); } }
        }); ui.add_space(6.0); });
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| { ui.add_space(6.0);
            if let Some(w) = self.asking.clone() {
                ui.label(RichText::new("Allow this?").strong().color(GOLD)); egui::ScrollArea::vertical().id_salt("ask").max_height(220.0).show(ui, |ui| ui.monospace(w));
                ui.horizontal(|ui| { for (name, v) in [("Allow", true), ("No", false)] { if ui.button(RichText::new(name).size(18.0)).clicked() { self.asking = None; if let Some(y) = &self.yes { let _ = y.send(v); } } } });
            } else {
                let r = ui.add(egui::TextEdit::multiline(&mut self.input).desired_rows(3).desired_width(f32::INFINITY).hint_text("What should I build? Ctrl+Enter sends."));
                ui.horizontal(|ui| { let key = r.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    if ui.add_enabled(!self.busy, egui::Button::new("Send")).clicked() || key { self.send(ctx); }
                    if self.busy { ui.spinner(); ui.label("Working. Esc stops."); } ui.label(&self.note); });
            }
            ui.add_space(6.0); });
        let root = std::path::PathBuf::from(&self.folder);
        egui::SidePanel::right("canvas").resizable(true).default_width(ctx.screen_rect().width() * 0.45).show(ctx, |ui| self.canvas.show(ui, &root));
        egui::CentralPanel::default().show(ctx, |ui| { egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| { for (n, s) in self.log.iter().enumerate() { match s {
            Say::You(t) => { ui.add_space(10.0); ui.label(RichText::new(t).color(GOLD).size(16.0)); }
            Say::Model(t) => { ui.add_space(6.0); ui.label(RichText::new(t).size(16.0)); }
            Say::Tool(name, out) => { egui::CollapsingHeader::new(name).id_salt(n).show(ui, |ui| ui.monospace(out)); }
            Say::Error(e) => { ui.colored_label(Color32::from_rgb(255, 130, 110), e); }
            _ => {} } }
            if !self.thought.is_empty() { let from = self.thought.char_indices().rev().nth(600).map_or(0, |x| x.0); ui.label(RichText::new(&self.thought[from..]).color(Color32::GRAY).italics()); }
        }); });
    }
}
fn main() -> eframe::Result {
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("ENDYMION ENGINEER").with_app_id("endymion").with_maximized(true), ..Default::default() };
    eframe::run_native("endymion", opts, Box::new(|cc| {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        preload(); let (tx, rx) = channel(); let stop = Arc::new(AtomicBool::new(false));
        let folder = projects().into_iter().next().unwrap_or(format!("{}/projects", home()));
        let (history, log) = load(&folder);
        Ok(Box::new(App { agent: Arc::new(Mutex::new(Agent { root: folder.clone().into(), port: agent::PORT, history, undo: vec![], seen: vec![], stop: stop.clone() })), stop, thought: String::new(), log, folder, input: String::new(), build: false, busy: false, asking: None, rx, tx, yes: None, note: start_model(), canvas: Default::default() }))
    }))
}
