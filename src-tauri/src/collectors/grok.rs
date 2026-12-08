//! Grok CLI (Grok Build): <root>/sessions/<url-encoded workspace>/<session>/updates.jsonl, with summary.json and signals.json beside it.
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/grok.rs`, ccusage `rust/adapters/grok/src/{paths,parser}.rs`):
//! - Root: `$GROK_HOME` else `~/.grok`; every file named `updates.jsonl` below `<root>/sessions` is a session. Not read: tokscale's
//!   `logs/unified.jsonl` (per-inference rows; neither it nor ccusage's reader is needed for the totals below).
//! - Records are JSON-RPC updates. Time: `params._meta.agentTimestampMs` / `params.update._meta.agentTimestampMs` (ms), else the
//!   envelope `timestamp` (seconds, ccusage; tokscale accepts both), else summary.json `updated_at`, else file mtime.
//! - Per-turn usage (newer builds): `params.update.sessionUpdate == "turn_completed"` with `params.update.usage {inputTokens, outputTokens,
//!   cachedReadTokens, cacheCreationTokens, reasoningTokens, modelUsage{<model>: same fields}}`. Input includes cache reads AND writes
//!   (ccusage, newer than tokscale which keeps writes on top) and output includes reasoning, so input = input - cached - creation;
//!   output stays whole and reasoning is the informational subset (Tallyo prices output only). One event per model row (sorted by name), or one for the whole turn in the session model. The log's
//!   `costUsdTicks` is ignored. A turn can be sent again (retransmission): `params.update.promptId` (or `params._meta.promptId`)
//!   identifies it and the larger copy wins (tokscale; ccusage keys on `eventId`, which tokscale found is reused by old builds).
//! - Legacy cumulative counter: any record's `params._meta.totalTokens` (or `params.update._meta.totalTokens`, `params.update.totalTokens`,
//!   `params.totalTokens`, `usage.totalTokens`, `totalTokens`) is the session's running total. Turn-by-turn amounts come from
//!   `common::deltas` (a drop restarts from the new value, never negative), recorded as input (no split exists), summed per turn (a turn
//!   starts at each `user_message_chunk`), stamped with the last record that raised the counter. With turn_completed rows present, only
//!   counter activity newer than the latest of them is kept (a running turn); older counter activity is the same work.
//! - signals.json: without turn_completed rows, `max(totalTokens, totalTokensBeforeCompaction + contextTokensUsed)` (or
//!   `before + totalTokens` when `contextTokensUsed` is absent) is the true session total; what the counter missed becomes one input
//!   event (`grok:<session>:signals`) stamped at the last update, not at the file mtime (which moves on every rewrite).
//! - Model: `params.update._meta.modelId`, `params._meta.modelId`, `params.modelId`, `model_id`, `modelId`, `model` as seen; else
//!   summary.json `current_model_id` / `model_id`, signals `primaryModelId`; else `grok-unknown`.
//! - Session id = summary `info.id`, else the session folder name. Project = last folder of summary `info.cwd` / `git_root_dir`, else of
//!   the percent-decoded workspace folder name (ccusage).
//! - Dedupe keys: `grok:<session>:prompt:<promptId>:<model>`, `grok:<session>:usage:<ts>:<model>:<tokens>` (no prompt id),
//!   `grok:<session>:turn:<n>` for counter turns, `grok:<session>:signals`.

use super::common::{deltas, jsonl_lines};
use super::*;

fn roots_from(grok_home: Option<&str>, home: &Path) -> Vec<PathBuf> {
    match grok_home.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => vec![PathBuf::from(d)],
        None => vec![home.join(".grok")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("GROK_HOME").ok().as_deref(), &home())
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        walk(&r.join("sessions"), &|n| n == "updates.jsonl", &mut acc);
    }
    acc.sort();
    acc.dedup();
    acc.into_iter()
        .map(|f| {
            let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
            FileRef { app: "grok", sig: sig(&[f.clone(), dir.join("summary.json"), dir.join("signals.json")]), file: f, min_interval_ms: 0 }
        })
        .collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r.join("sessions"), true)).collect()
}

const UNKNOWN: &str = "grok-unknown";

fn path<'a>(v: &'a Value, p: &[&str]) -> Option<&'a Value> {
    p.iter().try_fold(v, |c, k| c.get(*k))
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn num(v: Option<&Value>) -> Option<u64> {
    v.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).map(|n| n.max(0) as u64)
}

fn count(v: &Value, keys: &[&str]) -> u64 {
    keys.iter().find_map(|k| num(v.get(*k))).unwrap_or(0)
}

/// Epoch seconds or milliseconds, or RFC 3339 text.
fn time_of(v: &Value) -> Option<i64> {
    let t = match v {
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp_millis()).or_else(|| s.trim().parse::<f64>().ok().map(scale))?,
        Value::Number(n) => scale(n.as_f64()?),
        _ => return None,
    };
    (t > 0).then_some(t)
}

fn scale(f: f64) -> i64 {
    if f < 1e11 {
        (f * 1000.0) as i64
    } else {
        f as i64
    }
}

fn record_time(l: &Value) -> Option<i64> {
    [&["params", "_meta", "agentTimestampMs"][..], &["params", "update", "_meta", "agentTimestampMs"], &["params", "timestamp"], &["timestamp"], &["ts"]].iter().find_map(|p| path(l, p).and_then(time_of))
}

fn record_model(l: &Value) -> Option<String> {
    [&["params", "update", "_meta", "modelId"][..], &["params", "_meta", "modelId"], &["params", "modelId"], &["model_id"], &["modelId"], &["model"]].iter().find_map(|p| text(path(l, p)))
}

fn record_total(l: &Value) -> Option<u64> {
    [
        &["params", "_meta", "totalTokens"][..],
        &["params", "update", "_meta", "totalTokens"],
        &["params", "update", "totalTokens"],
        &["params", "totalTokens"],
        &["usage", "totalTokens"],
        &["totalTokens"],
    ]
    .iter()
    .find_map(|p| num(path(l, p)))
}

fn prompt_id(l: &Value) -> Option<String> {
    [&["params", "update", "promptId"][..], &["params", "update", "prompt_id"], &["params", "_meta", "promptId"], &["params", "_meta", "prompt_id"]].iter().find_map(|p| text(path(l, p)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16)) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

/// One model row of a turn_completed usage block, split into Tallyo's buckets: (input, output, cache read, cache write, reasoning).
type Buckets = (u64, u64, u64, u64, u64);

fn split(u: &Value) -> Buckets {
    let input = count(u, &["inputTokens", "input_tokens", "promptTokens"]);
    let output = count(u, &["outputTokens", "output_tokens", "completionTokens"]);
    let cached = count(u, &["cachedReadTokens", "cacheReadTokens", "cache_read_input_tokens"]).min(input);
    let created = count(u, &["cacheCreationTokens", "cachedWriteTokens", "cacheWriteTokens", "cache_creation_input_tokens"]).min(input - cached);
    let reasoning = count(u, &["reasoningTokens", "thoughtTokens", "thinkingTokens"]).min(output);
    (input - cached - created, output, cached, created, reasoning)
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let dir = file.parent().ok_or("no folder")?;
    let summary = read_json(&dir.join("summary.json"));
    let signals = read_json(&dir.join("signals.json"));
    let folder = dir.file_name().and_then(|n| n.to_str()).filter(|s| !s.is_empty()).unwrap_or("unknown").to_string();
    let sid = summary.as_ref().and_then(|s| text(s.pointer("/info/id"))).unwrap_or(folder);
    let project = summary
        .as_ref()
        .and_then(|s| text(s.pointer("/info/cwd")).or_else(|| text(s.get("git_root_dir"))))
        .or_else(|| dir.parent().and_then(Path::file_name).and_then(|n| n.to_str()).map(percent_decode))
        .and_then(|p| basename(&p));
    let default_model = summary
        .as_ref()
        .and_then(|s| text(s.get("current_model_id")).or_else(|| text(s.get("model_id"))))
        .or_else(|| signals.as_ref().and_then(|s| text(s.get("primaryModelId")).or_else(|| text(s.get("modelsUsed").and_then(|m| m.get(0))))));
    let base_ts = summary.as_ref().and_then(|s| s.get("updated_at").or_else(|| s.get("created_at")).and_then(time_of)).unwrap_or_else(|| mtime(file));

    let mut model = default_model.clone();
    let mut chunks = 0usize;
    let mut usage: Vec<(Option<String>, Vec<Event>)> = Vec::new();
    // (time, running total, turn, model at that time)
    let mut series: Vec<(i64, u64, usize, String)> = Vec::new();
    for l in jsonl_lines(file)? {
        if let Some(m) = record_model(&l) {
            model = Some(m);
        }
        let ts = record_time(&l).unwrap_or(base_ts);
        let update = path(&l, &["params", "update"]);
        let kind = update.and_then(|u| u.get("sessionUpdate")).and_then(Value::as_str);
        if kind == Some("user_message_chunk") {
            chunks += 1;
        }
        let current = model.clone().unwrap_or_else(|| UNKNOWN.to_string());
        if kind == Some("turn_completed") {
            if let Some(u) = update.and_then(|u| u.get("usage")).filter(|u| u.is_object()) {
                let rows: Vec<(String, Buckets)> = match u.get("modelUsage").and_then(Value::as_object).filter(|m| !m.is_empty()) {
                    Some(m) => {
                        let mut r: Vec<_> = m.iter().map(|(k, v)| (k.trim().to_string(), split(v))).collect();
                        r.sort_by(|a, b| a.0.cmp(&b.0));
                        r
                    }
                    None => vec![(current.clone(), split(u))],
                };
                let pid = prompt_id(&l);
                let mut group = Vec::new();
                for (m, t) in rows {
                    if t == (0, 0, 0, 0, 0) {
                        continue;
                    }
                    let key = match &pid {
                        Some(p) => format!("grok:{sid}:prompt:{p}:{m}"),
                        None => format!("grok:{sid}:usage:{ts}:{m}:{}:{}:{}:{}:{}", t.0, t.1, t.2, t.3, t.4),
                    };
                    group.push(Event::new(ts, m, t.0, t.1, t.2, t.3, 0, t.4, key));
                }
                if group.is_empty() {
                    continue;
                }
                // a retransmitted turn replaces its earlier copy as a whole when it is at least as large
                let total = |g: &[Event]| g.iter().map(|e| e.2 + e.3 + e.4 + e.5 + e.7).sum::<u64>();
                match pid.as_ref().and_then(|p| usage.iter_mut().find(|(q, _)| q.as_ref() == Some(p))) {
                    Some((_, old)) => {
                        if total(&group) >= total(old) {
                            *old = group;
                        }
                    }
                    None => usage.push((pid, group)),
                }
            }
        }
        if let Some(t) = record_total(&l) {
            series.push((ts, t, chunks.saturating_sub(1), current));
        }
    }

    // legacy counter: deltas per record, summed per turn
    let steps = deltas(&series.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>());
    let mut turns: Vec<(usize, i64, u64, String)> = Vec::new(); // (turn, ts, tokens, model)
    for (s, (_, d)) in series.iter().zip(steps) {
        if d == 0 {
            continue;
        }
        match turns.last_mut() {
            Some(t) if t.0 == s.2 => {
                t.1 = s.0;
                t.2 += d;
                t.3 = s.3.clone();
            }
            _ => turns.push((s.2, s.0, d, s.3.clone())),
        }
    }
    let mut events: Vec<Event> = usage.into_iter().flat_map(|(_, g)| g).collect();
    let latest_usage = events.iter().map(|e| e.0).max();
    let mut counter_total = 0u64;
    for (turn, ts, tokens, m) in turns {
        counter_total += tokens;
        if latest_usage.is_some_and(|u| ts <= u) {
            continue;
        }
        events.push(Event::new(ts, m, tokens, 0, 0, 0, 0, 0, format!("grok:{sid}:turn:{turn}")));
    }
    if latest_usage.is_none() {
        if let Some(s) = &signals {
            let n = |k: &str| num(s.get(k)).unwrap_or(0);
            let total = match s.get("contextTokensUsed") {
                None => n("totalTokensBeforeCompaction") + n("totalTokens"),
                Some(c) => n("totalTokens").max(n("totalTokensBeforeCompaction") + num(Some(c)).unwrap_or(0)),
            };
            let extra = total.saturating_sub(counter_total);
            if extra > 0 {
                let ts = events.iter().map(|e| e.0).max().unwrap_or(base_ts);
                let m = default_model.clone().or(model.clone()).unwrap_or_else(|| UNKNOWN.to_string());
                events.push(Event::new(ts, m, extra, 0, 0, 0, 0, 0, format!("grok:{sid}:signals")));
            }
        }
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(sid), project: project.clone(), title: None, last_ts: l.0, model: l.1.clone(), context: 0, context_window: None, calls: events.len() });
    let project = if events.is_empty() { None } else { project };
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_796_029_200_000; // 2026-11-30T09:00:00Z
    const T2: i64 = T + 3_600_000;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("grok")
    }
    fn parsed(sess: &str) -> Parsed {
        let f = files_in(&[root()]).into_iter().find(|f| f.file.to_string_lossy().contains(&format!("{sess}{}updates.jsonl", std::path::MAIN_SEPARATOR))).unwrap_or_else(|| panic!("{sess} not listed"));
        parse(&f.file).unwrap()
    }
    fn sum(p: &Parsed, f: fn(&Event) -> u64) -> u64 {
        p.events.iter().map(f).sum()
    }
    fn totals(p: &Parsed) -> [u64; 6] {
        [sum(p, |e| e.2), sum(p, |e| e.3), sum(p, |e| e.4), sum(p, |e| e.5), sum(p, |e| e.6), sum(p, |e| e.7)]
    }

    #[test]
    fn grok_totals() {
        // cumulative totals become per-turn deltas, recorded as input; signals.json adds what compaction hid (720 - 520)
        assert_eq!(totals(&parsed("sess-a")), [720, 0, 0, 0, 0, 0]);
        // turn_completed rows: cache is carved out of input; output keeps its reasoning
        assert_eq!(totals(&parsed("sess-b")), [350, 210, 600, 100, 0, 50]);
        assert!(parsed("sess-c").events.is_empty());
    }

    #[test]
    fn grok_models_and_times() {
        let a = parsed("sess-a");
        assert_eq!(a.events.iter().map(|e| e.0).collect::<Vec<_>>(), [T + 20_000, T + 90_000, T + 90_000]);
        assert!(a.events.iter().all(|e| e.1 == "grok-4" && e.8.starts_with("grok:")));
        let b = parsed("sess-b");
        let rows: Vec<(i64, &str)> = b.events.iter().map(|e| (e.0, e.1.as_str())).collect();
        assert_eq!(rows, [(T2 + 9_000, "grok-4"), (T2 + 9_000, "grok-code-fast-1"), (T2 + 70_000, "grok-4")]);
    }

    #[test]
    fn grok_projects_and_sessions() {
        let a = parsed("sess-a");
        assert_eq!(a.meta.project.as_deref(), Some("demo"), "from the url-encoded workspace folder");
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts), (Some("sess-a"), "grok-4", 3, T + 90_000));
        let b = parsed("sess-b");
        assert_eq!(b.meta.project.as_deref(), Some("demo-app"), "summary.json cwd wins");
        assert_eq!(b.meta.session.unwrap().id.as_deref(), Some("sess-b"));
        assert_eq!(parsed("sess-c").meta.project, None, "nothing counted, nothing shown");
    }

    #[test]
    fn grok_retransmitted_turn_counted_once() {
        let b = parsed("sess-b");
        assert_eq!(b.events.len(), 3, "p1 was sent twice (the second one is complete) and the stale cumulative counter is ignored");
        let keys: std::collections::HashSet<&String> = b.events.iter().map(|e| &e.8).collect();
        assert_eq!(keys.len(), 3);
        assert!(b.events.iter().any(|e| e.8 == "grok:sess-b:prompt:p1:grok-4"));
    }

    #[test]
    fn grok_counter_reset_never_negative() {
        let a = parsed("sess-a");
        // turn 2 saw 400 -> 50 -> 120: the reset restarts from 50, so 150 + 50 + 70
        assert_eq!(a.events[1].2, 270);
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("sessions").join("w").join("s");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("updates.jsonl"), "{\"timestamp\":1796029200,\"totalTokens\":500}\n{\"timestamp\":1796029210,\"totalTokens\":100}\n{\"timestamp\":1796029220,\"totalTokens\":30}\n").unwrap();
        let p = parse(&d.join("updates.jsonl")).unwrap();
        assert_eq!(sum(&p, |e| e.2), 500 + 100 + 30);
    }

    #[test]
    fn grok_partial_last_line() {
        assert_eq!(parsed("sess-a").events.len(), 3, "the cut-off line is ignored");
    }

    #[test]
    fn grok_missing_dir_is_empty() {
        assert!(files_in(&[root().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let l = files_in(&[root()]);
        assert_eq!(l.len(), 3);
        assert!(l.iter().all(|f| f.file.ends_with("updates.jsonl")));
    }

    #[test]
    fn grok_env_roots() {
        let h = Path::new("/h");
        assert_eq!(roots_from(None, h), vec![h.join(".grok")]);
        assert_eq!(roots_from(Some(" "), h), vec![h.join(".grok")]);
        assert_eq!(roots_from(Some("/g"), h), vec![PathBuf::from("/g")]);
    }
}
