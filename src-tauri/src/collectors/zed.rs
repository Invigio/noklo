//! Zed Agent: the SQLite store `threads/threads.db`, one row per thread.
//!
//! Field map (source: tokscale `sessions/zed.rs` + `scanner.rs` (Zed paths); ccusage has no Zed adapter):
//! - Database: Windows `%LOCALAPPDATA%\Zed\threads\threads.db`, macOS `~/Library/Application Support/Zed/threads/threads.db` (both are
//!   `dirs::data_local_dir()/Zed/...`), Linux `<XDG_DATA_HOME or ~/.local/share>/zed/threads/threads.db`. Read only through
//!   `common::sqlite_copy`, at most every 30 s (longer for a big store, see `common::sqlite_interval_ms`).
//! - Table `threads`: `id`, `updated_at` (RFC 3339), optional `created_at`, `folder_paths` (one path per line) and `folder_paths_order`
//!   (comma separated ranks; the path with the lowest rank is the project), `summary`, `data_type` (`json` or `zstd`) and `data`
//!   (the thread, JSON, zstd-compressed when `data_type` is `zstd`; larger than 32 MiB decoded is refused).
//! - Thread JSON: `model {provider, model}`, `imported` (true = copied from another tool, skipped), `request_token_usage` (map or list of
//!   `{input_tokens, output_tokens, cache_read_input_tokens, cache_creation_input_tokens}`; Zed keeps only the last request per user message,
//!   so it can fall short in an agent loop), `cumulative_token_usage` (same fields, the thread total). tokscale prefers the sum of the
//!   requests, and the cumulative total for ChatGPT-subscribed threads; here the larger of the two (by total) is used for every thread, since
//!   the requests are a subset of the cumulative total. Cache write = `cache_creation_input_tokens` (5 minute bucket). No reasoning field.
//! - Only threads whose `model.provider` is `zed.dev` (Zed-hosted) or `openai-subscribed` (ChatGPT subscription) count, as in tokscale
//!   ("external ACP agents have their own usage sources"). Neither source says how other providers (own API key, Copilot, Ollama...) split
//!   input and cache, and other Tallyo readers may already cover them, so they are skipped.
//! - One event per thread, at `created_at` (else `updated_at`), so a long thread is dated by its start. Dedupe key `zed:<thread id>`.
//!   Project = last folder of the chosen `folder_paths` entry; title = thread `title`, else `summary`.

use super::common::{data_home, sqlite_copy};
use super::*;
use std::collections::HashSet;
use std::io::Read;

/// Largest decoded thread accepted (the same limit tokscale uses).
const MAX_THREAD_BYTES: u64 = 32 * 1024 * 1024;

fn db_candidates(data_local: Option<&Path>, data_home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = data_local.map(|d| d.join("Zed").join("threads").join("threads.db")).into_iter().collect();
    v.push(data_home.join("zed").join("threads").join("threads.db"));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

fn candidates() -> Vec<PathBuf> {
    db_candidates(dirs::data_local_dir().as_deref(), &data_home())
}

fn files_in(candidates: &[PathBuf]) -> Vec<FileRef> {
    let mut dbs: Vec<PathBuf> = candidates.iter().filter(|p| p.is_file()).cloned().collect();
    dbs.sort();
    dbs.dedup();
    dbs.into_iter().map(|f| super::common::sqlite_ref("zed", f)).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&candidates())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    candidates().into_iter().filter_map(|p| p.parent().map(|d| (d.to_path_buf(), false))).collect()
}

fn decode(data_type: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    match data_type.trim().to_ascii_lowercase().as_str() {
        "json" if data.len() as u64 <= MAX_THREAD_BYTES => Ok(data.to_vec()),
        "zstd" => {
            let mut out = Vec::new();
            zstd::Decoder::new(data).map_err(|e| e.to_string())?.take(MAX_THREAD_BYTES + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
            if out.len() as u64 > MAX_THREAD_BYTES {
                return Err("thread too large".into());
            }
            Ok(out)
        }
        other => Err(format!("unsupported data_type {other:?}")),
    }
}

fn time(s: &str) -> Option<i64> {
    let s = s.trim();
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .ok()
        .or_else(|| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").ok().map(|d| d.and_utc().timestamp_millis()))
        .or_else(|| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").ok().map(|d| d.and_utc().timestamp_millis()))
        .filter(|t| *t > 0)
}

fn n(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).unwrap_or(0)
}

/// (input, output, cache read, cache write) of one usage record.
type Usage = (u64, u64, u64, u64);

fn usage(v: &Value) -> Usage {
    (n(v, "input_tokens"), n(v, "output_tokens"), n(v, "cache_read_input_tokens"), n(v, "cache_creation_input_tokens"))
}

fn total(u: Usage) -> u64 {
    u.0 + u.1 + u.2 + u.3
}

/// The thread's tokens and number of requests: the larger of the retained per-request sum and the cumulative total.
fn thread_usage(t: &Value) -> Option<(Usage, usize)> {
    let reqs: Vec<Usage> = match t.get("request_token_usage") {
        Some(Value::Object(m)) => m.values().map(usage).collect(),
        Some(Value::Array(a)) => a.iter().map(usage).collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|u| total(*u) > 0)
    .collect();
    let sum = reqs.iter().fold((0, 0, 0, 0), |a, u| (a.0 + u.0, a.1 + u.1, a.2 + u.2, a.3 + u.3));
    let cumulative = t.get("cumulative_token_usage").map(usage).unwrap_or((0, 0, 0, 0));
    let best = if total(cumulative) > total(sum) { cumulative } else { sum };
    (total(best) > 0).then_some((best, reqs.len().max(1)))
}

/// The project folder: the `folder_paths` line with the lowest `folder_paths_order` rank (the first when there is no order).
fn project(paths: Option<&str>, order: Option<&str>) -> Option<String> {
    let paths: Vec<&str> = paths?.lines().map(str::trim).filter(|p| !p.is_empty()).collect();
    let first = paths.first()?;
    let pick = order
        .and_then(|o| o.split(',').map(str::trim).enumerate().filter_map(|(i, r)| Some((i, r.parse::<usize>().ok()?))).filter(|(i, _)| *i < paths.len()).min_by_key(|(_, r)| *r).map(|(i, _)| i))
        .and_then(|i| paths.get(i))
        .unwrap_or(first);
    basename(pick)
}

fn columns(c: &rusqlite::Connection) -> HashSet<String> {
    let Ok(mut st) = c.prepare("PRAGMA table_info(threads)") else { return HashSet::new() };
    let Ok(rows) = st.query_map([], |r| r.get::<_, String>(1)) else { return HashSet::new() };
    rows.flatten().map(|n| n.to_lowercase()).collect()
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let c = sqlite_copy(file)?;
    let cols = columns(&c);
    if !["id", "updated_at", "data_type", "data"].iter().all(|n| cols.contains(*n)) {
        return Ok(Parsed::default());
    }
    let opt = |name: &str| if cols.contains(name) { name.to_string() } else { "NULL".to_string() };
    let sql = format!("SELECT CAST(id AS TEXT), CAST(updated_at AS TEXT), {}, {}, {}, {}, data_type, data FROM threads ORDER BY id", opt("created_at"), opt("folder_paths"), opt("folder_paths_order"), opt("summary"));
    let mut st = c.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = st.query([]).map_err(|e| e.to_string())?;
    let mut events = Vec::new();
    let mut sessions = Vec::new();
    while let Some(r) = rows.next().map_err(|e| e.to_string())? {
        let id: String = r.get(0).map_err(|e| e.to_string())?;
        let updated: Option<String> = r.get(1).ok().flatten();
        let created: Option<String> = r.get(2).ok().flatten();
        let (paths, order, summary): (Option<String>, Option<String>, Option<String>) = (r.get(3).ok().flatten(), r.get(4).ok().flatten(), r.get(5).ok().flatten());
        let data_type: String = r.get::<_, Option<String>>(6).ok().flatten().unwrap_or_default();
        let data: Vec<u8> = match r.get_ref(7).map_err(|e| e.to_string())? {
            rusqlite::types::ValueRef::Blob(b) | rusqlite::types::ValueRef::Text(b) => b.to_vec(),
            _ => continue,
        };
        // a thread that cannot be decoded is skipped, not an error: the rest of the database still counts
        let Ok(json) = decode(&data_type, &data) else { continue };
        let Ok(t) = serde_json::from_slice::<Value>(&json) else { continue };
        if t.get("imported").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let provider = t.get("model").and_then(|m| m.get("provider")).and_then(Value::as_str).map(|p| p.trim().to_ascii_lowercase());
        if !matches!(provider.as_deref(), Some("zed.dev" | "openai-subscribed")) {
            continue;
        }
        let Some(model) = t.get("model").and_then(|m| m.get("model")).and_then(Value::as_str).map(str::trim).filter(|m| !m.is_empty()) else { continue };
        let Some((u, calls)) = thread_usage(&t) else { continue };
        let Some(ts) = created.as_deref().and_then(time).or_else(|| updated.as_deref().and_then(time)).or_else(|| t.get("updated_at").and_then(Value::as_str).and_then(time)) else { continue };
        let project = project(paths.as_deref(), order.as_deref());
        let mut e = Event::new(ts, model, u.0, u.1, u.2, u.3, 0, 0, format!("zed:{id}"));
        if let Some(p) = &project {
            e = e.with_project(p.clone());
        }
        events.push(e);
        let title = t.get("title").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).or(summary.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
        let mut usage = SessionUsage::new();
        usage.insert(model.to_string(), [u.0, u.1, u.2, u.3, 0]);
        sessions.push(Session { tools: Default::default(), id: Some(id), project, title, last_ts: ts, model: model.to_string(), context: 0, context_window: None, calls, usage, branch: None });
    }
    Ok(Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn thread(provider: &str, model: &str, reqs: Value, cumulative: Value) -> String {
        json!({"version":"0.3.0","title":"A thread","messages":[],"updated_at":"2025-11-30T12:00:00Z","request_token_usage":reqs,"cumulative_token_usage":cumulative,"model":{"provider":provider,"model":model},"imported":false}).to_string()
    }

    fn db() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("threads.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE threads (id TEXT PRIMARY KEY, summary TEXT NOT NULL, updated_at TEXT NOT NULL, data_type TEXT NOT NULL, data BLOB NOT NULL,
               parent_id TEXT, folder_paths TEXT, folder_paths_order TEXT, created_at TEXT);",
        )
        .unwrap();
        let ins = |id: &str, summary: &str, updated: &str, created: Option<&str>, kind: &str, data: Vec<u8>, paths: Option<&str>, order: Option<&str>| {
            c.execute(
                "INSERT INTO threads(id, summary, updated_at, data_type, data, folder_paths, folder_paths_order, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                rusqlite::params![id, summary, updated, kind, data, paths, order, created],
            )
            .unwrap();
        };
        // json: two retained requests that equal the cumulative total
        let t1 = thread(
            "zed.dev",
            "claude-sonnet-4-5",
            json!({"m1":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":400,"cache_creation_input_tokens":20},"m2":{"input_tokens":200,"output_tokens":80}}),
            json!({"input_tokens":300,"output_tokens":130,"cache_read_input_tokens":400,"cache_creation_input_tokens":20}),
        );
        ins("t1", "One", "2025-11-30T10:30:00Z", Some("2025-11-30T10:00:00Z"), "json", t1.into_bytes(), Some("/home/u/zp\n/home/u/other"), Some("1,0"));
        // zstd: only the last request survived, the cumulative total is larger; no created_at
        let t2 = thread("openai-subscribed", "claude-opus-4-5", json!({"m1":{"input_tokens":10,"output_tokens":5}}), json!({"input_tokens":50,"output_tokens":25,"cache_read_input_tokens":5}));
        ins("t2", "Two", "2025-11-30T11:00:00+00:00", None, "zstd", zstd::encode_all(t2.as_bytes(), 3).unwrap(), None, None);
        // imported, empty, undecodable
        let t3 = thread("zed.dev", "gpt-5", json!({}), json!({"input_tokens":9,"output_tokens":9})).replace("\"imported\":false", "\"imported\":true");
        ins("t3", "Three", "2025-11-30T11:00:00Z", None, "json", t3.into_bytes(), None, None);
        ins("t4", "Four", "2025-11-30T11:00:00Z", None, "json", thread("zed.dev", "gpt-5", json!({}), json!({})).into_bytes(), None, None);
        let t6 = thread("anthropic", "claude-opus-4-5", json!({}), json!({"input_tokens":77,"output_tokens":7}));
        ins("t6", "Six", "2025-11-30T11:00:00Z", None, "json", t6.into_bytes(), None, None);
        ins("t5", "Five", "2025-11-30T11:00:00Z", None, "zstd", b"not zstd".to_vec(), None, None);
        drop(c);
        dir
    }

    fn parsed(dir: &tempfile::TempDir) -> Parsed {
        let f = files_in(&[dir.path().join("threads.db")]).remove(0);
        assert_eq!(f.min_interval_ms, 30_000);
        parse(&f.file).unwrap()
    }

    #[test]
    fn zed_totals() {
        let p = parsed(&db());
        assert_eq!(p.events.len(), 2, "imported, empty, undecodable and non-hosted (anthropic) threads add nothing");
        let s = p.events.iter().fold((0, 0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5, a.4 + e.7));
        assert_eq!(s, (350, 155, 405, 20, 0));
    }

    #[test]
    fn zed_models_and_times() {
        let p = parsed(&db());
        assert_eq!(p.events.iter().map(|e| (e.0, e.1.as_str(), e.8.as_str())).collect::<Vec<_>>(), [(A1, "claude-sonnet-4-5", "zed:t1"), (A1 + 3_600_000, "claude-opus-4-5", "zed:t2")]);
    }

    #[test]
    fn zed_projects_and_sessions() {
        let p = parsed(&db());
        // folder_paths_order "1,0": the second path has the lowest rank
        assert_eq!(p.events[0].9, "other");
        assert_eq!(p.events[1].9, "");
        let s: Vec<_> = p.meta.sessions.iter().map(|s| (s.id.as_deref(), s.project.as_deref(), s.title.as_deref(), s.calls, s.last_ts)).collect();
        assert_eq!(s, [(Some("t1"), Some("other"), Some("A thread"), 2, A1), (Some("t2"), None, Some("A thread"), 1, A1 + 3_600_000)]);
    }

    #[test]
    fn zed_old_schema_without_optional_columns() {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("threads.db")).unwrap();
        c.execute_batch("CREATE TABLE threads (id TEXT PRIMARY KEY, summary TEXT, updated_at TEXT, data_type TEXT, data BLOB);").unwrap();
        let t = thread("zed.dev", "gpt-5", json!({"a":{"input_tokens":4,"output_tokens":2}}), json!({}));
        c.execute("INSERT INTO threads VALUES ('x','s','2025-11-30T10:00:00Z','json',?1)", [t.as_bytes()]).unwrap();
        drop(c);
        let p = parsed(&dir);
        assert_eq!((p.events[0].0, p.events[0].2, p.events[0].3), (A1, 4, 2));
    }

    #[test]
    fn zed_missing_dir_is_empty() {
        let none = tempfile::tempdir().unwrap();
        assert!(files_in(&[none.path().join("nope").join("threads.db")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let junk = none.path().join("threads.db");
        rusqlite::Connection::open(&junk).unwrap().execute_batch("CREATE TABLE other(x)").unwrap();
        assert!(parse(&junk).unwrap().events.is_empty());
    }

    #[test]
    fn zed_paths_per_os() {
        let dh = Path::new("/h/.local/share");
        let local = Path::new("C:/Users/u/AppData/Local");
        let w = db_candidates(Some(local), dh);
        assert_eq!(w[0], local.join("Zed").join("threads").join("threads.db"));
        assert_eq!(w[1], dh.join("zed").join("threads").join("threads.db"));
        // Linux: data_local_dir() is the XDG data home, which differs from it only by the folder case
        assert_eq!(db_candidates(None, dh), vec![dh.join("zed").join("threads").join("threads.db")]);
        assert_eq!(db_candidates(Some(dh), dh).len(), 2);
    }
}
