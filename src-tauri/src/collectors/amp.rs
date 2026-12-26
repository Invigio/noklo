//! Amp: <root>/threads/*.json, one JSON document per thread.
//!
//! Field map (source: ccusage `rust/adapters/amp/src/{paths,loader,parser}.rs`; tokscale's `amp.rs` reads a copy that tokscale
//! synchronises itself, not Amp's own files, so it is not used here):
//! - Root: `$AMP_DATA_DIR` (one or a comma-separated list) else `$XDG_DATA_HOME/amp` or `~/.local/share/amp` (ccusage uses that path
//!   on every OS). Every `*.json` below `<root>/threads` is a thread; a thread being written is not valid JSON yet: that is an Err, so
//!   the engine keeps the earlier result and tries again.
//! - Thread: `{id, messages[], usageLedger{events[]}}`.
//!   - With a ledger (`usageLedger.events`): each event `{id, timestamp (RFC 3339), model, toMessageId, tokens{input, output, total}}`
//!     is one call. Cache tokens are not in the event: they come from the assistant message whose numeric `messageId == toMessageId`
//!     (`usage.cacheCreationInputTokens` / `usage.cacheReadInputTokens`). `credits` is ignored.
//!   - Without a ledger (newer Amp): every `role == "assistant"` message with `usage {inputTokens, outputTokens,
//!     cacheCreationInputTokens, cacheReadInputTokens, totalTokens, model, timestamp}` is one call; the usage's own model and
//!     timestamp win over the message's. A call with no model or no valid timestamp is skipped (ccusage reports it and skips it).
//! - `total` is only a cross-check (ccusage books a difference as unclassified tokens; Tallyo has no such bucket, so it is dropped).
//!   There is no reasoning field. Input is uncached input (ccusage adds cache on top).
//! - Session id = thread `id` (else the file stem); the thread file names no project (ccusage reports none), so project is empty.
//! - Dedupe: `amp:<thread>:<event id>` for ledger events, `amp:<thread>:msg:<messageId>` for messages (`...:ledger:<n>` / `...:msg:#<n>`
//!   by position when an id is missing). The same thread copied to another file therefore counts once; so does an event repeated in a file.

use super::common::env_dir;
use super::*;
use std::collections::{HashMap, HashSet};

fn roots_from(amp_data_dir: Option<&str>, data_home: &Path) -> Vec<PathBuf> {
    match amp_data_dir.filter(|s| !s.trim().is_empty()).map(|d| d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect::<Vec<_>>()).filter(|v| !v.is_empty()) {
        Some(v) => v,
        None => vec![data_home.join("amp")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("AMP_DATA_DIR").ok().as_deref(), &env_dir("XDG_DATA_HOME", home().join(".local").join("share")))
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        walk(&r.join("threads"), &|n| n.ends_with(".json"), &mut acc);
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "amp", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r.join("threads"), true)).collect()
}

fn count(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

fn text(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn time(v: &Value, k: &str) -> Option<i64> {
    Some(parse_ts(v.get(k)).max(0)).filter(|t| *t > 0)
}

/// `messageId` as text (numbers and strings both occur).
fn message_id(m: &Value) -> Option<String> {
    match m.get("messageId")? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let thread: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let sid = text(&thread, "id").or_else(|| file.file_stem().and_then(|s| s.to_str()).map(str::to_string)).unwrap_or_else(|| "unknown".into());
    let messages: &[Value] = thread.get("messages").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let assistant = |m: &&Value| m.get("role").and_then(Value::as_str) == Some("assistant");
    // (cache write, cache read) by numeric message id
    let cache: HashMap<i64, (u64, u64)> = messages
        .iter()
        .filter(assistant)
        .filter_map(|m| {
            let id = m.get("messageId")?.as_i64()?;
            let u = m.get("usage").filter(|u| u.is_object());
            Some((id, (u.map_or(0, |u| count(u, "cacheCreationInputTokens")), u.map_or(0, |u| count(u, "cacheReadInputTokens")))))
        })
        .collect();

    let mut events: Vec<Event> = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |ev: Event| {
        if seen.insert(ev.8.clone()) {
            events.push(ev);
        }
    };
    match thread.pointer("/usageLedger/events").and_then(Value::as_array) {
        Some(ledger) => {
            for (n, e) in ledger.iter().enumerate() {
                let Some(t) = e.get("tokens").filter(|t| t.is_object()) else { continue };
                let (cw, cr) = e.get("toMessageId").and_then(Value::as_i64).and_then(|id| cache.get(&id).copied()).unwrap_or((0, 0));
                let (i, o) = (count(t, "input"), count(t, "output"));
                if i + o + cw + cr == 0 {
                    continue;
                }
                let (Some(model), Some(ts)) = (text(e, "model"), time(e, "timestamp")) else { continue };
                let key = match text(e, "id") {
                    Some(id) => format!("amp:{sid}:{id}"),
                    None => format!("amp:{sid}:ledger:{n}"),
                };
                push(Event::new(ts, model, i, o, cr, cw, 0, 0, key));
            }
        }
        None => {
            for (n, m) in messages.iter().enumerate() {
                if m.get("role").and_then(Value::as_str) != Some("assistant") {
                    continue;
                }
                let Some(u) = m.get("usage").filter(|u| u.is_object()) else { continue };
                let (i, o, cw, cr) = (count(u, "inputTokens"), count(u, "outputTokens"), count(u, "cacheCreationInputTokens"), count(u, "cacheReadInputTokens"));
                if i + o + cw + cr == 0 {
                    continue;
                }
                let (Some(model), Some(ts)) = (text(u, "model").or_else(|| text(m, "model")), time(u, "timestamp").or_else(|| time(m, "timestamp"))) else { continue };
                let key = match message_id(m) {
                    Some(id) => format!("amp:{sid}:msg:{id}"),
                    None => format!("amp:{sid}:msg:#{n}"),
                };
                push(Event::new(ts, model, i, o, cr, cw, 0, 0, key));
            }
        }
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(sid), project: None, title: None, last_ts: l.0, model: l.1.clone(), context: l.2 + l.4, context_window: None, calls: events.len(), usage: Default::default(), branch: None });
    Ok(Parsed { events, meta: Meta { project: None, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("amp")
    }
    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn file(name: &str) -> PathBuf {
        files_in(&[root()]).into_iter().find(|f| f.file.ends_with(name)).unwrap_or_else(|| panic!("{name} not listed")).file
    }
    fn parsed(name: &str) -> Parsed {
        parse(&file(name)).unwrap()
    }
    fn sum(p: &Parsed, f: fn(&Event) -> u64) -> u64 {
        p.events.iter().map(f).sum()
    }

    #[test]
    fn amp_totals() {
        // ledger: tokens from the event, cache from the assistant message it points at; the repeated e2 and the empty e3 add nothing
        let l = parsed("T-ledger.json");
        assert_eq!(l.events.len(), 2);
        assert_eq!((sum(&l, |e| e.2), sum(&l, |e| e.3), sum(&l, |e| e.4), sum(&l, |e| e.5), sum(&l, |e| e.6), sum(&l, |e| e.7)), (300, 130, 510, 30, 0, 0));
        // no ledger: usage on the assistant messages
        let m = parsed("T-messages.json");
        assert_eq!((sum(&m, |e| e.2), sum(&m, |e| e.3), sum(&m, |e| e.4), sum(&m, |e| e.5)), (11, 22, 100, 5));
        assert!(parsed("T-empty.json").events.is_empty());
    }

    #[test]
    fn amp_models_and_times() {
        let l = parsed("T-ledger.json");
        assert_eq!(l.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(ms("2026-11-30T09:00:00Z"), "claude-sonnet-4-5"), (ms("2026-11-30T09:05:00Z"), "gpt-5")]);
        let m = parsed("T-messages.json");
        assert_eq!(
            m.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(),
            [(ms("2026-11-30T10:00:00Z"), "claude-opus-4-5"), (ms("2026-11-30T10:01:00Z"), "claude-haiku-4-5")],
            "the usage's own model and time win over the message's; a call with no model is skipped"
        );
        assert!(l.events.iter().chain(&m.events).all(|e| e.8.starts_with("amp:")));
    }

    #[test]
    fn amp_projects_and_sessions() {
        let l = parsed("T-ledger.json");
        assert_eq!(l.meta.project, None);
        let s = l.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("T-ledger"), "gpt-5", 2, ms("2026-11-30T09:05:00Z"), 210));
        assert_eq!(parsed("T-messages.json").meta.session.unwrap().id.as_deref(), Some("T-messages"));
    }

    #[test]
    fn amp_copied_thread_counted_once() {
        let (a, b) = (parsed("T-ledger.json"), parsed("T-ledger-copy.json"));
        assert_eq!(a.events, b.events, "same thread id and event ids give the same keys, so the engine counts them once");
        assert_eq!(a.events[0].8, "amp:T-ledger:e1");
    }

    #[test]
    fn amp_half_written_thread_is_an_error_not_data() {
        assert!(parse(&file("T-truncated.json")).is_err(), "the engine keeps the previous result and retries");
    }

    #[test]
    fn amp_missing_dir_is_empty() {
        assert!(files_in(&[root().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        assert_eq!(files_in(&[root()]).len(), 5);
    }

    #[test]
    fn amp_env_roots() {
        let d = Path::new("/d");
        assert_eq!(roots_from(None, d), vec![d.join("amp")]);
        assert_eq!(roots_from(Some(" , "), d), vec![d.join("amp")]);
        assert_eq!(roots_from(Some("/a, /b"), d), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}
