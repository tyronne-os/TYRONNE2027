// Passwords and typed answers, shared by the login and the installer.
#[link(name = "crypt")]
extern "C" { fn crypt(k: *const c_char, s: *const c_char) -> *mut c_char; fn crypt_gensalt(p: *const c_char, n: libc::c_ulong, r: *const c_char, l: i32) -> *mut c_char; }

fn hash(pw: &str, salt: &str) -> Option<String> {
    let (p, s) = (cstr(pw), cstr(salt));
    let r = unsafe { crypt(p.as_ptr(), s.as_ptr()) };
    if r.is_null() { return None; }
    let h = unsafe { CStr::from_ptr(r) }.to_string_lossy().into_owned();
    (!h.starts_with('*')).then_some(h)
}
fn random(n: usize) -> io::Result<Vec<u8>> { let mut r = vec![0u8; n]; fs::File::open("/dev/urandom")?.read_exact(&mut r)?; Ok(r) }
fn new_hash(pw: &str) -> Option<String> {
    let r = random(32).ok()?;
    let p = cstr("$y$");
    let s = unsafe { crypt_gensalt(p.as_ptr(), 0, r.as_ptr() as _, 32) };
    if s.is_null() { return None; }
    let salt = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
    hash(pw, &salt)
}
/// The moving logo at the top of the text screens. One at a time, and never in the way if it can't run.
const LOGO_PID: &str = "/run/tyronne/logo.pid";
fn logo_pid() -> Option<i32> { let p: i32 = fs::read_to_string(LOGO_PID).ok()?.trim().parse().ok()?; (fs::read_to_string(format!("/proc/{p}/comm")).ok()?.trim() == "tylogo" && !fs::read_to_string(format!("/proc/{p}/stat")).ok()?.contains(") Z ")).then_some(p) }
fn logo_on() -> bool {
    let _ = fs::write("/run/tyronne/logo-stop", ""); if !std::path::Path::new("/sys/class/graphics/fb0").exists() { return false; } if logo_pid().is_some() { return true; }
    match std::process::Command::new("/usr/bin/tylogo").arg("top").stdin(std::process::Stdio::null()).spawn() { Ok(c) => { let _ = fs::write(LOGO_PID, c.id().to_string()); true } Err(_) => false }
}
#[allow(dead_code)]
fn logo_off() { if let Some(p) = logo_pid() { unsafe { libc::kill(p, libc::SIGKILL); libc::waitpid(p, std::ptr::null_mut(), 0); } } let _ = fs::remove_file(LOGO_PID); }
/// Clears the screen under the logo, and keeps text from ever scrolling over it.
fn page(title: &str) {
    // The text screen only wakes up at the first letter. Until then it claims to be 80 by 25, so wait for it.
    let awake = || fs::read_dir("/sys/class/vtconsole").into_iter().flatten().flatten().any(|e| { let g = |f: &str| fs::read_to_string(e.path().join(f)).unwrap_or_default(); g("name").contains("frame buffer") && g("bind").trim() == "1" });
    if !awake() { put("."); for _ in 0..30 { if awake() { break; } std::thread::sleep(std::time::Duration::from_millis(50)); } std::thread::sleep(std::time::Duration::from_millis(100)); }
    let size = fs::read_to_string("/sys/class/graphics/fb0/virtual_size").unwrap_or_default(); let (w, h) = size.trim().split_once(',').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((0, 0));
    let mut z: libc::winsize = unsafe { std::mem::zeroed() }; unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut z); } let rows = z.ws_row as u32;
    if h > 0 && rows >= 25 && logo_on() { let top = rows * (w * 116 / 1000 + h * 4 / 100) / h + 2; put(&format!("\x1b[0m\x1b[r\x1b[2J\x1b[{top};{rows}r\x1b[{top};1H")); } else { put(&format!("\x1b[0m\x1b[r\x1b[2J\x1b[H\n   {GOLD}T Y R O N N E   O S{PLAIN}\n\n")); }
    if !title.is_empty() { put(&format!("   {GOLD}{title}{PLAIN}\n\n")); }
}
/// Prints without ever crashing, because the screen can be reset underneath us.
fn put(s: &str) { let mut o = io::stdout(); let _ = o.write_all(s.as_bytes()); let _ = o.flush(); }
/// Typed letters stay hidden from start to end, not only while a question is waiting for its answer.
fn echo(on: bool) { let mut t: libc::termios = unsafe { std::mem::zeroed() }; unsafe { if libc::tcgetattr(0, &mut t) == 0 { t.c_lflag |= libc::ICANON; if on { t.c_lflag |= libc::ECHO } else { t.c_lflag &= !libc::ECHO } libc::tcsetattr(0, libc::TCSANOW, &t); } } }
fn line() -> String { let mut s = String::new(); if io::stdin().lock().read_line(&mut s).unwrap_or(0) == 0 { std::thread::sleep(Duration::from_secs(1)); } s.trim_end_matches(['\n', '\r']).to_string() }
fn ask(prompt: &str) -> String { echo(false); put(prompt); let s = line(); put("\n"); s }
#[allow(dead_code)]
fn ask_seen(prompt: &str) -> String { put(prompt); echo(true); let s = line(); echo(false); s }
#[allow(dead_code)]
fn ask_twice(prompt: &str, least: usize) -> String {
    loop {
        let a = ask(prompt);
        if a.chars().count() < least { put(&format!("   Please use at least {least} characters.\n\n")); continue; }
        if a == ask("   Type it again: ") { return a; }
        put("   Those did not match. Try again.\n\n");
    }
}
