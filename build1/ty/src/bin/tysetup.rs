//! Hardware setup at each start: the NVIDIA device files, which normally need a superuser tool.
use std::path::Path;
use std::process::Command;
use ty::*;
fn node(path: &str, major: u32, minor: u32) {
    if Path::new(path).exists() { return; }
    let p = cstr(path);
    unsafe { if libc::mknod(p.as_ptr(), libc::S_IFCHR | 0o666, libc::makedev(major, minor)) == 0 { libc::chmod(p.as_ptr(), 0o666); } }
}
fn major(name: &str) -> Option<u32> { std::fs::read_to_string("/proc/devices").ok()?.lines().find_map(|l| { let (a, b) = l.trim().split_once(' ')?; (b == name).then(|| a.parse().ok())? }) }
/// Best speed this computer can keep up without overheating (requirement 21).
fn tune() {
    let rd = |p: &str| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let set = |p: &str, v: &str| match std::fs::write(p, v) { Ok(()) => println!("{p} = {v}"), Err(e) => println!("{p} not set: {e}") };
    for m in ["coretemp", "dell-smm-hwmon", "intel_rapl_msr", "x86_pkg_temp_thermal"] { let _ = Command::new("/usr/sbin/modprobe").args(["-q", m]).status(); }
    let mains = !std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().any(|e| rd(&format!("{}/type", e.path().display())) == "Mains" && rd(&format!("{}/online", e.path().display())) == "0");
    for e in std::fs::read_dir("/sys/devices/system/cpu/cpufreq").into_iter().flatten().flatten() {
        let g = format!("{}/scaling_governor", e.path().display());
        let have = rd(&format!("{}/scaling_available_governors", e.path().display()));
        let w = if mains { "performance" } else if have.contains("schedutil") { "schedutil" } else { "powersave" };
        if have.contains(w) { set(&g, w); }
    }
    // Some Dells ship a sustained limit far above what the cooling can carry, then overheat. Cap only those,
    // to a third above the processor's own rating, and leave a sane factory limit alone.
    let r = "/sys/class/powercap/intel-rapl:0"; let n = |f: &str| rd(&format!("{r}/{f}")).parse::<u64>().unwrap_or(0);
    let (pl1, tdp) = (n("constraint_0_power_limit_uw"), n("constraint_0_max_power_uw"));
    println!("processor power: sustained {} W, rated {} W, short burst {} W", pl1 / 1_000_000, tdp / 1_000_000, n("constraint_1_power_limit_uw") / 1_000_000);
    if tdp > 0 && pl1 > tdp * 3 / 2 { set(&format!("{r}/constraint_0_power_limit_uw"), &(tdp * 4 / 3).to_string()); }
    // Compressed memory: up to half of the RAM's size, using RAM only for what is really in it
    let z = "/sys/block/zram0"; let kb: u64 = rd("/proc/meminfo").lines().next().and_then(|l| l.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0);
    if rd(&format!("{z}/disksize")) == "0" { set(&format!("{z}/comp_algorithm"), "zstd"); set(&format!("{z}/disksize"), &(kb / 2 * 1024).to_string());
        if Command::new("/usr/sbin/mkswap").arg("/dev/zram0").stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success()) { let _ = Command::new("/usr/sbin/swapon").args(["-p", "100", "/dev/zram0"]).status(); } }
}
fn main() {
    tune();
    let nvidia = std::fs::read_dir("/sys/bus/pci/devices").into_iter().flatten().flatten().any(|d| {
        let r = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap_or_default();
        r("vendor").trim() == "0x10de" && r("class").starts_with("0x03") });
    if !nvidia || cmdline_has("tyronne.safe") { println!("No NVIDIA card in use; Intel or basic display."); return; }
    for m in ["nvidia", "nvidia-modeset", "nvidia-drm", "nvidia-uvm"] {
        match Command::new("/usr/sbin/modprobe").arg(m).status() { Ok(s) if s.success() => println!("{m} loaded"), r => println!("{m} did not load: {r:?}") }
    }
    node("/dev/nvidiactl", 195, 255); node("/dev/nvidia0", 195, 0); node("/dev/nvidia-modeset", 195, 254);
    if let Some(m) = major("nvidia-uvm") { node("/dev/nvidia-uvm", m, 0); node("/dev/nvidia-uvm-tools", m, 1); }
}
