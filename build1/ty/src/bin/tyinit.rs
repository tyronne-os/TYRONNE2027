//! First program after the kernel. Finds the Tyronne OS files, checks every one
//! against the fingerprints built into the startup image, copies them to memory,
//! stacks them and hands over to the system.
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ty::*;

const LOOP_SET_FD: libc::c_ulong = 0x4C00;
const LOOP_CTL_GET_FREE: libc::c_ulong = 0x4C82;

fn logo() {
    use std::os::unix::process::CommandExt; let mut c = std::process::Command::new("/tylogo"); c.arg0("@tylogo").arg("boot").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()); let _ = c.spawn();
}
fn say(s: &str) { if cmdline_has("tyronne.report") { let _ = fs::write("/dev/kmsg", format!("tyronne: {s}\n")); } }

fn stop(s: &str) -> ! {
    let _ = fs::create_dir_all("/run/tyronne"); let _ = fs::write("/run/tyronne/logo-stop", "now"); std::thread::sleep(Duration::from_millis(400)); print!("\x1b[2J\x1b[H\n");
    println!("\n{GOLD}TYRONNE OS could not start{PLAIN}\n\n  {s}\n\n  Nothing on this computer was changed.\n  Turn the computer off, check the USB stick and try again.\n  If it keeps happening, use your spare Tyronne OS stick.\n");
    let _ = io::stdout().flush();
    loop { std::thread::sleep(Duration::from_secs(3600)); }
}

fn on_usb(n: &str) -> bool { fs::canonicalize(format!("/sys/class/block/{n}")).is_ok_and(|p| p.to_string_lossy().contains("/usb")) }

/// Mounts each disk partition read-only until one holds this exact version. An installed computer uses
/// only its own drive; the installer and the preview look at USB sticks first.
fn find_files(first: &str, manifest: &str) -> Option<PathBuf> {
    let disk = cmdline_has("tyronne.disk");
    let m = Path::new("/medium");
    for round in 0..60 {
        let mut names: Vec<String> = fs::read_dir("/sys/class/block").into_iter().flatten().flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !["loop", "ram", "zram", "dm-", "sr", "fd"].iter().any(|x| n.starts_with(x))).collect();
        names.retain(|n| if disk { !on_usb(n) } else { round > 20 || on_usb(n) });
        names.sort();
        for n in names {
            for fsname in ["vfat", "ext4"] {
                let flags = libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
                // "noload" keeps ext4 from replaying its journal, so the disk really is not written
                let opts = if fsname == "ext4" { "noload" } else { "" };
                if mount(&format!("/dev/{n}"), m, fsname, flags, opts).is_ok() {
                    for d in ["tyronne", "tyronne-old"] {
                        let d = m.join(d);
                        if d.join("modules").join(first).is_file() && fs::read_to_string(d.join("manifest")).is_ok_and(|x| x == manifest) { return Some(d.join("modules")); }
                    }
                    unsafe { libc::umount(cstr("/medium").as_ptr()); }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    None
}

/// Copies and fingerprints in one pass, so the checked copy is the one that is used.
fn copy_checked(from: &Path, to: &Path, want: &str) -> io::Result<bool> {
    let (mut i, mut o, mut h, mut b) = (File::open(from)?, File::create(to)?, Sha256::new(), vec![0u8; 1 << 20]);
    loop { let n = i.read(&mut b)?; if n == 0 { break; } h.update(&b[..n]); o.write_all(&b[..n])?; }
    Ok(h.hex() == want)
}

fn attach(file: &Path) -> io::Result<String> {
    let ctl = File::open("/dev/loop-control")?;
    let n = check(unsafe { libc::ioctl(ctl.as_raw_fd(), LOOP_CTL_GET_FREE as _) })?;
    let dev = format!("/dev/loop{n}");
    let (l, f) = (File::open(&dev)?, File::open(file)?);
    check(unsafe { libc::ioctl(l.as_raw_fd(), LOOP_SET_FD as _, f.as_raw_fd()) })?;
    Ok(dev)
}

fn run() -> Result<(), String> {
    let e = |w: &'static str| move |x: io::Error| format!("{w}: {x}");
    for d in ["/proc", "/sys", "/dev", "/run", "/medium", "/new"] { let _ = fs::create_dir_all(d); }
    mount("dev", Path::new("/dev"), "devtmpfs", libc::MS_NOSUID, "mode=0755").ok();
    mount("proc", Path::new("/proc"), "proc", 0, "").map_err(e("proc"))?;
    mount("sys", Path::new("/sys"), "sysfs", 0, "").map_err(e("sys"))?;
    mount("run", Path::new("/run"), "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=0755,size=80%").map_err(e("run"))?;
    logo();
    // Keys pressed while starting must not show up on the logo
    if let Ok(t) = fs::OpenOptions::new().read(true).write(true).open("/dev/tty0") { unsafe { let mut a: libc::termios = std::mem::zeroed(); if libc::tcgetattr(t.as_raw_fd(), &mut a) == 0 { a.c_lflag &= !libc::ECHO; libc::tcsetattr(t.as_raw_fd(), libc::TCSANOW, &a); } } }
    say("starting");
    let manifest = fs::read_to_string("/manifest").map_err(e("The startup image is incomplete"))?;
    let list: Vec<(&str, &str)> = manifest.lines().filter_map(|l| l.split_once("  ")).collect();
    let first = list.first().ok_or("The startup image lists no system files.")?.1;
    let src = find_files(first, &manifest).ok_or("I could not find the Tyronne OS files. Plug the USB stick straight into the laptop.")?;
    let store = Path::new("/run/tyronne/modules");
    fs::create_dir_all(store).map_err(e("memory"))?;
    fs::write("/run/tyronne/manifest", &manifest).map_err(e("memory"))?;
    fs::write("/run/tyronne/bootfiles", fs::read("/bootfiles").unwrap_or_default()).map_err(e("memory"))?;
    let mut layers = vec![];
    for (sum, name) in &list {
        say(&format!("checking {name}"));
        let copy = store.join(name);
        match copy_checked(&src.join(name), &copy, sum) {
            Ok(true) => {}
            Ok(false) => return Err(format!("{name} has been changed or damaged, so I refused to use it.")),
            Err(x) => return Err(format!("{name} could not be read: {x}")),
        }
        let at = PathBuf::from(format!("/run/tyronne/layer/{name}"));
        fs::create_dir_all(&at).map_err(e("memory"))?;
        let dev = attach(&copy).map_err(e("loop device"))?;
        mount(&dev, &at, "squashfs", libc::MS_RDONLY | libc::MS_NODEV | libc::MS_NOSUID, "").map_err(|x| format!("{name} could not be opened: {x}"))?;
        layers.insert(0, at.to_string_lossy().into_owned());
    }
    unsafe { libc::umount(cstr("/medium").as_ptr()); }
    let rw = Path::new("/run/tyronne/changes");
    fs::create_dir_all(rw).map_err(e("memory"))?;
    mount("changes", rw, "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=0755,size=50%").map_err(e("memory"))?;
    for d in ["up", "work"] { fs::create_dir_all(rw.join(d)).map_err(e("memory"))?; }
    // nosuid: no file can hand out superuser rights, even if one slipped in
    mount("tyronne", Path::new("/new"), "overlay", libc::MS_NOSUID | libc::MS_NODEV,
        &format!("lowerdir={},upperdir=/run/tyronne/changes/up,workdir=/run/tyronne/changes/work", layers.join(":"))).map_err(e("Could not stack the system files"))?;
    for d in ["dev", "proc", "sys", "run"] {
        fs::create_dir_all(format!("/new/{d}")).ok();
        let (a, b) = (cstr(&format!("/{d}")), cstr(&format!("/new/{d}")));
        check(unsafe { libc::mount(a.as_ptr(), b.as_ptr(), std::ptr::null(), libc::MS_MOVE, std::ptr::null()) }).map_err(e("move"))?;
    }
    say("ready");
    std::env::set_current_dir("/new").map_err(e("switch"))?;
    let (dot, root) = (cstr("."), cstr("/"));
    check(unsafe { libc::mount(dot.as_ptr(), root.as_ptr(), std::ptr::null(), libc::MS_MOVE, std::ptr::null()) }).map_err(e("switch"))?;
    check(unsafe { libc::chroot(dot.as_ptr()) }).map_err(e("switch"))?;
    std::env::set_current_dir("/").map_err(e("switch"))?;
    use std::os::unix::process::CommandExt;
    // Stray lines from the system's own start would wipe the maker's logo. Its messages go to the journal.
    if let (Ok(n), false) = (fs::OpenOptions::new().read(true).write(true).open("/dev/null"), cmdline_has("tyronne.report")) { unsafe { for f in 0..3 { libc::dup2(n.as_raw_fd(), f); } } }
    Err(format!("The system did not start: {}", std::process::Command::new("/usr/lib/systemd/systemd").exec()))
}
fn main() { if let Err(x) = run() { stop(&x) } }
