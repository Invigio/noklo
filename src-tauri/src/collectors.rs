//! Reads the usage logs Antigravity, Claude Code and Codex keep on disk.
//! Every parser turns one file into events plus a little metadata (project, session).

use crate::protobuf as pb;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// [tsMs, model, input, output, cacheRead, cacheWrite5m, cacheWrite1h, reasoning, dedupeKey]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event(pub i64, pub String, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub String);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub last_ts: i64,
    pub model: String,
    pub context: u64,
    pub context_window: Option<u64>,
    pub calls: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub project: Option<String>,
    pub session: Option<Session>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_limits: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Parsed {
    pub events: Vec<Event>,
    pub meta: Meta,
}

pub struct FileRef {
    pub app: &'static str,
    pub file: PathBuf,
    pub sig: String,
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn walk(dir: &Path, test: &dyn Fn(&str) -> bool, acc: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, test, acc),
            Ok(_) if test(&e.file_name().to_string_lossy()) => acc.push(p),
            _ => {}
        }
    }
}

fn mtime_ms(meta: &fs::Metadata) -> f64 {
    meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// size:mtime of the file (and extras such as the SQLite -wal), so unchanged files are not re-parsed.
pub fn sig(files: &[PathBuf]) -> String {
    files
        .iter()
        .map(|f| match fs::metadata(f) {
            Ok(m) => format!("{}:{}", m.len(), mtime_ms(&m)),
            Err(_) => "-".into(),
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn basename(p: &str) -> Option<String> {
    p.split(['/', '\\']).filter(|s| !s.is_empty()).last().map(str::to_string)
}

fn parse_ts(s: Option<&Value>) -> i64 {
    s.and_then(Value::as_str)
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

// ---------------------------------------------------------------- Claude Code
fn claude_roots() -> Vec<PathBuf> {
    let mut roots = vec![home().join(".claude").join("projects")];
    if let Ok(d) = std::env::var("CLAUDE_CONFIG_DIR") {
        roots.push(PathBuf::from(d).join("projects"));
    }
    roots
}

pub fn claude_files() -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in claude_roots() {
        walk(&r, &|n| n.ends_with(".jsonl"), &mut acc);
    }
    acc.into_iter().map(|f| FileRef { app: "claude", sig: sig(std::slice::from_ref(&f)), file: f }).collect()
}

pub fn parse_claude(file: &Path) -> Result<Parsed, String> {
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut events = Vec::new();
    let (mut cwd, mut title): (Option<String>, Option<String>) = (None, None);
    for line in text.lines() {
        let want_cwd = cwd.is_none() && line.contains("\"cwd\"");
        let is_title = line.starts_with("{\"type\":\"ai-title\"") || line.starts_with("{\"type\":\"summary\"");
        let has_usage = line.contains("\"usage\"");
        if !(want_cwd || is_title || has_usage) {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        if want_cwd {
            cwd = o.get("cwd").and_then(Value::as_str).map(str::to_string);
        }
        if is_title {
            for k in ["aiTitle", "title", "summary"] {
                if let Some(t) = o.get(k).and_then(Value::as_str) {
                    title = Some(t.to_string());
                    break;
                }
            }
        }
        if !has_usage || o.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(m) = o.get("message") else { continue };
        let Some(us) = m.get("usage") else { continue };
        let model = m.get("model").and_then(Value::as_str).unwrap_or("unknown");
        if model == "<synthetic>" {
            continue;
        }
        let cc = us.get("cache_creation");
        let (cw5, cw1h) = match cc {
            Some(c) if c.get("ephemeral_5m_input_tokens").is_some() || c.get("ephemeral_1h_input_tokens").is_some() => {
                (u(c, "ephemeral_5m_input_tokens"), u(c, "ephemeral_1h_input_tokens"))
            }
            _ => (u(us, "cache_creation_input_tokens"), 0),
        };
        let reasoning = us.get("output_tokens_details").map(|d| u(d, "thinking_tokens")).unwrap_or(0);
        let id = m.get("id").or_else(|| o.get("uuid")).and_then(Value::as_str).unwrap_or("");
        let req = o.get("requestId").and_then(Value::as_str).unwrap_or("");
        events.push(Event(
            parse_ts(o.get("timestamp")),
            model.to_string(),
            u(us, "input_tokens"),
            u(us, "output_tokens"),
            u(us, "cache_read_input_tokens"),
            cw5,
            cw1h,
            reasoning,
            format!("c:{id}:{req}"),
        ));
    }
    let project = cwd.as_deref().and_then(basename);
    let path_s = file.to_string_lossy();
    let is_sub = path_s.contains("/subagents/") || path_s.contains("\\subagents\\");
    let session = events.last().filter(|_| !is_sub).map(|l| {
        let small = regex::Regex::new(r"haiku-4|sonnet-4-[0-5]|opus-4-[0-5]|claude-3").unwrap().is_match(&l.1);
        Session {
            project: project.clone(),
            title: title.clone(),
            last_ts: l.0,
            model: l.1.clone(),
            context: l.2 + l.4 + l.5 + l.6,
            context_window: Some(if small { 200_000 } else { 1_000_000 }),
            calls: events.len(),
        }
    });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None } })
}

// ---------------------------------------------------------------- Codex (ChatGPT)
fn codex_home() -> PathBuf {
    std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".codex"))
}

pub fn codex_files() -> Vec<FileRef> {
    let mut acc = Vec::new();
    for d in ["sessions", "archived_sessions"] {
        walk(&codex_home().join(d), &|n| n.ends_with(".jsonl") || n.ends_with(".jsonl.zst"), &mut acc);
    }
    acc.into_iter().map(|f| FileRef { app: "codex", sig: sig(std::slice::from_ref(&f)), file: f }).collect()
}

pub fn parse_codex(file: &Path) -> Result<Parsed, String> {
    let raw = fs::read(file).map_err(|e| e.to_string())?;
    let buf = if file.to_string_lossy().ends_with(".zst") { zstd::decode_all(&raw[..]).map_err(|e| e.to_string())? } else { raw };
    let text = String::from_utf8_lossy(&buf);
    let mut model = "gpt-unknown".to_string();
    let (mut limits, mut cwd, mut ctx_win, mut last_ctx): (Option<Value>, Option<String>, Option<u64>, u64) = (None, None, None, 0);
    let mut records: Vec<(i64, String, Value, Option<String>)> = Vec::new();
    let mut counts: Vec<(i64, String, Value, Option<u64>)> = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        let p = o.get("payload").cloned().unwrap_or(Value::Null);
        let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
        let pm = p.get("model").and_then(Value::as_str);
        match ty {
            "turn_context" if pm.is_some() => {
                model = pm.unwrap().to_string();
                if let Some(c) = p.get("cwd").and_then(Value::as_str) {
                    cwd = Some(c.to_string());
                }
            }
            "session_meta" if pm.is_some() => model = pm.unwrap().to_string(),
            "token_usage_record" => {
                if let Some(us) = p.get("usage") {
                    let id = p.get("response_id").and_then(Value::as_str).map(str::to_string);
                    records.push((parse_ts(o.get("timestamp")), model.clone(), us.clone(), id));
                }
            }
            "event_msg" if p.get("type").and_then(Value::as_str) == Some("token_count") => {
                if let Some(info) = p.get("info").filter(|i| i.get("last_token_usage").is_some()) {
                    let last = info["last_token_usage"].clone();
                    let total = info.get("total_token_usage").and_then(|t| t.get("total_tokens")).and_then(Value::as_u64);
                    counts.push((parse_ts(o.get("timestamp")), model.clone(), last.clone(), total));
                    if let Some(w) = info.get("model_context_window").and_then(Value::as_u64) {
                        ctx_win = Some(w);
                    }
                    if let Some(i) = last.get("input_tokens").and_then(Value::as_u64) {
                        last_ctx = i;
                    }
                }
                if let Some(rl) = p.get("rate_limits").and_then(Value::as_object) {
                    let mut m = rl.clone();
                    m.insert("ts".into(), Value::from(parse_ts(o.get("timestamp"))));
                    limits = Some(Value::Object(m));
                }
            }
            _ => {}
        }
    }
    let fname = file.to_string_lossy().to_string();
    let mk = |ts: i64, m: &str, us: &Value, key: String| {
        let cached = u(us, "cached_input_tokens");
        Event(ts, m.to_string(), u(us, "input_tokens").saturating_sub(cached), u(us, "output_tokens"), cached, u(us, "cache_write_input_tokens"), 0, u(us, "reasoning_output_tokens"), key)
    };
    let mut events = Vec::new();
    if !records.is_empty() {
        for (i, (ts, m, us, id)) in records.iter().enumerate() {
            events.push(mk(*ts, m, us, format!("x:{}", id.clone().unwrap_or_else(|| format!("{fname}#{i}")))));
        }
    } else {
        // Older logs: token_count repeats when nothing changed; keep only when the running total moves.
        let mut last_total: Option<Option<u64>> = None;
        for (i, (ts, m, us, tot)) in counts.iter().enumerate() {
            if last_total == Some(*tot) {
                continue;
            }
            last_total = Some(*tot);
            events.push(mk(*ts, m, us, format!("x:{fname}#{i}")));
        }
    }
    let project = cwd.as_deref().and_then(basename);
    let session = events.last().map(|l| Session { project: project.clone(), title: None, last_ts: l.0, model: l.1.clone(), context: last_ctx, context_window: ctx_win, calls: events.len() });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: limits } })
}

// ---------------------------------------------------------------- Antigravity
pub const AG_DIRS: [&str; 3] = ["antigravity", "antigravity-cli", "antigravity-ide"];

pub fn antigravity_files() -> Vec<FileRef> {
    let mut out = Vec::new();
    for d in AG_DIRS {
        let conv = home().join(".gemini").join(d).join("conversations");
        let Ok(rd) = fs::read_dir(&conv) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("db") {
                let wal = PathBuf::from(format!("{}-wal", p.to_string_lossy()));
                out.push(FileRef { app: "antigravity", sig: sig(&[p.clone(), wal]), file: p });
            }
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_antigravity(file: &Path) -> Result<Parsed, String> {
    use rusqlite::{Connection, OpenFlags};
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| e.to_string())?;
    // step index -> timestamp (ms)
    let mut times: BTreeMap<i64, i64> = BTreeMap::new();
    if let Ok(mut st) = db.prepare("SELECT idx, metadata FROM steps") {
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))).map_err(|e| e.to_string())?;
        for (idx, meta) in rows.flatten() {
            let sec = meta.as_deref().and_then(pb::parse).and_then(|f| pb::bytes(&f, 1).and_then(pb::parse)).and_then(|f| pb::int(&f, 1));
            if let Some(sec) = sec.filter(|s| *s > 0) {
                times.insert(idx, sec as i64 * 1000);
            }
        }
    }
    let file_mtime = fs::metadata(file).map(|m| mtime_ms(&m) as i64).unwrap_or(0);
    let time_for = |i: i64| -> i64 {
        times.range(..=i).next_back().map(|(_, v)| *v).or_else(|| times.values().next_back().copied()).unwrap_or(file_mtime)
    };
    let fname = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut events = Vec::new();
    let mut st = db.prepare("SELECT idx, data FROM gen_metadata ORDER BY idx").map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))).map_err(|e| e.to_string())?;
    for (idx, data) in rows.flatten() {
        let Some(data) = data else { continue };
        let Some(m) = pb::parse(&data).and_then(|t| pb::bytes(&t, 1).and_then(pb::parse)) else { continue };
        let Some(us) = pb::bytes(&m, 4).and_then(pb::parse) else { continue };
        let num = |n| pb::int(&us, n).unwrap_or(0);
        let model = pb::string(&m, 21).or_else(|| pb::string(&m, 19)).unwrap_or_else(|| "unknown".into());
        let mut step = 0i64;
        for kv in pb::all_bytes(&m, 20) {
            if let Some(p) = pb::parse(kv) {
                if pb::string(&p, 1).as_deref() == Some("last_step_index") {
                    step = pb::string(&p, 2).and_then(|s| s.parse().ok()).unwrap_or(0);
                }
            }
        }
        let (input, output, cache_read, reasoning) = (num(2), num(3), num(5), num(9));
        if input == 0 && output == 0 && cache_read == 0 {
            continue;
        }
        let key = pb::string(&us, 11).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{fname}#{idx}"));
        events.push(Event(time_for(step), model, input, output, cache_read, 0, 0, reasoning, format!("a:{key}")));
    }
    drop(st);
    let project = db
        .query_row("SELECT data FROM trajectory_metadata_blob WHERE id='main'", [], |r| r.get::<_, Vec<u8>>(0))
        .ok()
        .and_then(|blob| {
            let f1 = pb::parse(&blob).and_then(|f| pb::bytes(&f, 1).map(<[u8]>::to_vec))?;
            let uri = pb::parse(&f1).and_then(|f| pb::string(&f, 1))?;
            basename(&percent_decode(uri.trim_start_matches("file://").trim_start_matches('/')))
        });
    events.sort_by_key(|e| e.0);
    let session = events.last().map(|l| Session {
        project: project.clone(),
        title: None,
        last_ts: l.0.max(file_mtime - 1),
        model: l.1.clone(),
        context: l.2 + l.4,
        context_window: None,
        calls: events.len(),
    });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None } })
}

pub type ListFn = fn() -> Vec<FileRef>;
pub type ParseFn = fn(&Path) -> Result<Parsed, String>;

pub fn sources() -> Vec<(&'static str, ListFn, ParseFn)> {
    vec![
        ("antigravity", antigravity_files as ListFn, parse_antigravity as ParseFn),
        ("claude", claude_files as ListFn, parse_claude as ParseFn),
        ("codex", codex_files as ListFn, parse_codex as ParseFn),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protobuf::enc;

    #[test]
    fn claude_usage_project_and_synthetic() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("s.jsonl");
        let line = |id: &str, model: &str, usage: Value| serde_json::json!({"type":"assistant","timestamp":"2026-11-30T10:00:00Z","requestId":format!("r{id}"),"cwd":"C:\\code\\my-app","message":{"id":id,"model":model,"usage":usage}}).to_string();
        let text = [
            serde_json::json!({"type":"user","cwd":"C:\\code\\my-app"}).to_string(),
            line("m1", "claude-opus-5-5", serde_json::json!({"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":1000,"cache_creation":{"ephemeral_5m_input_tokens":5,"ephemeral_1h_input_tokens":50},"output_tokens_details":{"thinking_tokens":7}})),
            line("m2", "<synthetic>", serde_json::json!({"input_tokens":1,"output_tokens":1})),
            "not json".into(),
        ]
        .join("\n");
        fs::write(&f, text).unwrap();
        let p = parse_claude(&f).unwrap();
        assert_eq!(p.events.len(), 1);
        let e = &p.events[0];
        assert_eq!(e.0, chrono::DateTime::parse_from_rfc3339("2026-11-30T10:00:00Z").unwrap().timestamp_millis());
        assert_eq!((e.1.as_str(), e.2, e.3, e.4, e.5, e.6, e.7), ("claude-opus-5-5", 10, 20, 1000, 5, 50, 7));
        assert_eq!(e.8, "c:m1:rm1");
        assert_eq!(p.meta.project.as_deref(), Some("my-app"));
        assert_eq!(p.meta.session.unwrap().context_window, Some(1_000_000));
    }

    #[test]
    fn codex_compressed_and_cached_split() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("rollout.jsonl.zst");
        let rows = [
            serde_json::json!({"type":"turn_context","timestamp":"2026-11-30T10:00:00Z","payload":{"model":"gpt-6-astra","cwd":"/home/u/proj"}}),
            serde_json::json!({"type":"token_usage_record","timestamp":"2026-11-30T10:00:05Z","payload":{"response_id":"resp_1","usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":10}}}),
            serde_json::json!({"type":"event_msg","timestamp":"2026-11-30T10:00:06Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000},"model_context_window":258400},"rate_limits":{"plan_type":"plus"}}}),
        ];
        let text = rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        fs::write(&f, zstd::encode_all(text.as_bytes(), 3).unwrap()).unwrap();
        let p = parse_codex(&f).unwrap();
        assert_eq!(p.events.len(), 1);
        let e = &p.events[0];
        assert_eq!((e.1.as_str(), e.2, e.3, e.4, e.5, e.6, e.7), ("gpt-6-astra", 200, 50, 800, 0, 0, 10));
        assert_eq!(e.8, "x:resp_1");
        assert_eq!(p.meta.project.as_deref(), Some("proj"));
        assert_eq!(p.meta.session.unwrap().context_window, Some(258400));
    }

    #[test]
    fn codex_old_logs_skip_repeats() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("old.jsonl");
        let tc = |total: u64, input: u64| serde_json::json!({"type":"event_msg","timestamp":"2026-11-30T10:00:00Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":input,"output_tokens":1},"total_token_usage":{"total_tokens":total}}}}).to_string();
        fs::write(&f, [tc(100, 99), tc(100, 99), tc(250, 149)].join("\n")).unwrap();
        assert_eq!(parse_codex(&f).unwrap().events.len(), 2);
    }

    #[test]
    fn antigravity_db() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("conv.db");
        let db = rusqlite::Connection::open(&f).unwrap();
        db.execute_batch("CREATE TABLE steps (idx integer PRIMARY KEY, metadata blob); CREATE TABLE gen_metadata (idx integer PRIMARY KEY, data blob); CREATE TABLE trajectory_metadata_blob (id text PRIMARY KEY, data blob);").unwrap();
        let ts = 1_795_095_416u64;
        db.execute("INSERT INTO steps VALUES (3, ?1)", [enc::msg(1, &[enc::int(1, ts)])]).unwrap();
        let usage = enc::msg(4, &[enc::int(1, 1535), enc::int(2, 9243), enc::int(3, 1516), enc::int(5, 78002), enc::int(9, 833), enc::bytes(11, b"resp-x")]);
        let tag = enc::msg(20, &[enc::bytes(1, b"last_step_index"), enc::bytes(2, b"3")]);
        let gen = enc::msg(1, &[usage, enc::bytes(19, b"gemini-4-neon"), tag, enc::bytes(21, b"Gemini 4 Neon (XHigh)")]);
        db.execute("INSERT INTO gen_metadata VALUES (0, ?1)", [gen]).unwrap();
        db.execute("INSERT INTO trajectory_metadata_blob VALUES ('main', ?1)", [enc::msg(1, &[enc::bytes(1, b"file:///c:/Users/me/Desktop/Bolonia")])]).unwrap();
        drop(db);
        let p = parse_antigravity(&f).unwrap();
        assert_eq!(p.events.len(), 1);
        let e = &p.events[0];
        assert_eq!((e.0, e.1.as_str(), e.2, e.3, e.4, e.7), (ts as i64 * 1000, "Gemini 4 Neon (XHigh)", 9243, 1516, 78002, 833));
        assert_eq!(e.8, "a:resp-x");
        assert_eq!(p.meta.project.as_deref(), Some("Bolonia"));
    }
}
