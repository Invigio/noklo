//! GitHub Copilot CLI: <root>/session-state/<session>/events.jsonl and OpenTelemetry file exports (<root>/otel/**/*.jsonl, or the
//! file named by `COPILOT_OTEL_FILE_EXPORTER_PATH`).
//!
//! Field map. Sources: ccusage `rust/adapters/copilot/src/{paths,parser/session_state,parser/otel,loader}.rs` (reads both kinds of
//! file; newest) and tokscale `crates/tokscale-core/src/sessions/copilot.rs` (OTEL files only). They disagree on which files hold
//! usage; both are read here. Where they differ on the numbers, ccusage (newer) wins and the note says so.
//! - Root: `$COPILOT_HOME` else `~/.copilot`. Listed: `session-state/<dir>/events.jsonl` for every folder that has the file (a
//!   folder holding only lock/hold files has no usage and is skipped without error), every `*.jsonl` below `otel/`, and the file named by
//!   the exporter variable when it exists. Not read: `session-store.db` (a session index, no token counts in either source).
//! - session-state `events.jsonl` (one JSON object per line `{type, id, timestamp (RFC 3339), data}`; session = the folder name):
//!   - `session.usage_record`: one call. `data.usage {model, inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens,
//!     reasoningTokens, apiCallId, accounting{sourceSessionId, sequence}}`. `inputTokens` includes the cache reads and writes (ccusage,
//!     #1858), so input = input - read - write; `reasoningTokens` is part of `outputTokens` (ccusage never adds it): output stays whole and reasoning is
//!     the informational subset (Tallyo prices and totals output, not the reasoning field). `copilotUsage` credits are ignored.
//!   - `session.shutdown`: per-model totals for the stretch since the session started or resumed, `data.modelMetrics.<model>.usage
//!     {same fields}` and `.requests.count`. Used only when the file has no usage records at all and the shutdown carries no
//!     `usageAccountingWatermarks` above zero (those totals repeat records, in this or another file: ccusage, #2108). `session.usage_checkpoint`
//!     carries credits only. Calls also present as OTEL spans share their dedupe key (see Dedupe keys).
//! - OTEL records, one JSON object per line, with a flat `attributes` object: usage = `gen_ai.usage.input_tokens` (includes cache),
//!   `.output_tokens`, `.cache_read.input_tokens`, `.cache_write.input_tokens` or `.cache_creation.input_tokens`, `.reasoning.output_tokens`
//!   or `.reasoning_tokens`. Same arithmetic as above (tokscale carves out only the cache read; ccusage, newer, both). Four kinds of record
//!   carry usage; one call can be reported by several, so the best kind per trace id and per `gen_ai.response.id` is kept (as both sources do):
//!   chat span (`type:"span"`, `gen_ai.operation.name == "chat"` or name `chat ...`) > inference log (`event.name ==
//!   gen_ai.client.inference.operation.details` or body `GenAI inference:`) > agent-turn log (`copilot_chat.agent.turn`) > agent summary span
//!   (`invoke_agent`). Copilot CLI can re-export a chat span under new ids: a chat span with the same response id, model, counts (and a
//!   compatible `github.copilot.service_request_id`) as an earlier one is dropped.
//! - Time: `endTime`, `startTime`, `hrTime`, `_hrTime`, `time` as `[seconds, nanos]`; else `timestamp`, `observedTimestamp` (seconds, ms, us or
//!   ns), else `timeUnixNano`. Model: `gen_ai.response.model`, `gen_ai.request.model`, else any record of the same trace; names lose a
//!   trailing `-1m` / `-1m-internal`. Session: the best of `gen_ai.conversation.id` / `copilot_chat.session_id` / `session.id` (prio 3),
//!   `github.copilot.interaction_id` (2), `gen_ai.response.id` (1), of the record or its trace, else the trace id. Project: last folder
//!   of `cwd` / `process.cwd` / `process.working_directory` / `working_directory` in `resource.attributes` or the attributes (tokscale).
//! - Dedupe keys: `copilot:call:srq:<service request id>` when the record/span has one (counts may differ between the two files), else `copilot:call:<response id>:<reported counts>` for a usage record with `apiCallId` and an OTEL chat span with `gen_ai.response.id`
//!   (the same id, so a call seen in both kinds of file counts once); `copilot:rec:<sourceSession>:<sequence>` for other accounted records (so a session copied or resumed into another folder
//!   counts once), else `copilot:rec:<session>:event:<id>` / `:line:<n>`; `copilot:shutdown:<session>:<event id>:<model>` (or the
//!   timestamp + counts); OTEL: `copilot:span:<trace>:<span>`, `copilot:log:<trace>:<span>`, `copilot:turn:<trace>:<turn>`, or session +
//!   time + record position when ids are missing.

use super::common::jsonl_lines;
use super::*;
use serde_json::Map;
use std::collections::{BTreeMap, HashMap, HashSet};

fn root_from(copilot_home: Option<&str>, home: &Path) -> PathBuf {
    match copilot_home.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => home.join(".copilot"),
    }
}

fn exporter() -> Option<String> {
    std::env::var("COPILOT_OTEL_FILE_EXPORTER_PATH").ok()
}

fn files_in(root: &Path, exporter_path: Option<&str>) -> Vec<FileRef> {
    let mut acc = Vec::new();
    walk(&root.join("otel"), &|n| n.ends_with(".jsonl"), &mut acc);
    if let Ok(rd) = fs::read_dir(root.join("session-state")) {
        for e in rd.flatten() {
            let f = e.path().join("events.jsonl");
            if f.is_file() {
                acc.push(f);
            }
        }
    }
    if let Some(p) = exporter_path.map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from) {
        if p.is_file() {
            acc.push(p);
        }
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "copilot", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

fn base() -> PathBuf {
    root_from(std::env::var("COPILOT_HOME").ok().as_deref(), &home())
}

pub fn files() -> Vec<FileRef> {
    files_in(&base(), exporter().as_deref())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    let root = base();
    let mut v = vec![(root.join("session-state"), true), (root.join("otel"), true)];
    if let Some(parent) = exporter().map(PathBuf::from).and_then(|p| p.parent().map(Path::to_path_buf)).filter(|p| !p.as_os_str().is_empty()) {
        v.push((parent, false));
    }
    v
}

fn num(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// "claude-sonnet-4.5-1m" -> "claude-sonnet-4.5".
fn model_name(m: &str) -> String {
    let m = m.trim();
    m.strip_suffix("-1m-internal").or_else(|| m.strip_suffix("-1m")).unwrap_or(m).to_string()
}

/// Input without the cache it includes; output stays whole (Tallyo prices `output`, reasoning is an informational subset of it):
/// (input, output, cache read, cache write, reasoning).
fn split(input: u64, output: u64, read: u64, write: u64, reasoning: u64) -> (u64, u64, u64, u64, u64) {
    (input.saturating_sub(read.saturating_add(write)), output, read, write, reasoning.min(output))
}

type Tokens = (u64, u64, u64, u64, u64);

/// Token fields of a session-state usage object.
fn state_tokens(u: &Value) -> Tokens {
    split(num(u.get("inputTokens")), num(u.get("outputTokens")), num(u.get("cacheReadTokens")), num(u.get("cacheWriteTokens")), num(u.get("reasoningTokens")))
}

fn event(ts: i64, model: String, t: Tokens, key: String) -> Event {
    Event::new(ts, model, t.0, t.1, t.2, t.3, 0, t.4, key)
}

/// A call that carries a service request id (`serviceRequestId` / `github.copilot.service_request_id`, ccusage's first matching rule) is keyed
/// on it alone: the two sources can report slightly different counts for it.
fn srq_key(id: &str) -> String {
    format!("copilot:call:srq:{id}")
}

/// One model call, whichever file reports it: `apiCallId` of a session-state usage record is `gen_ai.response.id` of the OTEL chat span
/// (ccusage #2108), so both sources give the same key and the engine counts the call once. The reported counts keep apart calls that
/// share a response id (VS Code reuses it across a turn).
fn call_key(response_id: &str, raw: (u64, u64, u64, u64)) -> String {
    format!("copilot:call:{response_id}:{}:{}:{}:{}", raw.0, raw.1, raw.2, raw.3)
}

fn is_state_file(file: &Path) -> bool {
    file.file_name().is_some_and(|n| n == "events.jsonl") && file.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|n| n == "session-state")
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let lines = jsonl_lines(file)?;
    if is_state_file(file) {
        let sid = file.parent().and_then(Path::file_name).and_then(|n| n.to_str()).unwrap_or("unknown").to_string();
        Ok(parse_state(&lines, &sid))
    } else {
        Ok(parse_otel(&lines, file))
    }
}

fn parse_state(lines: &[Value], sid: &str) -> Parsed {
    let usage_records = lines.iter().any(|l| l.get("type").and_then(Value::as_str) == Some("session.usage_record") && l.pointer("/data/usage").is_some_and(Value::is_object));
    let mut events: Vec<Event> = Vec::new();
    let mut seen = HashSet::new();
    let mut counted = 0usize;
    for l in lines {
        let ts = parse_ts(l.get("timestamp"));
        let id = text(l.get("id"));
        match l.get("type").and_then(Value::as_str) {
            Some("session.usage_record") => {
                let Some(u) = l.pointer("/data/usage").filter(|u| u.is_object()) else { continue };
                let n = counted;
                counted += 1;
                let Some(model) = text(u.get("model")).map(|m| model_name(&m)) else { continue };
                let t = state_tokens(u);
                if ts <= 0 || t == (0, 0, 0, 0, 0) {
                    continue;
                }
                let acc = u.get("accounting").and_then(|a| Some((text(a.get("sourceSessionId"))?, num(a.get("sequence"))))).filter(|(_, s)| *s > 0);
                let raw = (num(u.get("inputTokens")), num(u.get("outputTokens")), num(u.get("cacheReadTokens")), num(u.get("cacheWriteTokens")));
                let key = match (text(u.get("serviceRequestId")), text(u.get("apiCallId")), acc, &id) {
                    (Some(srq), _, _, _) => srq_key(&srq),
                    (None, Some(api), _, _) => call_key(&api, raw),
                    (None, None, Some((src, seq)), _) => format!("copilot:rec:{src}:{seq}"),
                    (None, None, None, Some(id)) => format!("copilot:rec:{sid}:event:{id}"),
                    (None, None, None, None) => format!("copilot:rec:{sid}:line:{n}"),
                };
                if seen.insert(key.clone()) {
                    events.push(event(ts, model, t, key));
                }
            }
            Some("session.shutdown") if !usage_records => {
                let covered = l.pointer("/data/usageAccountingWatermarks").and_then(Value::as_object).is_some_and(|w| w.values().any(|v| num(Some(v)) > 0));
                if covered || ts <= 0 {
                    continue;
                }
                let Some(metrics) = l.pointer("/data/modelMetrics").and_then(Value::as_object) else { continue };
                // serde_json keeps keys sorted, so the models come in a fixed order
                for (raw, m) in metrics {
                    let Some(u) = m.get("usage").filter(|u| u.is_object()) else { continue };
                    let t = state_tokens(u);
                    if t == (0, 0, 0, 0, 0) {
                        continue;
                    }
                    let model = model_name(raw);
                    let key = match &id {
                        Some(id) => format!("copilot:shutdown:{sid}:{id}:{model}"),
                        None => format!("copilot:shutdown:{sid}:{ts}:{model}:{}:{}:{}:{}:{}", t.0, t.1, t.2, t.3, t.4),
                    };
                    if seen.insert(key.clone()) {
                        events.push(event(ts, model, t, key));
                    }
                }
            }
            _ => {}
        }
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(sid.to_string()), project: None, title: None, last_ts: l.0, model: l.1.clone(), context: l.2 + l.4, context_window: None, calls: events.len(), usage: Default::default(), branch: None });
    Parsed { events, meta: Meta { project: None, session, codex_limits: None, sessions: Vec::new() } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Src {
    Chat,
    Log,
    Turn,
    Summary,
}

impl Src {
    fn rank(self) -> u8 {
        self as u8
    }
}

struct Cand {
    src: Src,
    trace: Option<String>,
    span: Option<String>,
    response: Option<String>,
    service: Option<String>,
    model: String,
    session: String,
    ts: i64,
    raw: Tokens, // as reported: input incl. cache, output incl. reasoning
    turn: Option<u64>,
    index: usize,
    project: Option<String>,
}

const USAGE_ATTRS: [&str; 7] = [
    "gen_ai.usage.input_tokens",
    "gen_ai.usage.output_tokens",
    "gen_ai.usage.cache_read.input_tokens",
    "gen_ai.usage.cache_write.input_tokens",
    "gen_ai.usage.cache_creation.input_tokens",
    "gen_ai.usage.reasoning.output_tokens",
    "gen_ai.usage.reasoning_tokens",
];
const SESSION_ATTRS: [(&str, u8); 6] = [("gen_ai.conversation.id", 3), ("copilot_chat.session_id", 3), ("copilot_chat.chat_session_id", 3), ("session.id", 3), ("github.copilot.interaction_id", 2), ("gen_ai.response.id", 1)];
const CWD_ATTRS: [&str; 4] = ["cwd", "process.cwd", "process.working_directory", "working_directory"];

fn attr(a: &Map<String, Value>, k: &str) -> Option<String> {
    text(a.get(k))
}

fn attr_first(a: &Map<String, Value>, keys: &[&str]) -> u64 {
    keys.iter().map(|k| num(a.get(*k))).find(|n| *n > 0).unwrap_or(0)
}

fn model_attr(a: &Map<String, Value>) -> Option<String> {
    attr(a, "gen_ai.response.model").or_else(|| attr(a, "gen_ai.request.model"))
}

fn session_attr(a: &Map<String, Value>) -> Option<(String, u8)> {
    SESSION_ATTRS.iter().filter_map(|(k, p)| attr(a, k).map(|v| (v, *p))).max_by_key(|(_, p)| *p)
}

fn id_of(rec: &Value, key: &str, nested: &str) -> Option<String> {
    text(rec.get(key)).or_else(|| text(rec.pointer(&format!("/spanContext/{nested}"))))
}

fn is_span(rec: &Value) -> bool {
    if let Some(t) = rec.get("type").and_then(Value::as_str) {
        return t == "span";
    }
    text(rec.get("name")).is_some() && ["spanId", "traceId", "startTime", "endTime", "duration", "kind"].iter().any(|k| rec.get(*k).is_some())
}

fn body_of(rec: &Value) -> Option<String> {
    text(rec.get("body")).or_else(|| text(rec.get("_body")))
}

fn source_of(rec: &Value, a: &Map<String, Value>) -> Option<Src> {
    let name = text(rec.get("name")).unwrap_or_default();
    let op = attr(a, "gen_ai.operation.name").unwrap_or_default();
    let event_name = attr(a, "event.name").unwrap_or_default();
    let body = body_of(rec).unwrap_or_default();
    if is_span(rec) {
        if op == "chat" || name.starts_with("chat ") {
            Some(Src::Chat)
        } else if op == "invoke_agent" || name.starts_with("invoke_agent ") {
            Some(Src::Summary)
        } else {
            None
        }
    } else if event_name == "gen_ai.client.inference.operation.details" || body.starts_with("GenAI inference:") {
        Some(Src::Log)
    } else if event_name == "copilot_chat.agent.turn" || body.starts_with("copilot_chat.agent.turn") {
        Some(Src::Turn)
    } else {
        None
    }
}

/// `[seconds, nanos]`, or a number / numeric text in seconds, ms, us or ns, or RFC 3339.
fn when(v: &Value) -> Option<i64> {
    let scalar = |raw: f64| -> i64 {
        if raw >= 1e17 {
            (raw / 1e6) as i64
        } else if raw >= 1e14 {
            (raw / 1e3) as i64
        } else if raw < 1e11 {
            (raw * 1000.0) as i64
        } else {
            raw as i64
        }
    };
    let t = match v {
        Value::Array(p) => {
            let secs = num(p.first()) as i64;
            secs.checked_mul(1000)?.checked_add((num(p.get(1)) / 1_000_000) as i64)?
        }
        Value::Number(n) => scalar(n.as_f64()?),
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s).map(|d| d.timestamp_millis()).ok().or_else(|| s.trim().parse::<f64>().ok().map(scalar))?,
        _ => return None,
    };
    (t > 0).then_some(t)
}

fn record_time(rec: &Value) -> Option<i64> {
    ["endTime", "startTime", "hrTime", "_hrTime", "time", "timestamp", "observedTimestamp"].iter().find_map(|k| rec.get(*k).and_then(when)).or_else(|| {
        let ns = rec.get("timeUnixNano").map(|v| num(Some(v))).filter(|n| *n > 0)?;
        Some((ns / 1_000_000) as i64)
    })
}

fn cwd_of(rec: &Value, a: &Map<String, Value>) -> Option<String> {
    let res = rec.pointer("/resource/attributes").and_then(Value::as_object);
    CWD_ATTRS.iter().find_map(|k| res.and_then(|r| attr(r, k)).or_else(|| attr(a, k))).and_then(|p| basename(&p))
}

/// What a trace tells about its records: (model, best (session id, priority)).
type TraceCtx = (Option<String>, Option<(String, u8)>);

fn parse_otel(lines: &[Value], file: &Path) -> Parsed {
    // trace -> (model, best session): the context a usage record may lack, taken from any record of its trace
    let mut ctx: HashMap<String, TraceCtx> = HashMap::new();
    for rec in lines {
        let (Some(trace), Some(a)) = (id_of(rec, "traceId", "traceId"), rec.get("attributes").and_then(Value::as_object)) else { continue };
        let c = ctx.entry(trace).or_default();
        if c.0.is_none() {
            c.0 = model_attr(a);
        }
        if let Some(s) = session_attr(a) {
            if c.1.as_ref().is_none_or(|(_, p)| s.1 > *p) {
                c.1 = Some(s);
            }
        }
    }
    let fallback_ts = fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let mut cands: Vec<Cand> = Vec::new();
    for (index, rec) in lines.iter().enumerate() {
        let Some(a) = rec.get("attributes").and_then(Value::as_object) else { continue };
        if !USAGE_ATTRS.iter().any(|k| a.contains_key(*k)) {
            continue;
        }
        let Some(src) = source_of(rec, a) else { continue };
        let (input, output) = (num(a.get("gen_ai.usage.input_tokens")), num(a.get("gen_ai.usage.output_tokens")));
        let read = num(a.get("gen_ai.usage.cache_read.input_tokens"));
        let write = attr_first(a, &["gen_ai.usage.cache_write.input_tokens", "gen_ai.usage.cache_creation.input_tokens"]);
        let reasoning = attr_first(a, &["gen_ai.usage.reasoning.output_tokens", "gen_ai.usage.reasoning_tokens"]);
        if input + output + read + write == 0 {
            continue;
        }
        let trace = id_of(rec, "traceId", "traceId");
        let c = trace.as_ref().and_then(|t| ctx.get(t));
        let model = model_attr(a).or_else(|| c.and_then(|c| c.0.clone())).unwrap_or_else(|| "unknown".to_string());
        let session = session_attr(a).map(|s| s.0).or_else(|| c.and_then(|c| c.1.as_ref().map(|s| s.0.clone()))).or_else(|| trace.clone()).unwrap_or_else(|| "unknown-session".to_string());
        cands.push(Cand {
            src,
            span: id_of(rec, "spanId", "spanId"),
            response: attr(a, "gen_ai.response.id"),
            service: attr(a, "github.copilot.service_request_id"),
            model: model_name(&model),
            session,
            ts: record_time(rec).unwrap_or(fallback_ts),
            raw: (input, output, read, write, reasoning),
            turn: ["turn.index", "copilot_chat.turn.index"].iter().find_map(|k| a.get(*k).filter(|v| !v.is_null()).map(|v| num(Some(v)))),
            index,
            project: cwd_of(rec, a),
            trace,
        });
    }

    // the best kind of record per trace and per response id
    let mut best_trace: HashMap<&str, Src> = HashMap::new();
    let mut best_resp: HashMap<&str, Src> = HashMap::new();
    for c in &cands {
        for (map, id) in [(&mut best_trace, &c.trace), (&mut best_resp, &c.response)] {
            if let Some(id) = id {
                let e = map.entry(id.as_str()).or_insert(c.src);
                if c.src.rank() < e.rank() {
                    *e = c.src;
                }
            }
        }
    }
    // chat spans re-exported under new ids: keep the earliest of equal (response, model, counts) calls
    let mut kept: HashMap<(&str, &str, Tokens), Vec<usize>> = HashMap::new();
    let mut repeated: HashSet<usize> = HashSet::new();
    for (i, c) in cands.iter().enumerate() {
        let (Src::Chat, Some(resp)) = (c.src, c.response.as_deref()) else { continue };
        let copies = kept.entry((resp, c.model.as_str(), c.raw)).or_default();
        let same = copies.iter().position(|&k| match (&cands[k].service, &c.service) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        });
        match same {
            None => copies.push(i),
            Some(p) => {
                let k = copies[p];
                if c.ts < cands[k].ts {
                    repeated.insert(k);
                    copies[p] = i;
                } else {
                    repeated.insert(i);
                }
            }
        }
    }
    let outranked = |c: &Cand| c.trace.as_deref().and_then(|t| best_trace.get(t)).is_some_and(|b| b.rank() < c.src.rank()) || c.response.as_deref().and_then(|r| best_resp.get(r)).is_some_and(|b| b.rank() < c.src.rank());

    let mut events: Vec<Event> = Vec::new();
    let mut seen = HashSet::new();
    // per session: last time, model, context, project, calls
    let mut sessions: BTreeMap<String, Session> = BTreeMap::new();
    for (i, c) in cands.iter().enumerate() {
        let emit = if c.src == Src::Chat { !repeated.contains(&i) } else { !outranked(c) };
        if !emit {
            continue;
        }
        let key = match (c.src, &c.trace, &c.span) {
            (Src::Chat, _, _) if c.service.is_some() => srq_key(c.service.as_deref().unwrap_or_default()),
            (Src::Chat, _, _) if c.response.is_some() => call_key(c.response.as_deref().unwrap_or_default(), (c.raw.0, c.raw.1, c.raw.2, c.raw.3)),
            (Src::Chat | Src::Summary, Some(t), Some(s)) => format!("copilot:span:{t}:{s}"),
            (Src::Log, Some(t), Some(s)) => format!("copilot:log:{t}:{s}"),
            (Src::Turn, Some(t), _) => format!("copilot:turn:{t}:{}", c.turn.map_or_else(|| format!("idx-{}", c.index), |n| n.to_string())),
            _ => format!("copilot:otel:{}:{}:{}", c.session, c.ts, c.index),
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let t = split(c.raw.0, c.raw.1, c.raw.2, c.raw.3, c.raw.4);
        let mut ev = event(c.ts, c.model.clone(), t, key);
        if let Some(p) = &c.project {
            ev = ev.with_project(p.clone());
        }
        let s = sessions.entry(c.session.clone()).or_insert_with(|| Session { tools: Default::default(), id: Some(c.session.clone()), ..Session::default() });
        s.calls += 1;
        let su = s.usage.entry(c.model.clone()).or_default();
        su[0] = su[0].saturating_add(t.0);
        su[1] = su[1].saturating_add(t.1);
        su[2] = su[2].saturating_add(t.2);
        su[3] = su[3].saturating_add(t.3);
        if c.project.is_some() {
            s.project = c.project.clone();
        }
        if c.ts >= s.last_ts {
            s.last_ts = c.ts;
            s.model = c.model.clone();
            s.context = t.0 + t.2;
        }
        events.push(ev);
    }
    Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions: sessions.into_values().collect() } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("copilot")
    }
    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn parsed(rel: &str) -> Parsed {
        let want = Path::new(rel);
        let f = files_in(&root(), None).into_iter().find(|f| f.file.ends_with(want)).unwrap_or_else(|| panic!("{rel} not listed"));
        parse(&f.file).unwrap()
    }
    fn sum(p: &Parsed, f: fn(&Event) -> u64) -> u64 {
        p.events.iter().map(f).sum()
    }
    fn totals(p: &Parsed) -> [u64; 6] {
        [sum(p, |e| e.2), sum(p, |e| e.3), sum(p, |e| e.4), sum(p, |e| e.5), sum(p, |e| e.6), sum(p, |e| e.7)]
    }
    const RUN: &str = "session-state/sess-run/events.jsonl";
    const SHUT: &str = "session-state/sess-shut/events.jsonl";
    const OTEL: &str = "otel/trace.jsonl";

    #[test]
    fn copilot_totals() {
        // usage records: input includes cache reads and writes, output includes reasoning (and stays whole); the repeated record and the shutdown
        // snapshot that totals the same calls add nothing
        assert_eq!(totals(&parsed(RUN)), [800, 280, 600, 100, 0, 50]);
        // no usage records: the shutdown snapshots are the usage (checkpoints only carry credits)
        assert_eq!(totals(&parsed(SHUT)), [200, 130, 300, 50, 0, 0]);
        // OTEL: the re-exported span, the duplicate line and the agent summary of a traced chat call are not counted again
        assert_eq!(totals(&parsed(OTEL)), [510, 355, 1500, 100, 0, 40]);
    }

    #[test]
    fn copilot_models_and_times() {
        let r = parsed(RUN);
        assert_eq!(r.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(ms("2026-11-30T09:01:00Z"), "claude-sonnet-4.5"), (ms("2026-11-30T09:02:00Z"), "gpt-5")]);
        let s = parsed(SHUT);
        assert_eq!(s.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(ms("2026-11-30T08:00:00Z"), "claude-sonnet-4.5"), (ms("2026-11-30T08:00:00Z"), "gpt-5-mini"), (ms("2026-11-30T09:00:00Z"), "claude-sonnet-4.5")]);
        let o = parsed(OTEL);
        let rows: Vec<(i64, &str)> = o.events.iter().map(|e| (e.0, e.1.as_str())).collect();
        assert_eq!(rows, [(1_796_029_380_500, "gpt-5-2025-08-07"), (1_796_029_500_000, "claude-sonnet-4.5"), (1_796_029_600_000, "gpt-5")], "[sec, nanos] and unix-nano times; the -1m suffix is dropped");
        assert!([&r, &s, &o].iter().all(|p| p.events.iter().all(|e| e.8.starts_with("copilot:"))));
    }

    #[test]
    fn copilot_projects_and_sessions() {
        let r = parsed(RUN);
        let s = r.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts, s.context), (Some("sess-run"), "gpt-5", 2, ms("2026-11-30T09:02:00Z"), 500));
        let o = parsed(OTEL);
        let mut sessions: Vec<(String, Option<String>, usize)> = o.meta.sessions.iter().map(|s| (s.id.clone().unwrap(), s.project.clone(), s.calls)).collect();
        sessions.sort();
        assert_eq!(sessions, [("conv1".into(), Some("proj-x".into()), 1), ("conv2".into(), None, 1), ("t3".into(), None, 1)]);
        assert_eq!(o.events[0].9, "proj-x", "the project of one span, not of the file");
        assert_eq!(o.events[1].9, "");
    }

    #[test]
    fn copilot_copied_and_repeated_records_counted_once() {
        let run = parsed(RUN);
        let copy = parsed("session-state/sess-copy/events.jsonl");
        assert_eq!(copy.events.len(), 1);
        assert_eq!(copy.events[0].8, "copilot:call:api1:1000:200:600:100");
        assert_eq!(copy.events[0], run.events[0], "same (source session, sequence): the engine counts the copy once");
        let o = parsed(OTEL);
        assert_eq!(o.events[0].8, "copilot:call:resp1:2000:300:1500:100");
        assert_eq!(o.events[1].8, "copilot:span:t2:s2", "no response id: full trace + span id");
        let keys: std::collections::HashSet<&String> = o.events.iter().map(|e| &e.8).collect();
        assert_eq!(keys.len(), o.events.len());
    }

    #[test]
    fn copilot_session_state_and_otel_counted_once() {
        // the same call (api1) is in the session log and in an OTEL span: after the engine's key-based dedupe it is one call
        let state = parsed(RUN);
        let otel = parsed("otel/dup.jsonl");
        assert_eq!(otel.events.len(), 1);
        assert_eq!(otel.events[0].8, state.events[0].8, "same call, same key");
        let mut seen = std::collections::HashSet::new();
        let both: Vec<Event> = state.events.iter().chain(&otel.events).filter(|e| seen.insert(e.8.clone())).cloned().collect();
        assert_eq!(both.len(), state.events.len(), "the OTEL copy adds nothing");
        let t = |v: &[Event]| (v.iter().map(|e| e.2).sum::<u64>(), v.iter().map(|e| e.3).sum::<u64>(), v.iter().map(|e| e.4).sum::<u64>(), v.iter().map(|e| e.5).sum::<u64>(), v.iter().map(|e| e.7).sum::<u64>());
        assert_eq!(t(&both), t(&state.events));
        assert_eq!((otel.events[0].2, otel.events[0].3, otel.events[0].4, otel.events[0].5, otel.events[0].7), (state.events[0].2, state.events[0].3, state.events[0].4, state.events[0].5, state.events[0].7), "both sources split the call the same way");
    }

    #[test]
    fn copilot_shared_service_request_id_counted_once_despite_different_counts() {
        let state = parsed("session-state/sess-srq/events.jsonl");
        let otel = parsed("otel/srq.jsonl");
        assert_eq!((state.events[0].2, otel.events[0].2), (700, 704), "the two sources disagree slightly");
        assert_eq!(state.events[0].8, "copilot:call:srq:srq-1");
        assert_eq!(state.events[0].8, otel.events[0].8);
    }

    #[test]
    fn copilot_partial_last_line() {
        assert_eq!(parsed(RUN).events.len(), 2, "the cut-off ev4 line is ignored");
        assert_eq!(parsed(OTEL).events.len(), 3, "so is the cut-off span");
    }

    #[test]
    fn copilot_lock_only_session_folders_are_empty_not_errors() {
        // ~/.copilot/session-state/<uuid>/ holding only lock/hold files (no events.jsonl)
        let l = files_in(&root(), None);
        assert!(l.iter().all(|f| !f.file.to_string_lossy().contains("sess-lock")));
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("session-state").join("0b0c-uuid");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("inuse.77.lock"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("session-state").join("empty-one")).unwrap();
        std::fs::write(dir.path().join("session-state").join("stray-file"), "x").unwrap();
        assert!(files_in(dir.path(), None).is_empty());
    }

    #[test]
    fn copilot_missing_dir_is_empty() {
        assert!(files_in(&root().join("nope"), None).is_empty());
        assert_eq!(files_in(&root(), None).len(), 7, "4 session logs (not the lock-only folder) + 3 otel files");
        assert!(files_in(&root().join("nope"), Some("C:/definitely/not/here.jsonl")).is_empty());
    }

    #[test]
    fn copilot_exporter_path_is_listed_once() {
        let otel = root().join("otel").join("trace.jsonl");
        let l = files_in(&root().join("nope"), Some(&otel.to_string_lossy()));
        assert_eq!(l.len(), 1);
        assert_eq!(files_in(&root(), Some(&otel.to_string_lossy())).len(), 7, "already under otel/: not twice");
        assert_eq!(parse(&l[0].file).unwrap().events.len(), 3);
    }

    #[test]
    fn copilot_env_roots() {
        let h = Path::new("/h");
        assert_eq!(root_from(None, h), h.join(".copilot"));
        assert_eq!(root_from(Some(" "), h), h.join(".copilot"));
        assert_eq!(root_from(Some("/c"), h), PathBuf::from("/c"));
    }
}
