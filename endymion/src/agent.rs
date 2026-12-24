//! The loop that asks the local model, runs the tools it names, and feeds the results back.
//! Nothing that changes a file or runs a program happens without a yes from the person.
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// Only this computer. There is no setting that points anywhere else.
pub const PORT: u16 = 8080;
const STEPS: usize = 25;

pub enum Say { You(String), Model(String), Part(String), Thought(String), Tool(String, String), Ask(String), Error(String), Done }

pub struct Agent { pub root: PathBuf, pub port: u16, pub history: Vec<Value>, pub undo: Vec<(PathBuf, Option<Vec<u8>>)>, pub seen: Vec<String>, pub stop: Arc<AtomicBool> }

/// A path inside the project folder, or nothing. Links that lead out of it are refused too.
pub fn inside(root: &Path, p: &str) -> Result<PathBuf, String> {
    let rel = Path::new(if p.is_empty() { "." } else { p });
    if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) { return Err("Only paths inside the project folder are allowed.".into()); }
    let root = root.canonicalize().map_err(|e| format!("The project folder could not be opened: {e}"))?;
    let full = root.join(rel);
    let mut there = full.as_path(); while there.symlink_metadata().is_err() { there = there.parent().ok_or("That path has no folder.")?; }
    if !there.canonicalize().map_err(|e| e.to_string())?.starts_with(&root) { return Err("That link leads out of the project folder.".into()); }
    Ok(full)
}
fn cut(mut s: String) -> String { if s.len() > 12000 { let mut n = 12000; while !s.is_char_boundary(n) { n -= 1; } s.truncate(n); s.push_str("\n... (cut short)"); } s }
/// Words as typed, with "double" or 'single' quotes. There is no shell on this computer.
pub fn words(s: &str) -> Vec<String> {
    let (mut out, mut w, mut q, mut any) = (vec![], String::new(), None, false);
    for c in s.chars() { match q { Some(x) if c == x => q = None, Some(_) => w.push(c), None if c == '"' || c == '\'' => { q = Some(c); any = true } None if c.is_whitespace() => { if any { out.push(std::mem::take(&mut w)); any = false; } } None => { w.push(c); any = true } } }
    if any { out.push(w) } out
}
fn base64(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; let mut o = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { o.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); } }
    o
}
fn walk(d: &Path, root: &Path, what: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path(); let n = e.file_name(); let n = n.to_string_lossy();
        if out.len() >= 100 || n.starts_with('.') || n == "target" { continue; }
        match e.file_type() { Ok(t) if t.is_dir() => walk(&p, root, what, out), Ok(t) if t.is_file() => { if let Ok(s) = std::fs::read_to_string(&p) { for (i, l) in s.lines().enumerate() { if l.contains(what) && out.len() < 100 { out.push(format!("{}:{}: {}", p.strip_prefix(root).unwrap_or(&p).display(), i + 1, l.trim())); } } } } _ => {} }
    }
}

fn tools(build: bool) -> Value {
    let f = |name: &str, what: &str, args: &[(&str, &str)]| { let p: serde_json::Map<String, Value> = args.iter().map(|(k, d)| (k.to_string(), json!({"type": "string", "description": d}))).collect();
        json!({"type": "function", "function": {"name": name, "description": what, "parameters": {"type": "object", "properties": p, "required": args.iter().map(|a| a.0).collect::<Vec<_>>()}}}) };
    let mut v = vec![f("list_files", "List a folder", &[("path", "folder, . for the project")]), f("read_file", "Read a text file", &[("path", "file")]), f("search", "Find text in the project", &[("text", "exact text")])];
    if build { v.extend([f("write_file", "Create or replace a file", &[("path", "file"), ("content", "whole new content")]), f("edit_file", "Replace one exact passage", &[("path", "file"), ("old", "passage, once in the file"), ("new", "replacement")]), f("run_command", "Run a program in the project folder. No shell: no pipes or redirects", &[("command", "program and arguments")]), f("ship", "Put a finished, built program on the owner's home screen", &[("name", "short app name"), ("program", "path of the built program in the project"), ("color", "tile color as #rrggbb")]), f("save_skill", "Keep how to do something for later sessions", &[("name", "short-name"), ("content", "first line says when to use it, then the steps")])]); }
    v.push(f("look", "See a PNG picture from the project, to check how something came out", &[("path", "png file")]));
    Value::Array(v)
}

impl Agent {
    pub fn home() -> PathBuf { PathBuf::from(std::env::var("HOME").unwrap_or("/tmp".into())).join(".endymion") }
    /// Each project keeps its own conversation.
    pub fn session(&self) -> PathBuf { Self::home().join("sessions").join(format!("{}.json", self.root.file_name().unwrap_or_default().to_string_lossy())) }
    fn system(&self, build: bool) -> String {
        let mut s = format!("You are ENDYMION ENGINEER, a builder working in the folder {}. Look before you change anything. {}", self.root.display(), if build { "Make changes with the tools and check your work." } else { "This is Plan mode: look and explain the plan, change nothing." });
        for f in [Self::home().join("MEMORY.md"), self.root.join("ENDYMION.md")] { if let Ok(m) = std::fs::read_to_string(f) { s += "\n\nRemember:\n"; s += &cut(m); } }
        for e in std::fs::read_dir(Self::home().join("skills")).into_iter().flatten().flatten() { if let Ok(k) = std::fs::read_to_string(e.path().join("SKILL.md")) { s += &format!("\nSkill in {}: {}", e.path().display(), k.lines().next().unwrap_or("")); } }
        s
    }
    fn stopped(&self) -> bool { self.stop.load(Ordering::Relaxed) }
    /// Asks for the reply a piece at a time, so it can be read as it comes and stopped part way.
    fn ask_model(&self, build: bool, say: &Sender<Say>) -> Result<Value, String> {
        let mut messages = vec![json!({"role": "system", "content": self.system(build)})]; messages.extend(self.history.iter().cloned());
        let body = json!({"model": "kizzy", "messages": messages, "tools": tools(build), "stream": true}).to_string();
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).map_err(|_| format!("No model is running on this computer (port {}).", self.port))?;
        c.set_read_timeout(Some(Duration::from_millis(200))).map_err(|e| e.to_string())?;
        // HTTP 1.0 so the pieces arrive plainly and the line closes at the end
        write!(c, "POST /v1/chat/completions HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).map_err(|e| e.to_string())?;
        let (mut got, mut head, mut text, mut calls, mut last, mut buf) = (Vec::<u8>::new(), None::<bool>, String::new(), Vec::<Value>::new(), Instant::now(), [0u8; 4096]);
        loop {
            // Leaving closes the line, which makes the model stop working too
            if self.stopped() { break; }
            match c.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => { got.extend_from_slice(&buf[..n]); last = Instant::now(); }
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => { if last.elapsed() > Duration::from_secs(1800) { return Err("The model stopped answering.".into()); } continue; }
                Err(e) => return Err(format!("The model stopped answering: {e}")),
            }
            if head.is_none() { if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") { head = Some(String::from_utf8_lossy(&got[..i]).lines().next().unwrap_or("").contains(" 200")); got.drain(..i + 4); } }
            if head != Some(true) { continue; }
            while let Some(i) = got.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = got.drain(..=i).collect(); let line = String::from_utf8_lossy(&line);
                let Some(d) = line.trim().strip_prefix("data:").map(str::trim) else { continue };
                if d == "[DONE]" { continue; }
                let v: Value = serde_json::from_str(d).map_err(|e| format!("The model's answer could not be read: {e}"))?;
                if !v["error"].is_null() { return Err(format!("The model refused: {}", cut(v["error"].to_string()))); }
                let delta = &v["choices"][0]["delta"];
                if let Some(t) = delta["reasoning_content"].as_str().filter(|t| !t.is_empty()) { let _ = say.send(Say::Thought(t.into())); }
                if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) { text.push_str(t); let _ = say.send(Say::Part(t.into())); }
                for t in delta["tool_calls"].as_array().into_iter().flatten() {
                    let n = t["index"].as_u64().unwrap_or(0).min(31) as usize;
                    while calls.len() <= n { calls.push(json!({"id": "", "type": "function", "function": {"name": "", "arguments": ""}})); }
                    if let Some(id) = t["id"].as_str() { calls[n]["id"] = id.into(); }
                    for k in ["name", "arguments"] { if let Some(p) = t["function"][k].as_str() { let old = calls[n]["function"][k].as_str().unwrap_or("").to_string(); calls[n]["function"][k] = (old + p).into(); } }
                }
            }
        }
        if !self.stopped() { match head { None => return Err("The model sent nothing back.".into()), Some(false) => return Err(format!("The model refused: {}", cut(String::from_utf8_lossy(&got).into_owned()))), _ => {} } }
        let mut m = json!({"role": "assistant", "content": text});
        if !calls.is_empty() && !self.stopped() { m["tool_calls"] = Value::Array(calls); }
        Ok(m)
    }
    /// Runs a program in the project folder. Esc ends it and whatever it started.
    fn run(&self, w: &[String]) -> Result<String, String> {
        use std::os::unix::process::CommandExt;
        let mut k = Command::new("/usr/bin/timeout").arg("--foreground").arg("600").args(w).current_dir(&self.root).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).process_group(0).spawn().map_err(|e| e.to_string())?;
        fn drain(r: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> { std::thread::spawn(move || { let mut b = vec![]; if let Some(mut r) = r { let _ = r.read_to_end(&mut b); } b }) }
        let (out, err) = (drain(k.stdout.take()), drain(k.stderr.take()));
        let group = format!("-{}", k.id());
        let status = loop {
            if let Some(s) = k.try_wait().map_err(|e| e.to_string())? { break s; }
            if self.stopped() { let _ = Command::new("/usr/bin/kill").args(["-KILL", "--", &group]).status(); break k.wait().map_err(|e| e.to_string())?; }
            std::thread::sleep(Duration::from_millis(100));
        };
        let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
        if self.stopped() { return Err("Stopped by the person.".into()); }
        Ok(cut(format!("exit {}\n{}{}", status.code().unwrap_or(-1), String::from_utf8_lossy(&out), String::from_utf8_lossy(&err))))
    }
    fn keep(&mut self, p: &Path) { self.undo.push((p.to_path_buf(), std::fs::read(p).ok())); }
    /// Puts the last changed file back as it was.
    pub fn undo_last(&mut self) -> String {
        match self.undo.pop() { None => "Nothing to undo.".into(), Some((p, old)) => { let r = match old { Some(b) => std::fs::write(&p, b), None => std::fs::remove_file(&p) }; match r { Ok(()) => format!("Put back {}", p.display()), Err(e) => format!("Could not put back {}: {e}", p.display()) } } }
    }
    fn tool(&mut self, name: &str, a: &Value, build: bool, say: &Sender<Say>, yes: &Receiver<bool>) -> Result<String, String> {
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        let allow = |what: String| -> Result<(), String> { if !build { return Err("Plan mode: nothing may be changed or run.".into()); } let _ = say.send(Say::Ask(what)); if yes.recv().unwrap_or(false) && !self.stop.load(Ordering::Relaxed) { Ok(()) } else { Err("The person said no.".into()) } };
        let e = |x: std::io::Error| x.to_string();
        match name {
            "list_files" => { let mut v: Vec<String> = std::fs::read_dir(inside(&self.root, &s("path"))?).map_err(e)?.flatten().map(|d| format!("{}{}", d.file_name().to_string_lossy(), if d.path().is_dir() { "/" } else { "" })).collect(); v.sort(); Ok(cut(v.join("\n"))) }
            "read_file" => std::fs::read_to_string(inside(&self.root, &s("path"))?).map(cut).map_err(e),
            "search" => { let what = s("text"); if what.is_empty() { return Err("Nothing to search for.".into()); } let root = inside(&self.root, ".")?; let mut out = vec![]; walk(&root, &root, &what, &mut out); Ok(if out.is_empty() { "No matches.".into() } else { cut(out.join("\n")) }) }
            "write_file" => { let p = inside(&self.root, &s("path"))?; allow(format!("Write {}\n\n{}", s("path"), cut(s("content"))))?; self.keep(&p); if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(e)?; } std::fs::write(&p, s("content")).map_err(e)?; Ok("Written.".into()) }
            "edit_file" => { let p = inside(&self.root, &s("path"))?; let t = std::fs::read_to_string(&p).map_err(e)?; let (old, new) = (s("old"), s("new")); if old.is_empty() || t.matches(&old).count() != 1 { return Err("The old passage must appear exactly once.".into()); }
                allow(format!("Change {}\n\n--- remove\n{old}\n+++ add\n{new}", s("path")))?; self.keep(&p); std::fs::write(&p, t.replacen(&old, &new, 1)).map_err(e)?; Ok("Changed.".into()) }
            "run_command" => { let w = words(&s("command")); if w.is_empty() { return Err("No command given.".into()); } allow(format!("Run: {}", s("command")))?;
                self.run(&w) }
            "look" => { let p = inside(&self.root, &s("path"))?; let b = std::fs::read(p).map_err(e)?; if !b.starts_with(b"\x89PNG") || b.len() > 4_000_000 { return Err("Only PNG pictures up to 4 MB can be shown.".into()); } self.seen.push(format!("data:image/png;base64,{}", base64(&b))); Ok("The picture follows.".into()) }
            "ship" => { let n = s("name"); let slug: String = n.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect(); if slug.trim_matches('-').is_empty() { return Err("The app needs a name.".into()); }
                let from = inside(&self.root, &s("program"))?; if !from.is_file() { return Err("That program has not been built.".into()); }
                allow(format!("Put \"{n}\" on your home screen, running {}", s("program")))?;
                let d = Self::home().with_file_name("apps").join(slug); std::fs::create_dir_all(&d).map_err(e)?; let _ = std::fs::remove_file(d.join("run")); std::fs::copy(from, d.join("run")).map_err(e)?;
                std::fs::write(d.join("app.txt"), format!("{}\n{}\n", n.replace('\n', " "), s("color"))).map_err(e)?; Ok("Shipped. It is on the home screen now.".into()) }
            "save_skill" => { let n = s("name"); if n.is_empty() || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return Err("A skill name is letters, digits and dashes.".into()); } allow(format!("Keep the skill \"{n}\"\n\n{}", s("content")))?;
                let d = Self::home().join("skills").join(&n); std::fs::create_dir_all(&d).map_err(e)?; std::fs::write(d.join("SKILL.md"), s("content")).map_err(e)?; Ok("Skill kept.".into()) }
            _ => Err(format!("There is no tool called {name}.")),
        }
    }
    /// One request from the person, worked until the model has nothing more to do.
    pub fn work(&mut self, text: String, build: bool, say: &Sender<Say>, yes: &Receiver<bool>) {
        let _ = say.send(Say::You(text.clone())); self.history.push(json!({"role": "user", "content": text}));
        for step in 0.. {
            if step == STEPS { let _ = say.send(Say::Error("Stopped after 25 steps. Say \"go on\" to continue.".into())); break; }
            if self.stopped() { break; }
            let m = match self.ask_model(build, say) { Ok(m) => m, Err(e) => { let _ = say.send(Say::Error(e)); break } };
            self.history.push(m.clone());
            if self.stopped() { let _ = say.send(Say::Error("Stopped. Type what you want instead.".into())); break; }
            let calls = m["tool_calls"].as_array().cloned().unwrap_or_default(); if calls.is_empty() { break; }
            for c in calls.clone() {
                let name = c["function"]["name"].as_str().unwrap_or("").to_string(); let raw = &c["function"]["arguments"];
                let args: Value = raw.as_str().and_then(|x| serde_json::from_str(x).ok()).unwrap_or_else(|| raw.clone());
                // Every call still gets an answer, or the conversation could not be continued
                let out = if self.stopped() { "Stopped by the person.".into() } else { self.tool(&name, &args, build, say, yes).unwrap_or_else(|e| format!("Error: {e}")) };
                let _ = say.send(Say::Tool(format!("{name} {}", args["path"].as_str().or(args["command"].as_str()).or(args["text"].as_str()).unwrap_or("")), out.clone()));
                self.history.push(json!({"role": "tool", "tool_call_id": c["id"], "content": out}));
            }
            for url in std::mem::take(&mut self.seen) { self.history.push(json!({"role": "user", "content": [{"type": "text", "text": "The picture you asked to see:"}, {"type": "image_url", "image_url": {"url": url}}]})); }
        }
        let _ = std::fs::create_dir_all(Self::home().join("sessions")).and_then(|_| std::fs::write(self.session(), Value::Array(self.history.clone()).to_string()));
        let _ = say.send(Say::Done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc::channel;
    /// A stand-in model on this computer that answers with the given messages, one per request.
    fn stand_in(replies: Vec<Value>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for m in replies { let (s, _) = l.accept().unwrap(); let mut r = BufReader::new(s); let mut n = 0; loop { let mut h = String::new(); r.read_line(&mut h).unwrap(); if h == "\r\n" { break } if let Some(v) = h.strip_prefix("Content-Length: ") { n = v.trim().parse().unwrap(); } } let mut b = vec![0; n]; r.read_exact(&mut b).unwrap();
            let mut d = m.clone(); if let Some(c) = d.get_mut("tool_calls").and_then(|c| c.as_array_mut()) { for (i, x) in c.iter_mut().enumerate() { x["index"] = i.into(); } }
            write!(r.get_mut(), "HTTP/1.0 200 OK\r\n\r\ndata: {}\n\ndata: [DONE]\n\n", json!({"choices": [{"delta": d}]})).unwrap(); });
        port
    }
    fn call(name: &str, args: Value) -> Value { json!({"role": "assistant", "tool_calls": [{"id": "1", "function": {"name": name, "arguments": args.to_string()}}]}) }
    /// A model that keeps repeating itself until the line is closed.
    #[test]
    fn stop_ends_a_reply_part_way() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port();
        let model = std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let mut b = [0u8; 65536]; let _ = s.read(&mut b); write!(s, "HTTP/1.0 200 OK\r\n\r\n").unwrap();
            while write!(s, "data: {}\n\n", json!({"choices": [{"delta": {"content": "again "}}]})).is_ok() { std::thread::sleep(Duration::from_millis(20)); } });
        let (tx, rx) = channel(); let (_ytx, yrx) = channel::<bool>(); let stop: Arc<AtomicBool> = Default::default();
        let flag = stop.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(400)); flag.store(true, Ordering::Relaxed); });
        let mut a = Agent { root: std::env::temp_dir(), port, history: vec![], undo: vec![], seen: vec![], stop }; 
        let m = a.ask_model(false, &tx).unwrap(); assert!(m["content"].as_str().unwrap().starts_with("again ") && m.get("tool_calls").is_none());
        assert!(rx.try_iter().count() > 3); model.join().unwrap(); let _ = (&mut a, yrx);
    }
    #[test]
    fn writes_only_after_yes_stays_inside_and_undoes() {
        let d = std::env::temp_dir().join(format!("endymion-test-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); std::env::set_var("HOME", &d);
        let done = json!({"role": "assistant", "content": "done"});
        for (answer, build, expect) in [(false, true, false), (true, false, false), (true, true, true)] {
            let port = stand_in(vec![call("write_file", json!({"path": "a.txt", "content": "hi"})), done.clone()]);
            let (tx, rx) = channel(); let (ytx, yrx) = channel(); ytx.send(answer).unwrap();
            let mut a = Agent { root: d.clone(), port, history: vec![], undo: vec![], seen: vec![], stop: Default::default() }; a.work("go".into(), build, &tx, &yrx);
            assert!(rx.try_iter().any(|s| matches!(s, Say::Part(_))));
            assert_eq!(d.join("a.txt").exists(), expect);
            if expect { a.undo_last(); assert!(!d.join("a.txt").exists()); }
        }
        assert!(inside(&d, "../x").is_err() && inside(&d, "/etc/passwd").is_err());
        std::os::unix::fs::symlink("/etc", d.join("out")).unwrap(); assert!(inside(&d, "out/passwd").is_err());
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        assert_eq!(words("git commit -m \"two words\" ''"), ["git", "commit", "-m", "two words", ""]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
