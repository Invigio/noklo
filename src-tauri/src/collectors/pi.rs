//! Pi (pi-mono coding agent) and Oh My Pi: <store>/<encoded-cwd>/<timestamp>_<id>.jsonl (subagent files nest one level deeper).
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/{pi,omp}.rs`, ccusage `rust/adapters/pi/src/{paths,parser,loader}.rs`;
//! Oh My Pi writes the same record layout, so both stores are read as one tool):
//! - Stores: `$PI_AGENT_DIR` (ccusage; one or a comma-separated list of session stores; a parent folder works too because the scan
//!   is recursive) else `~/.pi/agent/sessions`; plus `~/.omp/agent/sessions` (tokscale fixes it: Oh My Pi's own override is the same
//!   variable Pi uses, so honouring it would read one tree twice). Every `*.jsonl` below a store is a session.
//! - Records: the first `type:"session"` record is the header `{id, cwd, title?, timestamp}` (OMP may write `type:"title"` records
//!   before it; anything else first = not a Pi file, skipped). Later: `model_change {provider, modelId}`, `title_change`,
//!   `message {id, parentId, timestamp, message{role, model, provider, responseId, stopReason, timestamp(ms), durationMs, usage}}`.
//! - Usage = assistant `message.usage {input, output, cacheRead, cacheWrite, reasoning, totalTokens, cost}`. `reasoning` is a subset
//!   of `output` (Pi's own total excludes it; both sources leave it out of their reasoning bucket), so it is NOT added again: the
//!   event's reasoning is 0. `cost` is ignored. Model = `message.model` (else the last `model_change`). Tool-result / compaction /
//!   `usage` operation records (tokscale counts them with the log's own cost) are not read.
//! - Time: entry `timestamp` (RFC 3339); with a `durationMs` the message's own request-start `timestamp` (ms) wins (tokscale v4);
//!   else that ms timestamp; else file mtime.
//! - Dedupe: a fork copies earlier records into a new file, so keys carry no session id. `pi:response:<responseId>` when the reply is
//!   complete (no `stopReason`, or a finished one: stop, toolUse, length, ...), else the composite
//!   `pi:message:<entry id>:<timestamp>:<provider>:<model>:<in>:<out>:<cacheR>:<cacheW>` (ccusage and tokscale do the same); a record with
//!   neither id falls back to the same fields without the entry id.
//! - Session id = header `id`; project = last folder of `cwd`; title = header `title`, else the latest `title`/`title_change` record.

use super::common::jsonl_lines;
use super::*;

fn split_list(s: &str) -> Vec<PathBuf> {
    s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

fn roots_from(agent_dir: Option<&str>, home: &Path) -> Vec<PathBuf> {
    let mut v = match agent_dir.filter(|s| !s.trim().is_empty()) {
        Some(d) => split_list(d),
        None => vec![home.join(".pi").join("agent").join("sessions")],
    };
    v.push(home.join(".omp").join("agent").join("sessions"));
    v
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("PI_AGENT_DIR").ok().as_deref(), &home())
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        walk(r, &|n| n.ends_with(".jsonl"), &mut acc);
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "pi", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r, true)).collect()
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn count(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

/// A reply that ran to its end (or whose stop reason is not stated).
fn is_complete(stop: Option<&str>) -> bool {
    match stop {
        None => true,
        Some(s) => matches!(
            s.to_ascii_lowercase().as_str(),
            "stop" | "tooluse" | "tool_use" | "tool_calls" | "tool_call" | "toolcalls" | "length" | "end_turn" | "stop_sequence" | "max_tokens"
        ),
    }
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let mtime = fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let mut header: Option<Value> = None;
    let mut title: Option<String> = None;
    let mut last_model: Option<String> = None;
    let mut events: Vec<Event> = Vec::new();
    for l in jsonl_lines(file)? {
        let kind = text(&l, "type").unwrap_or("");
        if header.is_none() {
            match kind {
                "session" => {
                    title = text(&l, "title").map(str::to_string).or(title);
                    header = Some(l);
                }
                "title" => title = text(&l, "title").map(str::to_string),
                _ => return Ok(Parsed::default()), // not a Pi session file
            }
            continue;
        }
        match kind {
            "model_change" => {
                if let Some(m) = text(&l, "modelId") {
                    last_model = Some(m.to_string());
                }
            }
            "title_change" => {
                if let Some(t) = text(&l, "title") {
                    title = Some(t.to_string());
                }
            }
            "message" => {
                let Some(m) = l.get("message") else { continue };
                if m.get("role").and_then(Value::as_str) != Some("assistant") {
                    continue;
                }
                let Some(u) = m.get("usage").filter(|u| u.is_object()) else { continue };
                let (input, output, cr, cw) = (count(u, "input"), count(u, "output"), count(u, "cacheRead"), count(u, "cacheWrite"));
                if input + output + cr + cw == 0 {
                    continue;
                }
                let Some(model) = text(m, "model").map(str::to_string).or_else(|| last_model.clone()) else { continue };
                if text(m, "model").is_some() {
                    last_model = Some(model.clone());
                }
                let entry_ts = parse_ts(l.get("timestamp"));
                let start_ts = m.get("timestamp").and_then(Value::as_i64).filter(|t| *t > 0);
                let has_duration = m.get("durationMs").and_then(Value::as_i64).is_some_and(|d| d > 0);
                let ts = if has_duration { start_ts.or(Some(entry_ts)) } else { Some(entry_ts) }.filter(|t| *t > 0).or(start_ts).unwrap_or(mtime);
                let provider = text(m, "provider").unwrap_or("");
                let complete = is_complete(text(m, "stopReason"));
                let key = match (text(m, "responseId"), text(&l, "id")) {
                    (Some(r), _) if complete => format!("pi:response:{r}"),
                    (_, Some(id)) => format!("pi:message:{id}:{entry_ts}:{provider}:{model}:{input}:{output}:{cr}:{cw}"),
                    _ => format!("pi:message::{entry_ts}:{provider}:{model}:{input}:{output}:{cr}:{cw}"),
                };
                events.push(Event::new(ts, model, input, output, cr, cw, 0, 0, key));
            }
            _ => {}
        }
    }
    let Some(h) = header else { return Ok(Parsed::default()) };
    let project = text(&h, "cwd").and_then(basename);
    let session = events.iter().max_by_key(|e| e.0).map(|last| Session { tools: Default::default(),
        id: text(&h, "id").map(str::to_string),
        project: project.clone(),
        title,
        last_ts: last.0,
        model: last.1.clone(),
        context: last.2 + last.4,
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

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("pi")
    }
    fn stores() -> Vec<PathBuf> {
        vec![fixture().join("agent").join("sessions"), fixture().join("omp").join("sessions")]
    }
    fn by_name(name: &str) -> Parsed {
        parse(&files_in(&stores()).into_iter().find(|f| f.file.to_string_lossy().ends_with(name)).unwrap().file).unwrap()
    }
    /// One event per key across all files, as the engine's dedupe leaves them.
    fn counted() -> Vec<Event> {
        let mut seen = std::collections::HashSet::new();
        files_in(&stores()).iter().flat_map(|f| parse(&f.file).unwrap().events).filter(|e| seen.insert(e.8.clone())).collect()
    }

    #[test]
    fn pi_totals() {
        let ev = counted();
        assert_eq!(ev.len(), 5, "e1..e4 and o1; the fork's copies are not new");
        let sum = |f: fn(&Event) -> u64| ev.iter().map(f).sum::<u64>();
        assert_eq!((sum(|e| e.2), sum(|e| e.3), sum(|e| e.4), sum(|e| e.5)), (641, 165, 503, 24));
        assert_eq!((sum(|e| e.6), sum(|e| e.7)), (0, 0), "reasoning is inside output, not added");
    }

    #[test]
    fn pi_models_and_times() {
        let ev = counted();
        let by = |k: &str| ev.iter().find(|e| e.8.contains(k)).unwrap_or_else(|| panic!("no {k}"));
        assert_eq!((by("resp_1").0, by("resp_1").1.as_str()), (A1, "claude-sonnet-4-5"));
        assert_eq!((by(":e2:").0, by(":e2:").1.as_str()), (A1 + 300_000, "gpt-5"));
        assert_eq!((by("resp_4").0, by("resp_4").1.as_str()), (A1 + 3_600_000, "claude-sonnet-4-5"));
        assert_eq!((by(":o1:").0, by(":o1:").1.as_str()), (A1 + 7_200_000, "glm-5"));
        assert!(ev.iter().all(|e| e.8.starts_with("pi:")));
    }

    #[test]
    fn pi_projects_and_sessions() {
        let a = by_name("sess-a.jsonl");
        assert_eq!(a.meta.project.as_deref(), Some("proj-a"));
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.title.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("sess-a"), Some("Refactor"), "gpt-5", 3, A1 + 360_000, 30));
        let o = by_name("sess-o.jsonl");
        assert_eq!(o.meta.project.as_deref(), Some("proj-o"));
        assert_eq!(o.meta.session.unwrap().title.as_deref(), Some("Omp title"), "title record before the header");
        assert_eq!(files_in(&stores()).len(), 3);
    }

    #[test]
    fn pi_fork_counted_once() {
        let a = by_name("sess-a.jsonl");
        let b = by_name("sess-b.jsonl");
        assert_eq!(b.events.len(), 4);
        // every record the fork copied has the key of the original
        for (x, y) in a.events.iter().zip(&b.events) {
            assert_eq!(x.8, y.8);
        }
        // complete reply: keyed by responseId; aborted one (still has responseId) and one without id: composite keys
        assert!(a.events[0].8 == "pi:response:resp_1");
        assert!(a.events[1].8.starts_with("pi:message:e2:"));
        assert!(a.events[2].8.starts_with("pi:message:e3:"), "an aborted reply is keyed by content, not by its responseId");
    }

    #[test]
    fn pi_partial_last_line() {
        assert_eq!(by_name("sess-a.jsonl").events.len(), 3, "the cut-off e9 line is ignored");
    }

    #[test]
    fn pi_missing_dir_is_empty() {
        assert!(files_in(&[fixture().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let h = Path::new("/h");
        assert_eq!(roots_from(None, h), vec![h.join(".pi/agent/sessions"), h.join(".omp/agent/sessions")]);
        assert_eq!(roots_from(Some("/a, /b"), h), vec![PathBuf::from("/a"), PathBuf::from("/b"), h.join(".omp/agent/sessions")]);
        assert_eq!(roots_from(Some(""), h).len(), 2);
    }
}
