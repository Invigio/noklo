//! OpenCode: SQLite store `opencode*.db` and the older one-JSON-file-per-message store `storage/message/<session>/<id>.json`.
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/{opencode,opencode_schema}.rs`, ccusage
//! `rust/adapters/opencode/src/{paths,parser,loader/*}.rs`):
//! - Root: `$OPENCODE_DATA_DIR` (ccusage; one or a comma-separated list) else `<XDG_DATA_HOME or ~/.local/share>/opencode` (on every OS).
//! - SQLite: `opencode.db` and channel builds `opencode-<channel>.db` in the root. Two generations, both read when present:
//!   v2 `session_message` (`type = 'assistant'`; payload has no `role`, model nested as `model:{id,providerID}`), joined to
//!   `session_v2` or `session`; v1 `message` (payload `role == "assistant"`), joined to `session`. Row = `id, session_id, data(JSON)`,
//!   optional `time_created`. Only payloads with a `tokens` object count. The db is only read through `common::sqlite_copy`.
//! - Payload: `id`, `modelID` (or `model.id`), `tokens {input, output, reasoning, cache {read, write}}`, `time.created` (ms),
//!   `path.root`. `reasoning` is its own counter beside `output` (not inside it): tokscale adds it as a separate bucket, ccusage as extra
//!   tokens, and tokscale's v2 fixture has output 20 / reasoning 23, which a subset cannot be. It is billed as output, so
//!   output = output + reasoning here and reasoning stays for display only. Any `cost` is ignored.
//!   Differs from tokscale (drops a message whose `cache` object is missing or partial): a missing cache counts as 0 here, as in ccusage.
//! - Project / session: `session.directory` (else the payload's `path.root`), shown as its last folder name; session id = row `session_id`
//!   (JSON: `sessionID`, else the folder name). One db holds many projects, so events carry `with_project` and `Meta.sessions` is filled.
//! - Dedupe key `opencode:<embedded payload id>` (row id if the payload has none; JSON without id: `opencode:json:<session>/<file stem>`).
//!   Embedded ids survive forks and the JSON -> SQLite migration, so a message copied into another session, or present in both stores,
//!   has one key and is counted once (inside a file here, across files by the key).

use super::common::{data_home, sqlite_copy, sqlite_ref};
use super::*;
use std::collections::{HashMap, HashSet};

fn roots_from(data_dir: Option<&str>, data_home: &Path) -> Vec<PathBuf> {
    match data_dir.filter(|s| !s.trim().is_empty()) {
        Some(d) => d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect(),
        None => vec![data_home.join("opencode")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("OPENCODE_DATA_DIR").ok().as_deref(), &data_home())
}

/// `opencode.db` or a channel build `opencode-<channel>.db`.
fn is_db_name(n: &str) -> bool {
    n == "opencode.db" || (n.starts_with("opencode-") && n.ends_with(".db") && n["opencode-".len()..n.len() - 3].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut dbs = Vec::new();
    let mut jsons = Vec::new();
    for root in roots {
        if let Ok(rd) = fs::read_dir(root) {
            dbs.extend(rd.flatten().filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false) && is_db_name(&e.file_name().to_string_lossy())).map(|e| e.path()));
        }
        walk(&root.join("storage").join("message"), &|n| n.ends_with(".json"), &mut jsons);
    }
    dbs.sort();
    dbs.dedup();
    jsons.sort();
    jsons.dedup();
    let mut out: Vec<FileRef> = dbs.into_iter().map(|f| sqlite_ref("opencode", f)).collect();
    out.extend(jsons.into_iter().map(|f| FileRef { app: "opencode", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }));
    out
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

/// The root itself (its db files) and the JSON message store; not the rest of the root recursively (`snapshot/` holds
/// git stores with many folders, which would use up Linux's inotify watches).
fn watch_in(roots: &[PathBuf]) -> Vec<(PathBuf, bool)> {
    roots.iter().flat_map(|r| [(r.clone(), false), (r.join("storage").join("message"), true)]).collect()
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    watch_in(&roots())
}

/// One assistant message's usage.
struct Msg {
    id: Option<String>,
    model: String,
    ts: i64,
    /// input, output, cache read, cache write, reasoning
    t: (u64, u64, u64, u64, u64),
    root: Option<String>,
}

fn count(v: Option<&Value>) -> u64 {
    v.and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// An assistant payload with usage. `role_required`: JSON files and v1 rows must say `assistant`; v2 rows have no role (the SQL type picks them).
fn from_payload(v: &Value, role_required: bool, fallback_ts: i64) -> Option<Msg> {
    match v.get("role").and_then(Value::as_str) {
        Some(r) if r != "assistant" => return None,
        None if role_required => return None,
        _ => {}
    }
    let t = v.get("tokens").filter(|t| t.is_object())?;
    let cache = t.get("cache");
    let t = (count(t.get("input")), count(t.get("output")), count(cache.and_then(|c| c.get("read"))), count(cache.and_then(|c| c.get("write"))), count(t.get("reasoning")));
    if t == (0, 0, 0, 0, 0) {
        return None;
    }
    let model = text(v, "modelID").or_else(|| v.get("model").and_then(|m| m.as_str().or_else(|| text(m, "id").or_else(|| text(m, "modelID")))))?;
    let created = v.get("time").and_then(|t| t.get("created")).and_then(|c| c.as_f64()).filter(|c| *c > 0.0).map(|c| c as i64);
    Some(Msg {
        id: text(v, "id").map(str::to_string),
        model: model.to_string(),
        ts: created.unwrap_or(fallback_ts),
        t,
        root: v.get("path").and_then(|p| text(p, "root")).map(str::to_string),
    })
}

fn project_name(dir: Option<&str>) -> Option<String> {
    dir.and_then(basename)
}

fn event(m: &Msg, key: String, project: Option<&str>) -> Event {
    let e = Event::new(m.ts, m.model.clone(), m.t.0, m.t.1.saturating_add(m.t.4), m.t.2, m.t.3, 0, m.t.4, key);
    match project {
        Some(p) => e.with_project(p),
        None => e,
    }
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn tables(c: &rusqlite::Connection) -> Result<HashSet<String>, String> {
    let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

fn columns(c: &rusqlite::Connection, table: &str) -> HashSet<String> {
    let Ok(mut st) = c.prepare(&format!("PRAGMA table_info({table})")) else { return HashSet::new() };
    let Ok(rows) = st.query_map([], |r| r.get::<_, String>(1)) else { return HashSet::new() };
    rows.flatten().map(|n| n.to_lowercase()).collect()
}

/// (id, session_id, payload, directory, title, time_created) rows of one message table, joined to whichever session tables exist.
type Row = (String, String, String, Option<String>, Option<String>, Option<i64>);

fn read_rows(c: &rusqlite::Connection, tables: &HashSet<String>, table: &str, typed: bool) -> Result<Vec<Row>, String> {
    let cols = columns(c, table);
    if !(cols.contains("id") && cols.contains("session_id") && cols.contains("data")) {
        return Ok(Vec::new());
    }
    let (mut dirs, mut titles, mut joins) = (Vec::new(), Vec::new(), String::new());
    for (i, st) in ["session_v2", "session"].iter().filter(|t| tables.contains(**t)).enumerate() {
        let sc = columns(c, st);
        if !sc.contains("id") {
            continue;
        }
        joins.push_str(&format!(" LEFT JOIN {st} s{i} ON s{i}.id = m.session_id"));
        if sc.contains("directory") {
            dirs.push(format!("NULLIF(s{i}.directory, '')"));
        }
        if sc.contains("title") {
            titles.push(format!("NULLIF(s{i}.title, '')"));
        }
    }
    let pick = |mut v: Vec<String>| match v.len() {
        0 => "NULL".to_string(),
        1 => v.remove(0),
        _ => format!("COALESCE({})", v.join(", ")),
    };
    let time = if cols.contains("time_created") { "m.time_created" } else { "NULL" };
    let filter = if typed && cols.contains("type") { " WHERE m.type = 'assistant'" } else { "" };
    let sql = format!("SELECT CAST(m.id AS TEXT), CAST(m.session_id AS TEXT), CAST(m.data AS TEXT), {}, {}, {time} FROM {table} m{joins}{filter} ORDER BY m.id", pick(dirs), pick(titles));
    let mut st = c.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

fn parse_db(file: &Path) -> Result<Parsed, String> {
    parse_db_as(file, "opencode")
}

/// The message-table reader for a database in OpenCode's schema; dedupe keys are `<app>:<embedded id>` (Kilo CLI uses it as `kilo`).
pub(super) fn parse_db_as(file: &Path, app: &str) -> Result<Parsed, String> {
    let c = sqlite_copy(file)?;
    let tables = tables(&c)?;
    let fallback = mtime(file);
    let mut rows = Vec::new();
    // v2 first, then v1: the first copy of an embedded id wins
    for (t, typed) in [("session_message", true), ("message", false)] {
        if tables.contains(t) {
            rows.extend(read_rows(&c, &tables, t, typed)?.into_iter().map(|r| (r, !typed)));
        }
    }
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    let mut sessions: HashMap<String, Session> = HashMap::new();
    for ((row_id, sid, data, dir, title, created), role_required) in rows {
        let Ok(v) = serde_json::from_str::<Value>(&data) else { continue };
        let ts_fallback = created.filter(|t| *t > 0).unwrap_or(fallback);
        let Some(m) = from_payload(&v, role_required, ts_fallback) else { continue };
        let key = format!("{app}:{}", m.id.clone().unwrap_or(row_id));
        if !seen.insert(key.clone()) {
            continue;
        }
        let project = project_name(dir.as_deref().or(m.root.as_deref()));
        events.push(event(&m, key, project.as_deref()));
        let s = sessions.entry(sid.clone()).or_insert_with(|| Session { tools: Default::default(), id: Some(sid), ..Session::default() });
        s.calls += 1;
        let su = s.usage.entry(m.model.clone()).or_default();
        su[0] = su[0].saturating_add(m.t.0);
        su[1] = su[1].saturating_add(m.t.1.saturating_add(m.t.4));
        su[2] = su[2].saturating_add(m.t.2);
        su[3] = su[3].saturating_add(m.t.3);
        if project.is_some() {
            s.project = project;
        }
        if title.is_some() {
            s.title = title;
        }
        if m.ts >= s.last_ts {
            s.last_ts = m.ts;
            s.model = m.model.clone();
            s.context = m.t.0 + m.t.2;
        }
    }
    let mut sessions: Vec<Session> = sessions.into_values().collect();
    sessions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions } })
}

fn parse_json(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let text_ = String::from_utf8_lossy(&bytes);
    let v: Value = serde_json::from_str(text_.strip_prefix('\u{feff}').unwrap_or(&text_)).map_err(|e| e.to_string())?;
    let Some(m) = from_payload(&v, true, mtime(file)) else { return Ok(Parsed::default()) };
    let folder = file.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    let sid = text(&v, "sessionID").map(str::to_string).or(folder).unwrap_or_else(|| "unknown".into());
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("unknown");
    let key = format!("opencode:{}", m.id.clone().unwrap_or_else(|| format!("json:{sid}/{stem}")));
    let project = project_name(m.root.as_deref());
    let session = Session { tools: Default::default(), id: Some(sid), project: project.clone(), title: None, last_ts: m.ts, model: m.model.clone(), context: m.t.0 + m.t.2, context_window: None, calls: 1, usage: Default::default(), branch: None };
    Ok(Parsed { events: vec![event(&m, key, None)], meta: Meta { project, session: Some(session), codex_limits: None, sessions: Vec::new() } })
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    if file.extension().and_then(|e| e.to_str()) == Some("db") {
        parse_db(file)
    } else {
        parse_json(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z
    const A2: i64 = A1 + 300_000;
    const B1: i64 = A1 + 3_600_000;
    const C1: i64 = A1 + 7_200_000;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("opencode")
    }

    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for e in fs::read_dir(from).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                copy_tree(&p, &to.join(e.file_name()));
            } else {
                fs::copy(&p, to.join(e.file_name())).unwrap();
            }
        }
    }

    fn msg(id: &str, role: &str, model: &str, t: (i64, i64, i64, i64, i64), created: i64) -> String {
        format!(
            r#"{{"id":"{id}","role":"{role}","modelID":"{model}","providerID":"x","cost":9.9,"time":{{"created":{created}}},"tokens":{{"input":{},"output":{},"reasoning":{},"cache":{{"read":{},"write":{}}}}}}}"#,
            t.0, t.1, t.2, t.3, t.4
        )
    }

    /// A root with the JSON store copied from the fixture, `opencode.db` (v1 tables) and `opencode-beta.db` (v2 tables).
    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        copy_tree(&fixture().join("storage"), &dir.path().join("storage"));
        let c = rusqlite::Connection::open(dir.path().join("opencode.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE session(id TEXT PRIMARY KEY, directory TEXT, title TEXT, time_updated INTEGER);
             CREATE TABLE message(id TEXT PRIMARY KEY, session_id TEXT, time_created INTEGER, data TEXT);
             INSERT INTO session VALUES ('ses_a','/home/u/proj-a','Fix bug',1),('ses_b','C:\\work\\proj-b','',1);",
        )
        .unwrap();
        let ins = |id: &str, ses: &str, data: String| {
            c.execute("INSERT INTO message(id, session_id, time_created, data) VALUES (?1, ?2, 0, ?3)", rusqlite::params![id, ses, data]).unwrap();
        };
        ins("row_a1", "ses_a", msg("msg_a1", "assistant", "claude-sonnet-4-5", (100, 50, 10, 400, 20), A1));
        ins("row_a2", "ses_a", msg("msg_a2", "assistant", "gpt-5", (200, 80, 0, 0, 0), A2));
        ins("row_au", "ses_a", r#"{"id":"msg_au","role":"user","time":{"created":1}}"#.into());
        ins("row_a4", "ses_a", r#"{"id":"msg_a4","role":"assistant","modelID":"gpt-5","time":{"created":1}}"#.into());
        ins("row_b1", "ses_b", msg("msg_b1", "assistant", "claude-sonnet-4-5", (300, 30, 5, 100, 0), B1));
        // a fork of ses_a: the same message (same embedded id) copied into ses_b under a new row id
        ins("row_fork", "ses_b", msg("msg_a2", "assistant", "gpt-5", (200, 80, 0, 0, 0), A2));
        drop(c);
        let c = rusqlite::Connection::open(dir.path().join("opencode-beta.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE session_v2(id TEXT PRIMARY KEY, directory TEXT, title TEXT, time_updated INTEGER);
             CREATE TABLE session_message(id TEXT PRIMARY KEY, session_id TEXT, type TEXT, time_created INTEGER, data TEXT);
             INSERT INTO session_v2 VALUES ('ses_c','/home/u/proj-c','V2 chat',1);
             INSERT INTO session_message VALUES ('sm_c1','ses_c','assistant',0,
               '{\"id\":\"msg_c1\",\"model\":{\"id\":\"kimi-k2\",\"providerID\":\"moonshot\"},\"time\":{\"created\":1764504000000},\"tokens\":{\"input\":50,\"output\":5,\"reasoning\":0,\"cache\":{\"read\":7,\"write\":1}}}');
             INSERT INTO session_message VALUES ('sm_cu','ses_c','user',0,'{\"id\":\"msg_cu\",\"time\":{\"created\":1}}');",
        )
        .unwrap();
        dir
    }

    /// Every event of every file, one per key (what the engine's dedupe leaves).
    fn counted(dir: &Path) -> Vec<Event> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for f in files_in(&[dir.to_path_buf()]) {
            for e in parse(&f.file).unwrap().events {
                if seen.insert(e.8.clone()) {
                    out.push(e);
                }
            }
        }
        out
    }

    #[test]
    fn opencode_totals() {
        let dir = root();
        let ev = counted(dir.path());
        assert_eq!(ev.len(), 5, "a1 (also a JSON file), a2 (forked), b1, c1, j1");
        let sum = |f: fn(&Event) -> u64| ev.iter().map(f).sum::<u64>();
        assert_eq!((sum(|e| e.2), sum(|e| e.3), sum(|e| e.4), sum(|e| e.5), sum(|e| e.7)), (661, 183, 510, 25, 16));
        assert_eq!(sum(|e| e.6), 0);
    }

    #[test]
    fn opencode_models_and_times() {
        let dir = root();
        let ev = counted(dir.path());
        let by = |k: &str| ev.iter().find(|e| e.8 == format!("opencode:{k}")).unwrap_or_else(|| panic!("no {k}"));
        assert_eq!((by("msg_a1").0, by("msg_a1").1.as_str()), (A1, "claude-sonnet-4-5"));
        assert_eq!((by("msg_a2").0, by("msg_a2").1.as_str()), (A2, "gpt-5"));
        assert_eq!((by("msg_c1").0, by("msg_c1").1.as_str()), (C1, "kimi-k2"));
        assert_eq!((by("msg_c1").2, by("msg_c1").3, by("msg_c1").4, by("msg_c1").5), (50, 5, 7, 1));
        assert_eq!(by("msg_j1").1, "claude-haiku-4-5");
        assert!(ev.iter().all(|e| e.8.starts_with("opencode:")));
    }

    #[test]
    fn opencode_projects_and_sessions() {
        let dir = root();
        let files = files_in(&[dir.path().to_path_buf()]);
        let db = files.iter().find(|f| f.file.ends_with("opencode.db")).unwrap();
        assert_eq!(db.min_interval_ms, 30_000);
        let p = parse(&db.file).unwrap();
        assert!(p.events.iter().filter(|e| e.8 == "opencode:msg_a1").all(|e| e.9 == "proj-a"));
        assert!(p.events.iter().filter(|e| e.8 == "opencode:msg_b1").all(|e| e.9 == "proj-b"), "Windows path: last folder");
        assert_eq!(p.meta.sessions.len(), 2);
        let a = p.meta.sessions.iter().find(|s| s.id.as_deref() == Some("ses_a")).unwrap();
        assert_eq!((a.project.as_deref(), a.title.as_deref(), a.calls, a.last_ts, a.model.as_str()), (Some("proj-a"), Some("Fix bug"), 2, A2, "gpt-5"));
        assert_eq!(a.context, 200);
        let v2 = parse(&files.iter().find(|f| f.file.ends_with("opencode-beta.db")).unwrap().file).unwrap();
        assert_eq!(v2.meta.sessions.len(), 1);
        assert_eq!((v2.meta.sessions[0].id.as_deref(), v2.meta.sessions[0].project.as_deref(), v2.meta.sessions[0].title.as_deref()), (Some("ses_c"), Some("proj-c"), Some("V2 chat")));
        let j = parse(&files.iter().find(|f| f.file.ends_with("msg_j1.json")).unwrap().file).unwrap();
        assert_eq!(j.meta.project.as_deref(), Some("proj-j"));
        assert_eq!(j.meta.session.unwrap().id.as_deref(), Some("ses_j"));
    }

    #[test]
    fn opencode_fork_counted_once() {
        let dir = root();
        let files = files_in(&[dir.path().to_path_buf()]);
        let p = parse(&files.iter().find(|f| f.file.ends_with("opencode.db")).unwrap().file).unwrap();
        assert_eq!(p.events.iter().filter(|e| e.8 == "opencode:msg_a2").count(), 1);
        // the JSON copy of a1 carries the same key as the SQLite row, so the pair is one message
        let all: Vec<Event> = files.iter().flat_map(|f| parse(&f.file).unwrap().events).collect();
        assert_eq!(all.iter().filter(|e| e.8 == "opencode:msg_a1").count(), 2);
        assert_eq!(counted(dir.path()).iter().filter(|e| e.8 == "opencode:msg_a1").count(), 1);
    }

    #[test]
    fn opencode_missing_dir_is_empty() {
        assert!(files_in(&[fixture().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let h = Path::new("/h");
        assert_eq!(roots_from(None, h), vec![h.join("opencode")]);
        assert_eq!(roots_from(Some("/a, /b"), h), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(roots_from(Some(" "), h), vec![h.join("opencode")]);
    }

    #[test]
    fn opencode_watch_is_narrow() {
        let r = PathBuf::from("/d/opencode");
        assert_eq!(watch_in(std::slice::from_ref(&r)), vec![(r.clone(), false), (r.join("storage").join("message"), true)]);
    }
}
