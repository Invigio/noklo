//! Qwen Code: <root>/projects/<project>/chats/*.jsonl (and chats/archive/*.jsonl, where finished sessions are moved).
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/qwen.rs`, ccusage `rust/adapters/qwen/src/{paths,parser}.rs`):
//! - Root: `$QWEN_DATA_DIR` (ccusage; one or a comma-separated list) else `~/.qwen`. Only `projects/<p>/chats/<f>.jsonl` and
//!   `projects/<p>/chats/archive/<f>.jsonl` count.
//! - One JSON object per line; only `type == "assistant"` lines with `usageMetadata` are usage. Fields: `timestamp` (RFC 3339;
//!   missing -> file mtime), `model`, `sessionId`, `usageMetadata {promptTokenCount, candidatesTokenCount, thoughtsTokenCount,
//!   cachedContentTokenCount, totalTokenCount}`. No cache-write field.
//! - `promptTokenCount` includes the cached prefix: input = prompt - cached (kept whole if cached > prompt); cache_read = cached.
//!   `thoughtsTokenCount` sits inside `candidatesTokenCount` on OpenAI-compatible providers (total == prompt + candidates, or an
//!   explicit total of 0 next to non-zero candidates) and beside it on the Gemini API: then output = candidates
//!   (already includes the reasoning) and reasoning = thoughts (capped at candidates); otherwise (thoughts are additive) output =
//!   candidates + thoughts, reasoning = thoughts. Reasoning is display only; output carries every billed output token. The
//!   inside/beside rule is tokscale's (tokscale splits the subset out, we keep it in output); ccusage reaches the same grand
//!   total but books the extra thoughts as unclassified "extra" tokens instead.
//! - Session id = `sessionId` (else `<project folder>-<file stem>`). Lines carry no id, and a resumed session replays earlier
//!   lines into a new or archived file, so the dedupe key is content based (as ccusage does):
//!   `qwen:<session>:<timestamp>:<model>:<input>:<output>:<cache>:<reasoning>`; tokscale's position-based key would double-count replays.
//! - Project: the `projects/<p>` folder name as is (Qwen encodes the path into it, which cannot be decoded reliably).

use super::common::jsonl_lines;
use super::*;

fn roots_from(data_dir: Option<&str>, home: &Path) -> Vec<PathBuf> {
    match data_dir.filter(|s| !s.trim().is_empty()) {
        Some(d) => d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect(),
        None => vec![home.join(".qwen")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("QWEN_DATA_DIR").ok().as_deref(), &home())
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for root in roots {
        let Ok(rd) = fs::read_dir(root.join("projects")) else { continue };
        for e in rd.flatten() {
            let chats = e.path().join("chats");
            let Ok(cd) = fs::read_dir(&chats) else { continue };
            for f in cd.flatten() {
                let p = f.path();
                let is_dir = f.file_type().map(|t| t.is_dir()).unwrap_or(false);
                if is_dir && f.file_name() == "archive" {
                    walk_flat(&p, &mut acc);
                } else if !is_dir && p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                    acc.push(p);
                }
            }
        }
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "qwen", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

fn walk_flat(dir: &Path, acc: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    acc.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("jsonl")));
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r.join("projects"), true)).collect()
}

/// `projects/<p>/chats/..`: the folder `<p>`.
fn project_of(file: &Path) -> Option<String> {
    let comps: Vec<String> = file.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    comps.windows(3).rposition(|w| w[0] == "projects" && w[2] == "chats").map(|i| comps[i + 1].clone()).filter(|p| !p.is_empty())
}

/// (input, output, cache read, reasoning) of one `usageMetadata`.
fn tokens(u: &Value) -> (u64, u64, u64, u64) {
    let n = |k: &str| u.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)));
    let prompt = n("promptTokenCount").unwrap_or(0);
    let cand = n("candidatesTokenCount").unwrap_or(0);
    let thoughts = n("thoughtsTokenCount").unwrap_or(0);
    let cached = n("cachedContentTokenCount").unwrap_or(0);
    let input = if cached <= prompt { prompt - cached } else { prompt };
    let inside = thoughts > 0
        && match n("totalTokenCount") {
            Some(0) => cand > 0,
            Some(t) => t > 0 && t == prompt.saturating_add(cand),
            None => false,
        };
    if inside {
        (input, cand, cached, thoughts.min(cand))
    } else {
        (input, cand.saturating_add(thoughts), cached, thoughts)
    }
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let mtime = fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let project = project_of(file);
    let mut sid: Option<String> = None;
    let mut rows = Vec::new();
    for l in jsonl_lines(file)? {
        if sid.is_none() {
            sid = l.get("sessionId").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        }
        if l.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(u) = l.get("usageMetadata").filter(|u| u.is_object()) else { continue };
        let t = tokens(u);
        if t == (0, 0, 0, 0) {
            continue;
        }
        let ts = match parse_ts(l.get("timestamp")) {
            0 => mtime,
            t => t,
        };
        let model = l.get("model").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("unknown").to_string();
        let line_sid = l.get("sessionId").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        rows.push((ts, model, t, line_sid));
    }
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("unknown");
    let fallback = format!("{}-{stem}", project.as_deref().unwrap_or("unknown"));
    let events: Vec<Event> = rows
        .into_iter()
        .map(|(ts, model, t, line_sid)| {
            let s = line_sid.or_else(|| sid.clone()).unwrap_or_else(|| fallback.clone());
            let key = format!("qwen:{s}:{ts}:{model}:{}:{}:{}:{}", t.0, t.1, t.2, t.3);
            Event::new(ts, model, t.0, t.1, t.2, 0, 0, t.3, key)
        })
        .collect();
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(),
        id: Some(sid.clone().unwrap_or(fallback)),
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
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("qwen")
    }
    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn parsed(name: &str) -> Parsed {
        let f = files_in(&[root()]).into_iter().find(|f| f.file.ends_with(name)).unwrap_or_else(|| panic!("{name} not listed"));
        parse(&f.file).unwrap()
    }

    #[test]
    fn qwen_totals() {
        let p = parsed("s1.jsonl");
        assert_eq!(p.events.len(), 3);
        let sum = |f: fn(&Event) -> u64| p.events.iter().map(f).sum::<u64>();
        // cached split out of the prompt; thoughts inside candidates (total == prompt + candidates) stay in output (reasoning is a view of them);
        // thoughts beside candidates (total larger) are added to output
        assert_eq!((sum(|e| e.2), sum(|e| e.3), sum(|e| e.4), sum(|e| e.7)), (1100, 210, 600, 40));
        assert_eq!(sum(|e| e.5 + e.6), 0);
    }

    #[test]
    fn qwen_models_and_times() {
        let p = parsed("s1.jsonl");
        let m: Vec<&str> = p.events.iter().map(|e| e.1.as_str()).collect();
        assert_eq!(m, ["qwen3-coder-plus", "qwen3-max", "qwen3-max"]);
        assert_eq!(p.events[0].0, ms("2026-11-30T09:00:00Z"));
        assert_eq!(p.events[2].0, ms("2026-11-30T09:10:00Z"));
        assert!(p.events.iter().all(|e| e.8.starts_with("qwen:")));
        // the three lines differ, so the keys differ
        let keys: std::collections::HashSet<&String> = p.events.iter().map(|e| &e.8).collect();
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn qwen_projects_and_sessions() {
        let a = parsed("s1.jsonl");
        assert_eq!(a.meta.project.as_deref(), Some("-home-u-app"));
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("q1"), "qwen3-max", 3, ms("2026-11-30T09:10:00Z"), 200));
        let b = parsed("s2.jsonl");
        assert_eq!(b.meta.session.unwrap().id.as_deref(), Some("q2"));
        assert_eq!(b.events[0].2, 50);
        assert_eq!(b.events[0].3, 5, "no thoughts, no cache: candidates are output");
    }

    #[test]
    fn qwen_fork_counted_once() {
        // an archived copy replays line 1 of s1: same key, so the engine counts it once
        let orig = parsed("s1.jsonl");
        let copy = parsed("q1-copy.jsonl");
        assert_eq!(copy.events.len(), 1);
        assert_eq!(copy.events[0].8, orig.events[0].8);
        assert_eq!(copy.events[0], orig.events[0]);
    }

    #[test]
    fn qwen_partial_last_line() {
        assert_eq!(parsed("s1.jsonl").events.len(), 3, "the cut-off 09:15 line is ignored");
    }

    #[test]
    fn qwen_missing_dir_is_empty() {
        assert!(files_in(&[root().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        assert_eq!(files_in(&[root()]).len(), 3, "live chats and archive/ are listed");
    }

    #[test]
    fn qwen_env_roots() {
        let h = Path::new("/h");
        assert_eq!(roots_from(None, h), vec![h.join(".qwen")]);
        assert_eq!(roots_from(Some(" "), h), vec![h.join(".qwen")]);
        assert_eq!(roots_from(Some("/a,/b"), h), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}
