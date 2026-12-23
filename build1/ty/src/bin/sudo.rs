//! `sudo` for the owner of this computer. It asks for the password, and the root helper runs the command.
use std::ffi::{c_char, CStr};
use std::time::Duration;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use ty::*;
#[allow(dead_code)] mod person { use super::*; include!("../person.rs"); pub fn secret(p: &str) -> String { ask_seen(p) } }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); if a.is_empty() { println!("Use: sudo command"); std::process::exit(1) }
    let pass = person::secret("Password for sudo (it shows as you type): ");
    let tty = std::fs::read_link("/proc/self/fd/0").map(|p| p.display().to_string()).unwrap_or_default();
    let cwd = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or("/".into());
    let r = (|| { let mut s = UnixStream::connect(ty::pass::SOCKET)?; let mut q = vec!["\u{1}sudo".to_string(), pass, tty, cwd]; q.extend(a); s.write_all(q.join("\0").as_bytes())?; s.shutdown(std::net::Shutdown::Write)?; let mut t = String::new(); s.read_to_string(&mut t)?; Ok::<_, std::io::Error>(t) })();
    let t = r.unwrap_or_else(|e| format!("1 sudo: {e}\n")); let (code, say) = t.split_once(' ').unwrap_or(("1", "")); eprint!("{say}"); std::process::exit(code.parse().unwrap_or(1))
}
