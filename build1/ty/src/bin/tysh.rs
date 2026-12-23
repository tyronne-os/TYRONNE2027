//! Tyronne shell. Runs programs you type. It does not read or run script files.
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use ty::*;

#[derive(Debug, PartialEq, Clone)]
enum Tok { Word(String), Pipe, And, Out, App, In }

fn split(line: &str) -> Result<Vec<Tok>, String> {
    let (mut v, mut w, mut has) = (vec![], String::new(), false);
    let mut it = line.chars().peekable();
    let var = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = String::new();
        while let Some(&c) = it.peek() { if c.is_alphanumeric() || c == '_' { n.push(c); it.next(); } else { break; } }
        if n.is_empty() { "$".into() } else { std::env::var(n).unwrap_or_default() }
    };
    macro_rules! end { () => { if has { v.push(Tok::Word(std::mem::take(&mut w))); has = false; } } }
    while let Some(c) = it.next() {
        match c {
            ' ' | '\t' => end!(),
            '\'' => { has = true; loop { match it.next() { Some('\'') => break, Some(x) => w.push(x), None => return Err("missing closing '".into()) } } }
            '"' => { has = true; loop { match it.next() { Some('"') => break, Some('$') => w.push_str(&var(&mut it)), Some('\\') => w.extend(it.next()), Some(x) => w.push(x), None => return Err("missing closing \"".into()) } } }
            '\\' => { has = true; w.extend(it.next()); }
            '$' => { has = true; w.push_str(&var(&mut it)); }
            '~' if !has => { has = true; w.push_str(&std::env::var("HOME").unwrap_or_default()); }
            '|' => { end!(); v.push(Tok::Pipe); }
            '&' if it.peek() == Some(&'&') => { it.next(); end!(); v.push(Tok::And); }
            '>' => { end!(); if it.peek() == Some(&'>') { it.next(); v.push(Tok::App) } else { v.push(Tok::Out) } }
            '<' => { end!(); v.push(Tok::In); }
            '#' if !has => break,
            _ => { has = true; w.push(c); }
        }
    }
    end!(); let _ = has;
    Ok(v)
}

const MENU: &str = "  /change-password   choose a new password\n  /checks            see the security checks\n  /restart           restart the computer\n  /off               turn the computer off\n  /logout            go back to the password screen\n  /clear             clear this window\n  /help              show this menu";
/// Reads a line without showing it.
fn secret(prompt: &str) -> String {
    let mut t: libc::termios = unsafe { std::mem::zeroed() }; let ok = unsafe { libc::tcgetattr(0, &mut t) } == 0; let old = t;
    if ok { t.c_lflag &= !libc::ECHO; unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &t); } } print!("{prompt}"); let _ = io::stdout().flush();
    let mut s = String::new(); let _ = io::stdin().read_line(&mut s); if ok { unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &old); } } println!(); s.trim_end_matches(['\n', '\r']).to_string()
}
fn change_password() -> bool {
    println!("Nothing shows while you type. Press Enter on an empty line to stop.");
    let old = secret("  Current password: "); if old.is_empty() { println!("Nothing was changed."); return false; }
    let new = secret("  New password: "); if new.is_empty() { println!("Nothing was changed."); return false; }
    if let Err(e) = pass::acceptable(&old, &new) { println!("{e} Nothing was changed."); return false; }
    if new != secret("  New password again: ") { println!("Those did not match. Nothing was changed."); return false; }
    println!("Changing it. This takes a few seconds."); match pass::change(&old, &new) { Ok(()) => { println!("{GOLD}Done.{PLAIN} Use your new password from now on, for the drive and the login."); true } Err(e) => { println!("{e}"); false } }
}
fn leave(what: &str) -> bool {
    print!("Are you sure? Type yes: "); let _ = io::stdout().flush(); let mut s = String::new(); let _ = io::stdin().read_line(&mut s); if !s.trim().eq_ignore_ascii_case("yes") { println!("Staying here."); return false; }
    if let Err(e) = std::fs::write("/run/tyronne-action/next", what) { println!("Could not do that: {e}"); return false; }
    Command::new("/usr/bin/labwc").arg("--exit").status().is_ok_and(|s| s.success()) || std::process::exit(0)
}
/// The short menu. Only these exact words, so real paths such as /usr/bin/ls still run.
fn menu(a: &[String]) -> Option<bool> {
    Some(match a[0].as_str() {
        "/" | "/help" => { println!("{MENU}"); true }
        "/change-password" | "/password" => change_password(),
        "/checks" => { print!("{}", std::fs::read_to_string("/run/tyronne-report/checks").unwrap_or("The checks have not finished yet.\n".into())); true }
        "/restart" => leave("reboot"), "/off" => leave("poweroff"), "/logout" => leave("logout"),
        "/clear" => { print!("\x1b[H\x1b[2J\x1b[3J"); true }
        w if w.starts_with('/') && w.len() > 1 && !w[1..].contains('/') && !std::path::Path::new(w).exists() => { println!("{w} is not in the menu:\n{MENU}"); false }
        _ => return None })
}
fn builtin(a: &[String]) -> Option<bool> {
    if let Some(r) = menu(a) { return Some(r); }
    match a[0].as_str() {
        "exit" | "logout" => std::process::exit(0),
        "cd" => {
            let d = a.get(1).cloned().or_else(|| std::env::var("HOME").ok()).unwrap_or("/".into());
            Some(std::env::set_current_dir(&d).map_err(|e| eprintln!("cd: {d}: {e}")).is_ok())
        }
        "set" => { if let (Some(k), Some(v)) = (a.get(1), a.get(2)) { if !k.is_empty() && !k.contains('=') { std::env::set_var(k, v); return Some(true); } } eprintln!("usage: set NAME value"); Some(false) }
        "help" => { println!("{MENU}\n\nType a program's name to run it, such as ls, cat, cp, mv, mkdir or cargo.\n  cd FOLDER      go to a folder\n  set NAME value set a value for this window\n  a | b          send a's output to b\n  a > file       save output to a file   (>> adds to it)\n  a && b         run b only if a worked\n  exit           close"); Some(true) }
        _ => None,
    }
}

fn pipeline(toks: &[Tok]) -> Result<bool, String> {
    let parts: Vec<&[Tok]> = toks.split(|t| *t == Tok::Pipe).collect();
    let (mut kids, mut prev): (Vec<Child>, Option<Stdio>) = (vec![], None);
    let last = parts.len() - 1;
    for (i, p) in parts.iter().enumerate() {
        let (mut args, mut fin, mut fout) = (vec![], None, None);
        let mut it = p.iter();
        while let Some(t) = it.next() {
            let mut file = || match it.next() { Some(Tok::Word(f)) => Ok(f.clone()), _ => Err("a file name is missing".to_string()) };
            match t {
                Tok::Word(w) => args.push(w.clone()),
                Tok::In => { let f = file()?; fin = Some(File::open(&f).map_err(|e| format!("{f}: {e}"))?) }
                Tok::Out => { let f = file()?; fout = Some(File::create(&f).map_err(|e| format!("{f}: {e}"))?) }
                Tok::App => { let f = file()?; fout = Some(OpenOptions::new().append(true).create(true).open(&f).map_err(|e| format!("{f}: {e}"))?) }
                _ => unreachable!(),
            }
        }
        if args.is_empty() { return Err("a command is missing".into()); }
        if parts.len() == 1 { if let Some(ok) = builtin(&args) { return Ok(ok); } }
        let mut c = Command::new(&args[0]); c.args(&args[1..]);
        if let Some(f) = fin { c.stdin(f); } else if let Some(s) = prev.take() { c.stdin(s); }
        if let Some(f) = fout { c.stdout(f); } else if i < last { c.stdout(Stdio::piped()); }
        unsafe { use std::os::unix::process::CommandExt; c.pre_exec(|| { libc::signal(libc::SIGINT, libc::SIG_DFL); Ok(()) }); }
        let mut k = c.spawn().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound if args[0].contains('/') && std::path::Path::new(&args[0]).exists() => format!("{}: script files do not run on Tyronne OS", args[0]),
            io::ErrorKind::NotFound => format!("{}: not found on this computer", args[0]),
            _ if e.raw_os_error() == Some(libc::ENOEXEC) => format!("{}: script files do not run on Tyronne OS", args[0]),
            _ => format!("{}: {e}", args[0]) })?;
        prev = k.stdout.take().map(Stdio::from);
        kids.push(k);
    }
    let mut ok = true;
    for k in &mut kids { ok = k.wait().map(|s| s.success()).unwrap_or(false); }
    Ok(ok)
}

fn run(line: &str) -> bool {
    let toks = match split(line) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return false; } };
    if toks.is_empty() { return true; }
    for part in toks.split(|t| *t == Tok::And) {
        match if part.is_empty() { Err("a command is missing".into()) } else { pipeline(part) } { Ok(true) => {} Ok(false) => return false, Err(e) => { eprintln!("{e}"); return false; } }
    }
    true
}

fn main() {
    if std::env::args().len() > 1 { eprintln!("tysh only takes typed commands. It does not run script files."); std::process::exit(2); }
    if unsafe { libc::isatty(0) } == 0 { eprintln!("tysh only takes typed commands."); std::process::exit(2); }
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN); }
    println!("{GOLD}Tyronne OS{PLAIN}  type /help for the menu, or a program's name to run it");
    if std::path::Path::new(pass::TEMP).exists() { println!("You are using your temporary password. Type {GOLD}/change-password{PLAIN} to choose your own."); }
    loop {
        let here = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or("?".into());
        let home = std::env::var("HOME").unwrap_or_default();
        let here = if !home.is_empty() && here.starts_with(&home) { here.replacen(&home, "~", 1) } else { here };
        print!("{GOLD}{here}{PLAIN} > "); let _ = io::stdout().flush();
        let mut s = String::new();
        if io::stdin().read_line(&mut s).unwrap_or(0) == 0 { println!(); return; }
        run(s.trim_end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(s: &str) -> Tok { Tok::Word(s.into()) }
    #[test] fn splits() {
        assert_eq!(split("a 'b c' \"d e\"|f>g").unwrap(), vec![w("a"), w("b c"), w("d e"), Tok::Pipe, w("f"), Tok::Out, w("g")]);
        assert_eq!(split("a && b >> c # note").unwrap(), vec![w("a"), Tok::And, w("b"), Tok::App, w("c")]);
        assert_eq!(split("a ''").unwrap(), vec![w("a"), w("")]);
        assert!(split("a 'b").is_err());
    }
    #[test] fn runs() {
        let f = std::env::temp_dir().join(format!("tysh-{}", std::process::id()));
        assert!(run(&format!("printf 'b\\na\\n' | sort > {}", f.display())));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a\nb\n");
        std::fs::remove_file(&f).unwrap();
        assert!(!run("false && true")); assert!(!run("no-such-program-x")); assert!(!run("| a")); assert!(!run("a >"));
    }
}
