//! Root helper that changes the password of the drive and of the login together. Only the person's own
//! programs can reach it, the old password is always needed, and wrong guesses are slowed down.
use std::ffi::{c_char, CStr};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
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
/// The owner's sudo: "password, folder, command", run as root on the caller's own input and output.
static RUNNING: std::sync::Mutex<Vec<(i32, i32)>> = std::sync::Mutex::new(Vec::new());
fn sudo(mut s: UnixStream, q: &str, mut fds: Vec<OwnedFd>, who: i32) -> io::Result<()> {
    use std::os::unix::process::CommandExt; let w: Vec<&str> = q.split('\0').collect();
    if w.len() < 3 || !person::check(w[0], &read(if cmdline_has("tyronne.disk") { "/data/system/password" } else { "/etc/tyronne/password" })) { std::thread::sleep(Duration::from_secs(3)); return s.write_all(b"1 sudo: that is not the password\n"); }
    if fds.len() != 3 { return s.write_all(b"1 sudo: it needs to be typed in a terminal\n"); }
    let (err, out, inp) = (fds.pop().unwrap(), fds.pop().unwrap(), fds.pop().unwrap());
    // Kept in the journal: sudo journalctl -t sudo
    if let Ok(line) = std::ffi::CString::new(format!("in {}: {}", w[1], w[2..].join(" "))) { unsafe { libc::openlog(c"sudo".as_ptr(), 0, libc::LOG_AUTHPRIV); libc::syslog(libc::LOG_NOTICE, c"%s".as_ptr(), line.as_ptr()); } }
    // Its own process group, so that Ctrl+C can reach everything it starts
    let r = std::process::Command::new(w[2]).args(&w[3..]).current_dir(w[1]).env("PATH", "/opt/rust/bin:/usr/sbin:/usr/bin:/sbin:/bin").env("HOME", "/root").env("USER", "root").stdin(inp).stdout(out).stderr(err).process_group(0).spawn();
    let mut k = match r { Ok(k) => k, Err(e) => return s.write_all(format!("1 sudo: {}: {e}\n", w[2]).as_bytes()) };
    let id = k.id() as i32; if let Ok(mut l) = RUNNING.lock() { l.push((who, id)); }
    let code = k.wait().ok().and_then(|x| x.code()).unwrap_or(1); if let Ok(mut l) = RUNNING.lock() { l.retain(|x| x.1 != id); }
    s.write_all(format!("{code} ").as_bytes())
}
/// Settings the owner may change from the desktop: the clock, the time zone and the screen brightness.
const ZONES: [&str; 6] = ["America/Chicago", "America/New_York", "America/Denver", "America/Los_Angeles", "Europe/London", "Etc/UTC"];
fn set(what: &str, v: &str) -> Result<(), String> {
    let e = |x: io::Error| x.to_string();
    match what {
        "time" => {
            let secs: i64 = v.parse().map_err(|_| "That is not a time.")?; if !(1_700_000_000..4_000_000_000).contains(&secs) { return Err("That date is out of range.".into()); }
            let t = libc::timespec { tv_sec: secs, tv_nsec: 0 }; if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &t) } != 0 { return Err(format!("The clock was not changed: {}", io::Error::last_os_error())); }
            // And the laptop's own clock, so it is still right after a restart. It keeps universal time.
            let mut m: libc::tm = unsafe { std::mem::zeroed() }; unsafe { libc::gmtime_r(&t.tv_sec, &mut m) };
            let rtc: [libc::c_int; 9] = [m.tm_sec, m.tm_min, m.tm_hour, m.tm_mday, m.tm_mon, m.tm_year, m.tm_wday, m.tm_yday, 0];
            let f = fs::OpenOptions::new().read(true).open("/dev/rtc0").map_err(|x| format!("Set for now, but the laptop's clock could not be opened: {x}"))?;
            if unsafe { libc::ioctl(f.as_raw_fd(), 0x4024_700a, rtc.as_ptr()) } != 0 { return Err(format!("Set for now, but the laptop's clock did not take it: {}", io::Error::last_os_error())); }
            Ok(())
        }
        "zone" => {
            if !ZONES.contains(&v) { return Err("That time zone is not offered.".into()); }
            let _ = fs::remove_file("/etc/localtime.new"); std::os::unix::fs::symlink(format!("/usr/share/zoneinfo/{v}"), "/etc/localtime.new").map_err(e)?; fs::rename("/etc/localtime.new", "/etc/localtime").map_err(e)?;
            if vault::mounted("/data") { fs::write("/data/system/timezone", v).map_err(e)?; }
            Ok(())
        }
        "light" => {
            let p: u64 = v.parse().map_err(|_| "That is not a brightness.")?; let d = fs::read_dir("/sys/class/backlight").map_err(e)?.flatten().next().ok_or("This screen's brightness cannot be set.")?.path();
            let max: u64 = read(&d.join("max_brightness").display().to_string()).trim().parse().map_err(|_| "This screen's brightness cannot be set.")?;
            fs::write(d.join("brightness"), (max * p.clamp(5, 100) / 100).max(1).to_string()).map_err(e)
        }
        _ => Err("There is no such setting.".into()),
    }
}
/// The first byte of a request. A sudo request brings the caller's input and output with it.
fn first_byte(s: &UnixStream) -> (u8, Vec<OwnedFd>) {
    unsafe {
        let mut byte = [0u8]; let mut iov = libc::iovec { iov_base: byte.as_mut_ptr() as _, iov_len: 1 }; let mut space = [0u64; 8];
        let mut m: libc::msghdr = std::mem::zeroed(); m.msg_iov = &mut iov; m.msg_iovlen = 1; m.msg_control = space.as_mut_ptr() as _; m.msg_controllen = std::mem::size_of_val(&space) as _;
        if libc::recvmsg(s.as_raw_fd(), &mut m, libc::MSG_CMSG_CLOEXEC) != 1 { return (0, vec![]); }
        let (mut fds, mut c) = (vec![], libc::CMSG_FIRSTHDR(&m));
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS { let n = ((*c).cmsg_len as usize - libc::CMSG_LEN(0) as usize) / 4; let d = libc::CMSG_DATA(c) as *const libc::c_int; for i in 0..n { fds.push(OwnedFd::from_raw_fd(std::ptr::read_unaligned(d.add(i)))); } }
            c = libc::CMSG_NXTHDR(&m, c);
        }
        (byte[0], fds)
    }
}
fn serve(mut s: UnixStream) -> io::Result<()> {
    let mut c: libc::ucred = unsafe { std::mem::zeroed() }; let mut l = std::mem::size_of::<libc::ucred>() as u32;
    if unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut c as *mut _ as _, &mut l) } != 0 || c.uid != 1000 { return Ok(()); }
    s.set_read_timeout(Some(Duration::from_secs(5)))?; let (b, fds) = first_byte(&s);
    let mut t = String::new(); (&mut s).take(65536).read_to_string(&mut t)?;
    if b == 2 { return sudo(s, &t, fds, c.pid); }
    let t = format!("{}{t}", b as char);
    if let Some(who) = t.strip_prefix("\u{1}int\0").and_then(|p| p.parse::<i32>().ok()) { if let Ok(l) = RUNNING.lock() { for x in l.iter().filter(|x| x.0 == who) { unsafe { libc::kill(-x.1, libc::SIGINT); } } } return Ok(()); }
    if let Some((what, v)) = t.strip_prefix("\u{1}set\0").and_then(|r| r.split_once('\0')) { return match set(what, v) { Ok(()) => s.write_all(b"OK"), Err(e) => s.write_all(e.as_bytes()) }; }
    let mut w = t.lines(); let (old, new) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    match change(old, new) { Ok(()) => s.write_all(b"OK"), Err(e) => { std::thread::sleep(Duration::from_secs(3)); s.write_all(e.as_bytes()) } }
}
fn main() -> io::Result<()> {
    let _ = fs::remove_file(pass::SOCKET); unsafe { libc::umask(0o177); } let l = UnixListener::bind(pass::SOCKET)?; std::os::unix::fs::chown(pass::SOCKET, Some(1000), Some(1000))?;
    for s in l.incoming().flatten() { std::thread::spawn(move || { let _ = serve(s); }); } Ok(())
}
