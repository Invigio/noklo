//! Gemini CLI: <tmp>/<project>/chats/*.json (one chat document) and *.jsonl (chat recording / headless).
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/gemini.rs`, ccusage `rust/adapters/gemini/src/{paths,parser}.rs`;
//! both read the same layout and agree on the token rules):
//! - Root: `$GEMINI_DATA_DIR` (ccusage; one or a comma-separated list of tmp folders) else `$GEMINI_CLI_HOME/.gemini/tmp`
//!   (Gemini CLI's own home override) else `~/.gemini/tmp`. Non-empty wins, in that order. Only `<tmp>/<id>/chats/**.json|jsonl`
//!   is read; `~/.gemini/antigravity*` (Antigravity) and `<tmp>/<id>/logs.json` are never touched.
//! - Chat document: `{sessionId, projectHash, startTime, lastUpdated, messages[]}`. A message counts when it has `tokens` and
//!   `model` (user messages have neither). `timestamp` RFC 3339; missing -> startTime -> file mtime.
//! - JSONL: lines are a header (`sessionId`), `{type:"init", session_id, model}` and `{type:"gemini", id, model?, tokens, timestamp}`
//!   records. A model on an earlier line is the hint for later records. A repeated `id` replaces the earlier record (the CLI
//!   rewrites a message as it streams). Headless `stats` / `result.stats` lines (`models.<m>.tokens` or flat) are also read.
//! - `tokens`: `{input, output, cached, thoughts, tool, total}`. `input` includes `cached` when `total == input+output+thoughts+tool`
//!   (and that is not `total` without cache): then input -= min(input, cached). Tool tokens are billed as input: input += tool.
//!   cache_read = cached. `thoughts` is its own counter beside `output`/`candidates` (the `total` check above is input+output+thoughts+tool;
//!   tokscale and ccusage both book it separately), and Gemini bills it as output, so output = output + thoughts and
//!   reasoning = thoughts (display only). Same for the headless `stats` path. No cache-write field.
//!   Alias keys (`prompt`, `candidates`, `*_tokens`, `reasoning`) are accepted as both sources do; floats are truncated.
//! - Session id = `sessionId` (file stem if absent). Dedupe key `gemini:<sessionId>:<message id or #index>`.
//! - Project: the `<tmp>/<id>` folder name when it is a readable name; newer CLIs name it after the project, older ones use the
//!   64-hex hash of the path, which says nothing, so the project stays empty then.
//!
//! Differs from the task brief ("input + tool - cached, clamp 0"): both sources only subtract cached when the total proves the
//! input includes it, so that is what is done here.

use super::common::jsonl_lines;
use super::*;

fn set(v: Option<&str>) -> Option<&str> {
    v.filter(|s| !s.trim().is_empty())
}

fn roots_from(data_dir: Option<&str>, cli_home: Option<&str>, home: &Path) -> Vec<PathBuf> {
    if let Some(d) = set(data_dir) {
        return d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    }
    if let Some(h) = set(cli_home) {
        return vec![PathBuf::from(h).join(".gemini").join("tmp")];
    }
    vec![home.join(".gemini").join("tmp")]
}

fn roots() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var(k).ok();
    roots_from(var("GEMINI_DATA_DIR").as_deref(), var("GEMINI_CLI_HOME").as_deref(), &home())
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for root in roots {
        let Ok(rd) = fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let chats = e.path().join("chats");
            walk(&chats, &|n| n.ends_with(".json") || n.ends_with(".jsonl"), &mut acc);
        }
    }
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "gemini", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r, true)).collect()
}

/// `<tmp>/<id>/chats/..`: the id folder as the project, unless it is a 64-hex path hash.
fn project_of(file: &Path) -> Option<String> {
    let comps: Vec<String> = file.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let i = comps.iter().rposition(|c| c == "chats")?;
    let id = comps.get(i.checked_sub(1)?)?;
    let hash = id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit());
    (!id.is_empty() && !hash).then(|| id.clone())
}

/// Number from a JSON value; floats are truncated, negatives are 0.
fn num(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f.max(0.0) as u64))
}

fn first(t: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|k| t.get(k).and_then(num))
}

/// (input, output, cache read, reasoning) of a message's `tokens` object.
fn message_tokens(t: &Value) -> Option<(u64, u64, u64, u64)> {
    if !t.is_object() {
        return None;
    }
    let input = first(t, &["input", "prompt", "input_tokens", "prompt_tokens"]).unwrap_or(0);
    let output = first(t, &["output", "candidates", "output_tokens", "candidates_tokens"]).unwrap_or(0);
    let cached = first(t, &["cached", "cached_tokens"]).unwrap_or(0);
    let thoughts = first(t, &["thoughts", "reasoning", "thoughts_tokens", "reasoning_tokens"]).unwrap_or(0);
    let tool = first(t, &["tool", "tool_tokens"]).unwrap_or(0);
    let total = first(t, &["total", "total_tokens"]);
    let inclusive = input.saturating_add(output).saturating_add(thoughts).saturating_add(tool);
    let input = if cached > 0 && total == Some(inclusive) && total != Some(inclusive.saturating_add(cached)) { input - input.min(cached) } else { input };
    let r = (input.saturating_add(tool), output.saturating_add(thoughts), cached, thoughts);
    (r != (0, 0, 0, 0)).then_some(r)
}

/// Headless `stats`: per model `{tokens:{..}}` (or the model's own object), or the flat stats. Input there always includes the cache.
fn stats_tokens(t: &Value) -> Option<(u64, u64, u64, u64)> {
    let t = t.get("tokens").unwrap_or(t);
    if !t.is_object() {
        return None;
    }
    let input = first(t, &["prompt", "input_tokens", "prompt_tokens", "input"]).unwrap_or(0);
    let output = first(t, &["candidates", "output", "output_tokens", "candidates_tokens"]).unwrap_or(0);
    let cached = first(t, &["cached", "cached_tokens"]).unwrap_or(0);
    let thoughts = first(t, &["thoughts", "thoughts_tokens", "reasoning", "reasoning_tokens"]).unwrap_or(0);
    let tool = first(t, &["tool", "tool_tokens"]).unwrap_or(0);
    let r = ((input - input.min(cached)).saturating_add(tool), output.saturating_add(thoughts), cached, thoughts);
    (r != (0, 0, 0, 0)).then_some(r)
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn str_of<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| v.get(k).and_then(Value::as_str)).filter(|s| !s.is_empty())
}

/// Events of one file, in order; a record with an id seen before replaces the earlier one.
struct Acc {
    sid: String,
    fallback_ts: i64,
    events: Vec<Event>,
    ids: std::collections::HashMap<String, usize>,
}

impl Acc {
    fn push(&mut self, id: String, ts: i64, model: &str, t: (u64, u64, u64, u64)) {
        let e = Event::new(ts, model, t.0, t.1, t.2, 0, 0, t.3, format!("gemini:{}:{id}", self.sid));
        match self.ids.get(&id) {
            Some(&i) => self.events[i] = e,
            None => {
                self.ids.insert(id, self.events.len());
                self.events.push(e);
            }
        }
    }

    /// A chat message / JSONL record that carries `tokens`.
    fn message(&mut self, rec: &Value, hint: Option<&str>, n: usize) {
        let Some(t) = rec.get("tokens").and_then(message_tokens) else { return };
        let Some(model) = str_of(rec, &["model"]).or(hint) else { return };
        let ts = match parse_ts(rec.get("timestamp").or_else(|| rec.get("created_at"))) {
            0 => self.fallback_ts,
            t => t,
        };
        let id = str_of(rec, &["id"]).map(str::to_string).unwrap_or_else(|| format!("#{n}"));
        self.push(id, ts, model, t);
    }

    /// A headless line with `stats` (or `result.stats`).
    fn stats(&mut self, rec: &Value, hint: Option<&str>, n: usize) {
        let Some(stats) = rec.get("stats").or_else(|| rec.get("result").and_then(|r| r.get("stats"))) else { return };
        let ts = match parse_ts(rec.get("timestamp").or_else(|| rec.get("created_at"))) {
            0 => self.fallback_ts,
            t => t,
        };
        let mut found = false;
        if let Some(models) = stats.get("models").and_then(Value::as_object) {
            for (m, d) in models {
                if let Some(t) = stats_tokens(d) {
                    self.push(format!("stats{n}:{m}"), ts, m, t);
                    found = true;
                }
            }
        }
        if !found {
            if let Some(t) = stats_tokens(stats) {
                self.push(format!("stats{n}"), ts, hint.unwrap_or("unknown"), t);
            }
        }
    }
}

fn finish(file: &Path, sid: String, events: Vec<Event>) -> Parsed {
    let project = project_of(file);
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(),
        id: Some(sid),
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
    Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } }
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("unknown").to_string();
    let mtime = mtime(file);
    let is_jsonl = file.extension().and_then(|e| e.to_str()) == Some("jsonl");
    if !is_jsonl {
        let bytes = fs::read(file).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(doc) = serde_json::from_str::<Value>(text.strip_prefix('\u{feff}').unwrap_or(&text)) {
            // logs.json is an array of prompts; nothing to count
            if !doc.is_object() {
                return Ok(Parsed::default());
            }
            let sid = str_of(&doc, &["sessionId", "session_id"]).map(str::to_string).unwrap_or(stem);
            let start = parse_ts(doc.get("startTime")).max(0);
            let mut acc = Acc { sid: sid.clone(), fallback_ts: if start > 0 { start } else { mtime }, events: Vec::new(), ids: Default::default() };
            if let Some(msgs) = doc.get("messages").and_then(Value::as_array) {
                for (n, m) in msgs.iter().enumerate() {
                    acc.message(m, None, n);
                }
            } else {
                acc.message(&doc, str_of(&doc, &["model"]), 0);
                acc.stats(&doc, str_of(&doc, &["model"]), 0);
            }
            return Ok(finish(file, sid, acc.events));
        }
        // not one JSON document: a half-written file, or JSON Lines saved as .json
    }
    let lines = jsonl_lines(file)?;
    if !is_jsonl && lines.is_empty() {
        return Err("not valid JSON".into());
    }
    let mut acc = Acc { sid: stem.clone(), fallback_ts: mtime, events: Vec::new(), ids: Default::default() };
    let mut sid = stem;
    let mut model: Option<String> = None;
    // the session id is on the first lines, but every record's key must use the final one
    for l in &lines {
        if let Some(id) = str_of(l, &["sessionId", "session_id"]) {
            sid = id.to_string();
        }
    }
    acc.sid = sid.clone();
    for (n, l) in lines.iter().enumerate() {
        if let Some(m) = str_of(l, &["model"]) {
            model = Some(m.to_string());
        }
        if l.get("type").and_then(Value::as_str) == Some("init") {
            continue;
        }
        if l.get("tokens").is_some() {
            acc.message(l, model.as_deref(), n);
        } else {
            acc.stats(l, model.as_deref(), n);
        }
    }
    Ok(finish(file, sid, acc.events))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("gemini")
    }
    fn tmp() -> PathBuf {
        fixture().join("tmp")
    }
    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn all() -> Vec<Parsed> {
        files_in(&[tmp()]).iter().map(|f| parse(&f.file).unwrap()).collect()
    }

    #[test]
    fn gemini_totals() {
        let ev: Vec<Event> = all().into_iter().flat_map(|p| p.events).collect();
        assert_eq!(ev.len(), 5);
        let sum = |f: fn(&Event) -> u64| ev.iter().map(f).sum::<u64>();
        // cache-inclusive input is split; the exclusive one (g3) is kept; tool is added to input
        assert_eq!((sum(|e| e.2), sum(|e| e.3), sum(|e| e.4), sum(|e| e.7)), (1710, 185, 550, 35));
        assert_eq!(sum(|e| e.5 + e.6), 0);
    }

    #[test]
    fn gemini_models_and_times() {
        let p = files_in(&[tmp()]);
        let a = parse(&p.iter().find(|f| f.file.ends_with("session-a.json")).unwrap().file).unwrap();
        assert_eq!(a.events[0].0, ms("2026-11-30T10:00:00Z"));
        assert_eq!(a.events[0].1, "gemini-2.5-pro");
        assert_eq!((a.events[0].2, a.events[0].3, a.events[0].4, a.events[0].7), (610, 80, 400, 30));
        assert_eq!(a.events[1].1, "gemini-2.5-flash");
        let b = parse(&p.iter().find(|f| f.file.ends_with("session-b.jsonl")).unwrap().file).unwrap();
        // g2 has no model of its own: the init line's model is used
        assert_eq!(b.events[1].1, "gemini-2.5-pro");
        assert_eq!(b.events[1].0, ms("2026-11-30T11:10:00Z"));
        assert!(b.events.iter().all(|e| e.8.starts_with("gemini:")));
    }

    #[test]
    fn gemini_projects_and_sessions() {
        let p = files_in(&[tmp()]);
        assert_eq!(p.len(), 2);
        let a = parse(&p.iter().find(|f| f.file.ends_with("session-a.json")).unwrap().file).unwrap();
        assert_eq!(a.meta.project.as_deref(), Some("my-app"));
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts), (Some("sess-a"), "gemini-2.5-flash", 2, ms("2026-11-30T10:05:00Z")));
        assert_eq!(s.context, 200);
        let b = parse(&p.iter().find(|f| f.file.ends_with("session-b.jsonl")).unwrap().file).unwrap();
        assert_eq!(b.meta.session.unwrap().id.as_deref(), Some("sess-b"));
        let hash = "9f2c0000000000000000000000000000000000000000000000000000000000aa";
        assert_eq!(project_of(Path::new(&format!("/h/.gemini/tmp/{hash}/chats/s.json"))), None);
        assert_eq!(project_of(Path::new("/h/.gemini/tmp/my-app/chats/s.json")).as_deref(), Some("my-app"));
    }

    #[test]
    fn gemini_fork_counted_once() {
        let p = files_in(&[tmp()]);
        let b = parse(&p.iter().find(|f| f.file.ends_with("session-b.jsonl")).unwrap().file).unwrap();
        let g1: Vec<&Event> = b.events.iter().filter(|e| e.8 == "gemini:sess-b:g1").collect();
        assert_eq!(g1.len(), 1);
        // the later (rewritten) record wins: 600 input - 100 cached
        assert_eq!((g1[0].2, g1[0].3, g1[0].4), (500, 65, 100));
    }

    #[test]
    fn gemini_partial_last_line() {
        let p = files_in(&[tmp()]);
        let b = parse(&p.iter().find(|f| f.file.ends_with("session-b.jsonl")).unwrap().file).unwrap();
        assert_eq!(b.events.len(), 3, "g4 is cut off mid-line and ignored");
    }

    #[test]
    fn gemini_missing_dir_is_empty() {
        assert!(files_in(&[fixture().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
    }

    #[test]
    fn gemini_never_reads_antigravity() {
        // the fixture holds a decoy next to tmp/; neither the root nor its parent's other folders are scanned
        assert!(fixture().join("antigravity").join("decoy.json").exists());
        assert!(files_in(&[tmp()]).iter().all(|f| !f.file.to_string_lossy().contains("antigravity")));
        let h = Path::new("/h");
        assert_eq!(roots_from(None, None, h), vec![h.join(".gemini").join("tmp")]);
    }

    #[test]
    fn gemini_env_roots() {
        let h = Path::new("/h");
        assert_eq!(roots_from(Some("/a, /b"), Some("/c"), h), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(roots_from(Some(""), Some("/c"), h), vec![PathBuf::from("/c").join(".gemini").join("tmp")]);
        assert_eq!(roots_from(Some("  "), Some(""), h), vec![h.join(".gemini").join("tmp")]);
    }
}
