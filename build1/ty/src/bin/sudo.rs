//! `sudo` for the owner of this computer. It asks for the password on the terminal and hands its own input and
//! output to the root helper, so `>` and `|` work. Ctrl+C is passed on to what the helper started.
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const HELP: &str = "sudo command      run a command as root\nsudo -i, sudo su -  a root shell in /root\nsudo -s, sudo su    a root shell here\nsudo -v           check the password\nsudo -l           what you may run\nType exit to leave a root shell.";
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn on_int(_: libc::c_int) { STOP.store(true, Ordering::SeqCst) }

/// The command to run and the folder to run it in. Err is something to print instead, with the exit code.
fn read_args(mut a: Vec<String>, cwd: String) -> Result<(Vec<String>, String), (i32, String)> {
    let (mut login, mut shell) = (false, false);
    while let Some(o) = a.first().cloned() {
        if !o.starts_with('-') { break; }
        a.remove(0);
        match o.as_str() {
            "--" => break,
            "-i" | "--login" => login = true,
            "-s" | "--shell" => shell = true,
            "-E" | "-H" | "-S" | "--preserve-env" => {}
            "-h" | "--help" => return Err((0, HELP.into())),
            "-k" | "-K" => return Err((0, "sudo asks for the password every time, so there is nothing to forget.".into())),
            "-l" => return Err((0, "You may run any command as root, with your password.".into())),
            "-v" => a = vec!["true".into()],
            "-u" if a.first().is_some_and(|u| u == "root") => { a.remove(0); }
            "-u" => return Err((1, "sudo: only root is available".into())),
            _ => return Err((1, format!("sudo: {o} is not supported\n{HELP}"))),
        }
    }
    if a.first().is_some_and(|c| c == "su") {
        let rest: Vec<&str> = a[1..].iter().map(String::as_str).collect();
        match rest.as_slice() { [] | ["root"] => shell = true, ["-" | "-l"] | ["-" | "-l", "root"] => login = true, _ => return Err((1, "sudo: only \"su\" and \"su -\" are available".into())) }
        a.clear();
    }
    if a.is_empty() { if !login && !shell { return Err((1, HELP.into())); } a.push("/usr/bin/tysh".into()); }
    if a[0] == "cd" { return Err((1, "sudo: cd is part of the shell. Use sudo -i, then cd.".into())); }
    if a[0].contains('=') && !a[0].starts_with('/') { a.insert(0, "env".into()); }
    Ok((a, if login { "/root".into() } else { cwd }))
}

/// Sends the request, with this program's input and output attached to the first byte.
fn hand_over(s: &mut UnixStream, request: &str) -> std::io::Result<()> {
    unsafe {
        let fds = [0 as libc::c_int, 1, 2]; let mut byte = [2u8]; let mut iov = libc::iovec { iov_base: byte.as_mut_ptr() as _, iov_len: 1 };
        let mut space = [0u64; 8]; let mut m: libc::msghdr = std::mem::zeroed(); m.msg_iov = &mut iov; m.msg_iovlen = 1;
        m.msg_control = space.as_mut_ptr() as _; m.msg_controllen = libc::CMSG_SPACE(std::mem::size_of_val(&fds) as u32) as _;
        let c = libc::CMSG_FIRSTHDR(&m); (*c).cmsg_level = libc::SOL_SOCKET; (*c).cmsg_type = libc::SCM_RIGHTS; (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of_val(&fds) as u32) as _;
        std::ptr::copy_nonoverlapping(fds.as_ptr(), libc::CMSG_DATA(c) as *mut libc::c_int, fds.len());
        if libc::sendmsg(s.as_raw_fd(), &m, 0) != 1 { return Err(std::io::Error::last_os_error()); }
    }
    s.write_all(request.as_bytes())?; s.shutdown(std::net::Shutdown::Write)
}

fn main() {
    let cwd = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or("/".into());
    let (cmd, dir) = match read_args(std::env::args().skip(1).collect(), cwd) { Ok(x) => x, Err((code, say)) => { println!("{say}"); std::process::exit(code) } };
    if unsafe { libc::getuid() } == 0 { let e = std::process::Command::new(&cmd[0]).args(&cmd[1..]).current_dir(&dir).exec(); eprintln!("sudo: {}: {e}", cmd[0]); std::process::exit(1) }
    // The password is read from the terminal itself, so it never eats what is piped in
    let Ok(mut tty) = OpenOptions::new().read(true).write(true).open("/dev/tty") else { eprintln!("sudo: it needs to be typed in a terminal"); std::process::exit(1) };
    let _ = write!(tty, "Password for sudo (it shows as you type): "); let mut pass = String::new(); let _ = BufReader::new(&tty).read_line(&mut pass);
    let r = (|| -> std::io::Result<String> {
        let mut q = vec![pass.trim_end_matches(['\r', '\n']).to_string(), dir]; q.extend(cmd);
        let mut s = UnixStream::connect(ty::pass::SOCKET)?;
        unsafe { libc::signal(libc::SIGINT, on_int as *const () as libc::sighandler_t); }
        hand_over(&mut s, &q.join("\0"))?;
        s.set_read_timeout(Some(Duration::from_millis(100)))?; let (mut t, mut b) = (Vec::new(), [0u8; 256]);
        loop {
            if STOP.swap(false, Ordering::SeqCst) { if let Ok(mut i) = UnixStream::connect(ty::pass::SOCKET) { let _ = write!(i, "\u{1}int\0{}", std::process::id()); } }
            match s.read(&mut b) { Ok(0) => break, Ok(n) => t.extend_from_slice(&b[..n]), Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted | std::io::ErrorKind::TimedOut) => {} Err(e) => return Err(e) }
        }
        Ok(String::from_utf8_lossy(&t).into_owned())
    })();
    let t = r.unwrap_or_else(|e| format!("1 sudo: {e}\n")); let (code, say) = t.split_once(' ').unwrap_or(("1", "sudo: the helper did not answer\n")); eprint!("{say}"); std::process::exit(code.parse().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(a: &str) -> Result<(Vec<String>, String), (i32, String)> { read_args(a.split_whitespace().map(String::from).collect(), "/here".into()) }
    #[test] fn options() {
        for a in ["-i", "su -", "su - root"] { assert_eq!(r(a).unwrap(), (vec!["/usr/bin/tysh".into()], "/root".into()), "{a}"); }
        for a in ["-s", "su", "su root"] { assert_eq!(r(a).unwrap(), (vec!["/usr/bin/tysh".into()], "/here".into()), "{a}"); }
        assert_eq!(r("-E -u root ls -l").unwrap().0, ["ls", "-l"]);
        assert_eq!(r("A=1 ls").unwrap().0, ["env", "A=1", "ls"]);
        assert_eq!(r("-k").unwrap_err().0, 0); assert_eq!(r("-z").unwrap_err().0, 1); assert_eq!(r("-u bob ls").unwrap_err().0, 1); assert_eq!(r("").unwrap_err().0, 1);
    }
}
