//! Checks the running system against REQUIREMENTS.md and writes a plain report.
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

fn walk(d: &Path, dev: u64, f: &mut dyn FnMut(&Path, &fs::Metadata)) {
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if let Ok(m) = fs::symlink_metadata(&p) { f(&p, &m); if m.is_dir() && m.dev() == dev { walk(&p, dev, f); } }
    }
}
/// Sockets that anything outside this computer could reach. Loopback does not count.
fn open_ports() -> Vec<String> {
    let mut v = vec![];
    for n in ["tcp", "tcp6", "udp", "udp6", "raw", "raw6", "packet"] {
        for l in fs::read_to_string(format!("/proc/net/{n}")).unwrap_or_default().lines().skip(1) {
            let a = l.split_whitespace().nth(1).unwrap_or("");
            let local = a.starts_with("0100007F:") || a.starts_with("00000000000000000000000001000000:");
            if !local { v.push(format!("{n} {a}")); }
        }
    }
    v
}
fn main() {
    let mut r: Vec<(bool, &str, String)> = vec![];
    let nets: Vec<String> = fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    r.push((nets == ["lo"], "No network devices", nets.join(" ")));
    let p = open_ports(); r.push((p.is_empty(), "Nothing listening to the outside", p.join(", ")));
    let mods = fs::read_to_string("/proc/modules").unwrap_or_default();
    let bad: Vec<&str> = mods.lines().filter_map(|l| l.split(' ').next()).filter(|m| ["tun", "bridge", "wireguard", "bluetooth", "cfg80211", "mac80211", "usbnet", "kvm", "virtio", "uinput", "uhid", "usblp", "thunderbolt", "usbmon"].iter().any(|b| m.starts_with(b))).collect();
    r.push((bad.is_empty(), "No tunnel, wireless, printer or virtual drivers", bad.join(" ")));
    let nodes: Vec<&str> = ["/dev/net/tun", "/dev/kvm", "/dev/uinput", "/dev/uhid", "/dev/vhost-net", "/dev/usbmon0", "/dev/mem", "/dev/kmem"].into_iter().filter(|p| Path::new(p).exists()).collect();
    r.push((nodes.is_empty(), "No tunnel, fake-input or spying devices", nodes.join(" ")));
    let banned = ["bash", "sh", "dash", "zsh", "ash", "busybox", "python", "python3", "perl", "node", "npm", "sudo", "su", "doas", "pkexec", "ssh", "sshd", "scp", "sftp", "curl", "wget", "nc", "ncat", "netcat", "telnet", "rsync", "nmcli", "connmanctl", "wpa_supplicant", "iwctl", "bluetoothctl", "Xorg", "Xwayland", "x11vnc", "wayvnc", "grim", "scrot", "wf-recorder", "wtype", "ydotool", "xdotool", "cupsd", "lp", "avahi-daemon", "qemu-system-x86_64", "apt", "apt-get", "dpkg", "chromium", "firefox", "openvpn", "wg", "ip", "ifconfig"];
    let (mut found, mut suid): (Vec<PathBuf>, Vec<PathBuf>) = (vec![], vec![]);
    let dev = fs::metadata("/").map(|m| m.dev()).unwrap_or(0);
    for top in ["/usr", "/etc", "/opt", "/var", "/home", "/root"] {
        walk(Path::new(top), dev, &mut |p, m| {
            if m.is_file() && m.permissions().mode() & 0o6000 != 0 { suid.push(p.into()); }
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !m.is_dir() && ["bin", "sbin"].iter().any(|d| p.parent().is_some_and(|q| q.ends_with(d))) && (banned.contains(&n.as_str()) || n.starts_with("python3.") || n.starts_with("perl5")) { found.push(p.into()); }
        });
    }
    let show = |v: &[PathBuf]| v.iter().take(8).map(|p| p.display().to_string()).collect::<Vec<_>>().join(" ");
    r.push((found.is_empty(), "No shells, remote, network, capture or admin tools", show(&found)));
    r.push((suid.is_empty(), "No file can grant superuser rights", show(&suid)));
    let root_nosuid = fs::read_to_string("/proc/mounts").unwrap_or_default().lines().any(|l| { let f: Vec<&str> = l.split(' ').collect(); f.len() > 3 && f[1] == "/" && f[3].split(',').any(|o| o == "nosuid") });
    r.push((root_nosuid, "The system ignores superuser files even if one is added", String::new()));
    let shadow = fs::read_to_string("/etc/shadow").unwrap_or_default();
    let open: Vec<&str> = shadow.lines().filter(|l| l.split(':').nth(1).is_some_and(|h| !h.starts_with('!') && !h.starts_with('*'))).map(|l| l.split(':').next().unwrap()).collect();
    r.push((!shadow.is_empty() && open.is_empty(), "No other account can log in, including root", open.join(" ")));
    let groups = fs::read_to_string("/etc/group").unwrap_or_default();
    let mine: Vec<&str> = groups.lines().filter(|l| l.rsplit(':').next().is_some_and(|m| m.split(',').any(|u| u == "tyronne"))).collect();
    r.push((mine.is_empty(), "You belong to no shared or admin group", mine.join(" ")));
    let s = "/run/tyronne-script-test"; let _ = fs::write(s, "#!/usr/bin/cat\n"); let _ = fs::set_permissions(s, fs::Permissions::from_mode(0o755));
    let ran = Command::new(s).output(); let _ = fs::remove_file(s);
    r.push((matches!(&ran, Err(e) if e.raw_os_error() == Some(libc::ENOEXEC)), "Script files do not run", match ran { Err(e) => e.to_string(), Ok(_) => "a script ran".into() }));
    let ttys: Vec<String> = Command::new("/usr/bin/systemctl").args(["list-units", "--plain", "--no-legend", "--state=active,activating", "getty@*", "serial-getty@*", "autovt@*", "debug-shell*", "ssh*"]).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.to_string()).collect()).unwrap_or_default();
    r.push((ttys.is_empty(), "One login screen only", ttys.join(", ")));
    let text = fs::read_dir("/sys/class/vtconsole").into_iter().flatten().flatten().any(|e| { let g = |f: &str| fs::read_to_string(e.path().join(f)).unwrap_or_default(); g("name").contains("frame buffer") && g("bind").trim() == "1" });
    r.push((text && Path::new("/sys/class/graphics/fb0").exists(), "A visible text screen is always available", "no text display is connected to the graphics driver".into()));
    if ty::cmdline_has("tyronne.disk") {
        let m = fs::read_to_string("/proc/mounts").unwrap_or_default();
        r.push((m.lines().any(|l| l.starts_with("/dev/mapper/tydata /data ")) && m.lines().any(|l| l.starts_with("/dev/mapper/tydata /home/tyronne ")), "Your files are on the encrypted drive", "the encrypted storage is not open yet".into()));
        let t = ty::vault::read("/run/tyronne-report/tamper"); r.push((t == "OK", "Start files, sizes and firmware match the record", t.replace('\n', "; ")));
    }
    r.push((ty::vault::read("/proc/swaps").contains("zram0"), "Compressed memory is on", String::new()));
    let more = ty::guard::all(ty::cmdline_has("tyronne.disk") && ty::vault::mounted("/data"));
    let notes: Vec<_> = more.iter().filter(|x| x.ok.is_none()).collect();
    r.extend(more.iter().filter_map(|x| Some((x.ok?, x.name, x.why.clone()))));
    let pass = r.iter().filter(|x| x.0).count(); let clock = Command::new("/usr/bin/date").arg("+%H:%M").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let mut out = format!("{pass} of {} checks passed at {clock}{}\n", r.len(), if notes.is_empty() { String::new() } else { format!(", {} could not be tested here", notes.len()) });
    r.sort_by_key(|x| x.0); for s in ty::guard::sizes() { out += &format!("{s}\n"); }
    for (ok, name, why) in &r { out += &format!("{}  {name}{}\n", if *ok { "PASS" } else { "FAIL" }, if *ok || why.is_empty() { String::new() } else { format!(": {why}") }); }
    for x in &notes { out += &format!("NOTE  {}: {}\n", x.name, x.why); }
    let _ = fs::create_dir_all("/run/tyronne-report"); let _ = fs::write("/run/tyronne-report/checks", &out);
    if ty::cmdline_has("tyronne.report") { if let Ok(mut f) = fs::OpenOptions::new().write(true).open("/dev/ttyS0") { let _ = write!(f, "\n=== TYRONNE CHECKS ===\n{out}=== END ===\n"); } }
    print!("{out}");
}
