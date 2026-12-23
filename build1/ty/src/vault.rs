//! The installed computer: encrypted storage, tamper record and drive facts. Used by login and installer.
use crate::*;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

pub const ESP: &str = "/run/tyronne/esp";
pub const MAP: &str = "/dev/mapper/tydata";
pub const BOOT_FILES: [&str; 5] = ["tyronne/kernel", "tyronne/start.img", "tyronne/manifest", "tyronne/font.pf2", "EFI/BOOT/BOOTX64.EFI"];

pub fn read(p: &str) -> String { fs::read_to_string(p).unwrap_or_default().trim().to_string() }
pub fn mounted(at: &str) -> bool { read("/proc/mounts").lines().any(|l| l.split(' ').nth(1) == Some(at)) }

/// Runs one system tool. The error text is the tool's own last words.
pub fn run(cmd: &str, args: &[&str], input: Option<&[u8]>) -> Result<String, String> {
    let mut c = Command::new(cmd).args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{cmd}: {e}"))?;
    if let (Some(d), Some(mut i)) = (input, c.stdin.take()) { let _ = i.write_all(d); }
    let o = c.wait_with_output().map_err(|e| format!("{cmd}: {e}"))?;
    if o.status.success() { return Ok(String::from_utf8_lossy(&o.stdout).into_owned()); }
    let e = String::from_utf8_lossy(&o.stderr);
    Err(format!("{}: {}", cmd.rsplit('/').next().unwrap(), e.trim().lines().last().unwrap_or("failed without a message")))
}
/// Size and fingerprint of a file.
pub fn print_of(p: &str) -> std::io::Result<(u64, String)> {
    let (mut f, mut h, mut n, mut b) = (fs::File::open(p)?, Sha256::new(), 0u64, vec![0u8; 1 << 20]);
    loop { let k = f.read(&mut b)?; if k == 0 { break; } h.update(&b[..k]); n += k as u64; }
    Ok((n, h.hex()))
}
/// Partition device by the name written in the partition table.
pub fn partition(label: &str) -> Option<String> {
    fs::read_dir("/sys/class/block").ok()?.flatten().find(|e| {
        let usb = e.path().canonicalize().is_ok_and(|p| p.to_string_lossy().contains("/usb"));
        !usb && read(&format!("{}/uevent", e.path().display())).lines().any(|l| l == format!("PARTNAME={label}"))
    }).map(|e| format!("/dev/{}", e.file_name().to_string_lossy()))
}
/// Recovery keys are typed by hand: ignore dashes, spaces and capitals.
pub fn tidy_key(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect() }
pub fn open(dev: &str, secret: &str) -> Result<(), String> {
    let go = |k: &str| run("/usr/sbin/cryptsetup", &["open", "--type", "luks2", "--allow-discards", "--perf-no_read_workqueue", "--perf-no_write_workqueue", "--key-file", "-", dev, "tydata"], Some(k.as_bytes())).map(|_| ());
    go(secret).or_else(|e| { let k = tidy_key(secret); if k.len() == 40 && k != secret { go(&k) } else { Err(e) } })
}
/// Swaps the password (slot 0) using the recovery key (slot 1). The recovery key is never removed.
pub fn new_password(dev: &str, key: &str, new: &str) -> Result<(), String> {
    let (k, n) = ("/run/tyronne/k", "/run/tyronne/n"); let s = |e: std::io::Error| e.to_string();
    for (f, v) in [(k, key), (n, new)] { fs::write(f, "").map_err(s)?; fs::set_permissions(f, fs::Permissions::from_mode(0o600)).map_err(s)?; fs::write(f, v).map_err(s)?; }
    let _ = run("/usr/sbin/cryptsetup", &["luksKillSlot", "--batch-mode", "--key-file", k, dev, "0"], None);
    let r = run("/usr/sbin/cryptsetup", &["luksAddKey", "--batch-mode", "--key-slot", "0", "--key-file", k, dev, n], None); for f in [k, n] { let _ = fs::remove_file(f); } r.map(|_| ())
}
pub fn mount_data() -> Result<(), String> {
    // 1 means "found and fixed something", which is a success
    let c = Command::new("/usr/sbin/e2fsck").args(["-p", MAP]).stdout(Stdio::null()).stderr(Stdio::null()).status().ok().and_then(|s| s.code()).unwrap_or(8);
    if c > 1 { run("/usr/sbin/e2fsck", &["-y", MAP], None).map(|_| ()).or_else(|e| if c < 4 { Ok(()) } else { Err(e) })?; }
    fs::create_dir_all("/data").map_err(|e| e.to_string())?;
    mount(MAP, Path::new("/data"), "ext4", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOATIME, "").map_err(|e| format!("The encrypted storage did not open: {e}"))
}
pub fn bind(from: &str, to: &str, noexec: bool) -> std::io::Result<()> {
    let (a, b) = (cstr(from), cstr(to));
    check(unsafe { libc::mount(a.as_ptr(), b.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) })?;
    let f = libc::MS_BIND | libc::MS_REMOUNT | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOATIME | if noexec { libc::MS_NOEXEC } else { 0 };
    check(unsafe { libc::mount(std::ptr::null(), b.as_ptr(), std::ptr::null(), f, std::ptr::null()) }).map(|_| ())
}
pub fn mount_esp(dev: &str, write: bool) -> Result<(), String> {
    fs::create_dir_all(ESP).ok();
    if mounted(ESP) { let _ = umount(ESP); }
    mount(dev, Path::new(ESP), "vfat", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC | if write { 0 } else { libc::MS_RDONLY }, "umask=0077").map_err(|e| format!("The start partition did not open: {e}"))
}
pub fn umount(at: &str) -> std::io::Result<()> { unsafe { libc::sync(); } check(unsafe { libc::umount(cstr(at).as_ptr()) }).map(|_| ()) }

/// Facts about this computer that should not change by themselves.
pub fn facts() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = ["sys_vendor", "product_name", "product_sku", "product_serial", "board_serial", "bios_version", "bios_date"].iter()
        .map(|k| (k.to_string(), read(&format!("/sys/class/dmi/id/{k}")))).collect();
    let kb: u64 = read("/proc/meminfo").lines().next().and_then(|l| l.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0);
    v.push(("memory_gb".into(), ((kb + 1_500_000) / 1_048_576).to_string()));
    v.push(("memory_fitted_mb".into(), crate::guard::fitted().to_string()));
    if let Some(d) = crate::guard::disk_facts() { v.push(("partitions".into(), d.parts.len().to_string())); v.push(("partition_table".into(), d.layout)); }
    v.push(("programs_before_start".into(), crate::guard::early_programs().join(","))); v.push(("other_systems".into(), crate::guard::foreign_starts().join(",")));
    // The security chip measures the firmware itself before anything of ours runs
    for n in [0, 2] { let p = read(&format!("/sys/class/tpm/tpm0/pcr-sha256/{n}")); if !p.is_empty() { v.push((format!("firmware_measure_{n}"), p)); } }
    v
}
fn all_files(root: &str, at: &str, v: &mut Vec<String>) {
    for e in fs::read_dir(format!("{root}/{at}")).into_iter().flatten().flatten() {
        let n = if at.is_empty() { e.file_name().to_string_lossy().into_owned() } else { format!("{at}/{}", e.file_name().to_string_lossy()) };
        if e.path().is_dir() { all_files(root, &n, v) } else if n != "first-start" && n != "first-password" { v.push(n) }
    }
}
/// Size and fingerprint of every file on the start partition.
pub fn file_record(root: &str) -> Vec<String> {
    let mut f = vec![]; all_files(root, "", &mut f); f.sort();
    f.iter().map(|n| match print_of(&format!("{root}/{n}")) { Ok((s, h)) => format!("file {s} {h} {n}"), Err(e) => format!("file 0 unreadable:{e} {n}") }).collect()
}
pub fn write_record(at: &str, files: &[String]) -> std::io::Result<()> {
    let mut o = files.join("\n") + "\n";
    for (k, v) in facts() { o += &format!("fact {k} {v}\n"); }
    fs::write(at, o)?; fs::set_permissions(at, fs::Permissions::from_mode(0o600))
}
/// What differs between the record and now. Empty means nothing changed.
pub fn compare(record: &str, now: &[String]) -> Vec<String> {
    let name = |l: &str| l.splitn(4, ' ').nth(3).unwrap_or("").to_string();
    let size = |l: &str| l.split(' ').nth(1).unwrap_or("").to_string();
    let old: Vec<&str> = record.lines().filter(|l| l.starts_with("file ")).collect();
    let mut d = vec![];
    for o in &old { match now.iter().find(|n| name(n) == name(o)) {
        None => d.push(format!("{} is missing", name(o))),
        Some(n) if n == o => {}
        Some(n) if size(n) != size(o) => d.push(format!("{} changed size: {} to {} bytes", name(o), size(o), size(n))),
        Some(_) => d.push(format!("{} was changed, same size", name(o))) } }
    for n in now { if !old.iter().any(|o| name(o) == name(n)) { d.push(format!("{} was added", name(n))); } }
    d
}
pub fn compare_facts(record: &str, now: &[(String, String)]) -> Vec<String> {
    now.iter().filter_map(|(k, v)| {
        let old = record.lines().find_map(|l| l.strip_prefix(&format!("fact {k} ")).or_else(|| (l == format!("fact {k}")).then_some("")))?;
        (old.trim() != v).then(|| format!("{}: was \"{}\", now \"{}\"", k.replace('_', " "), old.trim(), v))
    }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn spots_changes() {
        let rec = "file 10 aa tyronne/kernel\nfile 5 bb EFI/BOOT/BOOTX64.EFI\nfile 7 cc gone\nfact bios_version 1.42.0\nfact board_serial \n";
        let now: Vec<String> = ["file 10 ab tyronne/kernel", "file 6 bb EFI/BOOT/BOOTX64.EFI", "file 1 dd extra"].map(String::from).into();
        assert_eq!(compare(rec, &now), ["tyronne/kernel was changed, same size", "EFI/BOOT/BOOTX64.EFI changed size: 5 to 6 bytes", "gone is missing", "extra was added"]);
        assert!(compare("file 1 a b", &["file 1 a b".to_string()]).is_empty());
        assert_eq!(compare_facts(rec, &[("bios_version".into(), "1.43.0".into()), ("board_serial".into(), "".into()), ("new".into(), "x".into())]).len(), 1);
    }
    #[test] fn recovery_key_typing() { assert_eq!(tidy_key("abcde-FGHJK 12345"), "ABCDEFGHJK12345"); }
}
