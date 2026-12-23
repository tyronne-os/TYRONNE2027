//! Tyronne OS home screen: a backdrop, a shelf of app icons and a glass dock, with live proof that nothing is connected.
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind};
use std::process::{Child, Command};
mod idle;

const GOLD: Color32 = Color32::from_rgb(243, 207, 120);
const TEXT: Color32 = Color32::from_rgb(238, 232, 246);
const DIM: Color32 = Color32::from_rgb(178, 168, 196);
const GREEN: Color32 = Color32::from_rgb(120, 225, 150);
const RED: Color32 = Color32::from_rgb(255, 110, 110);
const TEMP: &str = "/home/tyronne/.temporary-password";
const PICK: &str = "/home/tyronne/.backdrop";
static BACKDROPS: [&[u8]; 2] = [include_bytes!("../assets/bridge-city.rgbz"), include_bytes!("../assets/bridge-close.rgbz")];

/// Asks the root helper, which needs the old password too. Runs beside the screen, since it takes a few seconds.
fn change(old: &str, new: &str) -> Result<(), String> {
    use std::io::{Read, Write}; let e = |x: std::io::Error| format!("The password helper did not answer: {x}");
    let mut s = std::os::unix::net::UnixStream::connect("/run/tyronne/password.sock").map_err(e)?; let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    s.write_all(format!("{old}\n{new}\n").as_bytes()).map_err(e)?; s.shutdown(std::net::Shutdown::Write).map_err(e)?;
    let mut r = String::new(); s.read_to_string(&mut r).map_err(e)?; if r == "OK" { Ok(()) } else if r.is_empty() { Err("The password helper stopped. Your old password still works.".into()) } else { Err(r) }
}

/// The start-up screen's animated logo, played again here. Black turns see-through, so it sits on the picture.
struct Logo { pos: Vec<(usize, usize)>, looped: usize, fps: u32, size: [usize; 2], pixels: Vec<u8>, next: usize, since: std::time::Instant, shown: u64, tex: Option<egui::TextureHandle> }
static LOGO: &[u8] = include_bytes!("../../ty/src/tylogo.bin");
impl Logo {
    fn new() -> Option<Logo> {
        let n = |i: usize| LOGO.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
        if LOGO.get(..8)? != b"TYLOGO1\0" { return None; }
        let (w, h, mut i, mut pos) = (n(8)?, n(12)?, 28, vec![]);
        for _ in 0..n(16)? { let l = n(i)?; pos.push((i + 4, l)); i += 4 + l; }
        Some(Logo { pos, looped: n(20)?, fps: n(24)? as u32, size: [w, h], pixels: vec![0; w * h * 3], next: 0, since: std::time::Instant::now(), shown: 0, tex: None })
    }
    fn frame(&mut self, ctx: &egui::Context) {
        let want = (self.since.elapsed().as_secs_f64() * self.fps as f64) as u64 + 1; let mut new = false;
        while self.shown < want.min(self.shown + 3) {
            let (a, l) = self.pos[self.next];
            if let Ok(x) = miniz_oxide::inflate::decompress_to_vec_zlib(&LOGO[a..a + l]) { if x.len() == self.pixels.len() { for (p, v) in self.pixels.iter_mut().zip(x) { *p ^= v; } } }
            self.next += 1; if self.next == self.pos.len() { self.next = self.looped + 1; } self.shown += 1; new = true;
        }
        if want > self.shown + 30 { self.shown = want; }
        if new {
            let [w, h] = self.size; let p = &self.pixels; let mut out = Vec::with_capacity(w / 2 * (h / 2));
            for y in 0..h / 2 { for x in 0..w / 2 { let i = (y * 2 * w + x * 2) * 3; let c = |k: usize| ((p[i + k] as u32 + p[i + 3 + k] as u32 + p[i + w * 3 + k] as u32 + p[i + w * 3 + 3 + k] as u32) / 4) as u8;
                let (r, g, b) = (c(0), c(1), c(2)); out.push(Color32::from_rgba_premultiplied(r, g, b, r.max(g).max(b))); } }
            let img = egui::ColorImage { size: [w / 2, h / 2], pixels: out };
            match &mut self.tex { Some(t) => t.set(img, egui::TextureOptions::LINEAR), None => self.tex = Some(ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)) }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(1000 / self.fps.max(1) as u64));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Icon { Salon, Terminal, Shield, Key, Picture, Build, Exit, Restart, Power }

#[derive(Default)]
struct Home { kids: Vec<Child>, note: String, sure: Option<&'static str>, checks: String, privacy: bool, name: String, form: bool, old: String, new: String, again: String, said: String, show: bool, wait: Option<std::sync::mpsc::Receiver<Result<(), String>>>, pick: usize, back: Option<egui::TextureHandle>, logo: Option<Logo> }

fn backdrop(ctx: &egui::Context, n: usize) -> Option<egui::TextureHandle> {
    let b = BACKDROPS[n % BACKDROPS.len()]; let w = u32::from_le_bytes(b[0..4].try_into().ok()?) as usize; let h = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
    let p = miniz_oxide::inflate::decompress_to_vec_zlib(&b[8..]).ok()?; if p.len() != w * h * 3 { return None; }
    Some(ctx.load_texture("backdrop", egui::ColorImage::from_rgb([w, h], &p), egui::TextureOptions::LINEAR))
}
fn clock() -> (String, String) {
    unsafe {
        let t = libc::time(std::ptr::null_mut()); let mut m: libc::tm = std::mem::zeroed(); libc::localtime_r(&t, &mut m);
        let day = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][m.tm_wday.rem_euclid(7) as usize];
        let month = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][m.tm_mon.rem_euclid(12) as usize];
        (format!("{}:{:02} {}", (m.tm_hour + 11) % 12 + 1, m.tm_min, if m.tm_hour < 12 { "AM" } else { "PM" }), format!("{day}, {month} {}", m.tm_mday))
    }
}
fn glass() -> egui::Frame { egui::Frame::new().fill(Color32::from_rgba_unmultiplied(12, 8, 22, 205)).stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40))).corner_radius(18.0).inner_margin(18.0) }

/// The pictures are drawn here, so no icon files or fonts are needed. `r` is the square they sit in.
fn draw(p: &Painter, r: Rect, icon: Icon) {
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let k = r.width() / 100.0; let white = Color32::WHITE; let line = Stroke::new(6.0 * k, white);
    let boxed = |a: Pos2, b: Pos2, round: f32| p.rect_stroke(Rect::from_min_max(a, b), CornerRadius::same((round * k) as u8), line, StrokeKind::Middle);
    let path = |v: Vec<Pos2>| { p.add(Shape::line(v, line)); };
    let arc = |c: Pos2, rad: f32, from: f32, to: f32| path((0..=40).map(|i| { let a = (from + (to - from) * i as f32 / 40.0).to_radians(); c + vec2(a.cos(), a.sin()) * rad }).collect());
    match icon {
        Icon::Salon => { p.circle_stroke(at(0.34, 0.31), 13.0 * k, line); p.circle_stroke(at(0.60, 0.33), 10.0 * k, line); boxed(at(0.18, 0.49), at(0.66, 0.78), 6.0); p.add(Shape::convex_polygon(vec![at(0.68, 0.63), at(0.86, 0.50), at(0.86, 0.77)], white, Stroke::NONE)); }
        Icon::Terminal => { boxed(at(0.15, 0.22), at(0.85, 0.78), 9.0); path(vec![at(0.27, 0.38), at(0.41, 0.50), at(0.27, 0.62)]); path(vec![at(0.49, 0.64), at(0.70, 0.64)]); }
        Icon::Shield => { p.add(Shape::closed_line(vec![at(0.50, 0.14), at(0.80, 0.26), at(0.77, 0.57), at(0.50, 0.85), at(0.23, 0.57), at(0.20, 0.26)], line)); path(vec![at(0.36, 0.48), at(0.47, 0.60), at(0.66, 0.37)]); }
        Icon::Key => { p.circle_stroke(at(0.34, 0.50), 15.0 * k, line); path(vec![at(0.49, 0.50), at(0.85, 0.50)]); path(vec![at(0.72, 0.50), at(0.72, 0.66)]); path(vec![at(0.83, 0.50), at(0.83, 0.62)]); }
        Icon::Build => { path(vec![at(0.30, 0.30), at(0.14, 0.50), at(0.30, 0.70)]); path(vec![at(0.70, 0.30), at(0.86, 0.50), at(0.70, 0.70)]); path(vec![at(0.57, 0.22), at(0.43, 0.78)]); }
        Icon::Picture => { boxed(at(0.15, 0.20), at(0.85, 0.80), 8.0); p.circle_filled(at(0.35, 0.37), 7.0 * k, white); path(vec![at(0.19, 0.73), at(0.42, 0.53), at(0.55, 0.64), at(0.68, 0.48), at(0.82, 0.66)]); }
        Icon::Exit => { path(vec![at(0.56, 0.18), at(0.20, 0.18), at(0.20, 0.82), at(0.56, 0.82)]); path(vec![at(0.42, 0.50), at(0.84, 0.50)]); path(vec![at(0.69, 0.35), at(0.84, 0.50), at(0.69, 0.65)]); }
        Icon::Restart => { arc(r.center(), 30.0 * k, -60.0, 230.0); path(vec![at(0.62, 0.08), at(0.66, 0.25), at(0.49, 0.29)]); }
        Icon::Power => { arc(r.center(), 30.0 * k, -55.0, 235.0); path(vec![at(0.50, 0.12), at(0.50, 0.46)]); }
    }
}
/// An app on the shelf: a rounded coloured tile with its picture, and the name under it.
fn app(ui: &mut egui::Ui, icon: Icon, name: &str, hint: &str, top: Color32) -> bool {
    let (r, a) = ui.allocate_exact_size(vec2(150.0, 150.0), Sense::click()); let p = ui.painter();
    if a.hovered() || a.has_focus() { p.rect_filled(r, CornerRadius::same(18), Color32::from_rgba_unmultiplied(255, 255, 255, 28)); }
    let t = Rect::from_center_size(r.center_top() + vec2(0.0, 58.0), vec2(92.0, 92.0)).translate(vec2(0.0, if a.hovered() { -3.0 } else { 0.0 }));
    p.rect_filled(t.translate(vec2(0.0, 5.0)), CornerRadius::same(24), Color32::from_black_alpha(110));
    p.rect_filled(t, CornerRadius::same(24), top);
    p.rect_stroke(t, CornerRadius::same(24), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)), StrokeKind::Inside);
    draw(p, t.shrink(10.0), icon);
    p.text(r.center_top() + vec2(0.0, 124.0), Align2::CENTER_CENTER, name, FontId::proportional(17.0), TEXT);
    a.on_hover_text(hint).clicked()
}
/// What ENDYMION has shipped: a folder each in ~/apps with the program and its name and color.
fn shipped() -> Vec<(String, Color32, String)> {
    let mut v: Vec<_> = std::fs::read_dir("/home/tyronne/apps").into_iter().flatten().flatten().filter_map(|e| {
        let run = e.path().join("run"); if !run.is_file() { return None; }
        let t = std::fs::read_to_string(e.path().join("app.txt")).ok()?; let mut l = t.lines(); let name: String = l.next()?.chars().take(18).collect();
        let c = l.next().and_then(|c| Color32::from_hex(c).ok()).unwrap_or(Color32::from_rgb(120, 70, 160)); Some((name, c, run.display().to_string()))
    }).collect(); v.sort_by(|a, b| a.0.cmp(&b.0)); v.truncate(12); v
}
/// A shipped app's own tile: its color and initials.
fn tile(ui: &mut egui::Ui, name: &str, color: Color32) -> bool {
    let (r, a) = ui.allocate_exact_size(vec2(120.0, 150.0), Sense::click()); let p = ui.painter();
    let t = Rect::from_center_size(r.center_top() + vec2(0.0, 58.0), vec2(92.0, 92.0));
    p.rect_filled(t, CornerRadius::same(24), color); p.rect_stroke(t, CornerRadius::same(24), Stroke::new(2.0_f32, GOLD), StrokeKind::Inside);
    let initials: String = name.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
    p.text(t.center(), Align2::CENTER_CENTER, initials, FontId::proportional(38.0), Color32::WHITE);
    p.text(r.center_top() + vec2(0.0, 124.0), Align2::CENTER_CENTER, name, FontId::proportional(15.0), TEXT); a.clicked()
}
/// A small round button in the dock.
fn dock(ui: &mut egui::Ui, icon: Icon, hint: &str) -> bool {
    let (r, a) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(12), Color32::from_rgba_unmultiplied(255, 255, 255, if a.hovered() { 55 } else { 18 }));
    draw(ui.painter(), r.shrink(7.0), icon); a.on_hover_text(hint).clicked()
}

impl Home {
    fn open(&mut self, name: &str, cmd: &str, args: &[&str]) {
        match Command::new(cmd).args(args).spawn() { Ok(c) => { self.kids.push(c); self.note = format!("Opening {name}"); } Err(e) => self.note = format!("{name} could not open: {e}") }
    }
    fn leave(&mut self, what: &str) {
        if let Err(e) = std::fs::write("/run/tyronne-action/next", what) { self.note = format!("Could not do that: {e}"); return; }
        self.open("log out", "/usr/bin/labwc", &["--exit"]);
    }
    fn password_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        glass().show(ui, |ui| { ui.set_width(400.0); ui.vertical_centered(|ui| {
            ui.label(RichText::new("Change password").size(20.0).color(GOLD).strong()); ui.add_space(8.0);
            if std::path::Path::new(TEMP).exists() { ui.label(RichText::new("You are using your temporary password.").color(DIM).size(14.0)); ui.add_space(6.0); }
            for (hint, text) in [("Current password", &mut self.old), ("New password (8 or more)", &mut self.new), ("New password again", &mut self.again)] { ui.add(egui::TextEdit::singleline(text).password(!self.show).hint_text(hint).desired_width(340.0).font(FontId::proportional(18.0))); ui.add_space(6.0); }
            ui.checkbox(&mut self.show, "Show what I type"); ui.add_space(4.0);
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
}
fn networks() -> Vec<String> { std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "lo").collect() }

impl eframe::App for Home {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.kids.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        if self.back.is_none() { self.back = backdrop(ctx, self.pick); }
        if let Some(r) = self.wait.as_ref().and_then(|w| w.try_recv().ok()) { self.wait = None; match r {
            Ok(()) => { self.form = false; self.said.clear(); self.note = "Password changed".into(); self.old.clear(); self.new.clear(); self.again.clear(); }
            Err(e) => self.said = e } }
        // The backdrop fills the screen, cut to fit rather than stretched
        let screen = ctx.screen_rect();
        if let Some(t) = &self.back {
            let size = t.size_vec2(); let k = (screen.width() / size.x).max(screen.height() / size.y); let show = vec2(screen.width() / (size.x * k), screen.height() / (size.y * k));
            ctx.layer_painter(egui::LayerId::background()).image(t.id(), screen, Rect::from_center_size(pos2(0.5, 0.5), show), Color32::WHITE);
        }
        let edge = |x: f32, y: f32| vec2(x, y);
        let wide = (screen.width() * 0.34).clamp(360.0, 640.0); let tall = wide * 0.29;
        if let Some(l) = &mut self.logo { l.frame(ctx); }
        egui::Area::new("title".into()).anchor(Align2::CENTER_TOP, edge(0.0, 8.0)).show(ctx, |ui| { ui.vertical_centered(|ui| {
            match self.logo.as_ref().and_then(|l| l.tex.as_ref()) {
                Some(t) => { let (r, _) = ui.allocate_exact_size(vec2(wide, tall), Sense::hover());
                    ui.painter().rect_filled(r.shrink2(vec2(20.0, 12.0)), CornerRadius::same(40), Color32::from_black_alpha(150));
                    ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                None => { ui.label(RichText::new("TYRONNE OS").size(40.0).color(GOLD).strong()); }
            }
            ui.label(RichText::new(&self.name).size(16.0).color(TEXT).strong());
        }); });
        let (time, date) = clock(); let n = networks();
        egui::Area::new("clock".into()).anchor(Align2::LEFT_TOP, edge(20.0, 18.0)).show(ctx, |ui| { glass().show(ui, |ui| { ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.label(RichText::new(time).size(30.0).color(TEXT));
            ui.label(RichText::new(date).size(15.0).color(DIM));
            if n.is_empty() { ui.label(RichText::new("Offline").size(13.0).color(GREEN)); }
            else { ui.label(RichText::new(format!("WARNING: network device found: {}", n.join(", "))).color(RED).strong()); }
        }); }); });
        egui::Area::new("cards".into()).anchor(Align2::CENTER_TOP, edge(0.0, tall + 46.0)).show(ctx, |ui| { ui.horizontal_top(|ui| {
            if self.form { self.password_card(ui); }
            else if self.privacy { glass().show(ui, |ui| { egui::ScrollArea::vertical().max_height((screen.height() - 520.0).max(180.0)).show(ui, |ui| for l in self.checks.lines() {
                let c = if l.starts_with("FAIL") { RED } else if l.starts_with("PASS") { GREEN } else { GOLD }; ui.label(RichText::new(l).color(c).size(14.0)); }); }); }
        }); });
        egui::Area::new("shelf".into()).anchor(Align2::CENTER_BOTTOM, edge(0.0, -96.0)).show(ctx, |ui| { glass().show(ui, |ui| { ui.horizontal(|ui| {
            if app(ui, Icon::Salon, "Kizzy Salon", "Refine and learn", Color32::from_rgb(142, 58, 190)) { self.open("Kizzy Salon", "/opt/kizzy/kizzy-dashboard", &[]); }
            if app(ui, Icon::Build, "Endymion", "ENDYMION ENGINEER builds things", Color32::from_rgb(20, 120, 140)) { self.open("Endymion", "/usr/bin/endymion", &[]); }
            if app(ui, Icon::Terminal, "Terminal", "Type commands, /help shows the menu", Color32::from_rgb(38, 42, 58)) { self.open("Terminal", "/usr/bin/foot", &[]); }
            if app(ui, Icon::Shield, "Privacy", "See the security checks", Color32::from_rgb(22, 132, 84)) { self.privacy = !self.privacy || self.form; self.form = false; self.checks = std::fs::read_to_string("/run/tyronne-report/checks").unwrap_or("The checks have not finished yet.".into()); }
            if app(ui, Icon::Key, "Password", "Change your password", Color32::from_rgb(178, 122, 30)) { self.form = !self.form; self.privacy = false; self.said.clear(); }
            if app(ui, Icon::Picture, "Backdrop", "Switch the picture behind", Color32::from_rgb(40, 104, 190)) { self.pick = (self.pick + 1) % BACKDROPS.len(); self.back = None; let _ = std::fs::write(PICK, self.pick.to_string()); }
            for (name, color, run) in shipped() { if tile(ui, &name, color) { self.open(&name, &run, &[]); } }
        }); }); });
        egui::Area::new("dock".into()).anchor(Align2::CENTER_BOTTOM, edge(0.0, -14.0)).show(ctx, |ui| { glass().inner_margin(8.0).show(ui, |ui| { ui.horizontal(|ui| {
            if let Some(w) = self.sure {
                ui.label(RichText::new(match w { "poweroff" => "Turn off?", "reboot" => "Restart?", _ => "Log out?" }).size(17.0).color(TEXT));
                if ui.button(RichText::new("Yes").size(17.0).color(GOLD)).clicked() { self.sure = None; self.leave(w); }
                if ui.button(RichText::new("No").size(17.0)).clicked() { self.sure = None; }
            } else {
                if dock(ui, Icon::Terminal, "Terminal") { self.open("Terminal", "/usr/bin/foot", &[]); }
                ui.separator();
                if dock(ui, Icon::Exit, "Log out") { self.sure = Some("logout"); }
                if dock(ui, Icon::Restart, "Restart") { self.sure = Some("reboot"); }
                if dock(ui, Icon::Power, "Turn off") { self.sure = Some("poweroff"); }
            }
            if !self.note.is_empty() { ui.separator(); ui.label(RichText::new(&self.note).color(DIM)); }
        }); }); });
    }
}
/// The screen saver: the animated logo drifting on black, so nothing burns into the screen. Any key or move ends it.
struct Saver { logo: Option<Logo>, since: std::time::Instant }
impl eframe::App for Saver {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let t = self.since.elapsed().as_secs_f32();
        let used = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. } | egui::Event::Text(_))) || i.pointer.delta().length() > 2.0);
        if used && t > 1.0 { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        ctx.set_cursor_icon(egui::CursorIcon::None);
        let s = ctx.screen_rect(); let p = ctx.layer_painter(egui::LayerId::background()); p.rect_filled(s, CornerRadius::ZERO, Color32::BLACK);
        if let Some(l) = &mut self.logo { l.frame(ctx); if let Some(tex) = &l.tex {
            let size = vec2(s.width() * 0.5, s.width() * 0.145); let room = s.size() - size;
            let at = pos2(s.left() + room.x * (0.5 + 0.45 * (t / 47.0).sin()), s.top() + room.y * (0.5 + 0.45 * (t / 31.0).sin()));
            p.image(tex.id(), Rect::from_min_size(at, size), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } }
    }
}
fn main() -> eframe::Result {
    if std::env::args().nth(1).as_deref() == Some("--saver") {
        let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Screen saver").with_app_id("tysaver").with_fullscreen(true).with_decorations(false), ..Default::default() };
        return eframe::run_native("tysaver", opts, Box::new(|_| Ok(Box::new(Saver { logo: Logo::new(), since: std::time::Instant::now() }))));
    }
    // One hour without a key or a mouse move; the file is there for anyone who wants another time
    let after = std::fs::read_to_string("/home/tyronne/.screensaver-seconds").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(3600u32);
    std::thread::spawn(move || idle::watch(after));
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Tyronne OS").with_app_id("tyhome").with_maximized(true).with_decorations(false), ..Default::default() };
    eframe::run_native("tyhome", opts, Box::new(|cc| {
        let mut v = egui::Visuals::dark(); v.panel_fill = Color32::from_rgb(13, 8, 21);
        cc.egui_ctx.set_theme(egui::Theme::Dark); cc.egui_ctx.set_visuals(v);
        let name = std::fs::read_to_string("/etc/passwd").unwrap_or_default().lines().find(|l| l.starts_with("tyronne:")).and_then(|l| l.split(':').nth(4)).unwrap_or("").to_string();
        let pick = std::fs::read_to_string(PICK).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        Ok(Box::new(Home { show: true, logo: Logo::new(), form: std::path::Path::new(TEMP).exists(), name, pick, ..Default::default() }))
    }))
}
