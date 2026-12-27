//! Usage from several computers, through a folder they share (OneDrive, Dropbox, Syncthing…).
//!
//! Each computer writes its own hourly rows to `<folder>/noklo-<machine id>.json` (whole file, then renamed) and
//! reads the other computers' files (including legacy `tallyo-*.json`). Only the summed rows travel: no prompts, no file paths, no sign-ins. Rows from
//! other computers are added to the totals; sessions, limits and the archive stay per computer.

use crate::engine::Row;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const PREFIX: &str = "noklo-";
const LEGACY_PREFIX: &str = "tallyo-";
const MAX_SYNC_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SYNC_ROWS: usize = 500_000;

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
            if p == own || (!name.starts_with(PREFIX) && !name.starts_with(LEGACY_PREFIX)) || !name.ends_with(".json") {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_file() {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.len() > MAX_SYNC_BYTES {
                changed |= self.files.remove(&p).is_some();
                continue;
            }
            let sig = format!("{}:{:?}", m.len(), m.modified().ok());
            seen.push(p.clone());
            if self.files.get(&p).is_some_and(|(s, _)| *s == sig) {
                continue;
            }
            // a broken or half-synced file: skipped (and tried again when it changes)
            match std::fs::read(&p)
                .ok()
                .and_then(|b| serde_json::from_slice::<MachineFile>(&b).ok())
                .filter(|f| f.v == 1 && !f.id.is_empty() && f.id != own_id && f.rows.len() <= MAX_SYNC_ROWS)
            {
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

    /// Unique remote machines, deduplicated by `id` (cloud sync conflict copies keep only the newest `updated_at`).
    fn unique_machines(&self) -> Vec<&MachineFile> {
        let mut by_id: HashMap<&str, (&PathBuf, &MachineFile)> = HashMap::new();
        for (p, (_, f)) in &self.files {
            match by_id.get(f.id.as_str()) {
                Some((prev_p, prev_f)) if (prev_f.updated_at, prev_p.as_os_str()) >= (f.updated_at, p.as_os_str()) => {}
                _ => {
                    by_id.insert(f.id.as_str(), (p, f));
                }
            }
        }
        let mut v: Vec<&MachineFile> = by_id.into_values().map(|(_, f)| f).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        v
    }

    pub fn machines(&self) -> Vec<&MachineFile> {
        self.unique_machines()
    }
}

/// Local rows plus every other computer's (excluding `hidden_ids`), summed per (hour, tool, model, project).
pub fn merge_filtered(local: Vec<Row>, remotes: &Remotes, hidden_ids: &[String]) -> Vec<Row> {
    let machines: Vec<&MachineFile> = remotes.unique_machines().into_iter().filter(|m| !hidden_ids.iter().any(|h| h == &m.id)).collect();
    if machines.is_empty() {
        return local;
    }
    let mut by: HashMap<(i64, String, String, String), Row> = HashMap::new();
    for r in local.into_iter().chain(machines.into_iter().flat_map(|f| f.rows.iter().cloned())) {
        match by.get_mut(&(r.0, r.1.clone(), r.2.clone(), r.10.clone())) {
            Some(b) => {
                b.3 = b.3.saturating_add(r.3);
                b.4 = b.4.saturating_add(r.4);
                b.5 = b.5.saturating_add(r.5);
                b.6 = b.6.saturating_add(r.6);
                b.7 = b.7.saturating_add(r.7);
                b.8 = b.8.saturating_add(r.8);
                b.9 = b.9.saturating_add(r.9);
            }
            None => {
                by.insert((r.0, r.1.clone(), r.2.clone(), r.10.clone()), r);
            }
        }
    }
    by.into_values().collect()
}

/// Local rows plus every other computer's, summed per (hour, tool, model, project).
#[cfg(test)]
pub fn merge(local: Vec<Row>, remotes: &Remotes) -> Vec<Row> {
    merge_filtered(local, remotes, &[])
}

/// Rows tagged with their originating machine id (local + non-hidden remotes).
/// Empty when there are no remote machines in the folder (zero overhead for single-machine users).
pub fn collect_tagged(local: &[Row], own_id: &str, remotes: &Remotes, hidden_ids: &[String]) -> Vec<(Row, String)> {
    let all = remotes.unique_machines();
    if all.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(local.len());
    for r in local {
        out.push((r.clone(), own_id.to_string()));
    }
    for m in all {
        if hidden_ids.iter().any(|h| h == &m.id) {
            continue;
        }
        for r in &m.rows {
            out.push((r.clone(), m.id.clone()));
        }
    }
    out
}

pub fn tokens(rows: &[Row]) -> u64 {
    rows.iter().fold(0u64, |acc, r| acc.saturating_add(r.3).saturating_add(r.4).saturating_add(r.5).saturating_add(r.6).saturating_add(r.7))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_skips_bad_version_and_dedupes_conflict_copies() {
        let dir = tempfile::tempdir().unwrap();
        let r1 = Row(1_000, "claude".into(), "m".into(), 10, 5, 0, 0, 0, 0, 1, String::new());
        let r2 = Row(1_000, "claude".into(), "m".into(), 25, 5, 0, 0, 0, 0, 1, String::new());
        // Older conflicted copy and newer real file sharing the same machine id
        let old = MachineFile { v: 1, id: "aaaa000000000001".into(), name: "Laptop".into(), updated_at: 100, rows: vec![r1.clone()] };
        let new = MachineFile { v: 1, id: "aaaa000000000001".into(), name: "Laptop".into(), updated_at: 200, rows: vec![r2.clone()] };
        let bad_v = MachineFile { v: 2, id: "bbbb000000000002".into(), name: "Future".into(), updated_at: 300, rows: vec![r1] };
        std::fs::write(dir.path().join("noklo-aaaa000000000001 (conflicted copy).json"), serde_json::to_vec(&old).unwrap()).unwrap();
        std::fs::write(dir.path().join("noklo-aaaa000000000001.json"), serde_json::to_vec(&new).unwrap()).unwrap();
        std::fs::write(dir.path().join("tallyo-bbbb000000000002.json"), serde_json::to_vec(&bad_v).unwrap()).unwrap();
        let legacy_peer = MachineFile { v: 1, id: "dddd000000000004".into(), name: "LegacyPeer".into(), updated_at: 250, rows: vec![Row(2_000, "claude".into(), "m".into(), 12, 3, 0, 0, 0, 0, 1, String::new())] };
        std::fs::write(dir.path().join("tallyo-dddd000000000004.json"), serde_json::to_vec(&legacy_peer).unwrap()).unwrap();

        let mut remotes = Remotes::default();
        assert!(remotes.refresh(Some(dir.path()), "own0000000000000"));
        let ms = remotes.machines();
        assert_eq!(ms.len(), 2, "conflict copy deduplicated, v!=1 rejected, legacy tallyo peer loaded");
        assert!(ms.iter().any(|m| m.id == "aaaa000000000001" && m.updated_at == 200));
        assert!(ms.iter().any(|m| m.id == "dddd000000000004"));
        let merged = merge(vec![], &remotes);
        assert_eq!(tokens(&merged), 45);
    }

    #[test]
    fn merge_and_tokens_saturate_on_overflow() {
        let huge = Row(1_000, "claude".into(), "m".into(), u64::MAX, 10, 0, 0, 0, 0, u64::MAX, String::new());
        let mut remotes = Remotes::default();
        let f = MachineFile { v: 1, id: "cccc000000000003".into(), name: "Other".into(), updated_at: 1, rows: vec![huge.clone()] };
        remotes.files.insert(dir_dummy(), ("1".into(), f));
        let merged = merge(vec![huge], &remotes);
        assert_eq!(merged[0].3, u64::MAX);
        assert_eq!(merged[0].9, u64::MAX);
        assert_eq!(tokens(&merged), u64::MAX);
    }

    #[test]
    fn merge_filtered_and_collect_tagged_respect_hidden_ids() {
        let dir = tempfile::tempdir().unwrap();
        let local = vec![Row(1_000, "claude".into(), "m".into(), 10, 0, 0, 0, 0, 0, 1, "p".into())];
        let r1 = MachineFile { v: 1, id: "aaaa000000000001".into(), name: "A".into(), updated_at: 100, rows: vec![Row(1_000, "claude".into(), "m".into(), 20, 0, 0, 0, 0, 0, 1, "p".into())] };
        let r2 = MachineFile { v: 1, id: "bbbb000000000002".into(), name: "B".into(), updated_at: 100, rows: vec![Row(1_000, "claude".into(), "m".into(), 40, 0, 0, 0, 0, 0, 1, "p".into())] };
        std::fs::write(dir.path().join("noklo-aaaa000000000001.json"), serde_json::to_vec(&r1).unwrap()).unwrap();
        std::fs::write(dir.path().join("noklo-bbbb000000000002.json"), serde_json::to_vec(&r2).unwrap()).unwrap();

        let mut remotes = Remotes::default();
        assert!(remotes.refresh(Some(dir.path()), "own0000000000000"));
        let hidden = vec!["bbbb000000000002".to_string()];

        let merged = merge_filtered(local.clone(), &remotes, &hidden);
        assert_eq!(tokens(&merged), 30);

        let tagged = collect_tagged(&local, "own0000000000000", &remotes, &hidden);
        assert_eq!(tagged.len(), 2);
        assert!(tagged.iter().any(|(r, id)| id == "own0000000000000" && r.3 == 10));
        assert!(tagged.iter().any(|(r, id)| id == "aaaa000000000001" && r.3 == 20));
        assert!(!tagged.iter().any(|(_, id)| id == "bbbb000000000002"));

        let empty_remotes = Remotes::default();
        assert!(collect_tagged(&local, "own0000000000000", &empty_remotes, &[]).is_empty());
    }

    fn dir_dummy() -> PathBuf {
        PathBuf::from("noklo-cccc000000000003.json")
    }
}
