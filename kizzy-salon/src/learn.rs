//! Takes a finished program apart and explains it. The program is only read,
//! never run. Output is a faithful step-by-step reading, not original source.
use iced_x86::{Decoder, DecoderOptions, FlowControl, Formatter, Instruction, IntelFormatter, Mnemonic as M, OpKind};
use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget, SectionKind};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

#[derive(Clone, Debug)]
pub struct Function { pub name: String, pub at: u64, pub size: u64 }
#[derive(Clone, Debug)]
pub struct Line { pub at: u64, pub label: bool, pub code: String, pub plain: String, pub teach: &'static str }
#[derive(Clone, Debug, Default)]
pub struct Lesson { pub summary: Vec<String>, pub lines: Vec<Line> }
struct Block { at: u64, data: Vec<u8>, code: bool }
pub struct Program {
    pub overview: Vec<String>, pub sections: Vec<(String, u64, &'static str)>, pub imports: Vec<(String, &'static str)>,
    pub strings: Vec<String>, pub functions: Vec<Function>, pub readable: bool,
    names: BTreeMap<u64, String>, blocks: Vec<Block>, bits: u32,
}

const MAX_BYTES: u64 = 300 << 20;
const MAX_LINES: usize = 3000;

pub fn topic(name: &str) -> &'static str {
    let n = name.trim_start_matches('_').to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
    if has(&["socket", "connect", "getaddrinfo", "recv", "winhttp", "internetopen", "curl_"]) { "opens connections, over a network or between local programs" }
    else if has(&["printf", "puts", "putchar", "messagebox"]) { "shows text" }
    else if has(&["malloc", "calloc", "realloc", "free", "heapalloc", "virtualalloc", "mmap"]) { "asks for or returns memory" }
    else if has(&["fopen", "fread", "fwrite", "open", "read", "write", "close", "stat", "createfile"]) { "works with files or devices" }
    else if has(&["strlen", "strcmp", "strcpy", "strcat", "strn", "memcpy", "memset", "memmove", "memcmp"]) { "copies or compares text and memory" }
    else if has(&["execve", "fork", "system", "createprocess", "posix_spawn"]) { "starts other programs" }
    else if has(&["pthread", "createthread", "mutex"]) { "runs work in parallel" }
    else if has(&["dlopen", "loadlibrary", "getprocaddress", "dlsym"]) { "loads more code while running" }
    else if has(&["ssl", "aes", "sha256", "crypt"]) { "encrypts or checks data" }
    else if has(&["sin", "cos", "sqrt", "pow", "exp", "log"]) { "does math" }
    else { "library helper" }
}

fn section_meaning(k: SectionKind) -> &'static str {
    match k {
        SectionKind::Text => "the instructions the processor runs", SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => "fixed values, such as text",
        SectionKind::Data => "values the program can change", SectionKind::UninitializedData => "empty space filled in at startup",
        SectionKind::Debug | SectionKind::DebugString => "notes that link code to its source", _ => "setup information",
    }
}

fn entropy(b: &[u8]) -> f64 {
    let mut n = [0usize; 256];
    b.iter().for_each(|&x| n[x as usize] += 1);
    n.iter().filter(|&&c| c > 0).map(|&c| { let p = c as f64 / b.len() as f64; -p * p.log2() }).sum()
}

pub fn open(path: &Path) -> Result<Program, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() { return Err("choose a file, not a folder".into()); }
    if meta.len() > MAX_BYTES { return Err("that file is over 300 MB".into()); }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let f = object::File::parse(&*data).map_err(|_| "this is not a program I can read (Linux, Windows and Mac programs are supported)".to_string())?;
    let bits = match f.architecture() { object::Architecture::X86_64 => 64, object::Architecture::I386 => 32, _ => 0 };
    let mut p = Program { overview: vec![], sections: vec![], imports: vec![], strings: vec![], functions: vec![], readable: bits != 0, names: BTreeMap::new(), blocks: vec![], bits };
    let mut packed = false;
    for s in f.sections() {
        let (name, kind) = (s.name().unwrap_or("?").to_string(), s.kind());
        p.sections.push((name, s.size(), section_meaning(kind)));
        if let Ok(d) = s.data() {
            if kind == SectionKind::Text && d.len() > 4096 && entropy(d) > 7.4 { packed = true; }
            if s.address() != 0 && !d.is_empty() { p.blocks.push(Block { at: s.address(), data: d.to_vec(), code: kind == SectionKind::Text }); }
            if matches!(kind, SectionKind::ReadOnlyData | SectionKind::ReadOnlyString | SectionKind::Data) {
                for t in d.split(|&b| b == 0) { if p.strings.len() < 5000 && t.len() >= 5 && t.iter().all(|&b| (32..127).contains(&b) || b == b'\n' || b == b'\t') { p.strings.push(String::from_utf8_lossy(t).trim().to_string()); } }
            }
        }
    }
    let clean = |n: &str| format!("{:#}", rustc_demangle::demangle(n));
    for s in f.symbols().chain(f.dynamic_symbols()) {
        if s.is_definition() && s.kind() == object::SymbolKind::Text && s.address() != 0 {
            if let Ok(n) = s.name() { if p.names.insert(s.address(), clean(n)).is_none() { p.functions.push(Function { name: clean(n), at: s.address(), size: s.size() }); } }
        }
    }
    // Slots the system fills with the addresses of outside functions.
    if let Some(r) = f.dynamic_relocations() {
        for (at, r) in r { if let RelocationTarget::Symbol(i) = r.target() { if let Some(n) = f.dynamic_symbol_table().and_then(|t| object::ObjectSymbolTable::symbol_by_index(&t, i).ok()).and_then(|s| s.name().ok().map(clean)) { if !n.is_empty() { p.names.entry(at).or_insert(n); } } } }
    }
    let mut seen = BTreeSet::new();
    for i in f.imports().unwrap_or_default() { let n = clean(&String::from_utf8_lossy(i.name())); if seen.insert(n.clone()) { p.imports.push((n.clone(), topic(&n))); } }
    let named = p.functions.len();
    if bits != 0 { p.find_functions(f.entry()); }
    p.functions.sort_by_key(|f| f.at);
    let rusty = p.strings.iter().any(|s| s.contains("/rustc/") || s.contains(".rs")) || p.names.values().any(|n| n.starts_with("core::") || n.starts_with("std::"));
    let kind = match f.format() { object::BinaryFormat::Elf => "Linux", object::BinaryFormat::Pe => "Windows", object::BinaryFormat::MachO => "Mac", _ => "Other" };
    p.overview.push(format!("{kind} program for {:?} processors, {:.2} MB.", f.architecture(), data.len() as f64 / 1e6));
    p.overview.push(if named > 3 { format!("Its function names were left in ({named}), which makes it easier to study.") } else { "Its function names were removed, so I number them by address.".into() });
    if rusty { p.overview.push("It looks like it was written in Rust.".into()); }
    if packed { p.overview.push("The code looks compressed or encrypted, so the steps may make no sense.".into()); }
    if !p.readable { p.overview.push("I can list its parts, but I only explain instructions for Intel and AMD processors.".into()); }
    let topics: BTreeSet<_> = p.imports.iter().map(|i| i.1).filter(|t| *t != "library helper").collect();
    if !topics.is_empty() { p.overview.push(format!("Judging by the outside functions it uses, it {}.", topics.into_iter().collect::<Vec<_>>().join("; "))); }
    Ok(p)
}

impl Program {
    fn bytes(&self, at: u64) -> Option<(&[u8], bool)> {
        self.blocks.iter().find(|b| at >= b.at && at - b.at < b.data.len() as u64).map(|b| (&b.data[(at - b.at) as usize..], b.code))
    }
    fn find_functions(&mut self, entry: u64) {
        let mut found = BTreeSet::from([entry]);
        for b in self.blocks.iter().filter(|b| b.code) {
            for i in Decoder::with_ip(self.bits, &b.data, b.at, DecoderOptions::NONE).iter() { if i.mnemonic() == M::Call && i.op0_kind() == OpKind::NearBranch64 || i.op0_kind() == OpKind::NearBranch32 && i.mnemonic() == M::Call { found.insert(i.near_branch_target()); } }
        }
        for at in found {
            if self.names.contains_key(&at) || !matches!(self.bytes(at), Some((_, true))) { continue; }
            let name = match self.stub(at) { Some(n) => { self.names.insert(at, n); continue; } None if at == entry => "program_start".to_string(), None => format!("function_{at:x}") };
            self.names.insert(at, name.clone());
            self.functions.push(Function { name, at, size: 0 });
        }
    }
    /// Short jump pads that lead to an outside function.
    fn stub(&self, at: u64) -> Option<String> {
        let (b, _) = self.bytes(at)?;
        for i in Decoder::with_ip(self.bits, b, at, DecoderOptions::NONE).iter().take(3) {
            if i.mnemonic() == M::Jmp && i.is_ip_rel_memory_operand() { return self.names.get(&i.ip_rel_memory_address()).cloned(); }
            if i.mnemonic() != M::Endbr64 { return None; }
        }
        None
    }
    fn text_at(&self, at: u64) -> Option<String> {
        let (b, code) = self.bytes(at)?;
        let n = b.iter().take(120).position(|&c| c == 0)?;
        (!code && n >= 2 && b[..n].iter().all(|&c| (32..127).contains(&c) || c == b'\n')).then(|| String::from_utf8_lossy(&b[..n]).replace('\n', "\\n"))
    }
    fn called(&self, i: &Instruction) -> String {
        let at = if i.is_ip_rel_memory_operand() { i.ip_rel_memory_address() } else if i.is_call_near() || i.is_jmp_short_or_near() { i.near_branch_target() } else { return "a function chosen while running".into() };
        self.names.get(&at).cloned().or_else(|| self.stub(at)).unwrap_or_else(|| format!("function_{at:x}"))
    }

    pub fn lesson(&self, f: &Function) -> Result<Lesson, String> {
        if !self.readable { return Err("only Intel and AMD instructions can be explained".into()); }
        let (b, _) = self.bytes(f.at).ok_or("this function's code is not in the file")?;
        let next = self.functions.iter().map(|x| x.at).filter(|&a| a > f.at).min().unwrap_or(u64::MAX);
        let len = if f.size > 0 { f.size } else { next - f.at }.min(b.len() as u64) as usize;
        let mut code = Vec::new();
        let mut reach = 0;
        for i in Decoder::with_ip(self.bits, &b[..len], f.at, DecoderOptions::NONE).iter() {
            if i.is_invalid() || code.len() >= MAX_LINES { break; }
            if i.is_jcc_short_or_near() || i.is_jmp_short_or_near() { let t = i.near_branch_target(); if t < f.at + len as u64 { reach = reach.max(t); } }
            code.push(i);
            if f.size == 0 && matches!(i.flow_control(), FlowControl::Return | FlowControl::UnconditionalBranch) && i.next_ip() > reach { break; }
        }
        if code.is_empty() { return Err("no instructions found here".into()); }
        let end = code.last().unwrap().next_ip();
        let inside = |t: u64| t >= f.at && t < end;
        let jumps: Vec<(u64, u64)> = code.iter().filter(|i| i.is_jcc_short_or_near() || i.is_jmp_short_or_near()).map(|i| (i.ip(), i.near_branch_target())).filter(|j| inside(j.1)).collect();
        let labels: BTreeSet<u64> = jumps.iter().map(|j| j.1).collect();
        // A backward jump is a loop only if its target can lead back to the jump.
        let at: BTreeMap<u64, usize> = code.iter().enumerate().map(|(n, i)| (i.ip(), n)).collect();
        let loops: BTreeSet<u64> = jumps.iter().filter(|j| j.1 <= j.0).filter(|j| {
            let (mut todo, mut seen) = (vec![j.1], BTreeSet::new());
            while let Some(x) = todo.pop() {
                if x == j.0 { return true; }
                let Some(i) = at.get(&x).map(|&n| &code[n]) else { continue };
                if !seen.insert(x) { continue; }
                if i.is_jcc_short_or_near() || i.is_jmp_short_or_near() { todo.push(i.near_branch_target()); }
                if !matches!(i.flow_control(), FlowControl::Return | FlowControl::UnconditionalBranch | FlowControl::IndirectBranch) { todo.push(i.next_ip()); }
            }
            false
        }).map(|j| j.0).collect();
        let (mut fmt, mut cmp, mut calls, mut l) = (IntelFormatter::new(), None::<(String, String, bool)>, BTreeSet::new(), Lesson::default());
        fmt.options_mut().set_branch_leading_zeros(false);
        for i in &code {
            let mut asm = String::new(); fmt.format(i, &mut asm);
            let mut op = |n: u32| { let mut s = String::new(); if n < i.op_count() { let _ = fmt.format_operand(i, &mut s, n); } s.replace("ptr ", "") };
            let (a, c) = (op(0), op(1));
            let go = |t: u64| if inside(t) { format!("step {t:x}{}", if loops.contains(&i.ip()) { " (back up: a loop)" } else { "" }) } else { self.names.get(&t).cloned().unwrap_or(format!("{t:x}")) };
            let (plain, teach) = match i.mnemonic() {
                M::Xor | M::Pxor | M::Xorps if a == c => (format!("{a} = 0"), "XOR of a value with itself is always 0. It's a short way to clear a register."),
                M::Mov | M::Movaps | M::Movups | M::Movss | M::Movsd | M::Movd | M::Movq | M::Movdqa | M::Movdqu => (format!("{a} = {c}"), "MOV copies a value. [square brackets] mean a place in memory."),
                M::Movzx | M::Movsx | M::Movsxd | M::Cdqe | M::Cdq | M::Cqo => (if a.is_empty() || c.is_empty() { "widen the value in rax".into() } else { format!("{a} = {c}, widened") }, "Small numbers are widened before being used as bigger ones."),
                M::Lea => { let t = i.is_ip_rel_memory_operand().then(|| self.text_at(i.ip_rel_memory_address())).flatten(); (match t { Some(t) => format!("{a} = address of the text \"{t}\""), None => format!("{a} = {} (calculated, memory not read)", c.trim_matches(|x| x == '[' || x == ']')) }, "LEA works out an address without reading it. Compilers also use it for quick math.") }
                M::Add => (format!("{a} += {c}"), "Adds, and keeps the result in the first operand."),
                M::Sub if a == "rsp" => (format!("make {c} bytes of room for local variables"), "The stack grows downward, so subtracting reserves space."),
                M::Sub => (format!("{a} -= {c}"), "Subtracts, and keeps the result in the first operand."),
                M::Imul if i.op_count() == 3 => { let d = op(2); (format!("{a} = {c} * {d}"), "Multiplies whole numbers.") }
                M::Imul if i.op_count() == 2 => (format!("{a} *= {c}"), "Multiplies whole numbers."),
                M::Inc => (format!("{a} += 1"), "Counts up by one."), M::Dec => (format!("{a} -= 1"), "Counts down by one."),
                M::And => (format!("{a} &= {c}"), "Keeps only chosen bits."), M::Or => (format!("{a} |= {c}"), "Turns chosen bits on."), M::Xor => (format!("{a} ^= {c}"), "Flips chosen bits. Common in checksums and encryption."),
                M::Shl | M::Sal => (format!("{a} <<= {c}"), "Each shift left doubles the number."), M::Shr | M::Sar => (format!("{a} >>= {c}"), "Each shift right halves the number."),
                M::Idiv | M::Div => (format!("divide by {a}: result in rax, remainder in rdx"), "Division always uses these two registers."),
                M::Cmp => { cmp = Some((a.clone(), c.clone(), false)); (format!("compare {a} with {c}"), "CMP only sets flags. The next jump reads them to make a decision.") }
                M::Test => { cmp = Some((a.clone(), c.clone(), true)); (if a == c { format!("check whether {a} is zero") } else { format!("check bits {c} of {a}") }, "TEST sets flags without changing the value.") }
                M::Push => (format!("save {a} on the stack"), "Functions save registers so the caller's values survive."), M::Pop => (format!("restore {a} from the stack"), "Undoes an earlier PUSH, in reverse order."),
                M::Call => { let n = self.called(i); calls.insert(n.clone()); (format!("call {n}  ({})", if self.functions.iter().any(|f| f.name == n) { "this program's own code" } else { topic(&n) }), "Linux passes the first inputs in rdi, rsi, rdx, rcx, r8, r9. Windows uses rcx, rdx, r8, r9. The answer returns in rax.") }
                M::Ret => ("return to the caller; the answer is in rax".into(), "RET jumps back to just after the CALL."),
                M::Leave => ("give back the local variable space".into(), "LEAVE undoes the stack setup from the start of the function."),
                M::Jmp if i.is_jmp_short_or_near() => (format!("go to {}", go(i.near_branch_target())), "An unconditional jump. Jumping back up makes a loop."),
                M::Endbr64 => ("mark a safe landing spot".into(), "A security feature: indirect jumps may only land here."), M::Nop => ("do nothing (padding)".into(), "Padding lines code up so it runs faster."),
                M::Syscall => ("ask the operating system to do something".into(), "The request number goes in rax."),
                _ if i.is_jcc_short_or_near() => {
                    use iced_x86::ConditionCode as C;
                    let sign = match i.condition_code() { C::e => "==", C::ne => "!=", C::l | C::b => "<", C::le | C::be => "<=", C::g | C::a => ">", C::ge | C::ae => ">=", _ => "" };
                    let test = match &cmp { Some((x, y, false)) if !sign.is_empty() => format!("{x} {sign} {y}"), Some((x, y, true)) if x == y && !sign.is_empty() => format!("{x} {sign} 0"), _ => format!("the last result meets \"{:?}\"", i.condition_code()) };
                    (format!("if {test}, go to {}", go(i.near_branch_target())), "A conditional jump is how IF statements and loops look to the processor.")
                }
                _ => (asm.clone(), "A less common instruction, shown as the processor sees it."),
            };
            l.lines.push(Line { at: i.ip(), label: labels.contains(&i.ip()), code: asm, plain, teach });
        }
        let choices = code.iter().filter(|i| i.is_jcc_short_or_near()).count();
        l.summary.push(format!("{} instructions, {choices} decision(s), {} loop(s).", code.len(), loops.len()));
        l.summary.push(if calls.is_empty() { "It calls nothing else, so everything it does is on this page.".into() } else { format!("It calls: {}.", calls.into_iter().take(12).collect::<Vec<_>>().join(", ")) });
        if code.len() >= MAX_LINES { l.summary.push(format!("Only the first {MAX_LINES} instructions are shown.")); }
        Ok(l)
    }
}

/// A question about one line: the code, three answers, and the right one's index.
pub fn quiz(l: &Lesson, n: usize) -> Option<(String, Vec<String>, usize, &'static str)> {
    let mut u: Vec<&Line> = vec![];
    for x in &l.lines { if x.plain != x.code && !u.iter().any(|y| y.plain == x.plain) { u.push(x); } }
    if u.len() < 3 { return None; }
    let k = n * 5 % u.len();
    let mut a: Vec<String> = (0..3).map(|j| u[(k + j) % u.len()].plain.clone()).collect();
    let right = n % 3; a.swap(0, right);
    Some((u[k].code.clone(), a, right, u[k].teach))
}
