//! Tyronne OS home screen: a few big buttons and live proof that nothing is connected.
use eframe::egui::{self, Color32, RichText};
use std::process::{Child, Command};

const GOLD: Color32 = Color32::from_rgb(243, 207, 120);
const DIM: Color32 = Color32::from_rgb(160, 148, 176);

#[derive(Default)]
struct Home { kids: Vec<Child>, note: String, sure: Option<&'static str>, checks: String, privacy: bool, name: String, key: String, form: bool, old: String, new: String, again: String, said: String, wait: Option<std::sync::mpsc::Receiver<Result<(), String>>> }
const TEMP: &str = "/home/tyronne/.temporary-password";
/// Asks the root helper, which needs the old password too. Runs beside the screen, since it takes a few seconds.
fn change(old: &str, new: &str) -> Result<(), String> {
    use std::io::{Read, Write}; let e = |x: std::io::Error| format!("The password helper did not answer: {x}");
    let mut s = std::os::unix::net::UnixStream::connect("/run/tyronne/password.sock").map_err(e)?; let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    s.write_all(format!("{old}\n{new}\n").as_bytes()).map_err(e)?; s.shutdown(std::net::Shutdown::Write).map_err(e)?;
    let mut r = String::new(); s.read_to_string(&mut r).map_err(e)?; if r == "OK" { Ok(()) } else if r.is_empty() { Err("The password helper stopped. Your old password still works.".into()) } else { Err(r) }
}
const KEY: &str = "/home/tyronne/RECOVERY-KEY.txt";

impl Home {
    fn open(&mut self, name: &str, cmd: &str, args: &[&str]) {
        match Command::new(cmd).args(args).spawn() { Ok(c) => { self.kids.push(c); self.note = format!("Opening {name}"); } Err(e) => self.note = format!("{name} could not open: {e}") }
    }
    fn leave(&mut self, what: &str) {
        if let Err(e) = std::fs::write("/run/tyronne-action/next", what) { self.note = format!("Could not do that: {e}"); return; }
        self.open("log out", "/usr/bin/labwc", &["--exit"]);
    }
}
fn networks() -> Vec<String> { std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "lo").collect() }

impl eframe::App for Home {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.kids.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        egui::TopBottomPanel::bottom("bar").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let n = networks();
                if n.is_empty() { ui.label(RichText::new("Offline: no network devices").color(Color32::from_rgb(130, 210, 150))); }
                else { ui.label(RichText::new(format!("WARNING: network device found: {}", n.join(", "))).color(Color32::from_rgb(255, 110, 110)).strong()); }
                ui.separator(); ui.label(RichText::new(&self.note).color(DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(w) = self.sure {
                        if ui.button("No").clicked() { self.sure = None; }
                        if ui.button(RichText::new("Yes").color(GOLD)).clicked() { self.sure = None; self.leave(w); }
                        ui.label(match w { "poweroff" => "Turn off?", "reboot" => "Restart?", _ => "Log out?" });
                    } else {
                        if ui.button("Turn off").clicked() { self.sure = Some("poweroff"); }
                        if ui.button("Restart").clicked() { self.sure = Some("reboot"); }
                        if ui.button("Log out").clicked() { self.sure = Some("logout"); }
                    }
                });
            });
            ui.add_space(6.0);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(if self.form || !self.key.is_empty() { 24.0 } else { (ui.available_height() * 0.16).min(140.0) });
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("TYRONNE OS").size(58.0).color(GOLD).strong());
                ui.label(RichText::new(&self.name).size(24.0_f32).color(DIM));
                ui.add_space(24.0_f32);
                if !self.key.is_empty() {
                    egui::Frame::group(ui.style()).stroke(egui::Stroke::new(2.0_f32, GOLD)).inner_margin(18.0).show(ui, |ui| { ui.set_max_width(684.0); ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Your recovery key. Write it on paper and keep it away from the laptop.").size(17.0));
                        ui.label(RichText::new("If you forget your password, this is the only way in.").size(15.0).color(DIM));
                        ui.add_space(8.0); ui.label(RichText::new(&self.key).monospace().size(22.0).color(GOLD)); ui.add_space(8.0);
                        if ui.button(RichText::new("I wrote it down").size(17.0)).clicked() {
                            let _ = std::fs::write(KEY, " ".repeat(self.key.len())).and_then(|_| std::fs::File::open(KEY)?.sync_all());
                            match std::fs::remove_file(KEY) { Ok(()) => self.key.clear(), Err(e) => self.note = format!("The key could not be removed: {e}") }
                        }
                    }); });
                    ui.add_space(20.0);
                }
                let w = 220.0 * 4.0 + 32.0;
                ui.allocate_ui(egui::vec2(w, 130.0), |ui| ui.horizontal(|ui| {
                    let b = |ui: &mut egui::Ui, a: &str, c: &str| ui.add_sized([220.0, 120.0], egui::Button::new(RichText::new(format!("{a}\n{c}")).size(17.0))).clicked();
                    if b(ui, "Kizzy Salon", "Refine and learn") { self.open("Kizzy Salon", "/opt/kizzy/kizzy-dashboard", &[]); }
                    if b(ui, "Terminal", "Type commands") { self.open("Terminal", "/usr/bin/foot", &[]); }
                    if b(ui, "Privacy", "See the checks") { self.privacy = !self.privacy; self.checks = std::fs::read_to_string("/run/tyronne-report/checks").unwrap_or("The checks have not finished yet.".into()); }
                    if b(ui, "Change password", "Choose your own") { self.form = !self.form; self.said.clear(); }
                }));
                if let Some(r) = self.wait.as_ref().and_then(|w| w.try_recv().ok()) { self.wait = None; match r {
                    Ok(()) => { self.form = false; self.said.clear(); self.note = "Password changed".into(); self.old.clear(); self.new.clear(); self.again.clear(); }
                    Err(e) => self.said = e } }
                if self.form {
                    ui.add_space(16.0);
                    egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0_f32, GOLD)).inner_margin(18.0).show(ui, |ui| { ui.set_max_width(420.0); ui.vertical_centered(|ui| {
                        if std::path::Path::new(TEMP).exists() { ui.label(RichText::new("You are using your temporary password. Choose your own now.").color(GOLD).size(16.0)); ui.add_space(6.0); }
                        for (hint, text) in [("Current password", &mut self.old), ("New password (8 or more)", &mut self.new), ("New password again", &mut self.again)] { ui.add(egui::TextEdit::singleline(text).password(true).hint_text(hint).desired_width(340.0).font(egui::FontId::proportional(18.0))); ui.add_space(6.0); }
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if self.wait.is_some() { ui.spinner(); ui.label("Changing it. This takes a few seconds."); }
                        else if ui.button(RichText::new("Change password").size(17.0)).clicked() || (enter && !self.again.is_empty()) {
                            if self.new != self.again { self.said = "The new passwords do not match.".into(); }
                            else if self.new.chars().count() < 8 { self.said = "Please use at least 8 characters.".into(); }
                            else { self.said.clear(); let (tx, rx) = std::sync::mpsc::channel(); self.wait = Some(rx); let (o, n, c) = (self.old.clone(), self.new.clone(), ctx.clone()); std::thread::spawn(move || { let _ = tx.send(change(&o, &n)); c.request_repaint(); }); }
                        }
                        if !self.said.is_empty() { ui.label(RichText::new(&self.said).color(Color32::from_rgb(255, 150, 110))); }
                    }); });
                }
                if self.privacy { ui.add_space(20.0); egui::ScrollArea::vertical().show(ui, |ui| for l in self.checks.lines() {
                    let c = if l.starts_with("FAIL") { Color32::from_rgb(255, 110, 110) } else if l.starts_with("PASS") { Color32::from_rgb(130, 210, 150) } else { GOLD };
                    ui.label(RichText::new(l).color(c).size(15.0));
                }); }
            });
        });
    }
}
fn main() -> eframe::Result {
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Tyronne OS").with_app_id("tyhome").with_maximized(true).with_decorations(false), ..Default::default() };
    eframe::run_native("tyhome", opts, Box::new(|cc| {
        let mut v = egui::Visuals::dark(); v.panel_fill = Color32::from_rgb(13, 8, 21); v.override_text_color = Some(Color32::from_rgb(232, 224, 240));
        cc.egui_ctx.set_theme(egui::Theme::Dark); cc.egui_ctx.set_visuals(v);
        let name = std::fs::read_to_string("/etc/passwd").unwrap_or_default().lines().find(|l| l.starts_with("tyronne:")).and_then(|l| l.split(':').nth(4)).unwrap_or("").to_string();
        Ok(Box::new(Home { form: std::path::Path::new(TEMP).exists(), name, key: std::fs::read_to_string(KEY).unwrap_or_default().trim().to_string(), ..Default::default() }))
    }))
}
