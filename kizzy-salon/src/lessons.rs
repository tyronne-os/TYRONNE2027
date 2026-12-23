//! Lesson packs: short courses that work with no internet.
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Quiz { pub ask: String, pub answers: Vec<String>, pub right: usize }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lesson { pub title: String, pub idea: String, pub code: Vec<String>, pub practice: String, pub terms: Vec<String>, pub quiz: Option<Quiz> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pack { pub title: String, pub source: String, pub lessons: Vec<Lesson>, pub next: Vec<String> }

pub const GLOSSARY: &[(&str, &str)] = &[
    ("activation", "the numbers flowing through a model while it thinks"), ("attention", "how a model decides which earlier words matter now"),
    ("blendshape", "a stored face pose, such as a smile, that can be mixed with others"), ("codec", "a way to compress sound or video"),
    ("context", "how much text a model can consider at once"), ("dataset", "the examples a model learns from"),
    ("diffusion", "making an image by removing noise step by step"), ("embedding", "a list of numbers that captures meaning"),
    ("fine-tuning", "extra training that teaches a finished model something new"), ("frame rate", "how many pictures are shown each second"),
    ("gguf", "a compact model file used by llama.cpp"), ("inference", "running a trained model to get an answer"),
    ("latency", "the wait between asking and getting a response"), ("lora", "a small add-on that changes a model without rewriting it"),
    ("onnx", "a model format that many programs can run"), ("parameter", "one of the numbers a model learned"),
    ("phoneme", "the smallest unit of sound in speech"), ("quantiz", "storing a model's numbers with fewer bits so it fits in less memory"),
    ("rigging", "adding bones and controls so a 3D character can move"), ("sample rate", "how many sound measurements are taken each second"),
    ("token", "a word or piece of a word that a model reads"), ("transformer", "the model design behind most modern AI"),
    ("viseme", "the mouth shape that goes with a speech sound"), ("voice activity detection", "noticing when someone is speaking"),
    ("vram", "the memory on a graphics card"),
];

fn quiz_for(terms: &[String], n: usize) -> Option<Quiz> {
    let t = terms.get(n % terms.len().max(1))?;
    let k = GLOSSARY.iter().position(|g| g.0 == t)?;
    let mut answers: Vec<String> = [0, 7, 13].iter().map(|o| GLOSSARY[(k + o) % GLOSSARY.len()].1.to_string()).collect();
    let right = n % 3; answers.swap(0, right);
    Some(Quiz { ask: format!("What does \"{}\" mean?", if t == "quantiz" { "quantization" } else { t }), answers, right })
}

fn lesson(title: String, idea: String, code: Vec<String>, n: usize) -> Lesson {
    let all = format!("{title} {idea}").to_lowercase();
    let words: BTreeSet<&str> = all.split(|c: char| !c.is_alphanumeric()).collect();
    let terms: Vec<String> = GLOSSARY.iter().map(|g| g.0).filter(|t| if t.len() < 6 { words.contains(t) || words.contains(format!("{t}s").as_str()) } else { all.contains(t) }).map(String::from).collect();
    let practice = if code.is_empty() { "Close this lesson and explain the idea out loud in two sentences. Then check what you missed." } else { "Read the code line by line and write down what each line does before you run anything. If you have the project's files, scan them in Discover." };
    Lesson { quiz: quiz_for(&terms, n), title, idea, code, practice: practice.into(), terms }
}

/// Removes HTML tags, images and link addresses, keeping the readable words.
fn plain(s: &str) -> String {
    let (mut out, mut tag, c) = (String::new(), false, s.chars().collect::<Vec<_>>());
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '<' if c.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic() || *x == '/' || *x == '!') => tag = true,
            '>' if tag => tag = false,
            _ if tag => {}
            ']' if c.get(i + 1) == Some(&'(') => { while i < c.len() && c[i] != ')' { i += 1; } }
            '[' | '*' | '`' | '!' if c[i] != '!' || c.get(i + 1) == Some(&'[') => {}
            x => out.push(x),
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max { return s.into(); }
    let cut: String = s.chars().take(max).collect();
    match cut.rfind(". ") { Some(p) if p > max / 3 => cut[..=p].into(), _ => format!("{}...", cut.trim_end()) }
}

pub fn from_markdown(title: &str, source: &str, text: &str) -> Result<Pack, String> {
    let (mut parts, mut head, mut body, mut code, mut fence) = (vec![], "Overview".to_string(), String::new(), vec![], None::<String>);
    for l in text.lines().chain(["# end"]) {
        if l.trim_start().starts_with("```") { match fence.take() { Some(c) => if !c.trim().is_empty() { code.push(c.chars().take(1500).collect()) }, None => fence = Some(String::new()) } continue; }
        if let Some(c) = &mut fence { c.push_str(l); c.push('\n'); continue; }
        if l.starts_with('#') && l.trim_start_matches('#').starts_with(' ') {
            parts.push((std::mem::replace(&mut head, plain(l.trim_start_matches('#'))), std::mem::take(&mut body), std::mem::take(&mut code)));
        } else if !l.trim_start().starts_with('|') { body.push_str(l); body.push('\n'); }
    }
    let skip = ["license", "citation", "references", "acknowledg", "contribut", "star history", "table of contents", "contents", "changelog", "appendix"];
    let good: Vec<_> = parts.into_iter().map(|(h, b, c)| (h, plain(&b), c)).filter(|(h, b, c): &(String, String, Vec<String>)| !skip.iter().any(|s| h.to_lowercase().contains(s)) && (b.split(' ').count() >= 12 || !c.is_empty())).collect();
    if good.is_empty() { return Err("that page has too little readable text for a lesson".into()); }
    let next = good.iter().skip(12).map(|g| g.0.clone()).take(20).collect();
    let lessons = good.into_iter().take(12).enumerate().map(|(n, (h, b, c))| lesson(h, shorten(&b, 900), c.into_iter().take(2).collect(), n)).collect();
    Ok(Pack { title: title.into(), source: source.into(), lessons, next })
}

/// Turns captions (.vtt, .srt) or a plain transcript into lessons of about 200 words.
pub fn from_transcript(title: &str, source: &str, text: &str) -> Result<Pack, String> {
    let mut lines: Vec<String> = vec![];
    for l in text.lines().map(plain) {
        let meta = l.is_empty() || l.contains("-->") || l.chars().all(|c| c.is_ascii_digit()) || l.starts_with("WEBVTT") || l.starts_with("Kind:") || l.starts_with("Language:");
        if !meta && lines.last() != Some(&l) { lines.push(l); }
    }
    let words: Vec<String> = lines.join(" ").split(' ').map(String::from).filter(|w| !w.is_empty()).collect();
    if words.len() < 20 { return Err("that transcript is too short for a lesson".into()); }
    let lessons = words.chunks(200).take(40).enumerate().map(|(n, w)| lesson(format!("Part {}: {}...", n + 1, w.iter().take(6).cloned().collect::<Vec<_>>().join(" ")), w.join(" "), vec![], n)).collect();
    Ok(Pack { title: title.into(), source: source.into(), lessons, next: vec![] })
}

impl Pack {
    pub fn save(&self, dir: &Path) -> Result<PathBuf, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let slug: String = self.title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(50).collect();
        let slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
        let p = (1..1000).map(|n| dir.join(format!("{}{}.json", if slug.is_empty() { "lesson" } else { &slug }, if n > 1 { format!("-{n}") } else { String::new() }))).find(|p| !p.exists()).ok_or("too many lessons with that name")?;
        fs::write(&p, serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Ok(p)
    }
    pub fn load(p: &Path) -> Result<Pack, String> {
        if fs::metadata(p).map_err(|e| e.to_string())?.len() > 20 << 20 { return Err("that lesson file is too large".into()); }
        let k: Pack = serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|e| format!("not a lesson file: {e}"))?;
        if k.lessons.is_empty() || k.lessons.iter().any(|l| l.quiz.as_ref().is_some_and(|q| q.right >= q.answers.len())) { return Err("that lesson file is damaged".into()); }
        Ok(k)
    }
}

pub type Progress = BTreeMap<String, BTreeSet<usize>>;
pub fn load_progress(dir: &Path) -> Progress { fs::read(dir.join("progress.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
pub fn save_progress(dir: &Path, p: &Progress) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("progress.json"), serde_json::to_vec_pretty(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// The built-in course: a talking 3D avatar on this laptop.
pub fn avatar_course() -> Pack {
    let l = |title: &str, idea: &str, code: &str, practice: &str, ask: &str, answers: [&str; 3], right: usize| Lesson { title: title.into(), idea: idea.into(), code: if code.is_empty() { vec![] } else { vec![code.into()] }, practice: practice.into(), terms: lesson(title.into(), idea.into(), vec![], 0).terms, quiz: Some(Quiz { ask: ask.into(), answers: answers.map(String::from).to_vec(), right }) };
    Pack { title: "Build a talking 3D avatar".into(), source: "Built into Kizzy Salon".into(), next: vec!["Photoreal faces".into(), "Teaching her new gestures".into(), "Tuning her personality in Groom".into()], lessons: vec![
        l("1. The whole loop", "A talking avatar is a loop: hear, understand, think, speak, move, listen again. Each part is a separate small model or program. Because they hand work to each other, you can build and test them one at a time. She feels alive when the loop is fast and never freezes, so aim to start speaking about 1.5 seconds after you stop.", "microphone -> voice detector -> speech to text -> language model\n     ^                                               |\n     |                                               v\n  listening <- face and body <- mouth shapes <- voice", "Draw the loop from memory. Mark which parts run on the CPU and which on the graphics card.", "Why split the avatar into parts?", ["Each part can be built and tested alone", "It uses more memory", "One model cannot make text"], 0),
        l("2. Knowing when you are talking", "Voice activity detection decides, many times a second, whether the sound is speech. Start listening on speech, and treat a short silence as the end of your turn. Too short a silence and she interrupts you. Too long and she feels slow. If you speak while she is talking, stop her voice at once.", "if speech { quiet_ms = 0; talking = true; }\nelse if talking {\n    quiet_ms += 30;\n    if quiet_ms >= 600 { talking = false; send_to_whisper(); }\n}", "Say one sentence with a natural pause in it. Decide how long the silence should be before she answers.", "She keeps cutting you off. What do you change?", ["Shorten the silence limit", "Lengthen the silence limit", "Use a bigger language model"], 1),
        l("3. Turning speech into text", "Whisper turns sound into words. It expects one channel at a sample rate of 16,000 per second. Small versions run on the CPU and are usually good enough for conversation. Keep the audio in memory and never save recordings unless you mean to.", "", "Work out how many numbers 5 seconds of 16,000 per second audio holds.", "What sound format does Whisper expect?", ["Two channels at 48,000", "Any video file", "One channel at 16,000"], 2),
        l("4. Her mind", "A small language model writes the reply one token at a time. A personality file sets who she is, and the recent conversation is added before each reply. Ask her to mark an emotion at the start, so the face knows what to do. Send each finished sentence to the voice right away instead of waiting for the whole answer; this cuts latency the most.", "[emotion: amused] You remembered! I was hoping you would.", "Write five lines describing her: how she speaks, what she loves and what annoys her.", "What cuts the wait the most?", ["Speaking sentence by sentence", "Longer answers", "A larger personality file"], 0),
        l("5. Memory", "The model forgets everything outside its context. Long-term memory saves short facts in a database, then finds the few that fit the moment using embeddings and adds them to the prompt. Save little and choose well: a wrong or repeated memory breaks the illusion faster than a missing one.", "", "List ten things she should remember about you and three she should never save.", "How does she remember last week?", ["The model learns while talking", "Saved facts are found and added to the prompt", "It replays every old conversation"], 1),
        l("6. Her voice", "Text to speech turns each sentence into sound. Realism comes from rhythm: pauses, breaths and small changes in pitch. Keep the timing of each sound, because the mouth needs it next. Use a voice you made, or one you have permission to use.", "", "Read one line aloud in three moods. Note what changes: speed, pitch or pauses.", "Why keep the timing of each sound?", ["To save disk space", "To pick the language", "To move the mouth in step"], 2),
        l("7. Her body: your own 3D model", "Make your character in a tool such as Blender. She needs a skeleton (rigging) for the body and blendshapes for the face. The common set of 52 face shapes from Apple's ARKit covers blinks, brows, jaw and lips. Export as glTF or VRM. Keep the textures modest: the whole scene must fit in 4 GB of VRAM.", "", "Make a simple head with four blendshapes: jaw open, smile, blink and brow up. That is enough to talk.", "What moves the face?", ["Blendshapes", "Textures", "The skeleton's leg bones"], 0),
        l("8. Lip sync", "Each speech sound has a matching mouth shape, called a viseme. Many sounds share one: P, B and M all close the lips. Blend smoothly between shapes and start each one slightly early, because real mouths move before the sound. Lips that fail to close on M are the first thing people notice.", "// each frame, ease toward the target shape\nweight += (target - weight) * (1.0 - (-18.0 * seconds).exp());", "Say \"maybe\" slowly in a mirror and write down each mouth shape.", "Which sounds need closed lips?", ["S, T and K", "P, B and M", "A, E and O"], 1),
        l("9. Human expression", "Stillness looks dead, so layer small motions: blinks at uneven times, breathing, tiny eye movements and slight head sway. Then add emotion from lesson 4, eased in over about a third of a second. While you speak she should look at you, nod now and then and react. Less is more: strong expressions held too long look false.", "", "Watch someone listen for one minute with the sound off. Count blinks, nods and glances away.", "Why vary the time between blinks?", ["To save memory", "To sync the lips", "Even timing looks mechanical"], 2),
        l("10. Letting her do things", "To act on the computer, she picks from a short list of tools your program offers, such as open a lesson, run a test or save a file. Your code checks each request, shows it to you, then does it and reports back. On Tyronne OS this replaces a simulated mouse and screen capture, which your security rules block.", "allowed: open_lesson, run_self_test, scan_folder, save_note\nrequest: run_self_test  ->  you approve  ->  result shown", "Pick three tools you would trust her with, and one that must always ask first.", "Who should check a request before it runs?", ["Your program, then you", "The language model", "Nobody"], 0),
        l("11. Put it together", "Give each part its own thread and pass messages between them, so slow thinking never freezes the face. Measure every stage. Protect the frame rate first: on the P2000, lower the resolution before you lower the smoothness. Test the full loop for an hour to find leaks and drift.", "hear 0.3s + think 0.5s + first sound 0.3s = 1.1s", "Write a time budget for your loop, then measure it and fix the slowest part first.", "The face freezes while she thinks. Why?", ["The voice is too quiet", "Thinking and drawing share one thread", "The microphone is off"], 1),
    ]}
}

/// Link reading, for the HP only.
#[cfg(feature = "online")]
pub mod online {
    use super::*;
    #[derive(Debug, PartialEq)]
    pub enum Link { Github(String, String), Paper(String), Model(String), Youtube(String) }

    pub fn parse(url: &str) -> Result<Link, String> {
        let u = url.trim();
        let u = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).unwrap_or(u);
        let (path, query) = u.split_once('?').unwrap_or((u, ""));
        let p: Vec<&str> = path.split('#').next().unwrap().trim_end_matches('/').split('/').collect();
        let ok = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        let host = p[0].to_lowercase();
        let vid = |s: &str| (s.len() == 11 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| Link::Youtube(s.into()));
        match (host.trim_start_matches("www.").trim_start_matches("m."), &p[1..]) {
            ("github.com", [o, r, ..]) if ok(o) && ok(r) => Ok(Link::Github(o.to_string(), r.trim_end_matches(".git").into())),
            ("huggingface.co", ["papers", id, ..]) | ("arxiv.org", ["abs" | "pdf" | "html", id, ..]) if ok(id) => Ok(Link::Paper(id.trim_end_matches(".pdf").into())),
            ("huggingface.co", [o, m, ..]) if ok(o) && ok(m) && !["datasets", "spaces", "docs", "blog"].contains(o) => Ok(Link::Model(format!("{o}/{m}"))),
            ("youtube.com", ["shorts" | "live" | "embed", id, ..]) | ("youtu.be", [id, ..]) => vid(id).ok_or("that video link looks incomplete".into()),
            ("youtube.com", ["watch"]) => query.split('&').find_map(|q| q.strip_prefix("v=")).and_then(vid).ok_or("that video link looks incomplete".into()),
            _ => Err("use a link to a GitHub project, a Hugging Face or arXiv paper, a Hugging Face model, or a YouTube video".into()),
        }
    }
    fn get(url: &str, accept: &str) -> Result<String, String> {
        let o = std::process::Command::new("curl").args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "40", "--max-filesize", "8000000", "-A", "kizzy-lessons", "-H", accept, "--", url]).output().map_err(|e| format!("curl is needed on the HP: {e}"))?;
        if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr); if e.contains("401") || e.contains("403") { return Err("that page is private or needs you to sign in and accept its terms first".into()); } return Err(format!("could not read the page: {}", String::from_utf8_lossy(&o.stderr).trim())); }
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    }
    /// `transcript` is a caption or text file; YouTube links need one.
    pub fn make(url: &str, transcript: &str) -> Result<Pack, String> {
        let any = "Accept: */*";
        match parse(url)? {
            Link::Github(o, r) => from_markdown(&format!("{o}/{r}"), url.trim(), &get(&format!("https://api.github.com/repos/{o}/{r}/readme"), "Accept: application/vnd.github.raw+json")?),
            Link::Model(m) => { let t = get(&format!("https://huggingface.co/{m}/raw/main/README.md"), any)?; let t = t.strip_prefix("---\n").and_then(|x| x.split_once("\n---")).map_or(t.as_str(), |x| x.1).to_string(); from_markdown(&m, url.trim(), &t) }
            Link::Paper(id) => { let t = get(&format!("https://huggingface.co/papers/{id}.md"), any)?; let title = t.lines().find_map(|l| l.strip_prefix("# ").or_else(|| l.strip_prefix("Title: "))).unwrap_or(&id).trim().to_string(); from_markdown(&plain(&title), url.trim(), &t) }
            Link::Youtube(v) => {
                if transcript.trim().is_empty() { return Err("YouTube lessons need the transcript: on YouTube choose Show transcript, copy it into a text file, and put that file's path in the transcript box".into()); }
                let text = fs::read_to_string(transcript.trim()).map_err(|e| format!("transcript: {e}"))?;
                let j = get(&format!("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{v}"), any)?;
                let j: serde_json::Value = serde_json::from_str(&j).map_err(|e| e.to_string())?;
                from_transcript(&format!("{} by {}", j["title"].as_str().unwrap_or("Video"), j["author_name"].as_str().unwrap_or("unknown")), url.trim(), &text)
            }
        }
    }
}
