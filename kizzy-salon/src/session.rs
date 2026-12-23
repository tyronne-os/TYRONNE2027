//! Every result is a version with a parent, saved to disk with its own log.
use crate::tune::{Goal, Scores, Settings};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub id: u32, pub parent: Option<u32>, pub when: u64, pub model: String, pub practice: bool,
    pub settings: Settings, pub goal: Goal, pub scores: Scores, pub note: String,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Session { pub versions: Vec<Version>, pub current: Option<u32>, #[serde(skip)] dir: PathBuf }

/// Settings that can be carried to another model.
#[derive(Serialize, Deserialize)]
pub struct Recipe { pub settings: Settings, pub goal: Goal }

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

fn save_json(path: &Path, v: &impl Serialize) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    f.write_all(&serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

impl Session {
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let p = dir.join("session.json");
        let mut s: Session = if p.exists() {
            serde_json::from_slice(&fs::read(&p).map_err(|e| e.to_string())?).map_err(|e| format!("session file is damaged: {e}"))?
        } else { Session::default() };
        s.dir = dir.into();
        Ok(s)
    }
    /// Like `open`, but sets a damaged file aside (never deletes it) and starts fresh.
    pub fn open_or_recover(dir: &Path) -> Result<(Self, Option<String>), String> {
        match Self::open(dir) {
            Ok(s) => Ok((s, None)),
            Err(e) => {
                let old = dir.join(format!("session-damaged-{}.json", now()));
                fs::rename(dir.join("session.json"), &old).map_err(|_| e.clone())?;
                Ok((Self::open(dir)?, Some(format!("{e}. It was kept as {} and a new session was started.", old.display()))))
            }
        }
    }
    pub fn get(&self, id: u32) -> Option<&Version> { self.versions.iter().find(|v| v.id == id) }
    pub fn add(&mut self, model: String, practice: bool, settings: Settings, goal: Goal, scores: Scores, note: String) -> Result<u32, String> {
        let id = self.versions.iter().map(|v| v.id).max().unwrap_or(0) + 1;
        self.versions.push(Version { id, parent: self.current, when: now(), model, practice, settings, goal, scores, note });
        self.current = Some(id);
        self.save()?;
        Ok(id)
    }
    pub fn go_to(&mut self, id: u32) -> Result<(), String> {
        self.get(id).ok_or("no such version")?;
        self.current = Some(id);
        self.save()
    }
    pub fn save(&self) -> Result<(), String> { save_json(&self.dir.join("session.json"), self) }
    pub fn log(&self, line: &str) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.dir.join("session.log")) { let _ = writeln!(f, "{} {line}", now()); }
    }
    pub fn export_recipe(&self, id: u32) -> Result<PathBuf, String> {
        let v = self.get(id).ok_or("no such version")?;
        let p = self.dir.join(format!("recipe-v{id}.json"));
        save_json(&p, &Recipe { settings: v.settings.clone(), goal: v.goal.clone() })?;
        Ok(p)
    }
}
pub fn load_recipe(p: &Path) -> Result<Recipe, String> {
    serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
