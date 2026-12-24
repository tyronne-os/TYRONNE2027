//! The only way in: one person, one typed password, on this computer's own screen.
use std::ffi::{c_char, CStr};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::Duration;
use ty::vault::{self, read, MAP};
use ty::*;

include!("../person.rs");
fn store() -> &'static str { if cmdline_has("tyronne.disk") { "/data/system/password" } else { "/etc/tyronne/password" } }

fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0 }

fn head() { page(""); }

fn choose() -> String {
    head();
    println!("   Choose your password. You will type it each time you log in.\n   Nothing shows on screen while you type.\n");
    loop {
        let a = ask("   New password: ");
        if a.chars().count() < 6 { println!("   Please use at least 6 characters.\n"); continue; }
        if a != ask("   Type it again: ") { println!("   Those did not match. Try again.\n"); continue; }
        match new_hash(&a) {
            Some(h) => {
                let _ = fs::create_dir_all("/etc/tyronne");
                let _ = fs::write(store(), &h).and_then(|_| fs::set_permissions(store(), fs::Permissions::from_mode(0o600)));
                return h;
            }
            None => println!("   The password could not be saved. Try again.\n"),
        }
    }
}

/// Carries out a waiting "turn off" or "restart". Closing the desktop resets the screen, so printing
/// can fail here: ask systemd first, forget the request only once it is accepted, and print last.
/// main() also calls this at start, in case this program was restarted before it got here.
fn leave() {
    let act = "/run/tyronne-action/next";
    let (say, verb) = match fs::read_to_string(act).unwrap_or_default().trim() {
        "poweroff" => ("Turning off. Goodbye.", "poweroff"), "reboot" => ("Restarting.", "reboot"), _ => { let _ = fs::remove_file(act); return } };
    let ok = Command::new("/usr/bin/systemctl").args(["--no-block", verb]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let _ = fs::remove_file(act);
    if !ok { return; }
    let _ = write!(io::stdout(), "\x1b[0m\x1b[2J\x1b[H\n\n   {GOLD}T Y R O N N E   O S{PLAIN}\n\n   {say}\n");
    let _ = io::stdout().flush();
    std::thread::sleep(Duration::from_secs(60));
}
/// Installed computer: opens the encrypted storage, then compares every start file, its size and the
/// firmware with the record made at install. A difference is shown before anyone types a login password.
/// Test builds only: plants harmless stand-ins for real attacks, so the self-test can prove it finds them.
#[cfg(feature = "fault")]
fn plant() {
    use std::io::{Seek, SeekFrom};
    let _ = ty::disk::set_var("Driver0001", &[1, 0, 0, 0, 0, 0, 0, 0]);
    let _ = fs::copy("/usr/bin/sleep", "/usr/bin/rogue"); let _ = Command::new("/usr/bin/rogue").arg("9999").spawn();
    let _ = Command::new("/usr/bin/sleep").arg("9999").env("LD_PRELOAD", "/usr/lib/x86_64-linux-gnu/libm.so.6").spawn();
    let _ = fs::copy("/usr/lib/x86_64-linux-gnu/libm.so.6", "/etc/evil.so"); let _ = Command::new("/usr/bin/sleep").arg("9998").env("LD_PRELOAD", "/etc/evil.so").spawn();
    if let Ok(mut f) = fs::OpenOptions::new().write(true).open("/run/tyronne/modules/03-rust.sb") { let _ = f.seek(SeekFrom::End(-1)); let _ = f.write_all(b"X"); }
}
/// True when the person has just typed the password, so it isn't asked twice.
fn unlock() -> bool {
    if vault::mounted("/data") { return false; }
    let mut typed = fs::remove_file("/run/tyronne/opened").is_ok(); let mut by_key = None;
    let Some(dev) = vault::partition("TYDATA") else { head(); put("   The encrypted storage is missing from the drive.\n   Start your Tyronne OS stick to repair or reinstall.\n"); loop { std::thread::sleep(Duration::from_secs(60)); } };
    head(); let mut wrong = 0u64;
    if let Some(d) = vault::partition("TYSTART") { if vault::mount_esp(&d, false).is_ok() { let k = fs::read_to_string(format!("{}/tyronne/auto.key", vault::ESP)).unwrap_or_default(); let _ = vault::umount(vault::ESP);
        if !k.is_empty() && vault::open(&dev, k.trim()).is_ok() { typed = true; let _ = fs::write("/run/tyronne/auto", ""); } } }
    while !std::path::Path::new(MAP).exists() {
        let p = ask_seen("   Password (or recovery key): "); put("   Opening...\n");
        if vault::open(&dev, &p).is_ok() { typed = true; if vault::tidy_key(&p).len() == 40 { by_key = Some(vault::tidy_key(&p)); } break; }
        wrong += 1; put("   That did not open it.\n\n"); std::thread::sleep(Duration::from_secs((wrong * 2).min(30)));
    }
    put("   Opened. Checking for tampering...\n");
    if let Err(e) = vault::mount_data() { put(&format!("   {e}\n   Your files have not been touched. Start your stick for help.\n")); loop { std::thread::sleep(Duration::from_secs(60)); } }
    let rec = read("/data/system/record");
    let mut files = vec![];
    let mut bad = match vault::partition("TYSTART") { Some(d) => match vault::mount_esp(&d, false) { Ok(()) => { files = vault::file_record(vault::ESP); let r = vault::compare(&rec, &files); let _ = vault::umount(vault::ESP); r } Err(e) => vec![e] }, None => vec!["the start partition is missing".into()] };
    if rec.is_empty() { bad.push("the tamper record is missing".into()); }
    bad.extend(vault::compare_facts(&rec, &vault::facts()));
    let _ = fs::create_dir_all("/run/tyronne-report"); let _ = fs::write("/run/tyronne-report/tamper", if bad.is_empty() { "OK\n".into() } else { bad.join("\n") });
    for (a, b, x) in [("/data/home", "/home/tyronne", false), ("/data/models", "/data/models", true)] { if let Err(e) = vault::bind(a, b, x) { put(&format!("   {b} did not open: {e}\n")); } }
    let zone = read("/data/system/timezone"); let zone = zone.trim();
    if !zone.is_empty() && !zone.contains("..") && std::path::Path::new("/usr/share/zoneinfo").join(zone).is_file() { let _ = fs::remove_file("/etc/localtime"); let _ = std::os::unix::fs::symlink(format!("/usr/share/zoneinfo/{zone}"), "/etc/localtime"); }
    if std::path::Path::new("/data/system/swap").exists() { let _ = vault::run("/usr/sbin/swapon", &["-p", "10", "/data/system/swap"], None); }
    #[cfg(feature = "fault")] if cmdline_has("tyronne.plant") { plant(); }
    let _ = Command::new("/usr/bin/systemctl").args(["--no-block", "restart", "tyronne-check.service"]).status();
    if !bad.is_empty() {
        put(&format!("\n   {GOLD}WARNING: something changed since Tyronne OS was installed.{PLAIN}\n\n")); for b in &bad { put(&format!("   - {b}\n")); }
        put("\n   If you did not change this yourself, turn the computer off and don't log in.\n   Type YES to continue this once, or TRUST if you made this change yourself (a BIOS update, for example).\n");
        loop { match ask_seen("   > ").trim() {
            "YES" => break,
            "TRUST" if !files.is_empty() => { if let Err(e) = vault::write_record("/data/system/record", &files) { put(&format!("   Could not save that: {e}\n")); } break }
            _ => {} } }
        let mut f = fs::OpenOptions::new().append(true).create(true).open("/data/system/logs/tamper.txt").ok(); if let Some(f) = &mut f { let _ = writeln!(f, "accepted by the user: {}", bad.join("; ")); }
    }
    // Came in with the paper key: the password is lost, so choose a new one. The paper key stays the same.
    if let Some(k) = by_key { if !hash(&k, &read(store())).is_some_and(|h| same(&h, &read(store()))) {
        put("\n   Opened with the recovery key. Choose a new password.\n\n"); let p = ask_twice("   New password: ", 8);
        if let Err(e) = vault::new_password(&dev, &k, &p) { put(&format!("   The new password could not be saved: {e}\n   Your recovery key still works.\n")); std::thread::sleep(Duration::from_secs(8)); }
        else if let Some(h) = new_hash(&p) { let _ = fs::write(store(), h).and_then(|_| fs::set_permissions(store(), fs::Permissions::from_mode(0o600))); } } }
    typed
}
/// The installer runs in this program's place. If it ever crashes it is not started over and over.
fn installer() -> ! {
    use std::os::unix::process::CommandExt; let c = "/run/tyronne/installer-runs"; let n = read(c).parse::<u32>().unwrap_or(0) + 1; let _ = fs::write(c, n.to_string());
    if n <= 2 { let e = Command::new("/usr/bin/tyinstall").exec(); put(&format!("   The installer did not start: {e}\n")); }
    page(""); put("   The installer stopped by itself, so I won't keep trying.\n   The story so far is in tyronne-log on the stick. Hold the power button to turn off.\n"); loop { std::thread::sleep(Duration::from_secs(60)); }
}
/// Lets the start animation finish under the maker's logo. Never waits more than 9 seconds.
fn start_logo_done() {
    let on = || fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| read(e.path().join("comm").to_str().unwrap_or("")) == "tylogo" && fs::read(e.path().join("cmdline")).is_ok_and(|c| c.starts_with(b"@tylogo\0boot")));
    for _ in 0..90 { if !on() { break; } std::thread::sleep(Duration::from_millis(100)); }
}
/// When the desktop ends, the kernel hangs up this screen for everyone who had it open. Open it afresh.
fn screen_again() {
    use std::os::fd::AsRawFd; for _ in 0..30 { if let Ok(t) = fs::OpenOptions::new().read(true).write(true).open("/dev/tty1") { unsafe { for f in 0..3 { libc::dup2(t.as_raw_fd(), f); } libc::tcflush(0, libc::TCIFLUSH); } return; } std::thread::sleep(Duration::from_millis(100)); }
}
fn first_start() -> bool { let Some(d) = vault::partition("TYSTART") else { return false }; if vault::mounted("/data") || std::path::Path::new(MAP).exists() || vault::mount_esp(&d, false).is_err() { return false; } let y = std::path::Path::new(&format!("{}/first-start", vault::ESP)).exists(); let _ = vault::umount(vault::ESP); y }
fn main() {
    echo(false); let _ = fs::write("/run/tyronne/logo-stop", ""); start_logo_done();
    if cmdline_has("tyronne.install") { installer() }
    leave();
    let mut typed = false;
    if cmdline_has("tyronne.disk") { if first_start() { installer() } typed = unlock(); }
    let mut stored = fs::read_to_string(store()).unwrap_or_default().trim().to_string();
    if stored.is_empty() { stored = choose(); typed = true; }
    loop {
        head();
        put("   Offline. This computer has no network.\n\n");
        let mut wrong = 0u64;
        if !typed && std::path::Path::new("/run/tyronne/auto").exists() { ask_seen("   Press Enter to log in."); typed = true; }
        while !typed {
            let p = ask_seen("   Password: ");
            if hash(&p, &stored).is_some_and(|h| same(&h, &stored)) { break; }
            wrong += 1;
            put("   That is not the password.\n\n");
            std::thread::sleep(Duration::from_secs((wrong * 2).min(30)));
        }
        typed = false; put(&format!("\n   Welcome, {}.\n", read("/etc/passwd").lines().find(|l| l.starts_with("tyronne:")).and_then(|l| l.split(':').nth(4)).unwrap_or("")));
        // systemd starts the desktop as the ordinary user; this program never runs apps as root
        echo(true); logo_off();
        let _ = Command::new("/usr/bin/systemctl").args(["start", "--wait", "tyronne-session.service"]).status();
        screen_again(); echo(false);
        leave();
        let _ = Command::new("/usr/bin/systemctl").args(["reset-failed", "tyronne-session.service"]).status();
    }
}
