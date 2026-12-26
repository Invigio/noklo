//! Windsurf (Codeium): local session files (`~/.codeium/windsurf/cascade/*.pb`) are ChaCha20-Poly1305 encrypted
//! at rest, so Tallyo never guesses or decrypts token counts from them. Detection uses Windsurf's `globalStorage`
//! folder; plan limits are read strictly from `ItemTable` key `windsurf.settings.cachedPlanInfo` in `state.vscdb`
//! (zero browser cookies).

use super::*;
use std::collections::HashSet;

pub fn state_dbs() -> Vec<PathBuf> {
    if let Ok(d) = std::env::var("WINDSURF_DATA_DIR") {
        let d = d.trim();
        if !d.is_empty() {
            let p = PathBuf::from(d);
            return vec![if p.extension().is_some() { p } else { p.join("User").join("globalStorage").join("state.vscdb") }];
        }
    }
    let h = home();
    let mut v = Vec::new();
    for base in [dirs::config_dir(), dirs::data_dir()].into_iter().flatten() {
        v.push(base.join("Windsurf").join("User").join("globalStorage").join("state.vscdb"));
    }
    v.push(h.join("Library").join("Application Support").join("Windsurf").join("User").join("globalStorage").join("state.vscdb"));
    v.push(h.join(".config").join("Windsurf").join("User").join("globalStorage").join("state.vscdb"));
    v.push(h.join("AppData").join("Roaming").join("Windsurf").join("User").join("globalStorage").join("state.vscdb"));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

pub fn files() -> Vec<FileRef> {
    Vec::new()
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    state_dbs().into_iter().filter_map(|p| p.parent().map(|d| (d.to_path_buf(), false))).collect()
}

pub fn parse(_file: &Path) -> Result<Parsed, String> {
    Ok(Parsed::default())
}
