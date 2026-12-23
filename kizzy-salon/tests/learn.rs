use kizzy_salon::learn::*;
use std::{fs, path::{Path, PathBuf}, process::Command};
fn build(name: &str, extra: &[&str]) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a.c"), "#include <stdio.h>\n__attribute__((noinline)) int total(int n){int t=0;for(int i=1;i<=n;i++)t+=i*i;return t;}\nint main(int c,char**v){FILE*f=fopen(\"RAN\",\"w\");if(f)fclose(f);puts(\"hello lab\");return total(c+4);}\n").unwrap();
    assert!(Command::new("cc").args(["-O1", "a.c", "-o", "a"]).args(extra).current_dir(&d).status().unwrap().success()); d.join("a")
}
#[test] fn explains_a_named_program_without_running_it() {
    let b = build("named", &[]); let p = open(&b).unwrap();
    let f = p.functions.iter().find(|f| f.name == "total").unwrap(); let l = p.lesson(f).unwrap();
    assert!(l.summary[0].contains("1 loop"), "{:?}", l.summary); assert!(l.lines.iter().any(|x| x.plain.contains("a loop"))); assert!(l.lines.iter().any(|x| x.plain.starts_with("return")));
    let m = p.lesson(p.functions.iter().find(|f| f.name == "main").unwrap()).unwrap(); let t: Vec<_> = m.lines.iter().map(|x| x.plain.as_str()).collect();
    for w in ["text \"hello lab\"", "call puts  (shows text)", "call fopen", "call total"] { assert!(t.iter().any(|x| x.contains(w)), "{w}: {t:#?}"); }
    assert!(p.imports.iter().any(|i| i.0 == "puts")); assert!(!b.with_file_name("RAN").exists());
    for n in 0..30 { let (_, a, r, _) = quiz(&m, n).unwrap(); assert!(r < 3 && a[0] != a[1] && a[1] != a[2] && a[0] != a[2]); }
}
#[test] fn finds_functions_when_names_are_removed() {
    let p = open(&build("stripped", &["-s"])).unwrap(); assert!(p.functions.iter().any(|f| f.name == "program_start"));
    assert!(p.functions.iter().any(|f| p.lesson(f).is_ok_and(|l| l.summary[0].contains("1 loop"))));
}
#[test] fn damaged_files_never_crash() {
    let b = fs::read(build("damaged", &[])).unwrap(); let t = Path::new(env!("CARGO_TARGET_TMPDIR")).join("x.bin");
    for n in 0..400usize { let mut c = b.clone(); if n % 2 == 0 { c.truncate(b.len() * n / 400); } else { for k in 0..8 { let at = (n * 7919 + k * 104729) % if k < 4 { 1024 } else { c.len() }; c[at] ^= (n % 255 + 1) as u8; } }
        fs::write(&t, &c).unwrap(); if let Ok(p) = open(&t) { for f in p.functions.iter().take(40) { let _ = p.lesson(f); } } }
    assert!(open(Path::new("/tmp")).is_err());
}
#[test] fn reads_large_real_programs() {
    for f in ["/usr/bin/ls", env!("CARGO_BIN_EXE_kizzy-dashboard")] {
        let t = std::time::Instant::now(); let p = open(Path::new(f)).unwrap(); let ok = p.functions.iter().take(500).filter(|f| p.lesson(f).is_ok()).count();
        println!("{f}: {} functions, {ok}/{} explained, {:.1}s; {}", p.functions.len(), p.functions.len().min(500), t.elapsed().as_secs_f32(), p.overview.join(" "));
        assert!(p.functions.len() > 50 && ok * 10 >= p.functions.len().min(500) * 9);
    }
}
