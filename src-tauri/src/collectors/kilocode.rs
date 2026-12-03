//! Kilo Code, the VS Code extension `kilocode.kilo-code`: `tasks/<id>/ui_messages.json`, the format Roo Code uses (see `vscode_task`;
//! sources tokscale `sessions/kilocode.rs` which calls the Roo parser; no ccusage adapter for the extension).
//!
//! - Roots: `<globalStorage>/kilocode.kilo-code/tasks` of every VS Code flavour. Like Roo, `tokensIn` is gross of the cache counts
//!   (2025-11-02 on, `openai` protocol rows before). Dedupe key `kilo:<task>:<ts>`, session = task folder, project empty.
//! - The same tool id `kilo` also covers the Kilo CLI database, see `kilo.rs`, which lists both.

use super::vscode_task::{self, Flavor};
use super::*;

pub(super) const FLAVOR: Flavor = Flavor { app: "kilo", gross_input: true };

pub(super) fn task_roots() -> Vec<PathBuf> {
    super::common::vscode_storage_roots("kilocode.kilo-code").into_iter().map(|r| r.join("tasks")).collect()
}

pub fn files() -> Vec<FileRef> {
    vscode_task::task_files("kilo", &task_roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    task_roots().into_iter().map(|r| (r, true)).collect()
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    vscode_task::parse(file, FLAVOR)
}
