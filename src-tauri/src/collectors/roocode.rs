//! Roo Code: VS Code extension `rooveterinaryinc.roo-cline`, `tasks/<id>/ui_messages.json` (the format and field map are in `vscode_task`;
//! sources tokscale `sessions/roocode.rs`, which holds the shared parser). No ccusage adapter exists for Roo Code.
//!
//! - Roots: `<globalStorage>/rooveterinaryinc.roo-cline/tasks` of every VS Code flavour (`common::vscode_storage_roots`); no env override.
//! - Roo writes `tokensIn` gross of the cache counts (from 3.29.5, 2025-11-02; `openai` protocol rows before that), so input = tokensIn -
//!   cacheReads - cacheWrites. Dedupe key `roo:<task>:<ts>`; session = task folder; project empty.

use super::vscode_task::{self, Flavor};
use super::*;

const FLAVOR: Flavor = Flavor { app: "roo", gross_input: true };

fn task_roots() -> Vec<PathBuf> {
    super::common::vscode_storage_roots("rooveterinaryinc.roo-cline").into_iter().map(|r| r.join("tasks")).collect()
}

pub fn files() -> Vec<FileRef> {
    vscode_task::task_files("roo", &task_roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    task_roots().into_iter().map(|r| (r, true)).collect()
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    vscode_task::parse(file, FLAVOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z
    const B1: i64 = A1 + 3_600_000;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("roo").join("tasks")
    }
    fn parsed(task: &str) -> Parsed {
        parse(&root().join(task).join("ui_messages.json")).unwrap()
    }
    fn sums(p: &Parsed) -> (u64, u64, u64, u64) {
        p.events.iter().fold((0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5))
    }

    #[test]
    fn roo_totals() {
        // 1000 gross - 700 cache = 300 (new row); the pre-2025-11-02 anthropic row is net (1000); the old openai-protocol row is gross (300)
        assert_eq!(sums(&parsed("roo-1")), (1600, 30, 1800, 300));
        // the repeated call counts once; the other call at the same ts is kept
        assert_eq!(sums(&parsed("roo-2")), (57, 6, 0, 0));
    }

    #[test]
    fn roo_models_and_times() {
        let p = parsed("roo-1");
        assert_eq!(p.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(A1, "gpt-5"), (1_761_000_000_000, "gpt-5"), (1_761_000_060_000, "gpt-5")]);
        assert!(p.events.iter().all(|e| e.8.starts_with("roo:roo-1:")));
        assert!(parsed("roo-2").events.iter().all(|e| e.1 == "claude-sonnet-4-5" && e.0 == B1));
    }

    #[test]
    fn roo_projects_and_sessions() {
        let p = parsed("roo-2");
        assert_eq!(p.meta.project, None);
        let s = p.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts), (Some("roo-2"), "claude-sonnet-4-5", 2, B1));
    }

    #[test]
    fn roo_repeated_call_counted_once() {
        let k: Vec<String> = parsed("roo-2").events.into_iter().map(|e| e.8).collect();
        assert_eq!(k, [format!("roo:roo-2:{B1}"), format!("roo:roo-2:{B1}#2")]);
    }

    #[test]
    fn roo_missing_dir_is_empty() {
        assert!(vscode_task::task_files("roo", &[root().join("nope")]).is_empty());
        assert_eq!(vscode_task::task_files("roo", &[root()]).len(), 2);
        for r in task_roots() {
            assert!(r.ends_with(Path::new("rooveterinaryinc.roo-cline").join("tasks")));
        }
    }
}
