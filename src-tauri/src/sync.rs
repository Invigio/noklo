//! Usage from several computers, through a folder they share (OneDrive, Dropbox, Syncthing…).
//!
//! Each computer writes its own hourly rows to `<folder>/tallyo-<machine id>.json` (whole file, then renamed) and
//! reads the other computers' files. Only the summed rows travel: no prompts, no file paths, no sign-ins. Rows from
//! other computers are added to the totals; sessions, limits and the archive stay per computer.

use crate::engine::Row;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const PREFIX: &str = "tallyo-";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineFile {
    pub v: u32,
    pub id: String,
    pub name: String,
    pub updated_at: i64,
    pub rows: Vec<Row>,
}

pub fn file_for(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{PREFIX}{id}.json"))
}

/// Writes this computer's rows (whole, then renamed, so a sync tool never uploads half a file).
pub fn export(dir: &Path, id: &str, name: &str, rows: &[Row], now: i64) -> std::io::Result<()> {
    let f = MachineFile { v: 1, id: id.into(), name: name.into(), updated_at: now, rows: rows.to_vec() };
    let file = file_for(dir, id);
    let tmp = dir.join(format!(".{PREFIX}{id}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&f).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, &file)
}

/// The other computers' files, re-read only when their size or time changes.
#[derive(Default)]
pub struct Remotes {
    files: HashMap<PathBuf, (String, MachineFile)>,
}

impl Remotes {
    /// Reads what changed in `dir` (all but `own_id`'s file). Returns true if anything was added, changed or went.
    pub fn refresh(&mut self, dir: Option<&Path>, own_id: &str) -> bool {
        let Some(dir) = dir else {
            let had = !self.files.is_empty();
            self.files.clear();
            return had;
        };
        let own = file_for(dir, own_id);
        let mut seen = Vec::new();
        let mut changed = false;
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p == own || !name.starts_with(PREFIX) || !name.ends_with(".json") {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let sig = format!("{}:{:?}", m.len(), m.modified().ok());
            seen.push(p.clone());
            if self.files.get(&p).is_some_and(|(s, _)| *s == sig) {
                continue;
            }
            // a broken or half-synced file: skipped (and tried again when it changes)
            match std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<MachineFile>(&b).ok()).filter(|f| f.id != own_id) {
                Some(f) => {
                    self.files.insert(p, (sig, f));
                    changed = true;
                }
                None => changed |= self.files.remove(&p).is_some(),
            }
        }
        let before = self.files.len();
        self.files.retain(|p, _| seen.contains(p));
        changed || self.files.len() != before
    }

    pub fn machines(&self) -> Vec<&MachineFile> {
        let mut v: Vec<&MachineFile> = self.files.values().map(|(_, f)| f).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        v
    }
}

/// Local rows plus every other computer's, summed per (hour, tool, model, project).
pub fn merge(local: Vec<Row>, remotes: &Remotes) -> Vec<Row> {
    if remotes.files.is_empty() {
        return local;
    }
    let mut by: HashMap<(i64, String, String, String), Row> = HashMap::new();
    for r in local.into_iter().chain(remotes.files.values().flat_map(|(_, f)| f.rows.iter().cloned())) {
        match by.get_mut(&(r.0, r.1.clone(), r.2.clone(), r.10.clone())) {
            Some(b) => {
                b.3 += r.3;
                b.4 += r.4;
                b.5 += r.5;
                b.6 += r.6;
                b.7 += r.7;
                b.8 += r.8;
                b.9 += r.9;
            }
            None => {
                by.insert((r.0, r.1.clone(), r.2.clone(), r.10.clone()), r);
            }
        }
    }
    by.into_values().collect()
}

pub fn tokens(rows: &[Row]) -> u64 {
    rows.iter().map(|r| r.3 + r.4 + r.5 + r.6 + r.7).sum()
}

/// A new id for this install: 16 hex digits.
pub fn new_id(seed: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    seed.hash(&mut h);
    std::process::id().hash(&mut h);
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The computer's own name, for a first default.
pub fn host_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|k| std::env::var(k).ok()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Computer".into())
}
