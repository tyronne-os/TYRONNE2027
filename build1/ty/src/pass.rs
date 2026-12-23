//! Changing the password. The desktop has no special rights, so it asks a small root helper over a private socket.
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const SOCKET: &str = "/run/tyronne/password.sock";
pub const TEMP: &str = "/home/tyronne/.temporary-password";
pub const LEAST: usize = 8;

pub fn acceptable(old: &str, new: &str) -> Result<(), String> {
    if new.chars().count() < LEAST { return Err(format!("Please use at least {LEAST} characters.")); }
    if new.len() > 256 || old.len() > 256 { return Err("That is too long.".into()); }
    if old.chars().chain(new.chars()).any(|c| c.is_control()) { return Err("Please use only letters, numbers and signs.".into()); }
    if old == new { return Err("The new password is the same as the old one.".into()); } Ok(())
}
/// Takes a few seconds, because the drive's lock is made slow on purpose.
pub fn change(old: &str, new: &str) -> Result<(), String> {
    acceptable(old, new)?; let e = |x: std::io::Error| format!("The password helper did not answer: {x}");
    let mut s = UnixStream::connect(SOCKET).map_err(e)?; s.set_read_timeout(Some(Duration::from_secs(120))).map_err(e)?;
    s.write_all(format!("{old}\n{new}\n").as_bytes()).map_err(e)?; s.shutdown(std::net::Shutdown::Write).map_err(e)?;
    let mut r = String::new(); s.read_to_string(&mut r).map_err(e)?; if r == "OK" { Ok(()) } else if r.is_empty() { Err("The password helper stopped. Your old password still works.".into()) } else { Err(r) }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn rules() { assert!(acceptable("oldpassword", "short").is_err()); assert!(acceptable("same-same", "same-same").is_err()); assert!(acceptable("a", "line\nbreak-x").is_err()); assert!(acceptable("OLD-ONE!", "New one 2027!").is_ok()); }
}
