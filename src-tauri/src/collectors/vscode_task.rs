//! The task-folder log the Cline, Roo Code and Kilo Code VS Code extensions share (Roo and Kilo are Cline forks):
//! `<globalStorage>/<extension id>/tasks/<task id>/ui_messages.json` beside `api_conversation_history.json`.
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/{roocode,cline,kilocode}.rs`, where `roocode.rs` holds the shared parser;
//! ccusage `rust/adapters/cline/{README.md,src/parser.rs,src/paths.rs}` for Cline only). When they differ it is said below.
//! - `ui_messages.json` is one JSON array. An entry with `type == "say"`, `say == "api_req_started"` and a `text` that is itself a JSON string
//!   `{tokensIn, tokensOut, cacheReads, cacheWrites, cost, apiProtocol}` is one model call. `ts` is epoch milliseconds (tokscale also accepts an
//!   RFC 3339 string). `partial: true` (ccusage) is a call still being written and is skipped; so is an all-zero call (a request in flight).
//!   `cost` is ignored. Aggregate rows such as `deleted_api_reqs` are not `api_req_started` entries and so are ignored (parity with the sources).
//! - Model: the entry's own `modelInfo.modelId` (current Cline) wins. Without it tokscale reads the last `<model>` tag inside an
//!   `<environment_details>` block of `api_conversation_history.json`. ccusage says that file never supplies the model and drops such calls;
//!   the fallback is kept here because older Roo/Kilo logs have nothing else (disagreement: tokscale followed, as it is the superset).
//!   No model, or `unknown`, skips the call (it could not be priced).
//! - Input: Cline writes `tokensIn`, `cacheReads`, `cacheWrites` disjoint (both sources agree), so input is used as written. Roo and Kilo Code
//!   write `tokensIn` gross of the cache buckets from release 3.29.5 (rows with `ts >= 2025-11-02T00:00Z`; tokscale `GROSS_INPUT_FROM_MS`), so
//!   the two cache counts are subtracted (clamped at 0). Older rows are gross only when `apiProtocol` (last `/` segment) is `openai`.
//!   Cache read = `cacheReads`, cache write (5 minute bucket) = `cacheWrites`. There is no reasoning field.
//! - Session = task folder name; the log names no project, so project is empty.
//! - Dedupe key `<app>:<task id>:<ts>` (the same call written twice counts once; another call with the same ts in a task gets `#<n>`): identity-based, so a task folder copied or
//!   restored elsewhere counts once.

use super::*;
use std::collections::HashMap;

/// Which fork wrote the log; decides whether `tokensIn` includes the cache counts.
#[derive(Clone, Copy)]
pub struct Flavor {
    pub app: &'static str,
    /// Roo and Kilo Code: `tokensIn` is gross of cache from 2025-11-02 on (and for `openai` before that).
    pub gross_input: bool,
}

/// First millisecond (2025-11-02T00:00:00Z) from which Roo/Kilo Code rows are gross of cache.
const GROSS_INPUT_FROM_MS: i64 = 1_762_041_600_000;

/// `ui_messages.json` of every task folder below each root (a `globalStorage/<ext>/tasks` folder).
pub fn task_files(app: &'static str, task_roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in task_roots {
        walk(r, &|n| n == "ui_messages.json", &mut acc);
    }
    acc.sort();
    acc.dedup();
    acc.into_iter()
        .map(|f| {
            // the model can come from the history next to it, so both files decide whether a re-parse is due
            let history = f.with_file_name("api_conversation_history.json");
            FileRef { app, sig: sig(&[f.clone(), history]), file: f, min_interval_ms: 0 }
        })
        .collect()
}

fn count(v: &Value, k: &str) -> u64 {
    v.get(k)
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
        .unwrap_or(0)
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

/// `ts` as epoch milliseconds: a number, a numeric string or an RFC 3339 string.
fn ts_ms(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    let t = match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok().or_else(|| chrono::DateTime::parse_from_rfc3339(s.trim()).ok().map(|d| d.timestamp_millis())),
        _ => None,
    };
    t.filter(|t| *t > 0)
}

/// The last `<model>` of the `<environment_details>` blocks in the task's `api_conversation_history.json`.
fn history_model(ui_messages: &Path) -> Option<String> {
    let s = fs::read_to_string(ui_messages.with_file_name("api_conversation_history.json")).ok()?;
    let mut last = None;
    let mut rest = s.as_str();
    while let Some(a) = rest.find("<environment_details>") {
        let body = &rest[a + "<environment_details>".len()..];
        let Some(b) = body.find("</environment_details>") else { break };
        let block = &body[..b];
        if let (Some(i), Some(j)) = (block.find("<model>"), block.find("</model>")) {
            if i + 7 <= j {
                let m = block[i + 7..j].trim();
                if !m.is_empty() {
                    last = Some(m.to_string());
                }
            }
        }
        rest = &body[b + "</environment_details>".len()..];
    }
    last
}

fn usable_model(m: &str) -> bool {
    !m.is_empty() && !m.eq_ignore_ascii_case("unknown")
}

/// Parses one `ui_messages.json`. A half-written file is an Err (the engine keeps the earlier result and retries).
pub fn parse(file: &Path, flavor: Flavor) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let entries: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let entries = entries.as_array().ok_or("ui_messages.json is not an array")?;
    let task = file.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "unknown".into());
    let fallback_model = history_model(file);
    let mut events: Vec<Event> = Vec::new();
    let mut seen: HashMap<String, (u64, u64, u64, u64)> = HashMap::new();
    for e in entries {
        if e.get("type").and_then(Value::as_str) != Some("say") || e.get("say").and_then(Value::as_str) != Some("api_req_started") || e.get("partial").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(p) = e.get("text").and_then(Value::as_str).and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(Value::is_object) else { continue };
        let Some(ts) = ts_ms(e.get("ts")) else { continue };
        let Some(model) = e.get("modelInfo").and_then(|m| text(m, "modelId")).map(str::to_string).filter(|m| usable_model(m)).or_else(|| fallback_model.clone().filter(|m| usable_model(m))) else { continue };
        let (tin, out, cr, cw) = (count(&p, "tokensIn"), count(&p, "tokensOut"), count(&p, "cacheReads"), count(&p, "cacheWrites"));
        if tin + out + cr + cw == 0 {
            continue;
        }
        let openai = text(&p, "apiProtocol").and_then(|s| s.rsplit('/').next()).is_some_and(|s| s.eq_ignore_ascii_case("openai"));
        let gross = flavor.gross_input && (ts >= GROSS_INPUT_FROM_MS || openai);
        let input = if gross { tin.saturating_sub(cr).saturating_sub(cw) } else { tin };
        // the same call written twice (same ts and counts) counts once; a different call with the same ts gets a suffix
        let counts = (input, out, cr, cw);
        let mut key = format!("{}:{task}:{ts}", flavor.app);
        let mut n = 1;
        while let Some(prev) = seen.get(&key) {
            if *prev == counts {
                key.clear();
                break;
            }
            n += 1;
            key = format!("{}:{task}:{ts}#{n}", flavor.app);
        }
        if key.is_empty() {
            continue;
        }
        seen.insert(key.clone(), counts);
        events.push(Event::new(ts, model, input, out, cr, cw, 0, 0, key));
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(task), project: None, title: None, last_ts: l.0, model: l.1.clone(), context: l.2 + l.4, context_window: None, calls: events.len(), usage: Default::default(), branch: None });
    Ok(Parsed { events, meta: Meta { project: None, session, codex_limits: None, sessions: Vec::new() } })
}
