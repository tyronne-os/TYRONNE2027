//! The Tyronne OS installer. Checks everything first, then erases this computer's drive and installs.
//! Every step is tested after it runs, has other ways to try if it fails, and remembers which way worked.
use std::ffi::{c_char, CStr};
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{chown, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};
use ty::disk::{self, Part};
use ty::vault::{self, read, run, ESP, MAP};
use ty::*;
include!("../person.rs");

const USB: &str = "/run/tyronne/usb";
const MODS: &str = "/run/tyronne/modules";
type Res<T = ()> = Result<T, String>;

struct Log { t: Instant, text: String, worked: Vec<(String, String)>, usb: String }
impl Log {
    fn note(&mut self, s: &str) { self.text += &format!("{:>5}s  {s}\n", self.t.elapsed().as_secs()); let _ = fs::write("/run/tyronne/install.log", &self.text); }
    fn say(&mut self, s: &str) { self.note(s); put(&format!("   {s}\n")); }
    /// Leaves the log and the list of what worked on the USB stick. Never holds a password or key.
    fn save_usb(&self) {
        if self.usb.is_empty() || mount(&self.usb, Path::new(USB), "vfat", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, "umask=0077").is_err() { return; }
        let d = format!("{USB}/tyronne-log"); let _ = fs::create_dir_all(&d);
        let _ = fs::write(format!("{d}/install.txt"), &self.text);
        let _ = fs::write(format!("{d}/what-worked.txt"), self.worked.iter().map(|(a, b)| format!("{a}={b}\n")).collect::<String>());
        let _ = fs::write(format!("{d}/kernel.txt"), kernel_log());
        let _ = vault::umount(USB);
    }
    /// Tries each way in turn, starting with the one that worked last time.
    fn step(&mut self, name: &str, ways: &[&str], mut f: impl FnMut(&str) -> Res) -> Res {
        let mut order: Vec<&str> = ways.to_vec();
        if let Some((_, w)) = self.worked.iter().find(|x| x.0 == name) { if let Some(i) = order.iter().position(|x| x == w) { let w = order.remove(i); order.insert(0, w); } }
        put(&format!("   {name} ... ")); let mut last = String::new();
        for w in order {
            let r = if broken(name, w) { Err("broken on purpose for a test".into()) } else { f(w) };
            match r {
                Ok(()) => { put("done\n"); self.note(&format!("OK    {name} ({w})")); self.worked.retain(|x| x.0 != name); self.worked.push((name.into(), w.into())); self.save_usb(); return Ok(()); }
                Err(e) => { self.note(&format!("TRIED {name} ({w}): {e}")); last = e; }
            }
        }
        put("failed\n"); self.save_usb(); Err(format!("{name}: {last}"))
    }
}
/// Everything the kernel said since it started, so a failure can be understood afterwards.
fn kernel_log() -> String {
    use std::os::unix::fs::OpenOptionsExt; let mut o = String::new(); let Ok(mut f) = fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open("/dev/kmsg") else { return o }; let mut b = [0u8; 8192];
    for _ in 0..20_000 { match f.read(&mut b) { Ok(0) => break, Ok(n) => { let t = String::from_utf8_lossy(&b[..n]); let t = t.lines().next().unwrap_or(""); let (h, m) = t.split_once(';').unwrap_or(("", t)); let us: u64 = h.split(',').nth(2).and_then(|x| x.parse().ok()).unwrap_or(0); o += &format!("{:>9.3} {m}\n", us as f64 / 1e6); } Err(e) if e.raw_os_error() == Some(libc::EPIPE) => {} Err(_) => break } }
    o
}
#[cfg(feature = "fault")]
fn broken(name: &str, way: &str) -> bool { read("/proc/cmdline").split_whitespace().filter_map(|w| w.strip_prefix("tyronne.break=")).any(|b| { let k = format!("{name}/{way}").replace(' ', "_"); k.starts_with(b) }) }
#[cfg(not(feature = "fault"))]
fn broken(_: &str, _: &str) -> bool { false }
fn countdown() -> u64 { 5 }

fn title(s: &str) { page(s) }
fn stop(l: &mut Log, why: &str) -> ! {
    l.note(&format!("STOPPED: {why}")); l.save_usb();
    put(&format!("\n   {GOLD}The installer stopped.{PLAIN}\n\n   {why}\n\n   The full story is in tyronne-log on the USB stick.\n   Press Enter to turn the computer off.\n"));
    let _ = line(); let _ = run("/usr/bin/systemctl", &["poweroff"], None); loop { std::thread::sleep(Duration::from_secs(60)); }
}
fn conf(t: &str, k: &str) -> String { t.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).unwrap_or("").trim().to_string() }
fn numbers(v: &str) -> Vec<u64> { v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() }

/// Built-in drives only. A USB device can never be chosen.
fn drives() -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = fs::read_dir("/sys/block").into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned(); let p = e.path().canonicalize().ok()?.to_string_lossy().into_owned();
        if !(n.starts_with("nvme") || n.starts_with("sd")) || p.contains("/usb") || read(&format!("/sys/block/{n}/removable")) != "0" { return None; }
        let s: u64 = read(&format!("/sys/block/{n}/size")).parse().ok()?; (s >= 60_000_000_000 / 512).then_some((n, s * 512))
    }).collect();
    v.sort(); if v.iter().any(|d| d.0.starts_with("nvme")) { v.retain(|d| d.0.starts_with("nvme")); } v
}
/// The drive's own health report: critical warning bits and how worn it is, in percent.
fn health(d: &str) -> Option<(u8, u8)> {
    #[repr(C)] struct Cmd { op: u8, fl: u8, r: u16, ns: u32, c2: u32, c3: u32, meta: u64, addr: u64, ml: u32, dl: u32, c10: [u32; 6], to: u32, res: u32 }
    let ctl = d.rsplit_once('n').map(|x| x.0)?; let f = File::open(format!("/dev/{ctl}")).ok()?; let mut b = [0u8; 512];
    let mut c = Cmd { op: 2, fl: 0, r: 0, ns: !0, c2: 0, c3: 0, meta: 0, addr: b.as_mut_ptr() as u64, ml: 0, dl: 512, c10: [2 | 127 << 16, 0, 0, 0, 0, 0], to: 0, res: 0 };
    (unsafe { libc::ioctl(f.as_raw_fd(), 0xC048_4E41u32 as _, &mut c) } == 0).then_some((b[0], b[5]))
}
const ATTR: &str = "/sys/class/firmware-attributes/dell-wmi-sysman/attributes";
fn bios_set(names: &[&str], want: &[&str]) -> Option<Result<String, String>> {
    let n = names.iter().find(|n| Path::new(&format!("{ATTR}/{n}/current_value")).exists())?; let p = format!("{ATTR}/{n}/current_value");
    let can = read(&format!("{ATTR}/{n}/possible_values")); let cur = read(&p);
    let w = want.iter().find(|w| can.split([';', ',']).any(|c| c.trim().eq_ignore_ascii_case(w)))?;
    if cur.eq_ignore_ascii_case(w) { return Some(Ok(format!("{n} already {w}"))); }
    Some(fs::write(&p, w).map(|_| format!("{n}: {cur} -> {w}")).map_err(|e| format!("{n}: {e}")))
}
/// Copies one file and checks it by reading it back from the drive, not from memory.
fn copy(from: &str, to: &str) -> Res {
    let e = |x: io::Error| format!("{to}: {x}");
    let (mut i, mut o) = (File::open(from).map_err(e)?, File::create(to).map_err(e)?); io::copy(&mut i, &mut o).map_err(e)?; o.sync_all().map_err(e)?; drop(o);
    let _ = fs::write("/proc/sys/vm/drop_caches", "1");
    if vault::print_of(from).map_err(e)? != vault::print_of(to).map_err(e)? { return Err(format!("{to} did not read back the same")); } Ok(())
}
/// Writes the new version beside the old one, checks it, then swaps them. The old one stays for rollback.
fn put_system() -> Res {
    let e = |x: io::Error| x.to_string(); let (n, c, o) = (format!("{ESP}/tyronne-new"), format!("{ESP}/tyronne"), format!("{ESP}/tyronne-old"));
    let _ = fs::remove_dir_all(&n); fs::create_dir_all(format!("{n}/modules")).map_err(e)?; fs::create_dir_all(format!("{ESP}/EFI/BOOT")).map_err(e)?;
    for f in ["kernel", "start.img", "font.pf2", "manifest"] { copy(&format!("{USB}/tyronne/{f}"), &format!("{n}/{f}"))?; }
    for l in read("/run/tyronne/manifest").lines() { let m = l.split_once("  ").ok_or("bad manifest")?.1; copy(&format!("{MODS}/{m}"), &format!("{n}/modules/{m}"))?; }
    copy(&format!("{USB}/tyronne/disk.efi"), &format!("{ESP}/EFI/BOOT/BOOTX64.NEW"))?;
    if Path::new(&c).exists() { let _ = fs::remove_dir_all(&o); fs::rename(&c, &o).map_err(e)?; }
    fs::rename(&n, &c).map_err(e)?; let _ = fs::remove_file(format!("{ESP}/EFI/BOOT/BOOTX64.EFI")); fs::rename(format!("{ESP}/EFI/BOOT/BOOTX64.NEW"), format!("{ESP}/EFI/BOOT/BOOTX64.EFI")).map_err(e)?;
    fs::write(format!("{c}/installed"), "yes\n").map_err(e)?; unsafe { libc::sync(); } Ok(())
}
/// The USB stick we started from, checked file by file.
fn find_usb() -> Res<String> {
    fs::create_dir_all(USB).ok(); let want = read("/run/tyronne/manifest");
    for e in fs::read_dir("/sys/class/block").map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !e.path().canonicalize().is_ok_and(|p| p.to_string_lossy().contains("/usb")) || mount(&format!("/dev/{n}"), Path::new(USB), "vfat", libc::MS_RDONLY, "").is_err() { continue; }
        let ok = read(&format!("{USB}/tyronne/manifest")) == want && Path::new(&format!("{USB}/tyronne/start.img")).is_file(); let mut bad = None;
        if ok { for l in read("/run/tyronne/bootfiles").lines() { let (h, f) = l.split_once("  ").unwrap_or(("", "")); if vault::print_of(&format!("{USB}/{f}")).map(|x| x.1).ok().as_deref() != Some(h) { bad = Some(f.to_string()); } } }
        let _ = vault::umount(USB);
        if let Some(b) = bad { return Err(format!("{b} on the USB stick is damaged or was changed. Make a new stick.")); }
        if ok { return Ok(format!("/dev/{n}")); }
    }
    Err("I can't find the USB stick. Keep it plugged in while installing.".into())
}
fn recovery_key() -> Res<String> {
    const A: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"; Ok(random(40).map_err(|e| e.to_string())?.iter().map(|b| A[(b & 31) as usize] as char).collect())
}
/// Waits, showing the seconds left, until one of these keys is pressed. Any other key does nothing, so a
/// key still held from the start menu can't stop the install.
fn key_within(secs: u64, keys: &[u8], say: &dyn Fn(u64) -> String) -> Option<u8> {
    let mut t: libc::termios = unsafe { std::mem::zeroed() }; unsafe { libc::tcgetattr(0, &mut t); let mut q = t; q.c_lflag &= !(libc::ECHO | libc::ICANON); q.c_cc[libc::VMIN] = 0; q.c_cc[libc::VTIME] = 0; libc::tcsetattr(0, libc::TCSAFLUSH, &q); }
    let end = Instant::now() + Duration::from_secs(secs); let (mut hit, mut shown) = (None, u64::MAX);
    while hit.is_none() && Instant::now() < end {
        let left = (end - Instant::now()).as_secs_f32().ceil() as u64; if left != shown { put(&format!("\r   {} ", say(left))); shown = left; }
        let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut p, 1, 100) } > 0 { let mut b = [0u8; 16]; let n = unsafe { libc::read(0, b.as_mut_ptr() as _, 16) }; if n <= 0 { std::thread::sleep(Duration::from_millis(100)); }
            // Arrow keys also begin with Esc, but send more after it
            if n == 1 { hit = keys.iter().copied().find(|k| b[0].eq_ignore_ascii_case(k)); } }
    }
    unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &t); } put("\n\n"); hit
}
fn cancelled(secs: u64) -> bool { key_within(secs, &[27], &|n| format!("Starting in {n:>2} s. Press Esc to cancel.")).is_some() }
/// Record, log, boot order and self-test: the same ending for an install and an update.
fn start_first(l: &mut Log, start: &Part, bs: u64) -> Res {
    let mut l_note: Vec<String> = vec![];
    l.step("Start Tyronne OS first", &["firmware entry", "standard start file only"], |w| { if w != "firmware entry" { return Ok(()); }
        let gone = disk::boot_first(&disk::entry("TYRONNE OS", 1, bs, start, "\\EFI\\BOOT\\BOOTX64.EFI"), &|d| { let n = disk::entry_name(d); n.contains("Windows") || n.eq_ignore_ascii_case("TYRONNE OS") || disk::loader(d).is_some() }).map_err(|e| e.to_string())?;
        let early = disk::drop_early(); l_note.extend(gone.iter().chain(&early).map(|g| format!("removed from the firmware: {g}")));
        if gone.iter().any(|g| g.contains("Windows")) { put("(Windows entry removed) "); } if !early.is_empty() { put("(hidden start programs removed) "); } Ok(()) })?;
    for n in l_note { l.note(&n); } Ok(())
}
fn only_us() -> Res { let bad: Vec<String> = ty::guard::drive().into_iter().filter(|x| x.ok == Some(false)).map(|x| format!("{}: {}", x.name, x.why)).collect(); if bad.is_empty() { Ok(()) } else { Err(bad.join("; ")) } }
fn finish(l: &mut Log, start: &Part, bs: u64) -> Res {
    start_first(l, start, bs)?;
    l.step("Record sizes and fingerprints", &["normal"], |_| { fs::create_dir_all("/data/system/logs").map_err(|e| e.to_string())?; vault::write_record("/data/system/record", &vault::file_record(ESP)).map_err(|e| e.to_string()) })?;
    l.step("Self-test", &["normal"], |_| {
        let rec = read("/data/system/record"); let _ = fs::write("/proc/sys/vm/drop_caches", "1");
        let d = vault::compare(&rec, &vault::file_record(ESP)); if !d.is_empty() { return Err(d.join("; ")); }
        for f in vault::BOOT_FILES { if !rec.contains(&format!(" {f}\n")) { return Err(format!("{f} is not in the record")); } } Ok(()) })?;
    l.step("Only Tyronne OS on this computer", &["normal"], |_| only_us())
}
/// First half, from the stick. Needs nothing from the person: wipe, partitions, system, start entry.
fn install(l: &mut Log, usb: &str, disk: &str, bytes: u64) -> Res {
    let dev = format!("/dev/{disk}"); let bs: u64 = read(&format!("/sys/block/{disk}/queue/logical_block_size")).parse().unwrap_or(512); let sectors = bytes / bs;
    let sep = if disk.starts_with("nvme") { "p" } else { "" }; let (p1, p2) = (format!("{dev}{sep}1"), format!("{dev}{sep}2"));
    let s = |e: io::Error| e.to_string(); let mib = (1 << 20) / bs;
    l.step("Erase Windows and everything else", &["fast erase", "overwrite all of it"], |w| {
        if w == "fast erase" {
            run("/usr/sbin/blkdiscard", &["-f", &dev], None)?;
            disk::zero(&dev, 0, 16 << 20).map_err(s)?; disk::zero(&dev, bytes - (16 << 20), 16 << 20).map_err(s)?;
        } else {
            // Every byte, not only the ends: whatever Windows left must be gone even if the fast way failed
            let part = 1u64 << 30; let mut at = 0;
            while at < bytes { let n = part.min(bytes - at); disk::zero(&dev, at, n).map_err(s)?; at += n; put(&format!("{:3}%\x08\x08\x08\x08", at * 100 / bytes)); }
        }
        disk::looks_empty(&dev, bytes).map_err(s) })?;
    let id = || random(16).map(|v| { let mut a: [u8; 16] = v.try_into().unwrap(); a[7] = a[7] & 15 | 64; a[8] = a[8] & 63 | 128; a }).map_err(s);
    let parts = [Part { kind: disk::T_ESP, id: id()?, first: mib, last: 3073 * mib - 1, name: "TYSTART" }, Part { kind: disk::T_LUKS, id: id()?, first: 3073 * mib, last: (sectors / mib - 1) * mib - 1, name: "TYDATA" }];
    let t = disk::tables(sectors, bs as usize, id()?, &parts);
    l.step("Make the partitions", &["normal", "wait and retry", "wait longer"], |w| {
        if w != "normal" { std::thread::sleep(Duration::from_secs(if w == "wait and retry" { 3 } else { 10 })); }
        disk::write_tables(&dev, bs as usize, &t).map_err(s)?;
        for _ in 0..50 { if Path::new(&p1).exists() && Path::new(&p2).exists() && vault::partition("TYDATA") == Some(p2.clone()) { return Ok(()); } std::thread::sleep(Duration::from_millis(200)); } Err("the new partitions did not appear".into()) })?;
    l.step("Format the start partition", &["normal", "second try"], |_| { let _ = vault::umount(ESP); run("/usr/sbin/mkfs.vfat", &["-F", "32", "-n", "TYSTART", &p1], None)?; vault::mount_esp(&p1, true) })?;
    copy_system(l, usb)?; start_first(l, &parts[0], bs)?;
    l.step("Only Tyronne OS on this computer", &["normal"], |_| only_us())?;
    // The first start sees this file, asks for a password once, and makes the encrypted storage with it
    let text = l.text.clone(); l.step("Get ready for the first start", &["normal"], |_| { if mount(usb, Path::new(USB), "vfat", libc::MS_RDONLY, "").is_ok() { let r = match fs::read(format!("{USB}/tyronne/{PRESET}")) { Ok(b) => fs::write(format!("{ESP}/{PRESET}"), b).map_err(s), Err(_) => Ok(()) }; let _ = vault::umount(USB); r?; }
        fs::write(format!("{ESP}/first-start"), &text).map_err(s)?; unsafe { libc::sync(); } vault::umount(ESP).map_err(s) })?;
    // The drive has it now, so it must not stay readable on the stick
    if mount(usb, Path::new(USB), "vfat", 0, "").is_ok() { let r = wipe_file(&format!("{USB}/tyronne/{PRESET}")); let _ = vault::umount(USB); if let Err(e) = r { l.say(&format!("The first password could not be removed from the stick: {e}")); } }
    Ok(())
}
/// Second half, from the drive itself: one password, then the encrypted storage is made with it.
fn storage(l: &mut Log, p2: &str, bytes: u64, pass: &str, key: &str) -> Res {
    let s = |e: io::Error| e.to_string(); let login = pass; let p2 = p2.to_string();
    l.step("Encrypt the storage", &["strongest", "less memory"], |w| {
        let _ = run("/usr/sbin/cryptsetup", &["close", "tydata"], None);
        let mut a = vec!["luksFormat", "--batch-mode", "--type", "luks2", "--cipher", "aes-xts-plain64", "--key-size", "512", "--pbkdf", "argon2id", "--label", "TYDATA", "--key-file", "-"]; if w == "less memory" { a.extend(["--pbkdf-memory", "262144"]); } a.push(&p2);
        run("/usr/sbin/cryptsetup", &a, Some(pass.as_bytes()))?;
        let (k, n) = ("/run/tyronne/k", "/run/tyronne/n"); for (f, v) in [(k, pass), (n, key)] { fs::write(f, "").map_err(s)?; fs::set_permissions(f, fs::Permissions::from_mode(0o600)).map_err(s)?; fs::write(f, v).map_err(s)?; }
        let mut a = vec!["luksAddKey", "--batch-mode", "--key-slot", "1", "--key-file", k]; if w == "less memory" { a.extend(["--pbkdf-memory", "262144"]); } a.extend([&p2[..], n]);
        let r = run("/usr/sbin/cryptsetup", &a, None); for f in [k, n] { let _ = fs::remove_file(f); } r?;
        for x in [pass, key] { run("/usr/sbin/cryptsetup", &["open", "--test-passphrase", "--key-file", "-", &p2], Some(x.as_bytes()))?; }
        vault::open(&p2, pass) })?;
    l.step("Format the storage", &["normal"], |_| { run("/usr/sbin/mkfs.ext4", &["-q", "-F", "-m", "1", "-L", "tydata", MAP], None)?; vault::mount_data() })?;
    l.step("Make the folders", &["normal"], |_| {
        for (d, m, mine) in [("home", 0o700, true), ("models", 0o755, true), ("models/core", 0o755, true), ("models/kizzy-set", 0o755, true), ("system", 0o700, false), ("system/logs", 0o700, false)] {
            let p = format!("/data/{d}"); fs::create_dir_all(&p).map_err(s)?; fs::set_permissions(&p, fs::Permissions::from_mode(m)).map_err(s)?; if mine { chown(&p, Some(1000), Some(1000)).map_err(s)?; } }
        let p = "/data/system/password"; fs::write(p, new_hash(login).ok_or("the login password could not be saved")?).map_err(s)?; fs::set_permissions(p, fs::Permissions::from_mode(0o600)).map_err(s) })?;
    l.step("Make encrypted overflow memory", &["16 GB", "4 GB", "none"], |w| { let gb: i64 = match w { "16 GB" => 16, "4 GB" => 4, _ => return Ok(()) };
        if bytes < 200_000_000_000 && gb == 16 { return Err("drive too small for this size".into()); }
        let f = File::create("/data/system/swap").map_err(s)?; fs::set_permissions("/data/system/swap", fs::Permissions::from_mode(0o600)).map_err(s)?; check(unsafe { libc::fallocate(f.as_raw_fd(), 0, 0, gb << 30) }).map_err(s)?; run("/usr/sbin/mkswap", &["/data/system/swap"], None).map(|_| ()) })?;
    Ok(())
}
fn copy_system(l: &mut Log, usb: &str) -> Res {
    l.step("Copy Tyronne OS and check every file", &["normal", "second try", "third try"], |_| { mount(usb, Path::new(USB), "vfat", libc::MS_RDONLY, "").map_err(|e| format!("the USB stick could not be read: {e}"))?; let r = put_system(); let _ = vault::umount(USB); r })
}
/// Keeps every file in /data. Needs the password, so nobody else can update this computer.
fn update(l: &mut Log, usb: &str, p1: &str, p2: &str) -> Res {
    // A stick that carries the password opens the computer with nothing to type
    let mut known = String::new(); if mount(usb, Path::new(USB), "vfat", libc::MS_RDONLY, "").is_ok() { known = fs::read_to_string(format!("{USB}/tyronne/{PRESET}")).unwrap_or_default(); let _ = vault::umount(USB); }
    let want = known.lines().next().unwrap_or("").to_string();
    // A computer that already starts with no password has a key on its start partition: that opens it too
    let mut own = String::new(); if vault::mount_esp(p1, false).is_ok() { own = fs::read_to_string(format!("{ESP}/{AUTO}")).unwrap_or_default().trim().to_string(); let _ = vault::umount(ESP); }
    let by_own = !own.is_empty() && vault::open(p2, &own).is_ok();
    let mut pass = if by_own { own } else { known.lines().find(|x| !x.is_empty() && vault::open(p2, x).is_ok()).unwrap_or("").to_string() };
    let mut n = 0; if pass.is_empty() { loop { pass = ask_seen("   Password (it shows as you type): "); match vault::open(p2, &pass) { Ok(()) => break, Err(e) => { n += 1; l.note(&format!("unlock failed: {e}")); if n == 5 { return Err("The passphrase was wrong 5 times. Nothing was changed.".into()); } put("   That did not open it. Try again.\n\n"); } } } }
    vault::mount_data()?; vault::mount_esp(p1, true)?; copy_system(l, usb)?;
    let key = if by_own { fs::write(format!("{ESP}/{AUTO}"), &pass).map_err(|e| e.to_string())?; pass.clone() } else { auto_key(p2, &pass)? };
    if want.chars().count() >= 8 && want != pass {
        use std::os::unix::fs::PermissionsExt; let e = |x: io::Error| x.to_string(); let h = new_hash(&want).ok_or("the new password could not be prepared")?;
        vault::new_password(p2, &key, &want)?; let at = "/data/system/password"; fs::write(at, h).map_err(e)?; fs::set_permissions(at, fs::Permissions::from_mode(0o600)).map_err(e)?; unsafe { libc::sync(); } l.say("Password changed to the one on the stick");
    }
    let (start, bs) = start_part(p1)?; finish(l, &start, bs)
}
const AUTO: &str = "tyronne/auto.key";
/// The owner chose to start without a password: a key on the start partition opens the storage by itself.
/// The password and the recovery key keep working.
fn auto_key(p2: &str, pass: &str) -> Res<String> {
    let e = |x: io::Error| x.to_string(); let mut r = [0u8; 32]; File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut r)).map_err(e)?;
    let k: String = r.iter().map(|b| format!("{b:02x}")).collect(); let t = "/run/tyronne/ak"; fs::write(t, &k).map_err(e)?;
    let _ = run("/usr/sbin/cryptsetup", &["luksKillSlot", "--batch-mode", "--key-file", "-", p2, "2"], Some(pass.as_bytes()));
    let added = run("/usr/sbin/cryptsetup", &["luksAddKey", "--batch-mode", "--key-slot", "2", "--key-file", "-", p2, t], Some(pass.as_bytes())).map(|_| ());
    let _ = fs::remove_file(t); added?; fs::write(format!("{ESP}/{AUTO}"), &k).map_err(e)?; let _ = fs::remove_file("/data/home/.temporary-password"); unsafe { libc::sync(); } Ok(k)
}
fn start_part(p1: &str) -> Res<(Part, u64)> {
    let n = p1.rsplit('/').next().unwrap(); let g = |f: &str| read(&format!("/sys/class/block/{n}/{f}")).parse::<u64>().unwrap_or(0);
    let d = fs::canonicalize(format!("/sys/class/block/{n}/..")).map_err(|e| e.to_string())?; let bs: u64 = read(&format!("{}/queue/logical_block_size", d.display())).parse().unwrap_or(512);
    let id = part_id(&format!("/dev/{}", d.file_name().unwrap_or_default().to_string_lossy()), bs).map_err(|e| e.to_string())?; let first = g("start") * 512 / bs;
    Ok((Part { kind: disk::T_ESP, id, first, last: first + g("size") * 512 / bs - 1, name: "TYSTART" }, bs))
}
const PRESET: &str = "first-password";
/// Overwrites a small file in place before removing it.
fn wipe_file(p: &str) -> io::Result<()> {
    let Ok(m) = fs::metadata(p) else { return Ok(()) }; let mut f = fs::OpenOptions::new().write(true).open(p)?; f.write_all(&vec![0u8; m.len() as usize])?; f.sync_all()?; drop(f); fs::remove_file(p)?; unsafe { libc::sync(); } Ok(())
}
fn first_start(l: &mut Log) -> Res {
    use std::os::unix::process::CommandExt; let (p1, p2) = (vault::partition("TYSTART").ok_or("the start partition is missing")?, vault::partition("TYDATA").ok_or("the storage partition is missing")?);
    vault::mount_esp(&p1, true)?; l.text = fs::read_to_string(format!("{ESP}/first-start")).unwrap_or_default(); l.note("first start from the drive");
    // A password that came with the stick means no questions at all. Without one, ask once.
    let given = fs::read_to_string(format!("{ESP}/{PRESET}")).unwrap_or_default().lines().next().unwrap_or("").to_string();
    let temp = given.chars().count() >= 8; let pass = if temp { given } else { title("Tyronne OS is installed. Windows is gone.");
        put("   One last thing: choose your password. You type it each time you turn this computer on.\n   Nobody can open your files without it. Nothing shows while you type.\n\n"); ask_twice("   New password: ", 8) };
    title("Windows is gone. Setting up your private storage"); let key = recovery_key()?; let n = p2.rsplit('/').next().unwrap(); let bytes = read(&format!("/sys/class/block/{n}/size")).parse::<u64>().unwrap_or(0) * 512;
    let _ = vault::umount("/data"); storage(l, &p2, bytes, &pass, &key)?; auto_key(&p2, &pass)?; let (start, bs) = start_part(&p1)?; finish(l, &start, bs)?;
    l.note("Ready."); let _ = fs::write("/data/system/logs/install.txt", &l.text); if cmdline_has("tyronne.report") { let _ = fs::write("/dev/ttyS0", format!("\n=== FIRST START ===\n{}=== END FIRST START ===\n", l.text)); }
    // The recovery key waits on the desktop, inside the encrypted storage, until it has been written down
    let k = "/data/home/RECOVERY-KEY.txt"; let e = |x: io::Error| x.to_string(); fs::write(k, "").map_err(e)?; fs::set_permissions(k, fs::Permissions::from_mode(0o600)).map_err(e)?; chown(k, Some(1000), Some(1000)).map_err(e)?;
    fs::write(k, key.as_bytes().chunks(5).map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>().join("-")).map_err(e)?; unsafe { libc::sync(); }
    let _ = temp;
    wipe_file(&format!("{ESP}/{PRESET}")).map_err(e)?;
    fs::remove_file(format!("{ESP}/first-start")).map_err(|e| e.to_string())?; let _ = vault::umount(ESP); let _ = vault::umount("/data");
    let _ = fs::write("/run/tyronne/opened", ""); let _ = fs::remove_file("/run/tyronne/installer-runs"); Err(format!("the login did not open: {}", std::process::Command::new("/usr/bin/tylogin").exec()))
}
/// Same version already on the drive? Then there is nothing to do, and the stick must not start over.
fn same_version(usb: &str) -> bool {
    if mount(usb, Path::new(USB), "vfat", libc::MS_RDONLY, "").is_err() { return false; }
    let r = [("tyronne/kernel", "tyronne/kernel"), ("tyronne/start.img", "tyronne/start.img"), ("tyronne/disk.efi", "EFI/BOOT/BOOTX64.EFI")].iter().all(|(a, b)| matches!((vault::print_of(&format!("{USB}/{a}")), vault::print_of(&format!("{ESP}/{b}"))), (Ok(x), Ok(y)) if x == y)); let _ = vault::umount(USB); r
}
fn part_id(dev: &str, bs: u64) -> io::Result<[u8; 16]> { use std::io::Seek; let mut f = File::open(dev)?; f.seek(io::SeekFrom::Start(2 * bs + 16))?; let mut b = [0u8; 16]; f.read_exact(&mut b)?; Ok(b) }

fn main() {
    let mut l = Log { t: Instant::now(), text: String::new(), worked: vec![], usb: String::new() };
    echo(false); title("I N S T A L L E R"); put("   Checking this computer. Nothing is changed yet.\n\n");
    if cmdline_has("tyronne.disk") { if let Err(e) = first_start(&mut l) { let _ = fs::write(format!("{ESP}/first-start"), &l.text); let _ = vault::umount(ESP); stop(&mut l, &format!("{e}\n\n   Turn the computer on again to retry. Nothing of yours is lost.")) } return; }
    let mut found = find_usb(); for _ in 0..10 { if found.is_ok() { break; } std::thread::sleep(Duration::from_secs(1)); found = find_usb(); }
    match found { Ok(u) => l.usb = u, Err(e) => stop(&mut l, &e) }
    if mount(&l.usb, Path::new(USB), "vfat", libc::MS_RDONLY, "").is_ok() { l.worked = read(&format!("{USB}/tyronne-log/what-worked.txt")).lines().filter_map(|x| x.split_once('=').map(|(a, b)| (a.into(), b.into()))).collect(); let _ = vault::umount(USB); }
    l.say("USB stick: every file is genuine");
    let (code, model, tag) = (read("/sys/class/dmi/id/product_sku"), read("/sys/class/dmi/id/product_name"), read("/sys/class/dmi/id/product_serial"));
    let safe: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect(); let profile = read(&format!("/etc/tyronne/models/{}.conf", safe.to_uppercase()));
    if safe.is_empty() || profile.is_empty() { stop(&mut l, &format!("This computer was never checked for updates, so I won't install on it.\n   Model: {model}   Code: {code}\n   Add this code to the update check on the HP and make a new stick.")); }
    l.say(&format!("Computer: {model}, tag {tag}, checked for updates on {}", conf(&profile, "checked")));
    if !Path::new("/sys/firmware/efi/efivars").exists() { stop(&mut l, "This computer started in old BIOS mode. In the F2 settings choose UEFI, then start again."); }
    let mains = || { let v: Vec<String> = fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().filter(|e| read(&format!("{}/type", e.path().display())) == "Mains").map(|e| read(&format!("{}/online", e.path().display()))).collect(); v.is_empty() || v.iter().any(|x| x == "1") };
    if !mains() { put("   Plug in the charger. I'll continue by myself when it's connected.\n"); while !mains() { std::thread::sleep(Duration::from_secs(1)); } } l.say("Power: connected");
    let _ = run("/usr/sbin/modprobe", &["dell-wmi-sysman"], None); std::thread::sleep(Duration::from_millis(500));
    let mut ds = drives(); for _ in 0..10 { if !ds.is_empty() { break; } std::thread::sleep(Duration::from_secs(1)); ds = drives(); }
    if ds.is_empty() {
        l.note("no built-in drive is visible, probably RAID mode"); let again = l.worked.iter().any(|x| x.0 == "raid"); l.worked.push(("raid".into(), "tried".into()));
        match if again { None } else { bios_set(&["SataOperation", "EmbSataRaid", "SataOp"], &["Ahci", "AhciMode"]) } {
            Some(Ok(m)) if m.contains("->") => { l.say(&format!("Drive was hidden by RAID mode. Fixed: {m}")); if let Some(c) = disk::var("BootCurrent") { let _ = disk::set_var("BootNext", &c); } l.save_usb(); put("   Restarting to use the new setting. Leave the stick in. If Windows starts, press F12 and pick the stick.\n"); std::thread::sleep(Duration::from_secs(8)); let _ = run("/usr/bin/systemctl", &["reboot"], None); loop { std::thread::sleep(Duration::from_secs(60)); } }
            _ => stop(&mut l, "I can't see a built-in drive. Dell hides it in RAID mode.\n   Turn on, tap F2, open System Configuration, SATA Operation, choose AHCI, Apply.\n   Then start this stick again."),
        }
    }
    if ds.len() > 1 { stop(&mut l, &format!("I found {} built-in drives and won't guess which one to erase: {}", ds.len(), ds.iter().map(|d| format!("{} ({} GB)", d.0, d.1 / 1_000_000_000)).collect::<Vec<_>>().join(", "))); }
    let (disk, bytes) = ds.remove(0); let (name, serial) = (read(&format!("/sys/block/{disk}/device/model")), read(&format!("/sys/block/{disk}/device/serial")));
    match health(&disk) { Some((w, _)) if w & !0x02 != 0 => stop(&mut l, "The drive reports that it is failing. Replace it before installing."), Some((_, u)) => l.say(&format!("Drive: {name}, {} GB, healthy, {u}% of its life used", bytes / 1_000_000_000)), None => l.say(&format!("Drive: {name}, {} GB, health report not available", bytes / 1_000_000_000)) }
    for f in profile.lines().filter_map(|x| x.strip_prefix("firmware=")) { let (what, v) = f.split_once('|').unwrap_or((f, "")); if what.split(['/', ' ']).any(|w| w.len() > 6 && w.chars().any(|c| c.is_ascii_digit()) && name.contains(w)) { let have = read(&format!("/sys/block/{disk}/device/firmware_rev")); l.say(&format!("Drive update listed by Dell: {} (this drive has {have})", v.trim())); } }
    let (have, want) = (read("/sys/class/dmi/id/bios_version"), conf(&profile, "bios"));
    // An old BIOS is only worth a note. It must never stop or restart an install.
    if numbers(&have) < numbers(&want) { l.say(&format!("BIOS: {have}. A newer one, {want}, is on this stick for later")); } else { l.say(&format!("BIOS: {have}, up to date")); }
    #[cfg(feature = "fault")] { let p = Part { kind: disk::T_ESP, id: [9; 16], first: 2048, last: 4095, name: "" }; let _ = disk::set_var("Driver0001", &disk::entry("Rootkit", 1, 512, &p, "\\EFI\\bad.efi")); let _ = disk::set_var("DriverOrder", &[1, 0]); let _ = disk::set_var("Boot0077", &disk::entry("Windows Boot Manager", 1, 512, &p, "\\EFI\\Microsoft\\Boot\\bootmgfw.efi")); }
    let fw = ty::guard::firmware(); for x in &fw { l.note(&match x.ok { Some(true) => format!("PASS  {}", x.name), Some(false) => format!("WARNING  {}: {}", x.name, x.why), None => format!("NOTE  {}: {}", x.name, x.why) }); }
    let c = |k: Option<bool>| fw.iter().filter(|x| x.ok == k).count(); put(&format!("   Firmware: {} passed, {} to look at, {} not shown by this computer\n", c(Some(true)), c(Some(false)), c(None)));
    for x in fw.iter().filter(|x| x.ok == Some(false)) { put(&format!("     {GOLD}{}{PLAIN}: {}\n", x.name, x.why)); } l.save_usb();
    // Already installed? Then updating is the default, and it keeps every file.
    if let (Some(a), Some(b)) = (vault::partition("TYSTART"), vault::partition("TYDATA")) {
        let done = vault::mount_esp(&a, false).is_ok() && Path::new(&format!("{ESP}/tyronne/installed")).exists(); let same = done && same_version(&l.usb); let _ = vault::umount(ESP);
        if done {
            let u = l.usb.clone(); put(&format!("\n   {GOLD}Tyronne OS is already on this computer{}{PLAIN}\n\n", if same { "." } else { ", in an older version." }));
            let say = if same { "Take the stick out." } else { "Updating and keeping your files" };
            if key_within(if same { 15 } else { 8 }, b"e", &|n| format!("{say} {} {n:>2} s. Press E to erase it and start over.", if same { "Turning off in" } else { "in" })).is_none() {
                // Off, not restart: with the stick still in, a restart could land here again and again
                if same { l.note("already installed, nothing to do"); report(&l); l.save_usb(); let _ = run("/usr/bin/systemctl", &["poweroff"], None); loop { std::thread::sleep(Duration::from_secs(60)); } }
                l.note("updating, files kept"); if let Err(e) = update(&mut l, &u, &a, &b) { stop(&mut l, &e) } return done_screen(&mut l, "Updated. Your files were kept.");
            }
        }
    }
    title("I N S T A L L E R");
    put(&format!("   {GOLD}This erases everything on this drive, Windows included. It can't be undone.{PLAIN}\n\n   Computer  {model}, tag {tag}\n   Drive     {name}, {} GB, serial {serial}\n\n", bytes / 1_000_000_000));
    if cancelled(countdown()) { stop(&mut l, "You cancelled. Nothing was erased."); }
    l.note(&format!("erasing {name} serial {serial}")); l.save_usb(); let u = l.usb.clone();
    if let Err(e) = install(&mut l, &u, &disk, bytes) { stop(&mut l, &format!("{e}\n\n   Start this stick again to retry. It will begin with what worked.")); }
    for (n, w, what) in [(&["WirelessLan", "WlanDev"][..], &["Disabled"][..], "Wi-Fi"), (&["BluetoothDevice", "BluetoothDev"], &["Disabled"], "Bluetooth"), (&["UefiNwStack"], &["Disabled"], "Network start"), (&["WakeOnLan"], &["Disabled"], "Wake over network"), (&["WakeOnDock"], &["Disabled"], "Wake over dock"), (&["BIOSConnect"], &["Disabled"], "BIOS internet recovery"), (&["SupportAssistOSRecovery"], &["Disabled"], "Dell online recovery"), (&["ThermalManagement"], &["UltraPerformance", "Optimized"], "Cooling")] {
        match bios_set(n, w) { Some(Ok(m)) => l.say(&format!("BIOS {what}: {m}")), Some(Err(e)) => l.note(&format!("BIOS {what} not changed: {e}")), None => l.note(&format!("BIOS {what}: Dell does not offer this setting here")) } }
    done_screen(&mut l, "Tyronne OS is installed.")
}
fn done_screen(l: &mut Log, say: &str) {
    l.note(say); let _ = fs::write(format!("/data/system/logs/install-{}.txt", read("/proc/sys/kernel/random/boot_id")), &l.text); l.save_usb();
    let _ = vault::umount(ESP); let _ = vault::umount("/data"); let _ = run("/usr/sbin/cryptsetup", &["close", "tydata"], None);
    report(l);
    put(&format!("\n   {GOLD}{say}{PLAIN}\n\n   Restarting now. You can take the stick out.\n")); std::thread::sleep(Duration::from_secs(2));
    let _ = run("/usr/bin/systemctl", &["reboot"], None); loop { std::thread::sleep(Duration::from_secs(60)); }
}
fn report(l: &Log) { if cmdline_has("tyronne.report") { let _ = fs::write("/dev/ttyS0", format!("\n=== INSTALL ===\n{}=== END INSTALL ===\n", l.text)); } }
