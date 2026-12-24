//! The Settings card: date and time, screen, password, privacy, this computer and the keyboard.
use super::*;

#[derive(Default)]
pub struct ClockSet { month: String, day: String, year: String, hour: String, minute: String, pm: bool, filled: bool }
const ZONES: [(&str, &str); 6] = [("New Orleans, Chicago", "America/Chicago"), ("New York", "America/New_York"), ("Denver", "America/Denver"), ("Los Angeles", "America/Los_Angeles"), ("London", "Europe/London"), ("Universal time", "Etc/UTC")];
const TABS: [&str; 6] = ["Date and time", "Screen", "Password", "Privacy", "This computer", "Keyboard"];
const KEYS: &str = "Super is the Windows key.\nSuper+Enter  Terminal\nSuper+E  Endymion\nSuper+K  Kizzy Salon\nSuper+Q  close the window\nSuper+H  tuck the window away\nSuper+Up, Left, Right  full or half screen\nSuper+M  menu\nAlt+Tab  next window\n1 to 4 on this screen  open the icons\nTab and Space  move and press inside Settings\nEsc  close Settings";

/// Asks the root helper to change something on the computer.
fn set(what: &str, value: &str) -> Result<(), String> {
    use std::io::{Read, Write}; let e = |x: std::io::Error| format!("The settings helper did not answer: {x}");
    let mut s = std::os::unix::net::UnixStream::connect("/run/tyronne/password.sock").map_err(e)?; let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    s.write_all(format!("\u{1}set\0{what}\0{value}").as_bytes()).map_err(e)?; s.shutdown(std::net::Shutdown::Write).map_err(e)?;
    let mut r = String::new(); s.read_to_string(&mut r).map_err(e)?; if r == "OK" { Ok(()) } else { Err(r) }
}
/// The typed local date and time as seconds since 1970, or nothing if there is no such moment.
pub fn moment(month: &str, day: &str, year: &str, hour: &str, minute: &str, pm: bool) -> Option<i64> {
    let n = |s: &str, from: i32, to: i32| s.trim().parse::<i32>().ok().filter(|v| (from..=to).contains(v));
    let (mo, d, y, h, mi) = (n(month, 1, 12)?, n(day, 1, 31)?, n(year, 2024, 2090)?, n(hour, 1, 12)?, n(minute, 0, 59)?);
    let mut m: libc::tm = unsafe { std::mem::zeroed() };
    m.tm_year = y - 1900; m.tm_mon = mo - 1; m.tm_mday = d; m.tm_hour = h % 12 + if pm { 12 } else { 0 }; m.tm_min = mi; m.tm_isdst = -1;
    let t = unsafe { libc::mktime(&mut m) };
    (t > 0 && m.tm_mday == d && m.tm_mon == mo - 1).then_some(t as i64)
}
impl ClockSet {
    fn fill(&mut self) {
        let mut m: libc::tm = unsafe { std::mem::zeroed() }; unsafe { let t = libc::time(std::ptr::null_mut()); libc::localtime_r(&t, &mut m); }
        *self = ClockSet { month: (m.tm_mon + 1).to_string(), day: m.tm_mday.to_string(), year: (m.tm_year + 1900).to_string(), hour: ((m.tm_hour + 11) % 12 + 1).to_string(), minute: format!("{:02}", m.tm_min), pm: m.tm_hour >= 12, filled: true };
    }
}
fn read(p: &str) -> String { std::fs::read_to_string(p).unwrap_or_default().trim().to_string() }
fn computer() -> Vec<(String, String)> {
    let mem = read("/proc/meminfo"); let kb = |k: &str| mem.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1048576.0;
    let mut v = vec![("Memory".to_string(), format!("{:.1} GB free of {:.1} GB", kb("MemAvailable"), kb("MemTotal")))];
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c"/home/tyronne".as_ptr(), &mut s) } == 0 { let g = |b: u64| b as f64 * s.f_frsize as f64 / 1e9; v.push(("Your storage".into(), format!("{:.0} GB free of {:.0} GB", g(s.f_bavail as u64), g(s.f_blocks as u64)))); }
    let bat = read("/sys/class/power_supply/BAT0/capacity"); if !bat.is_empty() { v.push(("Battery".into(), format!("{bat}% ({})", read("/sys/class/power_supply/BAT0/status")))); }
    if let Ok(t) = read("/sys/class/thermal/thermal_zone0/temp").parse::<i64>() { v.push(("Temperature".into(), format!("{} C", t / 1000))); }
    v.push(("System core".into(), read("/proc/sys/kernel/osrelease"))); v
}
fn light() -> Option<u32> {
    let d = std::fs::read_dir("/sys/class/backlight").ok()?.flatten().next()?.path();
    let n = |f: &str| std::fs::read_to_string(d.join(f)).ok()?.trim().parse::<u64>().ok();
    Some((n("brightness")? * 100 / n("max_brightness")?.max(1)) as u32)
}
impl Home {
    pub fn settings_card(&mut self, ui: &mut egui::Ui) {
        let tall = (ui.ctx().screen_rect().height() - 460.0).max(260.0);
        ui.horizontal_top(|ui| {
            glass().show(ui, |ui| { ui.set_width(150.0); ui.vertical(|ui| {
                ui.label(RichText::new("Settings").size(20.0).color(GOLD).strong()); ui.add_space(6.0);
                for (n, name) in TABS.iter().enumerate() { if ui.selectable_label(self.tab == n, RichText::new(*name).size(17.0)).clicked() { self.tab = n; self.said.clear(); self.clock_set = Default::default(); if n == 3 { self.checks = std::fs::read_to_string("/run/tyronne-report/checks").unwrap_or("The checks have not finished yet.".into()); } } }
                ui.add_space(6.0); if ui.button("Close (Esc)").clicked() { self.settings = false; }
            }); });
            if self.tab == 2 { self.password_card(ui); return; }
            glass().show(ui, |ui| { ui.set_width(430.0); egui::ScrollArea::vertical().max_height(tall).show(ui, |ui| { ui.vertical(|ui| match self.tab {
                0 => self.date_page(ui),
                1 => self.screen_page(ui),
                3 => for l in self.checks.lines() { let c = if l.starts_with("FAIL") { RED } else if l.starts_with("PASS") { GREEN } else { GOLD }; ui.label(RichText::new(l).color(c).size(14.0)); },
                4 => for (k, v) in computer() { ui.label(RichText::new(k).color(DIM)); ui.label(RichText::new(v).color(TEXT).size(17.0)); ui.add_space(6.0); },
                _ => { ui.label(RichText::new(KEYS).color(TEXT).size(15.0)); }
            }); }); });
        });
    }
    fn date_page(&mut self, ui: &mut egui::Ui) {
        if !self.clock_set.filled { self.clock_set.fill(); }
        let c = &mut self.clock_set;
        let field = |ui: &mut egui::Ui, name: &str, v: &mut String, wide: f32| { ui.vertical(|ui| { ui.label(RichText::new(name).color(DIM).size(13.0)); ui.add(egui::TextEdit::singleline(v).desired_width(wide).char_limit(4).font(FontId::proportional(20.0))); }); };
        ui.horizontal(|ui| { field(ui, "Month", &mut c.month, 50.0); field(ui, "Day", &mut c.day, 50.0); field(ui, "Year", &mut c.year, 70.0); });
        ui.horizontal(|ui| { field(ui, "Hour", &mut c.hour, 50.0); field(ui, "Minute", &mut c.minute, 50.0); ui.selectable_value(&mut c.pm, false, "AM"); ui.selectable_value(&mut c.pm, true, "PM"); });
        ui.add_space(6.0);
        if ui.button(RichText::new("Set date and time").size(17.0)).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.said = match moment(&c.month, &c.day, &c.year, &c.hour, &c.minute, c.pm) { None => "There is no such date or time.".into(), Some(t) => match set("time", &t.to_string()) { Ok(()) => "The clock is set.".into(), Err(e) => e } };
        }
        ui.label(RichText::new(&self.said).color(GOLD)); ui.separator(); ui.label(RichText::new("Time zone").color(DIM));
        let now = std::fs::read_link("/etc/localtime").map(|p| p.display().to_string()).unwrap_or_default();
        for (name, zone) in ZONES { if ui.selectable_label(now.ends_with(zone), name).clicked() { match set("zone", zone) { Ok(()) => { self.clock_set.filled = false; self.said = format!("Time zone: {name}"); } Err(e) => self.said = e } } }
    }
    fn screen_page(&mut self, ui: &mut egui::Ui) {
        if let Some(mut now) = light() { ui.label(RichText::new("Brightness").color(DIM)); if ui.add(egui::Slider::new(&mut now, 5..=100).suffix("%")).changed() { if let Err(e) = set("light", &now.to_string()) { self.said = e; } } ui.add_space(10.0); }
        ui.label(RichText::new("Backdrop").color(DIM));
        if ui.button("Next picture").clicked() { self.pick = (self.pick + 1) % BACKDROPS.len(); self.back = None; let _ = std::fs::write(PICK, self.pick.to_string()); }
        ui.add_space(10.0); ui.label(RichText::new("Screen saver starts after (from your next login)").color(DIM));
        ui.horizontal(|ui| for (name, s) in [("5 min", 300), ("15 min", 900), ("30 min", 1800), ("1 hour", 3600)] { if ui.selectable_label(self.saver == s, name).clicked() { self.saver = s; let _ = std::fs::write("/home/tyronne/.screensaver-seconds", s.to_string()); } });
        ui.label(RichText::new(&self.said).color(GOLD));
    }
}

#[cfg(test)]
mod tests {
    #[test] fn dates() {
        std::env::set_var("TZ", "America/Chicago");
        assert_eq!(super::moment("12", "23", "2026", "6", "42", true), Some(1798072920));
        assert_eq!(super::moment("2", "30", "2026", "6", "42", true), None);
        assert_eq!(super::moment("13", "1", "2026", "6", "0", false), None);
        assert_eq!(super::moment("1", "1", "2026", "12", "00", false), Some(1767247200));
    }
}
