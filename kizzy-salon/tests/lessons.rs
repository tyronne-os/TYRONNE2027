use kizzy_salon::lessons::*;
use std::path::PathBuf;
fn dir(n: &str) -> PathBuf { let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(n); let _ = std::fs::remove_dir_all(&d); d }
#[test] fn avatar_course_is_complete() {
    let p = avatar_course(); assert_eq!(p.lessons.len(), 11);
    for l in &p.lessons { let q = l.quiz.as_ref().unwrap(); assert!(!l.idea.is_empty() && !l.practice.is_empty() && q.right < 3 && q.answers.len() == 3); }
}
#[test] fn pages_become_lessons() {
    let long = "This model uses quantization so inference fits in little vram and it keeps latency low for everyone who tries it.";
    let md = format!("# Tool\n<img src='x'> {long} See [the docs](https://a.b/c).\n## Install\n```sh\n# not a heading\nmake\n```\n## License\n{long}\n## Tiny\nshort\n");
    let p = from_markdown("T", "s", &md).unwrap(); assert_eq!(p.lessons.iter().map(|l| l.title.as_str()).collect::<Vec<_>>(), ["Tool", "Install"]);
    assert!(p.lessons[0].idea.ends_with("See the docs.") && !p.lessons[0].idea.contains("img")); assert!(p.lessons[1].code[0].contains("# not a heading"));
    assert_eq!(p.lessons[0].terms, ["inference", "latency", "quantiz", "vram"]); assert!(from_markdown("T", "s", "# a\nb").is_err());
    let d = dir("packs"); let (a, b) = (p.save(&d).unwrap(), p.save(&d).unwrap()); assert_ne!(a, b); assert_eq!(Pack::load(&a).unwrap(), p);
    std::fs::write(&a, "{}").unwrap(); assert!(Pack::load(&a).is_err());
}
#[test] fn captions_become_lessons() {
    let v = format!("WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.000\nhello <c>there</c>\nhello there\n{}", "word ".repeat(450));
    let p = from_transcript("V", "s", &v).unwrap(); assert_eq!(p.lessons.len(), 3); assert!(p.lessons[0].idea.starts_with("hello there word"));
}
#[test] fn progress_is_saved() { let d = dir("prog"); let mut p = Progress::new(); p.entry("a".into()).or_default().insert(2); save_progress(&d, &p).unwrap(); assert_eq!(load_progress(&d), p); }
#[cfg(feature = "online")]
#[test] fn links_are_recognized_and_others_refused() {
    use online::{parse, Link::*};
    assert_eq!(parse("https://github.com/a/b.git").unwrap(), Github("a".into(), "b".into())); assert_eq!(parse("https://huggingface.co/papers/2508.16401").unwrap(), Paper("2508.16401".into()));
    assert_eq!(parse("https://arxiv.org/pdf/2508.16401.pdf").unwrap(), Paper("2508.16401".into())); assert_eq!(parse("huggingface.co/google/gemma-4-E2B-it").unwrap(), Model("google/gemma-4-E2B-it".into()));
    for u in ["https://www.youtube.com/watch?t=3&v=dQw4w9WgXcQ", "https://youtu.be/dQw4w9WgXcQ?si=x", "https://youtube.com/shorts/dQw4w9WgXcQ"] { assert_eq!(parse(u).unwrap(), Youtube("dQw4w9WgXcQ".into())); }
    for u in ["https://evil.com/a/b", "https://github.com/../x", "file:///etc/passwd", "https://github.com.evil.com/a/b", "https://youtu.be/;rm", ""] { assert!(parse(u).is_err(), "{u}"); }
}
#[cfg(feature = "online")]
#[test] #[ignore = "needs the internet; HP only"] fn real_links_work() {
    for u in ["https://github.com/Ampixa/talkinghead", "https://huggingface.co/papers/2508.16401", "https://huggingface.co/kyutai/pocket-tts"] { match online::make(u, "") { Ok(p) => println!("LINK OK {u}: \"{}\" {} lessons: {:?}", p.title, p.lessons.len(), p.lessons.iter().map(|l| &l.title).collect::<Vec<_>>()), Err(e) => println!("LINK FAIL {u}: {e}") } }
}
