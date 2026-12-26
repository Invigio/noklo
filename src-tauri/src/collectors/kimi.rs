//! Kimi CLI (legacy) and Kimi Code: `wire.jsonl` session logs.
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/kimi.rs`, ccusage `rust/adapters/kimi/src/{paths,parser}.rs`):
//! - Roots: legacy `$KIMI_DATA_DIR` (ccusage; one or a comma-separated list) else `~/.kimi`; Kimi Code `$KIMI_CODE_HOME` else `~/.kimi-code`.
//!   Under `<root>/sessions` a `wire.jsonl` counts at depth 3 (legacy `<group>/<session>/wire.jsonl`) or 5 (Kimi Code
//!   `<workspace>/<session>/agents/<agent>/wire.jsonl`); the `agents` folder tells the two variants apart.
//! - Legacy: lines `{timestamp (Unix seconds, float), message {type:"StatusUpdate", payload {message_id, token_usage {input_other, output,
//!   input_cache_read, input_cache_creation}}}}`; other lines (metadata, turns) carry no tokens. Model = `model` in `<root>/config.json`,
//!   else `kimi-for-coding`. Reasoning is inside output (no separate counter). A message streams several StatusUpdates with one
//!   `message_id`: the one with the larger token total wins (tie: the later). Key `kimi:<message_id>`; without an id
//!   `kimi:<session>:<timestamp>:<tokens>`. Project: none (the group folder is a hash of the path).
//! - Kimi Code: only `usage.record` lines with `usageScope == "turn"` (a missing scope or "session" is a cumulative/bookkeeping
//!   record and would double count). Fields: `time` (Unix ms; else file mtime), `model`, `usage {inputOther, output, inputCacheRead,
//!   inputCacheCreation}`, `agentId` (a line of another agent in this file is skipped). Model: `kimi-code/` prefix stripped; a symbolic
//!   `__name__` model falls back to the latest `llm.request` model, then `kimi-for-coding`. No id: key
//!   `kimi:code:<session>:<agent>:<time>:<model>:<tokens>`. Project from `<root>/workspaces.json` (`workspaces.<slug>.{root,name}`),
//!   else `<root>/session_index.jsonl` (`sessionId`/`sessionDir` -> `workDir`); the name or last folder of the root.
//! - Session id = the session folder name for both variants. Step timing (`step.end`) is not read, only tokens.

use super::common::jsonl_lines;
use super::*;

const DEFAULT_MODEL: &str = "kimi-for-coding";

fn split_list(s: &str) -> Vec<PathBuf> {
    s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

/// Roots (each holds `sessions/`): legacy ones first, then Kimi Code's.
fn roots_from(data_dir: Option<&str>, code_home: Option<&str>, home: &Path) -> Vec<PathBuf> {
    fn set(v: Option<&str>) -> Option<&str> {
        v.filter(|s| !s.trim().is_empty())
    }
    let mut v = match set(data_dir) {
        Some(d) => split_list(d),
        None => vec![home.join(".kimi")],
    };
    v.push(set(code_home).map(PathBuf::from).unwrap_or_else(|| home.join(".kimi-code")));
    v
}

fn roots() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var(k).ok();
    roots_from(var("KIMI_DATA_DIR").as_deref(), var("KIMI_CODE_HOME").as_deref(), &home())
}

/// `<sessions>/<a>/<b>/wire.jsonl` (legacy) or `<sessions>/<a>/<b>/agents/<c>/wire.jsonl` (Kimi Code).
fn is_wire(sessions: &Path, f: &Path) -> bool {
    f.strip_prefix(sessions).is_ok_and(|r| matches!(r.components().count(), 3 | 5))
}

fn is_code(wire: &Path) -> bool {
    wire.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|n| n == "agents")
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        let sessions = r.join("sessions");
        let mut found = Vec::new();
        walk(&sessions, &|n| n == "wire.jsonl", &mut found);
        acc.extend(found.into_iter().filter(|f| is_wire(&sessions, f)));
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "kimi", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r.join("sessions"), true)).collect()
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn count(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn name_of(p: Option<&Path>) -> String {
    p.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "unknown".into())
}

/// Kimi Code project of a session: workspaces.json by slug, else session_index.jsonl by session.
fn code_project(root: &Path, slug: &str, session: &str) -> Option<String> {
    if let Some(w) = fs::read(root.join("workspaces.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.get("workspaces")?.get(slug).cloned()) {
        if let Some(n) = text(&w, "name") {
            return Some(n.to_string());
        }
        if let Some(p) = text(&w, "root").and_then(basename) {
            return Some(p);
        }
    }
    for l in jsonl_lines(&root.join("session_index.jsonl")).unwrap_or_default() {
        let dir = text(&l, "sessionDir").and_then(|d| Path::new(d).file_name().map(|n| n.to_string_lossy().into_owned()));
        if text(&l, "sessionId") == Some(session) || dir.as_deref() == Some(session) {
            if let Some(p) = text(&l, "workDir").and_then(basename) {
                return Some(p);
            }
        }
    }
    None
}

/// Kimi Code `llm.request` hint, `kimi-code/` stripped; symbolic `__x__` names do not identify a model.
fn concrete_model(m: &str) -> Option<String> {
    let m = m.trim();
    let m = m.strip_prefix("kimi-code/").unwrap_or(m).trim();
    (!m.is_empty() && !(m.len() >= 4 && m.starts_with("__") && m.ends_with("__"))).then(|| m.to_string())
}

fn parse_legacy(file: &Path, session: &str) -> Result<Vec<Event>, String> {
    let model = file
        .ancestors()
        .nth(4)
        .and_then(|root| fs::read(root.join("config.json")).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| text(&v, "model").map(str::to_string))
        .unwrap_or_else(|| DEFAULT_MODEL.to_string());
    let fallback = mtime(file);
    let mut events: Vec<Event> = Vec::new();
    let mut by_id: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for l in jsonl_lines(file)? {
        let Some(msg) = l.get("message").filter(|m| text(m, "type") == Some("StatusUpdate")) else { continue };
        let Some(p) = msg.get("payload") else { continue };
        let Some(u) = p.get("token_usage").filter(|u| u.is_object()) else { continue };
        let (i, o, cr, cw) = (count(u, "input_other"), count(u, "output"), count(u, "input_cache_read"), count(u, "input_cache_creation"));
        if i + o + cr + cw == 0 {
            continue;
        }
        let ts = l.get("timestamp").and_then(Value::as_f64).map(|s| (s * 1000.0) as i64).filter(|t| *t > 0).unwrap_or(fallback);
        let id = text(p, "message_id");
        let key = match id {
            Some(id) => format!("kimi:{id}"),
            None => format!("kimi:{session}:{ts}:{i}:{o}:{cr}:{cw}"),
        };
        let e = Event::new(ts, model.clone(), i, o, cr, cw, 0, 0, key.clone());
        let total = |e: &Event| e.2 + e.3 + e.4 + e.5;
        match by_id.get(&key) {
            Some(&k) if total(&e) > total(&events[k]) || (total(&e) == total(&events[k]) && ts >= events[k].0) => events[k] = e,
            Some(_) => {}
            None => {
                by_id.insert(key, events.len());
                events.push(e);
            }
        }
    }
    Ok(events)
}

fn parse_code(file: &Path, session: &str) -> Result<Vec<Event>, String> {
    let agent = name_of(file.parent());
    let fallback = mtime(file);
    let mut hint: Option<String> = None;
    let mut events = Vec::new();
    for l in jsonl_lines(file)? {
        if text(&l, "agentId").is_some_and(|a| a != agent) {
            continue;
        }
        match text(&l, "type") {
            Some("llm.request") => {
                if let Some(m) = text(&l, "model").and_then(concrete_model) {
                    hint = Some(m);
                }
            }
            Some("usage.record") if text(&l, "usageScope") == Some("turn") => {
                let Some(u) = l.get("usage").filter(|u| u.is_object()) else { continue };
                let (i, o, cr, cw) = (count(u, "inputOther"), count(u, "output"), count(u, "inputCacheRead"), count(u, "inputCacheCreation"));
                if i + o + cr + cw == 0 {
                    continue;
                }
                let model = text(&l, "model").and_then(concrete_model).or_else(|| hint.clone()).unwrap_or_else(|| DEFAULT_MODEL.to_string());
                let time = l.get("time").and_then(Value::as_i64).filter(|t| *t > 0);
                let ts = time.unwrap_or(fallback);
                let key = format!("kimi:code:{session}:{agent}:{}:{model}:{i}:{o}:{cr}:{cw}", time.unwrap_or(0));
                events.push(Event::new(ts, model, i, o, cr, cw, 0, 0, key));
            }
            _ => {}
        }
    }
    Ok(events)
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let code = is_code(file);
    // legacy: wire <- session <- group <- sessions <- root; Kimi Code: wire <- agent <- agents <- session <- slug <- sessions <- root
    let (session_dir, project) = if code {
        let session_dir = file.ancestors().nth(3);
        let slug_dir = file.ancestors().nth(4);
        let root = file.ancestors().nth(6);
        (session_dir, root.zip(session_dir).and_then(|(r, s)| code_project(r, &name_of(slug_dir), &name_of(Some(s)))))
    } else {
        (file.ancestors().nth(1), None)
    };
    let session = name_of(session_dir);
    let events = if code { parse_code(file, &session)? } else { parse_legacy(file, &session)? };
    let meta_session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(),
        id: Some(session.clone()),
        project: project.clone(),
        title: None,
        last_ts: l.0,
        model: l.1.clone(),
        context: l.2 + l.4,
        context_window: None,
        calls: events.len(),
        usage: Default::default(),
        branch: None,
    });
    Ok(Parsed { events, meta: Meta { project, session: meta_session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_764_500_000_000; // Kimi Code fixture base time

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("kimi")
    }
    fn roots_fx() -> Vec<PathBuf> {
        vec![fixture().join("kimi"), fixture().join("kimi-code")]
    }
    fn by_name(suffix: &str) -> Parsed {
        let suffix = suffix.replace('/', std::path::MAIN_SEPARATOR_STR);
        parse(&files_in(&roots_fx()).into_iter().find(|f| f.file.to_string_lossy().ends_with(&suffix)).unwrap().file).unwrap()
    }
    fn counted() -> Vec<Event> {
        let mut seen = std::collections::HashSet::new();
        files_in(&roots_fx()).iter().flat_map(|f| parse(&f.file).unwrap().events).filter(|e| seen.insert(e.8.clone())).collect()
    }

    #[test]
    fn kimi_totals() {
        let ev = counted();
        assert_eq!(ev.len(), 5, "m1 (streamed twice), m2 (copied into a second session), m3, two Kimi Code turns");
        let sum = |f: fn(&Event) -> u64| ev.iter().map(f).sum::<u64>();
        assert_eq!((sum(|e| e.2), sum(|e| e.3), sum(|e| e.4), sum(|e| e.5)), (630, 171, 507, 21));
        assert_eq!((sum(|e| e.6), sum(|e| e.7)), (0, 0));
    }

    #[test]
    fn kimi_models_and_times() {
        let ev = counted();
        let by = |k: &str| ev.iter().find(|e| e.8 == k).unwrap_or_else(|| panic!("no {k}"));
        // the larger streamed update of m1 wins, with its own time (seconds -> ms)
        assert_eq!((by("kimi:m1").0, by("kimi:m1").1.as_str(), by("kimi:m1").3), (1_764_496_801_000, "kimi-k2-turbo", 50));
        assert_eq!(by("kimi:m3").0, 1_764_500_400_000);
        let code: Vec<&Event> = ev.iter().filter(|e| e.8.starts_with("kimi:code:")).collect();
        assert_eq!(code.len(), 2);
        assert_eq!((code[0].0, code[0].1.as_str()), (T + 2000, "kimi-for-coding"), "symbolic model: the llm.request model, prefix stripped");
        assert_eq!((code[1].0, code[1].1.as_str()), (T + 5000, "kimi-k2.6"));
    }

    #[test]
    fn kimi_projects_and_sessions() {
        let l = by_name("sess-1/wire.jsonl");
        assert_eq!(l.meta.project, None);
        let s = l.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("sess-1"), "kimi-k2-turbo", 2, 1_764_496_900_000, 200));
        let c = by_name("agents/main/wire.jsonl");
        assert_eq!(c.meta.project.as_deref(), Some("proj-k"));
        let s = c.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.calls, s.model.as_str()), (Some("sess-c1"), 2, "kimi-k2.6"));
        assert_eq!(files_in(&roots_fx()).len(), 3);
    }

    #[test]
    fn kimi_fork_counted_once() {
        let a = by_name("sess-1/wire.jsonl");
        let b = by_name("sess-2/wire.jsonl");
        let m2 = |p: &Parsed| p.events.iter().filter(|e| e.8 == "kimi:m2").count();
        assert_eq!((m2(&a), m2(&b)), (1, 1));
        assert_eq!(counted().iter().filter(|e| e.8 == "kimi:m2").count(), 1);
        assert_eq!(a.events.iter().filter(|e| e.8 == "kimi:m1").count(), 1, "streamed updates of one message collapse");
    }

    #[test]
    fn kimi_scope_and_partial_line() {
        let c = by_name("agents/main/wire.jsonl");
        // the session-scoped record, the other agent's record and the cut-off last line add nothing
        assert_eq!(c.events.len(), 2);
        assert_eq!(by_name("sess-1/wire.jsonl").events.len(), 2, "the zero-token update and the cut-off line add nothing");
    }

    #[test]
    fn kimi_missing_dir_is_empty() {
        assert!(files_in(&[fixture().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let h = Path::new("/h");
        assert_eq!(roots_from(None, None, h), vec![h.join(".kimi"), h.join(".kimi-code")]);
        assert_eq!(roots_from(Some("/a, /b"), Some("/c"), h), vec![PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")]);
        assert_eq!(roots_from(Some(" "), Some(""), h), vec![h.join(".kimi"), h.join(".kimi-code")]);
    }
}
