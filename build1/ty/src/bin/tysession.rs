//! Starts the desktop, and never leaves a black screen: NVIDIA or Intel first,
//! then plain drawing without the graphics card, then a text screen.
use std::process::Command;
use std::time::{Duration, Instant};
use ty::*;

/// Runs the desktop. Once the person asks to leave, it gets 3 seconds to close by itself.
fn desktop(env: &[(&str, &str)]) -> std::io::Result<bool> {
    let mut c = Command::new("/usr/bin/labwc").args(["-C", "/etc/tyronne/labwc", "-s", "/usr/bin/tyhome"]).envs(env.iter().copied()).spawn()?; let mut asked: Option<Instant> = None;
    loop {
        if let Some(s) = c.try_wait()? { return Ok(s.success() || asked.is_some()); }
        if asked.is_none() && std::path::Path::new("/run/tyronne-action/next").exists() { asked = Some(Instant::now()); }
        if asked.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) { eprintln!("tysession: the desktop did not close by itself"); let _ = c.kill(); let _ = c.wait(); return Ok(true); }
        std::thread::sleep(Duration::from_millis(100));
    }
}
/// Nothing typed before the password screen is back may show up.
fn quiet() { unsafe { let mut t: libc::termios = std::mem::zeroed(); if libc::tcgetattr(0, &mut t) == 0 { t.c_lflag &= !libc::ECHO; libc::tcsetattr(0, libc::TCSANOW, &t); } } }
fn main() {
    let safe = cmdline_has("tyronne.safe");
    let tries: &[(&str, &[(&str, &str)])] = &[
        ("graphics card", &[]),
        ("simple drawing", &[("WLR_RENDERER", "pixman"), ("WLR_NO_HARDWARE_CURSORS", "1"), ("LIBGL_ALWAYS_SOFTWARE", "1")]),
    ];
    for (name, env) in tries.iter().skip(usize::from(safe)) {
        eprintln!("tysession: trying {name}");
        let t = Instant::now();
        let r = desktop(env);
        eprintln!("tysession: {name} ended: {r:?}");
        if matches!(&r, Ok(true)) || t.elapsed() > Duration::from_secs(20) { quiet(); return; }
    }
    println!("\x1b[2J\x1b[H\n   {GOLD}TYRONNE OS{PLAIN}\n\n   The desktop could not start, so this is the text screen.\n   Your files are safe. Type help for commands, or exit to log out.\n");
    if let Ok(k) = std::fs::read_to_string("/home/tyronne/RECOVERY-KEY.txt") { println!("   Your recovery key, write it on paper: {GOLD}{k}{PLAIN}\n"); }
    let _ = Command::new("/usr/bin/tysh").status();
}
