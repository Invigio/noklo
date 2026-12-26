//! Cline: VS Code extension tasks (`tasks/<id>/ui_messages.json`, shared format, see `vscode_task`) and Cline CLI sessions
//! (`sessions/<id>/<id>.messages.json` with a manifest `<id>.json` beside it).
//!
//! Field map (sources: tokscale `sessions/cline.rs` + `roocode.rs`, ccusage `rust/adapters/cline/{README.md,src/parser.rs,src/paths.rs}`):
//! - Roots: `$CLINE_DATA_DIR` (ccusage: one or a comma-separated list, replaces the defaults) else the `saoudrizwan.claude-dev` folder of every
//!   VS Code flavour (`common::vscode_storage_roots`) plus `~/.cline`. Below a root: `tasks/*/ui_messages.json`, legacy CLI
//!   `data/tasks/*/ui_messages.json`, and CLI `data/sessions/*/*.messages.json` or `sessions/*/*.messages.json` (tokscale reads
//!   `$CLINE_DATA_DIR/sessions` only; ccusage's list is the superset and is followed).
//! - Extension tasks: `vscode_task::parse` (Cline keeps `tokensIn` disjoint from the cache counts).
//! - CLI file `{sessionId, agent, messages[]}`: an assistant message with `metrics {inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens}`
//!   is one call (`cost` ignored; all-zero skipped). `inputTokens` INCLUDES the two cache counts (both sources), so input = inputTokens -
//!   cacheRead - cacheWrite (clamped at 0). Model = `modelInfo.id`, else the last model seen, else the manifest's `model`; `unknown` skips the
//!   call. Time = integer ms `ts` (else RFC 3339 `timestamp`, as ccusage). There is no reasoning field.
//! - CLI manifest `<id>.json`: `workspace_root` (else `cwd`) names the project (last folder) and `metadata.title` the session title.
//! - CLI dedupe key `cline:cli:<session>:<message id>` (`#<position>` without an id); a call repeated in a file counts once.

use super::vscode_task::{self, Flavor};
use super::*;
use std::collections::HashSet;

const FLAVOR: Flavor = Flavor { app: "cline", gross_input: false };
const EXT_ID: &str = "saoudrizwan.claude-dev";

fn roots_from(cline_data_dir: Option<&str>, vscode: Vec<PathBuf>, home: &Path) -> Vec<PathBuf> {
    match cline_data_dir.filter(|s| !s.trim().is_empty()).map(|d| d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect::<Vec<_>>()).filter(|v| !v.is_empty()) {
        Some(v) => v,
        None => {
            let mut r = vscode;
            r.push(home.join(".cline"));
            r
        }
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("CLINE_DATA_DIR").ok().as_deref(), super::common::vscode_storage_roots(EXT_ID), &home())
}

fn task_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots.iter().flat_map(|r| [r.join("tasks"), r.join("data").join("tasks")]).collect()
}

fn session_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots.iter().flat_map(|r| [r.join("data").join("sessions"), r.join("sessions")]).collect()
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut out = vscode_task::task_files("cline", &task_dirs(roots));
    let mut cli = Vec::new();
    for d in session_dirs(roots) {
        walk(&d, &|n| n.ends_with(".messages.json"), &mut cli);
    }
    cli.sort();
    cli.dedup();
    out.extend(cli.into_iter().map(|f| {
        let manifest = manifest_path(&f);
        FileRef { app: "cline", sig: sig(&[f.clone(), manifest]), file: f, min_interval_ms: 0 }
    }));
    out
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    let r = roots();
    task_dirs(&r).into_iter().chain(session_dirs(&r)).map(|d| (d, true)).collect()
}

fn manifest_path(messages: &Path) -> PathBuf {
    let name = messages.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    messages.with_file_name(format!("{}.json", name.strip_suffix(".messages.json").unwrap_or(&name)))
}

fn text(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn count(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))
}

fn cli_time(m: &Value) -> Option<i64> {
    let t = match m.get("ts") {
        Some(v) => v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)),
        None => Some(parse_ts(m.get("timestamp"))),
    };
    t.filter(|t| *t > 0)
}

fn parse_cli(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let root: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let manifest: Value = fs::read(manifest_path(file)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let stem = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = stem.strip_suffix(".messages.json").unwrap_or(&stem).to_string();
    let sid = text(&root, "sessionId").or_else(|| text(&manifest, "session_id")).unwrap_or(stem);
    let project = text(&manifest, "workspace_root").or_else(|| text(&manifest, "cwd")).as_deref().and_then(basename);
    let title = manifest.get("metadata").and_then(|m| text(m, "title"));
    let mut model = text(&manifest, "model");
    let mut events: Vec<Event> = Vec::new();
    let mut seen = HashSet::new();
    for (n, m) in root.get("messages").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
        if m.get("role").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        if let Some(id) = m.get("modelInfo").and_then(|i| text(i, "id")) {
            model = Some(id);
        }
        let Some(u) = m.get("metrics").filter(|u| u.is_object()) else { continue };
        let (inclusive, out, cr, cw) = (count(u, "inputTokens").unwrap_or(0), count(u, "outputTokens").unwrap_or(0), count(u, "cacheReadTokens").unwrap_or(0), count(u, "cacheWriteTokens").unwrap_or(0));
        if inclusive + out + cr + cw == 0 {
            continue;
        }
        let (Some(model), Some(ts)) = (model.clone().filter(|m| !m.eq_ignore_ascii_case("unknown")), cli_time(m)) else { continue };
        let key = match text(m, "id") {
            Some(id) => format!("cline:cli:{sid}:{id}"),
            None => format!("cline:cli:{sid}:#{n}"),
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        events.push(Event::new(ts, model, inclusive.saturating_sub(cr).saturating_sub(cw), out, cr, cw, 0, 0, key));
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(sid), project: project.clone(), title, last_ts: l.0, model: l.1.clone(), context: l.2 + l.4, context_window: None, calls: events.len(), usage: Default::default(), branch: None });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    if file.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".messages.json")) {
        parse_cli(file)
    } else {
        vscode_task::parse(file, FLAVOR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("cline")
    }
    fn file(name: &str) -> PathBuf {
        files_in(&[root()]).into_iter().find(|f| f.file.to_string_lossy().replace('\\', "/").ends_with(name)).unwrap_or_else(|| panic!("{name} not listed")).file
    }
    fn parsed(name: &str) -> Parsed {
        parse(&file(name)).unwrap()
    }
    fn sums(p: &Parsed) -> (u64, u64, u64, u64, u64) {
        p.events.iter().fold((0, 0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5, a.4 + e.7))
    }

    #[test]
    fn cline_totals() {
        // task-a: the repeated call, the partial one, the all-zero one and the waiting one add nothing
        let a = parsed("tasks/task-a/ui_messages.json");
        assert_eq!(a.events.len(), 3);
        assert_eq!(sums(&a), (310, 135, 401, 22, 0), "tokensIn is already disjoint from the cache counts");
        assert_eq!(sums(&parsed("tasks/task-b/ui_messages.json")), (300, 30, 0, 0, 0), "the unknown model is skipped");
        // CLI: inputTokens includes the cache counts; m2 has no modelInfo, so the manifest's model; the repeated m1 and the no-metrics m3 add nothing
        assert_eq!(sums(&parsed("sessions/cli-1/cli-1.messages.json")), (40 + 30, 15, 20, 10, 0));
    }

    #[test]
    fn cline_models_and_times() {
        let a = parsed("tasks/task-a/ui_messages.json");
        assert_eq!(
            a.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(),
            [(A1, "claude-sonnet-4-5"), (A1 + 300_000, "gpt-5"), (A1 + 600_000, "claude-opus-4-5")],
            "no modelInfo: the last <model> of api_conversation_history.json"
        );
        let c = parsed("sessions/cli-1/cli-1.messages.json");
        assert_eq!(c.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(A1 + 7_200_000, "claude-haiku-4-5"), (A1 + 7_260_000, "claude-haiku-4-5")]);
        assert!(a.events.iter().chain(&c.events).all(|e| e.8.starts_with("cline:")));
    }

    #[test]
    fn cline_projects_and_sessions() {
        let a = parsed("tasks/task-a/ui_messages.json");
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("task-a"), "claude-opus-4-5", 3, A1 + 600_000, 11));
        assert_eq!(a.meta.project, None);
        let c = parsed("sessions/cli-1/cli-1.messages.json");
        assert_eq!(c.meta.project.as_deref(), Some("proj-cli"));
        let s = c.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.title.as_deref(), s.calls), (Some("cli-1"), Some("CLI task"), 2));
    }

    #[test]
    fn cline_repeated_call_counted_once() {
        let a = parsed("tasks/task-a/ui_messages.json");
        let keys: HashSet<&str> = a.events.iter().map(|e| e.8.as_str()).collect();
        assert_eq!(keys.len(), 3);
        assert!(keys.contains(format!("cline:task-a:{}", A1 + 300_000).as_str()));
        let c = parsed("sessions/cli-1/cli-1.messages.json");
        assert_eq!(c.events[0].8, "cline:cli:cli-1:m1");
    }

    #[test]
    fn cline_half_written_file_is_an_error_not_data() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("tasks").join("t1").join("ui_messages.json");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, r#"[{"ts":1,"type":"say","say":"api_req_sta"#).unwrap();
        assert!(parse(&f).is_err(), "the engine keeps the previous result and retries");
    }

    #[test]
    fn cline_missing_dir_is_empty() {
        assert!(files_in(&[root().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        assert_eq!(files_in(&[root()]).len(), 3);
    }

    #[test]
    fn cline_env_roots() {
        let h = Path::new("/h");
        assert_eq!(roots_from(None, vec![PathBuf::from("/vs")], h), vec![PathBuf::from("/vs"), h.join(".cline")]);
        assert_eq!(roots_from(Some(" "), vec![], h), vec![h.join(".cline")]);
        assert_eq!(roots_from(Some("/a, /b"), vec![PathBuf::from("/vs")], h), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        let r = [PathBuf::from("/r")];
        assert_eq!(task_dirs(&r), vec![Path::new("/r").join("tasks"), Path::new("/r").join("data").join("tasks")]);
        assert_eq!(session_dirs(&r), vec![Path::new("/r").join("data").join("sessions"), Path::new("/r").join("sessions")]);
    }
}
