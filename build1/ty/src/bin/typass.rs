//! Root helper that changes the password of the drive and of the login together. Only the person's own
//! programs can reach it, the old password is always needed, and wrong guesses are slowed down.
use std::ffi::{c_char, CStr};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;
use ty::vault::{self, read, run};
use ty::*;
#[allow(dead_code)] mod person { use super::*; include!("../person.rs"); pub fn make(p: &str) -> Option<String> { new_hash(p) } pub fn check(p: &str, h: &str) -> bool { hash(p, h).is_some_and(|x| x == h) } }

fn save(at: &str, h: &str) -> io::Result<()> { let n = format!("{at}.new"); fs::write(&n, "")?; fs::set_permissions(&n, fs::Permissions::from_mode(0o600))?; let mut f = fs::OpenOptions::new().write(true).open(&n)?; f.write_all(h.as_bytes())?; f.sync_all()?; fs::rename(&n, at) }
fn change(old: &str, new: &str) -> Result<(), String> {
    pass::acceptable(old, new)?; let h = person::make(new).ok_or("The new password could not be prepared. Your old password still works.")?;
    if !cmdline_has("tyronne.disk") { let at = "/etc/tyronne/password"; if !person::check(old, &read(at)) { return Err("The old password is not right.".into()); } return save(at, &h).map_err(|e| format!("It could not be saved: {e}")); }
    if !vault::mounted("/data") { return Err("The encrypted storage is not open.".into()); }
    let dev = vault::partition("TYDATA").ok_or("The encrypted storage is missing.")?; let test = |p: &str| run("/usr/sbin/cryptsetup", &["open", "--test-passphrase", "--key-slot", "0", "--key-file", "-", &dev], Some(p.as_bytes()));
    test(old).map_err(|_| "The old password is not right.")?;
    // cryptsetup writes the new lock first and only then drops the old one, so a power cut can't lock anyone out
    let (k, n) = ("/run/tyronne/pk", "/run/tyronne/pn"); let r = (|| { let s = |e: io::Error| e.to_string();
        for (f, v) in [(k, old), (n, new)] { fs::write(f, "").map_err(s)?; fs::set_permissions(f, fs::Permissions::from_mode(0o600)).map_err(s)?; fs::write(f, v).map_err(s)?; }
        run("/usr/sbin/cryptsetup", &["luksChangeKey", "--batch-mode", "--key-slot", "0", "--key-file", k, &dev, n], None).map(|_| ()) })();
    for f in [k, n] { let _ = fs::remove_file(f); }
    if test(new).is_err() { return Err(format!("It was not changed. Your old password still works. {}", r.err().unwrap_or_default())); }
    save("/data/system/password", &h).map_err(|e| format!("The drive has the new password, but the login could not be updated: {e}. Restart the computer and use the new one."))?;
    let _ = fs::remove_file(pass::TEMP); unsafe { libc::sync(); } Ok(())
}
/// The owner's sudo: "password, terminal, folder, command", run as root on that same terminal.
fn sudo(mut s: UnixStream, q: &str) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt; let w: Vec<&str> = q.split('\0').collect();
    if w.len() < 4 || !person::check(w[0], &read(if cmdline_has("tyronne.disk") { "/data/system/password" } else { "/etc/tyronne/password" })) { std::thread::sleep(Duration::from_secs(3)); return s.write_all(b"1 sudo: that is not the password\n"); }
    if !w[1].starts_with("/dev/pts/") || fs::metadata(w[1])?.uid() != 1000 { return s.write_all(b"1 sudo: it needs to be typed in a terminal\n"); }
    let tty = fs::OpenOptions::new().read(true).write(true).open(w[1])?;
    let r = std::process::Command::new(w[3]).args(&w[4..]).current_dir(w[2]).env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin").env("HOME", "/root").stdin(tty.try_clone()?).stdout(tty.try_clone()?).stderr(tty).status();
    match r { Ok(x) => s.write_all(format!("{} ", x.code().unwrap_or(1)).as_bytes()), Err(e) => s.write_all(format!("1 sudo: {e}\n").as_bytes()) }
}
fn serve(mut s: UnixStream) -> io::Result<()> {
    let mut c: libc::ucred = unsafe { std::mem::zeroed() }; let mut l = std::mem::size_of::<libc::ucred>() as u32;
    if unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut c as *mut _ as _, &mut l) } != 0 || c.uid != 1000 { return Ok(()); }
    s.set_read_timeout(Some(Duration::from_secs(5)))?; let mut t = String::new(); (&mut s).take(8192).read_to_string(&mut t)?;
    if let Some(q) = t.strip_prefix("\u{1}sudo\0") { return sudo(s, q); }
    let mut w = t.lines(); let (old, new) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    match change(old, new) { Ok(()) => s.write_all(b"OK"), Err(e) => { std::thread::sleep(Duration::from_secs(3)); s.write_all(e.as_bytes()) } }
}
fn main() -> io::Result<()> {
    let _ = fs::remove_file(pass::SOCKET); unsafe { libc::umask(0o177); } let l = UnixListener::bind(pass::SOCKET)?; std::os::unix::fs::chown(pass::SOCKET, Some(1000), Some(1000))?;
    for s in l.incoming().flatten() { std::thread::spawn(move || { let _ = serve(s); }); } Ok(())
}
