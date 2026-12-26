//! Kiro: the CLI's session files and its SQLite conversation store. The IDE logs are not read (see below).
//!
//! Field map (source: tokscale `sessions/kiro.rs` + `scanner.rs` (Kiro paths); ccusage has no Kiro adapter):
//! - CLI sessions: `~/.kiro/sessions/cli/<id>.json` (header; the `<id>.jsonl` transcript beside it is not needed). Header
//!   `{session_id, cwd, session_state {rts_model_state.model_info.model_id, conversation_metadata.user_turn_metadatas[]}}`; a turn has
//!   `input_token_count`, `output_token_count`, `cache_read_input_token_count`, `cache_write_input_token_count`, `end_timestamp` (epoch seconds
//!   or ms, or RFC 3339). Model = `model_id`, else `auto` (Kiro's routing choice; it has no price, so it shows as unpriced). Project =
//!   last folder of `cwd`.
//! - SQLite: `kiro-cli/data.sqlite3` under `<XDG_DATA_HOME or ~/.local/share>` (tokscale: `~/.local/share`) or `dirs::data_local_dir()`
//!   (macOS `~/Library/Application Support`, Windows `%LOCALAPPDATA%`; the Windows path is the OS data folder, the sources do not name
//!   it). Table `conversations_v2(key, conversation_id, value)`: `key` = the folder, `value` JSON `{model_info.model_id, history[]}`; a history
//!   entry's `request_metadata` holds the counts flat or under `token_usage`/`usage` (`input_tokens`|`uncached_input_tokens`|`input_token_count`,
//!   `output_tokens`|`output_token_count`, `cache_read_input_tokens`|`cache_read_tokens`|`cache_read`,
//!   `cache_write_input_tokens`|`cache_write_tokens`|`cache_creation_input_tokens`|`cache_write`) and `request_start_timestamp_ms` /
//!   `stream_end_timestamp_ms`. Read only through `common::sqlite_copy`, at most every 30 s (longer for a big store, see `common::sqlite_interval_ms`).
//! - Only counts the log really holds are used. tokscale also ESTIMATES a turn whose counts are zero (Kiro's Auto agent writes zeros) from
//!   prompt/response byte sizes and the context percentage; those are guesses, not usage, so such turns are skipped here. A turn needs
//!   input + output > 0. Reasoning is always 0: the sources name no reasoning field for Kiro.
//! - The IDE (`%APPDATA%\Kiro\User\globalStorage\kiro.kiroagent`, `~/.kiro/sessions/<workspace>/sess_*/`) stores no token counts at all (tokscale
//!   estimates every number from text length), so it is not read. Credits (`metering_usage`) are ignored.
//! - Dedupe key `kiro:<session id>:<turn index>` (the SQLite store: conversation id and history index); a session file copied elsewhere
//!   counts once.

use super::common::{data_home, sqlite_copy};
use super::*;
use std::collections::HashSet;

fn cli_dir(home: &Path) -> PathBuf {
    home.join(".kiro").join("sessions").join("cli")
}

fn db_candidates(data_local: Option<&Path>, data_home: &Path) -> Vec<PathBuf> {
    let mut v = vec![data_home.join("kiro-cli").join("data.sqlite3")];
    v.extend(data_local.map(|d| d.join("kiro-cli").join("data.sqlite3")));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

fn dbs() -> Vec<PathBuf> {
    db_candidates(dirs::data_local_dir().as_deref(), &data_home())
}

fn files_in(cli: &Path, dbs: &[PathBuf]) -> Vec<FileRef> {
    let mut sessions = Vec::new();
    if let Ok(rd) = fs::read_dir(cli) {
        sessions.extend(rd.flatten().filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false) && e.file_name().to_string_lossy().ends_with(".json")).map(|e| e.path()));
    }
    sessions.sort();
    let mut dbs: Vec<PathBuf> = dbs.iter().filter(|p| p.is_file()).cloned().collect();
    dbs.sort();
    dbs.dedup();
    let mut out: Vec<FileRef> = sessions.into_iter().map(|f| FileRef { app: "kiro", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect();
    out.extend(dbs.into_iter().map(|f| super::common::sqlite_ref("kiro", f)));
    out
}

pub fn files() -> Vec<FileRef> {
    files_in(&cli_dir(&home()), &dbs())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    let mut w = vec![(cli_dir(&home()), false)];
    w.extend(dbs().into_iter().filter_map(|p| p.parent().map(|d| (d.to_path_buf(), false))));
    w
}

fn count(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// The first of `names` present in `v`.
fn pick(v: &Value, names: &[&str]) -> Option<u64> {
    names.iter().find_map(|n| v.get(*n).and_then(count))
}

/// Epoch seconds or milliseconds (number or numeric string), or RFC 3339.
fn time_value(v: Option<&Value>) -> Option<i64> {
    let ms = |f: f64| if f.abs() < 1_000_000_000_000.0 { (f * 1000.0) as i64 } else { f as i64 };
    let t = match v? {
        Value::Number(n) => n.as_f64().map(ms),
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s.trim()).ok().map(|d| d.timestamp_millis()).or_else(|| s.trim().parse::<f64>().ok().map(ms)),
        _ => None,
    };
    t.filter(|t| *t > 0)
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn session_of(id: String, project: Option<String>, events: &[Event]) -> Option<Session> {
    let last = events.iter().max_by_key(|e| e.0)?;
    let mut usage = SessionUsage::new();
    for e in events {
        let u = usage.entry(e.1.clone()).or_default();
        u[0] = u[0].saturating_add(e.2);
        u[1] = u[1].saturating_add(e.3);
        u[2] = u[2].saturating_add(e.4);
        u[3] = u[3].saturating_add(e.5);
        u[4] = u[4].saturating_add(e.6);
    }
    Some(Session { tools: Default::default(), id: Some(id), project, title: None, last_ts: last.0, model: last.1.clone(), context: 0, context_window: None, calls: events.len(), usage, branch: None })
}

fn parse_cli(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let h: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let sid = text(h.get("session_id")).or_else(|| file.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "unknown".into());
    let project = text(h.get("cwd")).as_deref().and_then(basename);
    let model = text(h.pointer("/session_state/rts_model_state/model_info/model_id")).unwrap_or_else(|| "auto".into());
    let fallback = mtime(file);
    let mut events = Vec::new();
    let turns = h.pointer("/session_state/conversation_metadata/user_turn_metadatas").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    for (i, t) in turns.iter().enumerate() {
        let (input, output) = (pick(t, &["input_token_count"]).unwrap_or(0), pick(t, &["output_token_count"]).unwrap_or(0));
        if input + output == 0 {
            continue;
        }
        let (cr, cw) = (pick(t, &["cache_read_input_token_count"]).unwrap_or(0), pick(t, &["cache_write_input_token_count"]).unwrap_or(0));
        let ts = time_value(t.get("end_timestamp")).unwrap_or(fallback);
        events.push(Event::new(ts, model.clone(), input, output, cr, cw, 0, 0, format!("kiro:{sid}:{i}")));
    }
    let session = session_of(sid, project.clone(), &events);
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

fn parse_db(file: &Path) -> Result<Parsed, String> {
    let c = sqlite_copy(file)?;
    let has = c.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'conversations_v2'", [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?;
    if has == 0 {
        return Ok(Parsed::default());
    }
    let fallback = mtime(file);
    let mut st = c.prepare("SELECT CAST(key AS TEXT), CAST(conversation_id AS TEXT), CAST(value AS TEXT) FROM conversations_v2 ORDER BY conversation_id").map_err(|e| e.to_string())?;
    let rows: Vec<(Option<String>, Option<String>, Option<String>)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())?.flatten().collect();
    let mut events = Vec::new();
    let mut sessions = Vec::new();
    let mut seen = HashSet::new();
    for (key, cid, value) in rows {
        let (Some(cid), Some(value)) = (cid, value) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&value) else { continue };
        let project = key.as_deref().and_then(basename);
        let model = text(v.pointer("/model_info/model_id")).unwrap_or_else(|| "auto".into());
        let mut mine = Vec::new();
        for (i, turn) in v.get("history").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
            let Some(m) = turn.get("request_metadata").filter(|m| m.is_object()) else { continue };
            // counts flat, else under token_usage / usage
            let nested = m.get("token_usage").or_else(|| m.get("usage")).filter(|n| n.is_object());
            let get = |names: &[&str]| pick(m, names).or_else(|| nested.and_then(|n| pick(n, names))).unwrap_or(0);
            let input = get(&["input_tokens", "uncached_input_tokens", "input_token_count"]);
            let output = get(&["output_tokens", "output_token_count"]);
            if input + output == 0 {
                continue;
            }
            let cr = get(&["cache_read_input_tokens", "cache_read_tokens", "cache_read"]);
            let cw = get(&["cache_write_input_tokens", "cache_write_tokens", "cache_creation_input_tokens", "cache_write"]);
            let ts = time_value(m.get("request_start_timestamp_ms")).or_else(|| time_value(m.get("stream_end_timestamp_ms"))).unwrap_or(fallback);
            let k = format!("kiro:{cid}:{i}");
            if !seen.insert(k.clone()) {
                continue;
            }
            let mut e = Event::new(ts, model.clone(), input, output, cr, cw, 0, 0, k);
            if let Some(p) = &project {
                e = e.with_project(p.clone());
            }
            mine.push(e);
        }
        sessions.extend(session_of(cid, project, &mine));
        events.extend(mine);
    }
    Ok(Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions } })
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    if file.extension().and_then(|e| e.to_str()) == Some("json") {
        parse_cli(file)
    } else {
        parse_db(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn cli() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("kiro").join("cli")
    }
    fn cli_parsed(name: &str) -> Parsed {
        parse(&cli().join(name)).unwrap()
    }
    fn sums(p: &Parsed) -> (u64, u64, u64, u64, u64) {
        p.events.iter().fold((0, 0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5, a.4 + e.7))
    }

    fn db() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("data.sqlite3")).unwrap();
        c.execute_batch("CREATE TABLE conversations_v2 (key TEXT, conversation_id TEXT, value TEXT, created_at INTEGER, updated_at INTEGER, PRIMARY KEY (key, conversation_id));").unwrap();
        let v1 = serde_json::json!({
            "model_info": {"model_id": "claude-opus-4-5"},
            "history": [
                {"request_metadata": {"input_tokens": 1000, "output_tokens": 100, "cache_read_input_tokens": 50, "cache_write_input_tokens": 5, "reasoning_tokens": 7, "request_start_timestamp_ms": A1}},
                {"request_metadata": {"input_tokens": 0, "output_tokens": 0, "response_size": 4000, "user_prompt_length": 80, "context_usage_percentage": 20.0, "request_start_timestamp_ms": A1 + 1000}},
                {"request_metadata": {"token_usage": {"input_token_count": 10, "output_token_count": 2}, "stream_end_timestamp_ms": A1 + 60_000}},
                {"assistant": {"Response": {"content": "no metadata"}}}
            ]
        });
        c.execute("INSERT INTO conversations_v2(key, conversation_id, value) VALUES ('/home/u/dbproj', 'c1', ?1)", [v1.to_string()]).unwrap();
        c.execute("INSERT INTO conversations_v2(key, conversation_id, value) VALUES ('C:\\work\\two', 'c2', 'not json')", []).unwrap();
        drop(c);
        dir
    }
    fn db_parsed(dir: &tempfile::TempDir) -> Parsed {
        let f = files_in(&dir.path().join("none"), &[dir.path().join("data.sqlite3")]).remove(0);
        assert_eq!(f.min_interval_ms, 30_000);
        parse(&f.file).unwrap()
    }

    #[test]
    fn kiro_totals() {
        // the all-zero turn (Auto agent) is not estimated, so it adds nothing
        let a = cli_parsed("sess-a.json");
        assert_eq!(a.events.len(), 2);
        assert_eq!(sums(&a), (300, 130, 400, 20, 0));
        assert_eq!(sums(&cli_parsed("sess-b.json")), (5, 5, 0, 0, 0));
        // SQLite: flat counts, nested token_usage counts; zero and metadata-less turns add nothing; an unsourced reasoning field is ignored
        assert_eq!(sums(&db_parsed(&db())), (1010, 102, 50, 5, 0));
    }

    #[test]
    fn kiro_models_and_times() {
        let a = cli_parsed("sess-a.json");
        assert_eq!(a.events.iter().map(|e| (e.0, e.1.as_str(), e.8.as_str())).collect::<Vec<_>>(), [(A1, "claude-sonnet-4-5", "kiro:kiro-a:0"), (A1 + 300_000, "claude-sonnet-4-5", "kiro:kiro-a:2")]);
        let b = cli_parsed("sess-b.json");
        assert_eq!((b.events[0].0, b.events[0].1.as_str()), (A1 + 3_600_000, "auto"));
        let d = db_parsed(&db());
        assert_eq!(d.events.iter().map(|e| (e.0, e.1.as_str(), e.8.as_str())).collect::<Vec<_>>(), [(A1, "claude-opus-4-5", "kiro:c1:0"), (A1 + 60_000, "claude-opus-4-5", "kiro:c1:2")]);
    }

    #[test]
    fn kiro_projects_and_sessions() {
        let a = cli_parsed("sess-a.json");
        assert_eq!(a.meta.project.as_deref(), Some("kproj"));
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.calls, s.last_ts, s.model.as_str()), (Some("kiro-a"), 2, A1 + 300_000, "claude-sonnet-4-5"));
        assert_eq!(cli_parsed("sess-b.json").meta.project.as_deref(), Some("b"));
        let d = db_parsed(&db());
        assert_eq!(d.meta.sessions.iter().map(|s| (s.id.as_deref(), s.project.as_deref(), s.calls)).collect::<Vec<_>>(), [(Some("c1"), Some("dbproj"), 2)]);
        assert!(d.events.iter().all(|e| e.9 == "dbproj"));
    }

    #[test]
    fn kiro_copied_session_counted_once() {
        assert_eq!(cli_parsed("sess-a.json").events, cli_parsed("sess-a-copy.json").events, "same session id and turn index give the same keys");
    }

    #[test]
    fn kiro_missing_dir_is_empty() {
        let none = tempfile::tempdir().unwrap();
        assert!(files_in(&none.path().join("nope"), &[none.path().join("nope.sqlite3")]).is_empty());
        // the transcript .jsonl beside a header is not a source of its own
        let names: Vec<String> = files_in(&cli(), &[]).iter().map(|f| f.file.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["sess-a-copy.json", "sess-a.json", "sess-b.json"]);
        let junk = none.path().join("data.sqlite3");
        rusqlite::Connection::open(&junk).unwrap().execute_batch("CREATE TABLE other(x)").unwrap();
        assert!(parse(&junk).unwrap().events.is_empty());
        let half = none.path().join("h.json");
        fs::write(&half, "{\"session_id\": \"x\", \"sess").unwrap();
        assert!(parse(&half).is_err(), "half-written: the engine keeps the previous result");
    }

    #[test]
    fn kiro_paths_per_os() {
        let dh = Path::new("/h/.local/share");
        let mac = Path::new("/Users/u/Library/Application Support");
        let c = db_candidates(Some(mac), dh);
        assert_eq!(c, vec![dh.join("kiro-cli").join("data.sqlite3"), mac.join("kiro-cli").join("data.sqlite3")]);
        assert_eq!(db_candidates(Some(dh), dh).len(), 1, "Linux: both are the XDG data home");
        assert_eq!(cli_dir(Path::new("/h")), Path::new("/h").join(".kiro").join("sessions").join("cli"));
    }
}
