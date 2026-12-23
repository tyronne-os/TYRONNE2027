//! Looks for anything that is not Tyronne OS: in the firmware, on the drive, in memory and inside running programs.
//! It finds known tricks and any change since install. No program can prove that a computer is clean.
use crate::{disk, vault, vault::read, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::Path;

/// None means this computer does not let us look, so it is never counted as a pass.
pub struct Line { pub ok: Option<bool>, pub name: &'static str, pub why: String }
fn line(name: &'static str, bad: Vec<String>) -> Line { Line { ok: Some(bad.is_empty()), name, why: bad.into_iter().take(6).collect::<Vec<_>>().join("; ") } }
fn unknown(name: &'static str, why: &str) -> Line { Line { ok: None, name, why: why.into() } }

// ---- firmware ----
fn pci32(dev: &str, at: u64) -> Option<u32> {
    let mut b = [0u8; 4]; File::open(format!("/sys/bus/pci/devices/{dev}/config")).ok()?.read_exact_at(&mut b, at).ok()?;
    let v = u32::from_le_bytes(b); (v != 0 && v != !0).then_some(v)
}
/// Register meanings are from fwupd: pci-mei and pci-bcr.
pub fn guard_problem(r: u32) -> Vec<String> {
    let bit = |n: u32| r >> n & 1 == 1; let mut v = vec![];
    if bit(28) { v.push("the processor's firmware check is switched off".into()); return v; }
    if !bit(9) { v.push("the processor does not check Dell's signature".into()); }
    if !bit(0) { v.push("the check can be skipped".into()); }
    if !bit(30) { v.push("the check is not locked in at the factory".into()); }
    if !matches!(r >> 6 & 3, 2 | 3) { v.push("a failed check does not stop the computer".into()); }
    v
}
pub fn bios_lock_problem(r: u32) -> Vec<String> {
    let mut v = vec![]; if r & 1 != 0 { v.push("BIOS writing is switched on".into()); } if r & 2 == 0 { v.push("the BIOS write lock is off".into()); } if r & 32 == 0 { v.push("only Dell's own update code should be able to write the BIOS, but that lock is off".into()); } v
}
pub fn firmware() -> Vec<Line> {
    let mut o = vec![]; let mei = "0000:00:16.0";
    let n = "Firmware is authentic: the processor checks Dell's signature before it runs";
    o.push(match pci32(mei, 0x6c) { Some(r) => line(n, guard_problem(r)), None => unknown(n, "this computer does not show the result") });
    let n = "Firmware chip is locked against rewriting";
    o.push(match pci32("0000:00:1f.5", 0xdc) { Some(r) => line(n, bios_lock_problem(r)), None => unknown(n, "this computer hides the lock") });
    let n = "Factory and debug modes are closed";
    o.push(match pci32(mei, 0x40) { Some(r) => { let mut v = vec![]; if r >> 4 & 1 == 1 { v.push("the management chip is still in factory mode".into()); } if r >> 16 & 15 == 2 { v.push("the management chip is in debug mode".into()); } line(n, v) } None => unknown(n, "this computer does not show it") });
    let n = "Security chip has measured the firmware";
    let p = read("/sys/class/tpm/tpm0/pcr-sha256/0");
    o.push(if Path::new("/sys/class/tpm/tpm0").exists() { line(n, if p.is_empty() || p.bytes().all(|b| b == b'0' || b == b'F') { vec!["no measurement was made".into()] } else { vec![] }) } else { unknown(n, "no security chip was found, or it is off in the F2 settings") });
    o.push(line("No hidden programs start from the firmware", early_programs()));
    if Path::new("/sys/firmware/acpi/tables/WPBT").exists() { o.push(unknown("Software the BIOS carries for Windows (WPBT)", "present, usually Absolute/Computrace tracking. Tyronne OS never runs it. You can switch it off in the F2 settings")); }
    else { o.push(line("BIOS carries no software to inject (WPBT)", vec![])); }
    let old: Vec<String> = fs::read_dir("/sys/devices/system/cpu/vulnerabilities").into_iter().flatten().flatten().filter_map(|e| { let t = read(&e.path().to_string_lossy()); (t.starts_with("Vulnerable") || t.contains("no microcode")).then(|| format!("{}: {t}", e.file_name().to_string_lossy())) }).collect();
    o.push(line("Known processor flaws are covered", old)); o
}
/// Firmware variables that load a program before the operating system. None are ever needed here.
pub fn early_programs() -> Vec<String> {
    let mut v: Vec<String> = disk::var_names().into_iter().filter(|n| disk::is_early(n)).collect(); v.sort(); v
}
/// Start entries that load their own file from a drive, other than ours.
pub fn foreign_starts() -> Vec<String> {
    let ours = disk_facts().map(|d| d.start_id);
    let mut v: Vec<String> = disk::var_names().into_iter().filter(|n| disk::is_boot(n)).filter_map(|n| { let d = disk::var(&n)?; let l = disk::loader(&d)?;
        let mine = disk::entry_name(&d).eq_ignore_ascii_case("TYRONNE OS") && Some(l.0) == ours && l.1.eq_ignore_ascii_case(disk::OUR_FILE);
        (!mine && !l.1.eq_ignore_ascii_case(disk::OUR_FILE)).then(|| format!("{} ({})", disk::entry_name(&d), l.1)) }).collect(); v.sort(); v
}

// ---- the drive ----
pub struct DiskFacts { pub parts: Vec<String>, pub layout: String, pub gaps: Vec<String>, pub start_id: [u8; 16] }
pub fn disk_facts() -> Option<DiskFacts> {
    let data = vault::partition("TYDATA")?; let name = data.rsplit('/').next()?.to_string();
    let d = fs::canonicalize(format!("/sys/class/block/{name}/..")).ok()?.file_name()?.to_string_lossy().into_owned();
    let mut parts: Vec<String> = fs::read_dir(format!("/sys/class/block/{d}")).ok()?.flatten().filter(|e| e.path().join("partition").exists()).map(|e| e.file_name().to_string_lossy().into_owned()).collect(); parts.sort();
    let num = |p: String| read(&p).parse::<u64>().unwrap_or(0); let len = num(format!("/sys/class/block/{d}/size")) * 512; let bs = num(format!("/sys/class/block/{d}/queue/logical_block_size")).max(512);
    let f = File::open(format!("/dev/{d}")).ok()?; let head = 2 * bs + 16384; let tail = 16384 + bs;
    let get = |at: u64, n: u64| { let mut b = vec![0u8; n as usize]; f.read_exact_at(&mut b, at).ok().map(|_| b) };
    let (a, b) = (get(0, head)?, get(len - tail, tail)?); let mut h = Sha256::new(); h.update(&a); h.update(&b);
    let at = 2 * bs as usize + 16; let start_id = a[at..at + 16].try_into().ok()?;
    // Space that belongs to no partition must be blank, so nothing can hide there
    let mut used: Vec<(u64, u64)> = parts.iter().map(|p| { let s = num(format!("/sys/class/block/{p}/start")) * 512; (s, s + num(format!("/sys/class/block/{p}/size")) * 512) }).collect(); used.push((len - tail, len)); used.sort();
    let (mut pos, mut gaps) = (head, vec![]);
    for (s, e) in used { if s > pos { let n = (s - pos).min(64 << 20); if s - pos > 64 << 20 { gaps.push(format!("{} MB belong to no partition", (s - pos) >> 20)); } if get(pos, n).is_none_or(|b| b.iter().any(|x| *x != 0)) { gaps.push(format!("hidden data at byte {pos}")); } } pos = pos.max(e); }
    Some(DiskFacts { parts, layout: h.hex(), gaps, start_id })
}
fn other_drives(mine: &str) -> Vec<String> {
    fs::read_dir("/sys/block").into_iter().flatten().flatten().filter_map(|e| { let n = e.file_name().to_string_lossy().into_owned(); let p = e.path().canonicalize().ok()?.to_string_lossy().into_owned();
        ((n.starts_with("nvme") || n.starts_with("sd") || n.starts_with("mmc")) && !p.contains("/usb") && !mine.starts_with(&n)).then_some(n) }).collect()
}
pub fn drive() -> Vec<Line> {
    let n = "Only Tyronne OS is on the drive"; let Some(d) = disk_facts() else { return vec![line(n, vec!["the drive could not be read".into()])] };
    let mut bad = vec![]; if d.parts.len() != 2 { bad.push(format!("{} partitions instead of 2: {}", d.parts.len(), d.parts.join(" "))); }
    bad.extend(d.gaps); bad.extend(other_drives(&d.parts.concat()).into_iter().map(|x| format!("another drive is inside: {x}")));
    vec![line(n, bad), line("No other system can start", foreign_starts())]
}

// ---- memory and running programs ----
/// Kernel flags that mean a driver was forced in, is unsigned, or patched the running kernel.
pub fn taint_problem(t: u64) -> Vec<String> { [(1, "a driver was forced in"), (3, "a driver was forced out"), (13, "an unsigned driver was loaded"), (15, "the running kernel was patched")].iter().filter(|x| t >> x.0 & 1 == 1).map(|x| x.1.to_string()).collect() }
fn layers() -> Vec<String> { fs::read_dir("/run/tyronne/layer").into_iter().flatten().flatten().map(|e| e.path().to_string_lossy().into_owned()).collect() }
fn genuine(l: &[String], p: &str) -> bool { l.iter().any(|x| Path::new(&format!("{x}{p}")).exists()) && fs::symlink_metadata(format!("{CHANGES}{p}")).is_err() }
const CHANGES: &str = "/run/tyronne/changes/up";
fn files(at: &Path, v: &mut Vec<String>) { for e in fs::read_dir(at).into_iter().flatten().flatten() { let p = e.path(); if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) { files(&p, v) } else { v.push(p.to_string_lossy().into_owned()) } } }

fn drivers(l: &[String]) -> Vec<String> {
    let mut known = BTreeSet::new(); let mut v = vec![];
    for x in l { let mut f = vec![]; files(Path::new(&format!("{x}/usr/lib/modules")), &mut f); for p in f { if let Some(n) = p.rsplit('/').next().and_then(|n| n.strip_suffix(".ko")) { known.insert(n.replace('-', "_")); } } }
    let seen: BTreeSet<String> = read("/proc/modules").lines().filter_map(|l| Some(l.split(' ').next()?.to_string())).collect();
    for m in &seen { if !known.contains(m) { v.push(format!("{m} is not a Tyronne OS driver")); } }
    // A driver that hides itself from the list usually still shows here
    for e in fs::read_dir("/sys/module").into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if e.path().join("initstate").exists() && !seen.contains(&n) { v.push(format!("{n} is hiding from the driver list")); } }
    v.extend(taint_problem(read("/proc/sys/kernel/tainted").parse().unwrap_or(0))); v
}
fn pids() -> BTreeSet<u32> { fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect() }
fn hidden() -> Vec<String> {
    let last: u32 = read("/proc/loadavg").rsplit(' ').next().and_then(|x| x.parse().ok()).unwrap_or(32768);
    let look = || { let seen = pids(); (1..=last.min(200_000)).filter(|p| !seen.contains(p) && unsafe { libc::kill(*p as i32, 0) } == 0).filter(|p| read(&format!("/proc/{p}/status")).lines().find_map(|l| l.strip_prefix("Tgid:")?.trim().parse::<u32>().ok()).is_none_or(|t| t == *p)).collect::<BTreeSet<_>>() };
    let a = look(); if a.is_empty() { return vec![]; } std::thread::sleep(std::time::Duration::from_millis(300)); let b = look(); a.intersection(&b).map(|p| format!("program number {p} is hiding")).collect()
}
/// Memory that can run code, line by line from /proc/PID/maps. Returns what does not come from Tyronne OS.
pub fn odd_memory(maps: &str, ok: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
    // Graphics drivers build small programs for the graphics card in memory. Nothing else may.
    let draws = ["libgallium", "libLLVM", "libnvidia-"].iter().any(|g| maps.contains(g)); let mut v = BTreeSet::new();
    for l in maps.lines() { let mut f = l.split_whitespace(); let (_, perm) = (f.next(), f.next().unwrap_or("")); if !perm.contains('x') { continue; }
        let p = l.splitn(6, ' ').nth(5).unwrap_or("").trim();
        if p.starts_with("[vdso]") || p.starts_with("[vsyscall]") { continue; }
        if p.is_empty() || p.starts_with("[anon") || p.starts_with("/dev/nvidia") || p.starts_with("/dev/zero") || p.starts_with("/memfd:") { if !draws { v.insert("code that came from no file".to_string()); } continue; }
        if p.starts_with('[') { v.insert(format!("code in the {} area", p.trim_matches(['[', ']']))); continue; }
        if p.ends_with(" (deleted)") || !ok(p) { v.insert(format!("code from {p}")); }
        if perm.contains('w') { v.insert(format!("writable code from {p}")); } }
    v
}
fn programs(l: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut foreign, mut inject) = (BTreeSet::new(), vec![]); let mut known: BTreeMap<String, bool> = BTreeMap::new();
    if Path::new("/etc/ld.so.preload").exists() { inject.push("a file forces extra code into every program: /etc/ld.so.preload".into()); }
    for p in pids() {
        let Ok(exe) = fs::read_link(format!("/proc/{p}/exe")) else { continue }; let exe = exe.to_string_lossy().into_owned(); let name = read(&format!("/proc/{p}/comm"));
        if !*known.entry(exe.clone()).or_insert_with(|| genuine(l, &exe)) { foreign.insert(format!("{name} ({exe})")); continue; }
        let mut env = vec![]; let _ = File::open(format!("/proc/{p}/environ")).and_then(|mut f| f.read_to_end(&mut env));
        for e in env.split(|b| *b == 0) { let e = String::from_utf8_lossy(e); if e.starts_with("LD_PRELOAD=") || e.starts_with("LD_AUDIT=") { inject.push(format!("{name} was started with {e}")); } }
        if read(&format!("/proc/{p}/status")).lines().any(|l| l.strip_prefix("TracerPid:").is_some_and(|t| t.trim() != "0")) { inject.push(format!("{name} is being controlled by another program")); }
        let maps = fs::read_to_string(format!("/proc/{p}/maps")).unwrap_or_default();
        for o in odd_memory(&maps, &|f| genuine(l, f)) { inject.push(format!("{name} holds {o}")); }
    }
    (foreign.into_iter().collect(), inject)
}
fn image() -> Vec<String> {
    let m = read("/run/tyronne/manifest"); if m.is_empty() { return vec!["the list of system files is missing".into()]; }
    m.lines().filter_map(|l| l.split_once("  ")).filter_map(|(sum, n)| match vault::print_of(&format!("/run/tyronne/modules/{n}")) { Ok((_, h)) if h == sum => None, Ok(_) => Some(format!("{n} was changed in memory")), Err(e) => Some(format!("{n}: {e}")) }).collect()
}
/// Files added over the read-only system since start. Settings that the system writes itself are listed by name.
fn added() -> Vec<String> {
    let mut f = vec![]; files(Path::new(CHANGES), &mut f);
    f.iter().filter_map(|p| p.strip_prefix(CHANGES)).filter(|p| p.starts_with("/usr/") || p.starts_with("/opt/") || (p.starts_with("/etc/") && !WRITTEN.contains(p)) || ["/bin", "/sbin", "/lib", "/lib64", "/boot"].iter().any(|d| p == d || p.starts_with(&format!("{d}/")))).map(|p| p.to_string()).collect()
}
// The system makes these itself at each start: account lists, its own id and caches. Accounts are tested separately.
const WRITTEN: [&str; 14] = ["/etc/machine-id", "/etc/shadow", "/etc/shadow-", "/etc/passwd", "/etc/passwd-", "/etc/group", "/etc/group-", "/etc/gshadow", "/etc/gshadow-", "/etc/.pwd.lock", "/etc/.updated", "/etc/mtab", "/etc/ld.so.cache", "/etc/profile.d/70-systemd-shell-extra.sh"];
/// Only root may have number 0, and only root and tyronne may have a real program to log in with.
pub fn account_problem(passwd: &str) -> Vec<String> {
    passwd.lines().filter_map(|l| { let f: Vec<&str> = l.split(':').collect(); if f.len() < 7 { return Some(format!("broken line: {l}")); }
        if f[2] == "0" && f[0] != "root" { return Some(format!("{} has superuser rights", f[0])); }
        (!["root", "tyronne", "sync"].contains(&f[0]) && !f[6].ends_with("nologin") && !f[6].ends_with("/false")).then(|| format!("{} can log in with {}", f[0], f[6])) }).collect()
}
pub fn running() -> Vec<Line> {
    let l = layers(); if l.is_empty() { return vec![line("Every byte of Tyronne OS is original", vec!["the system files could not be found".into()])]; }
    let (foreign, inject) = programs(&l);
    vec![line("Every byte of Tyronne OS is original", image()), line("No system file was added or replaced", added()), line("No extra account has superuser or login rights", account_problem(&read("/etc/passwd"))), line("Only Tyronne OS programs are running", foreign),
        line("No code was injected into a running program", inject), line("Only Tyronne OS drivers are loaded, none hidden or forced", drivers(&l)), line("No program is hiding", hidden())]
}

// ---- exact sizes ----
/// Memory modules as the BIOS lists them, in MB.
pub fn fitted_mb(t: &[u8]) -> u64 {
    let (mut i, mut mb) = (0, 0u64);
    while i + 4 <= t.len() { let (k, n) = (t[i], t[i + 1] as usize); if n < 4 || i + n > t.len() { break; }
        if k == 17 && n >= 0x0E { let s = u16::from_le_bytes([t[i + 12], t[i + 13]]); mb += match s { 0 | 0xFFFF => 0, 0x7FFF if n >= 0x20 => u32::from_le_bytes(t[i + 0x1C..i + 0x20].try_into().unwrap()) as u64 & 0x7FFF_FFFF, s if s & 0x8000 != 0 => (s & 0x7FFF) as u64 / 1024, s => s as u64 }; }
        i += n; while i + 1 < t.len() && (t[i] != 0 || t[i + 1] != 0) { i += 1; } i += 2; if k == 127 { break; } }
    mb
}
pub fn fitted() -> u64 { fitted_mb(&fs::read("/sys/firmware/dmi/tables/DMI").unwrap_or_default()) }
fn commas(n: u64) -> String { let s = n.to_string(); s.bytes().enumerate().flat_map(|(i, b)| (i > 0 && (s.len() - i) % 3 == 0).then_some(',').into_iter().chain([b as char])).collect() }
pub fn sizes() -> Vec<String> {
    let m = read("/proc/meminfo"); let g = |k: &str| m.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024;
    let (all, free, fit) = (g("MemTotal"), g("MemAvailable"), fitted()); let rec = read("/data/system/record");
    let disk: u64 = rec.lines().filter_map(|l| l.strip_prefix("file ")?.split(' ').next()?.parse::<u64>().ok()).sum();
    let image: u64 = read("/run/tyronne/manifest").lines().filter_map(|l| l.split_once("  ")).filter_map(|(_, n)| fs::metadata(format!("/run/tyronne/modules/{n}")).ok()).map(|m| m.len()).sum();
    let mut v = vec![format!("SIZE  Tyronne OS system files: {} bytes exactly", commas(image))];
    if disk > 0 { v.push(format!("SIZE  Tyronne OS start partition: {} bytes exactly, all in the record", commas(disk))); }
    v.push(format!("SIZE  Memory fitted {} MB = Tyronne OS and open programs {} MB + free for you {} MB + kept by the hardware and kernel {} MB", commas(fit), commas(all - free), commas(free), commas(fit.saturating_sub(all)))); v
}

pub fn all(on_disk: bool) -> Vec<Line> { let mut v = firmware(); if on_disk { v.extend(drive()); } v.extend(running()); v }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn firmware_bits() {
        let good = 1 | 3 << 6 | 1 << 9 | 1 << 30; assert!(guard_problem(good).is_empty()); assert_eq!(guard_problem(1 << 28).len(), 1); assert_eq!(guard_problem(good & !(1 << 9)).len(), 1); assert_eq!(guard_problem(0).len(), 4);
        assert!(bios_lock_problem(0b100010).is_empty()); assert_eq!(bios_lock_problem(0b1).len(), 3);
    }
    #[test] fn accounts() { let ok = "root:x:0:0::/root:/usr/sbin/nologin\nsys:x:3:3::/dev:/usr/sbin/nologin\ntyronne:x:1000:1000::/home/tyronne:/usr/bin/x\n"; assert!(account_problem(ok).is_empty()); assert_eq!(account_problem(&format!("{ok}bad:x:0:0::/:/usr/sbin/nologin\nbob:x:5:5::/:/usr/bin/foot\n")).len(), 2); }
    #[test] fn kernel_flags() { assert!(taint_problem(1 | 1 << 12).is_empty()); assert_eq!(taint_problem(1 << 13 | 1 << 1).len(), 2); }
    #[test] fn injected_code() {
        let ok = |p: &str| p.starts_with("/usr/"); let clean = "55 r-xp 0 00:1 5    /usr/bin/foot\n7f rw-p 0 00:0 0 \n7f r-xp 0 00:0 0    [vdso]\n";
        assert!(odd_memory(clean, &ok).is_empty());
        assert_eq!(odd_memory(&format!("{clean}7f rwxp 0 00:0 0 \n"), &ok).len(), 1);
        assert_eq!(odd_memory(&format!("{clean}7f r-xp 0 00:0 9    /home/tyronne/evil.so\n"), &ok).into_iter().next().unwrap(), "code from /home/tyronne/evil.so");
        assert_eq!(odd_memory(&format!("{clean}7f r-xp 0 00:0 9    /usr/bin/x (deleted)\n7f r-xp 0 00:0 0    [stack]\n"), &ok).len(), 2);
        assert!(odd_memory("7f rwxp 0 00:0 0 \n7f r-xp 0 00:0 9    /usr/lib/libgallium.so\n", &ok).is_empty());
    }
    #[test] fn memory_modules() { let mut t = vec![17u8, 0x20]; t.resize(0x20, 0); t[12..14].copy_from_slice(&16384u16.to_le_bytes()); t.extend(b"A\0B\0\0"); let one = t.clone(); t.extend(&one); t.extend([127, 4, 0, 0, 0, 0]); assert_eq!(fitted_mb(&t), 32768); assert_eq!(commas(1234567), "1,234,567"); }
}
