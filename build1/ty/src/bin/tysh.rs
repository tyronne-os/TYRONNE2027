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

const MENU: &str = "  /change-password   choose a new password\n  /checks            see the security checks\n  /keys              keyboard shortcuts\n  /restart           restart the computer\n  /off               turn the computer off\n  /logout            go back to the password screen\n  /clear             clear this window\n  /help              show this menu";
const KEYS: &str = "The Windows key is called Super here.\n  Super+Enter   terminal            Super+E  Endymion\n  Super+K       Kizzy Salon         Super+H  tuck window away\n  Super+Q       close the window    Alt+Tab  next window\n  Super+Up      full screen on/off  Super+Left or Right  half screen\n  Super+M       menu (arrows, Enter)\nHome screen: 1 Kizzy Salon, 2 Endymion, 3 Terminal, 4 Privacy, 5 Password, 6 Backdrop\nTerminal: Up/Down earlier commands, Tab finishes names, Ctrl+A/E start and end, Ctrl+U clears, Ctrl+L wipes the screen\nEndymion: Ctrl+Enter sends, Esc stops";
fn change_password() -> bool {
    println!("Press Enter on an empty line to stop.");
    let secret = |p: &str| { print!("{p}"); let _ = io::stdout().flush(); let mut s = String::new(); let _ = io::stdin().read_line(&mut s); s.trim_end_matches(['\r', '\n']).to_string() };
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
        "/keys" => { println!("{KEYS}"); true }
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
        "help" => { println!("{MENU}\n\nType a program's name to run it, such as ls, cat, cp, mv, mkdir or cargo.\n  cd FOLDER      go to a folder\n  set NAME value set a value for this window\n  a | b          send a's output to b\n  a > file       save output to a file   (>> adds to it)\n  a && b         run b only if a worked\n  Up / Down      earlier commands      Tab  finish a name\n  Esc            clear the line        /keys  keyboard shortcuts\n  exit           close"); Some(true) }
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

/// The typing line: arrows move and recall earlier commands, Tab completes names.
#[derive(Default)]
struct Line { text: Vec<char>, at: usize, past: usize, draft: Vec<char> }
#[derive(PartialEq, Debug)]
enum Key { Char(char), Enter, Back, Delete, Left, Right, Up, Down, Home, End, Tab, Cancel, Eof, ClearLeft, ClearRight, Word, Screen, Other }
impl Line {
    fn key(&mut self, k: Key, hist: &[String]) {
        match k {
            Key::Char(c) => { self.text.insert(self.at, c); self.at += 1; }
            Key::Back => if self.at > 0 { self.at -= 1; self.text.remove(self.at); },
            Key::Delete => if self.at < self.text.len() { self.text.remove(self.at); },
            Key::Left => self.at = self.at.saturating_sub(1),
            Key::Right => self.at = (self.at + 1).min(self.text.len()),
            Key::Home => self.at = 0,
            Key::End => self.at = self.text.len(),
            Key::ClearLeft => { self.text.drain(..self.at); self.at = 0; }
            Key::ClearRight => self.text.truncate(self.at),
            Key::Word => { let mut n = self.at; while n > 0 && self.text[n - 1] == ' ' { n -= 1; } while n > 0 && self.text[n - 1] != ' ' { n -= 1; } self.text.drain(n..self.at); self.at = n; }
            Key::Up | Key::Down => {
                if self.past == 0 { self.draft = self.text.clone(); }
                self.past = if k == Key::Up { (self.past + 1).min(hist.len()) } else { self.past.saturating_sub(1) };
                self.text = if self.past == 0 { self.draft.clone() } else { hist[hist.len() - self.past].chars().collect() };
                self.at = self.text.len();
            }
            _ => {}
        }
    }
    /// Finishes the word before the cursor. Returns the choices when there is more than one.
    fn complete(&mut self) -> Vec<String> {
        let start = self.text[..self.at].iter().rposition(|c| *c == ' ').map_or(0, |i| i + 1);
        let word: String = self.text[start..self.at].iter().collect();
        let first = self.text[..start].iter().all(|c| *c == ' ') || self.text[..start].ends_with(&['s', 'u', 'd', 'o', ' ']);
        let home = std::env::var("HOME").unwrap_or_default();
        let (dir, name) = word.rfind('/').map_or(("", word.as_str()), |i| word.split_at(i + 1));
        let mut found: Vec<String> = vec![];
        let folders: Vec<String> = if first && dir.is_empty() { std::env::var("PATH").unwrap_or_default().split(':').map(String::from).collect() } else if dir.is_empty() { vec![".".into()] } else { vec![dir.replacen('~', &home, 1)] };
        for f in folders {
            for e in std::fs::read_dir(f).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(name) && (!n.starts_with('.') || name.starts_with('.')) { found.push(format!("{n}{}", if e.path().is_dir() { "/" } else { "" })); }
            }
        }
        found.sort(); found.dedup();
        if found.is_empty() || (first && word.is_empty()) { return vec![]; }
        let mut same: Vec<char> = found[0].chars().collect();
        for f in &found { let n = same.iter().zip(f.chars()).take_while(|(a, b)| **a == *b).count(); same.truncate(n); }
        let mut add: Vec<char> = same.iter().skip(name.chars().count()).flat_map(|c| if " '\"\\$|&<>#".contains(*c) { vec!['\\', *c] } else { vec![*c] }).collect();
        if found.len() == 1 && !found[0].ends_with('/') { add.push(' '); }
        let stuck = add.is_empty();
        for c in add { self.text.insert(self.at, c); self.at += 1; }
        if stuck && found.len() > 1 { found } else { vec![] }
    }
}
fn byte() -> Option<u8> { let mut b = 0u8; if unsafe { libc::read(0, (&mut b as *mut u8).cast(), 1) } == 1 { Some(b) } else { None } }
/// Is another byte already on its way? Tells a lone Esc from an arrow key.
fn waiting() -> bool { let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 }; unsafe { libc::poll(&mut p, 1, 40) > 0 } }
fn key() -> Key {
    let Some(b) = byte() else { return Key::Eof };
    match b {
        b'\r' | b'\n' => Key::Enter, 127 | 8 => Key::Back, b'\t' => Key::Tab,
        1 => Key::Home, 5 => Key::End, 3 => Key::Cancel, 4 => Key::Eof, 21 => Key::ClearLeft, 11 => Key::ClearRight, 23 => Key::Word, 12 => Key::Screen, 16 => Key::Up, 14 => Key::Down,
        27 => {
            if !waiting() { return Key::ClearLeft; }
            if !matches!(byte(), Some(b'[' | b'O')) { return Key::Other; }
            let mut n = String::new();
            loop { match byte() { Some(c @ (b'0'..=b'9' | b';')) => n.push(c as char), Some(c) => return match (c, n.as_str()) {
                (b'A', _) => Key::Up, (b'B', _) => Key::Down, (b'C', _) => Key::Right, (b'D', _) => Key::Left, (b'H', _) => Key::Home, (b'F', _) => Key::End,
                (b'~', "1" | "7") => Key::Home, (b'~', "4" | "8") => Key::End, (b'~', "3") => Key::Delete, _ => Key::Other }, None => return Key::Eof } }
        }
        b if b < 32 => Key::Other,
        b => {
            let mut v = vec![b]; let more = if b >= 0xf0 { 3 } else if b >= 0xe0 { 2 } else if b >= 0xc0 { 1 } else { 0 };
            for _ in 0..more { v.extend(byte()); }
            std::str::from_utf8(&v).ok().and_then(|s| s.chars().next()).map_or(Key::Other, Key::Char)
        }
    }
}
fn width() -> usize { let mut w: libc::winsize = unsafe { std::mem::zeroed() }; if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut w) } == 0 && w.ws_col > 0 { w.ws_col as usize } else { 80 } }
/// Characters on screen, not counting colour codes.
fn shown(s: &str) -> usize { let (mut n, mut esc) = (0, false); for c in s.chars() { if esc { esc = c != 'm'; } else if c == '\x1b' { esc = true; } else { n += 1; } } n }
/// Draws the prompt and line again, over what is there, however many rows it takes.
fn draw(prompt: &str, l: &Line, row: &mut usize) {
    let cols = width(); let before = shown(prompt); let end = before + l.text.len(); let at = before + l.at;
    let mut o = String::new();
    if *row > 0 { o += &format!("\x1b[{}A", *row); }
    o += "\r\x1b[J"; o += prompt; o.extend(l.text.iter());
    if end > 0 && end % cols == 0 { o += "\r\n"; }
    let up = end / cols - at / cols; if up > 0 { o += &format!("\x1b[{up}A"); }
    o += "\r"; if at % cols > 0 { o += &format!("\x1b[{}C", at % cols); }
    *row = at / cols;
    print!("{o}"); let _ = io::stdout().flush();
}
/// Reads one command. None means the window is being closed.
fn read_command(prompt: &str, hist: &[String]) -> Option<String> {
    let mut old: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(0, &mut old) } != 0 { return None; }
    let mut raw = old; raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN); raw.c_iflag &= !libc::IXON; raw.c_cc[libc::VMIN] = 1; raw.c_cc[libc::VTIME] = 0;
    unsafe { libc::tcsetattr(0, libc::TCSADRAIN, &raw) };
    let (mut l, mut row) = (Line::default(), 0);
    draw(prompt, &l, &mut row);
    let out = loop {
        match key() {
            Key::Enter => break Some(l.text.iter().collect()),
            Key::Eof if l.text.is_empty() => break None,
            Key::Eof => l.key(Key::Delete, hist),
            Key::Cancel => { l.at = l.text.len(); draw(prompt, &l, &mut row); print!("^C"); l = Line::default(); break Some(String::new()); }
            Key::Screen => { print!("\x1b[H\x1b[2J"); row = 0; }
            Key::Tab => { let many = l.complete(); if !many.is_empty() { let keep = l.at; l.at = l.text.len(); draw(prompt, &l, &mut row); l.at = keep; print!("\r\n{}\r\n", many.iter().take(60).cloned().collect::<Vec<_>>().join("  ")); row = 0; } }
            k => l.key(k, hist),
        }
        draw(prompt, &l, &mut row);
    };
    if out.is_some() { l.at = l.text.len(); if !l.text.is_empty() { draw(prompt, &l, &mut row); } println!(); }
    unsafe { libc::tcsetattr(0, libc::TCSADRAIN, &old) };
    out
}
fn history_file() -> String { format!("{}/.tysh_history", std::env::var("HOME").unwrap_or_default()) }
/// Keeps the last 500 commands for next time, readable only by their owner.
fn remember(hist: &mut Vec<String>, line: &str) {
    if line.trim().is_empty() || line.starts_with(' ') || hist.last().is_some_and(|l| l == line) { return; }
    hist.push(line.to_string()); if hist.len() > 500 { hist.remove(0); }
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(mut f) = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(history_file()) { let _ = f.write_all((hist.join("\n") + "\n").as_bytes()); }
}

fn main() {
    if std::env::args().len() > 1 { eprintln!("tysh only takes typed commands. It does not run script files."); std::process::exit(2); }
    if unsafe { libc::isatty(0) } == 0 { eprintln!("tysh only takes typed commands."); std::process::exit(2); }
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN); }
    println!("{GOLD}Tyronne OS{PLAIN}  type /help for the menu, or a program's name to run it");
    if std::path::Path::new(pass::TEMP).exists() { println!("You are using your temporary password. Type {GOLD}/change-password{PLAIN} to choose your own."); }
    let mut hist: Vec<String> = std::fs::read_to_string(history_file()).unwrap_or_default().lines().map(String::from).collect();
    loop {
        let here = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or("?".into());
        let home = std::env::var("HOME").unwrap_or_default();
        let here = if !home.is_empty() && here.starts_with(&home) { here.replacen(&home, "~", 1) } else { here };
        let prompt = if unsafe { libc::getuid() } == 0 { format!("{GOLD}root {here}{PLAIN} # ") } else { format!("{GOLD}{here}{PLAIN} > ") };
        let Some(s) = read_command(&prompt, &hist) else { println!(); return };
        remember(&mut hist, &s);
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
    #[test] fn edits() {
        let h = vec!["ls".to_string(), "pwd".to_string()];
        let mut l = Line::default();
        for c in "ab".chars() { l.key(Key::Char(c), &h); }
        l.key(Key::Left, &h); l.key(Key::Char('x'), &h); assert_eq!(l.text.iter().collect::<String>(), "axb");
        l.key(Key::Up, &h); assert_eq!(l.text.iter().collect::<String>(), "pwd");
        l.key(Key::Up, &h); l.key(Key::Up, &h); assert_eq!(l.text.iter().collect::<String>(), "ls");
        l.key(Key::Down, &h); l.key(Key::Down, &h); assert_eq!(l.text.iter().collect::<String>(), "axb");
        l.key(Key::Word, &h); assert!(l.text.is_empty());
        let d = std::env::temp_dir().join(format!("tab-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join("Qwen-mmproj.gguf"), "").unwrap();
        let mut l = Line { text: format!("cp {}/Qw", d.display()).chars().collect(), ..Default::default() }; l.at = l.text.len();
        assert!(l.complete().is_empty()); assert_eq!(l.text.iter().collect::<String>(), format!("cp {}/Qwen-mmproj.gguf ", d.display()));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test] fn runs() {
        let f = std::env::temp_dir().join(format!("tysh-{}", std::process::id()));
        assert!(run(&format!("printf 'b\\na\\n' | sort > {}", f.display())));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a\nb\n");
        std::fs::remove_file(&f).unwrap();
        assert!(!run("false && true")); assert!(!run("no-such-program-x")); assert!(!run("| a")); assert!(!run("a >"));
    }
}
