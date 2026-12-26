//! Goose: the SQLite store `sessions.db`.
//!
//! Field map (sources: tokscale `sessions/goose.rs` + `scanner.rs` (Goose paths), ccusage `docs/guide/goose/index.md` and
//! `rust/adapters/goose/src/{paths,parser}.rs`):
//! - Database: `$GOOSE_PATH_ROOT/data/sessions/sessions.db` when that variable is an absolute path (then it is the only candidate), else
//!   Windows `%APPDATA%\Block\goose\data\sessions\sessions.db` (`dirs::data_dir()` = Roaming), macOS
//!   `~/Library/Application Support/goose/sessions/sessions.db` (and the older `.../Block/goose/sessions/`), Linux
//!   `<XDG_DATA_HOME or ~/.local/share>/goose/sessions/sessions.db` (and the legacy `.../Block/goose/sessions/`). Every candidate that exists is
//!   read, only through `common::sqlite_copy`, at most every 30 s (longer for a big store, see `common::sqlite_interval_ms`).
//! - Table `sessions`: `id`, `model_config_json` (`{"model_name": ...}`; rows without one are skipped), `created_at` (RFC 3339, `YYYY-MM-DD
//!   HH:MM:SS` or a date, UTC), session totals `accumulated_input_tokens`/`accumulated_output_tokens` (else `input_tokens`/`output_tokens`).
//!   Goose has no cache or reasoning column. tokscale/ccusage book `total - input - output` as reasoning/"residual"; nothing says it is
//!   billed output, so it is not added to output; it is only put in the event's reasoning field, for display.
//! - Table `usage_ledger` (newer Goose): `id`, `session_id`, `created_timestamp` (epoch seconds), `model`, `input_tokens`, `output_tokens`,
//!   `total_tokens`, `cost_source`. A row with a timestamp and `cost_source != 'carried_forward'` is one dated call (model = its `model`, else the
//!   session's). What the ledger does not cover (carried-forward rows, sessions older than the ledger) stays on the session at `created_at`:
//!   remainder = max(session total, all ledger rows) - dated ledger rows, per direction, as tokscale does.
//! - Optional columns used when present: `working_dir` (project = its last folder) and `name` (session title). The sources do not read them.
//! - Dedupe keys: `goose:<session>:<ledger id>` per dated call, `goose:<session>` for the session remainder. Session id = `sessions.id`.

use super::common::{data_home, sqlite_copy};
use super::*;
use std::collections::{HashMap, HashSet};

fn db_candidates(goose_path_root: Option<&str>, data_dir: Option<&Path>, data_home: &Path, home: &Path) -> Vec<PathBuf> {
    if let Some(r) = goose_path_root.map(str::trim).filter(|r| !r.is_empty()).map(PathBuf::from).filter(|r| r.is_absolute()) {
        return vec![r.join("data").join("sessions").join("sessions.db")];
    }
    let mut v = Vec::new();
    if let Some(d) = data_dir {
        v.push(d.join("Block").join("goose").join("data").join("sessions").join("sessions.db"));
        v.push(d.join("goose").join("sessions").join("sessions.db"));
        v.push(d.join("Block").join("goose").join("sessions").join("sessions.db"));
    }
    v.push(data_home.join("goose").join("sessions").join("sessions.db"));
    v.push(data_home.join("Block").join("goose").join("sessions").join("sessions.db"));
    v.push(home.join("AppData").join("Roaming").join("Block").join("goose").join("data").join("sessions").join("sessions.db"));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

fn candidates() -> Vec<PathBuf> {
    db_candidates(std::env::var("GOOSE_PATH_ROOT").ok().as_deref(), dirs::data_dir().as_deref(), &data_home(), &home())
}

fn files_in(candidates: &[PathBuf]) -> Vec<FileRef> {
    let mut dbs: Vec<PathBuf> = candidates.iter().filter(|p| p.is_file()).cloned().collect();
    dbs.sort();
    dbs.dedup();
    dbs.into_iter().map(|f| super::common::sqlite_ref("goose", f)).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&candidates())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    candidates().into_iter().filter_map(|p| p.parent().map(|d| (d.to_path_buf(), false))).collect()
}

fn columns(c: &rusqlite::Connection, table: &str) -> HashSet<String> {
    let Ok(mut st) = c.prepare(&format!("PRAGMA table_info({table})")) else { return HashSet::new() };
    let Ok(rows) = st.query_map([], |r| r.get::<_, String>(1)) else { return HashSet::new() };
    rows.flatten().map(|n| n.to_lowercase()).collect()
}

fn model_name(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    v.get("model_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn created_ms(s: &str) -> i64 {
    let s = s.trim();
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return d.timestamp_millis();
    }
    if let Ok(d) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return d.and_utc().timestamp_millis();
    }
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc().timestamp_millis()).unwrap_or(0)
}

/// Epoch seconds (or milliseconds, when it is already that large) as milliseconds.
fn secs_to_ms(t: i64) -> i64 {
    if t > 100_000_000_000 {
        t
    } else {
        t * 1000
    }
}

#[derive(Default, Clone, Copy)]
struct Sum {
    input: u64,
    output: u64,
}

fn nat(v: Option<i64>) -> u64 {
    v.unwrap_or(0).max(0) as u64
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let c = sqlite_copy(file)?;
    let sc = columns(&c, "sessions");
    if !sc.contains("id") || !sc.contains("model_config_json") {
        return Ok(Parsed::default());
    }
    let col = |name: &str, alt: &str| if sc.contains(name) { name.to_string() } else { alt.to_string() };
    let sql = format!(
        "SELECT CAST(id AS TEXT), model_config_json, {}, {}, {}, {}, {}, {}, {}, {} FROM sessions WHERE model_config_json IS NOT NULL AND TRIM(model_config_json) != ''",
        col("created_at", "NULL"),
        col("input_tokens", "NULL"),
        col("output_tokens", "NULL"),
        col("accumulated_input_tokens", "NULL"),
        col("accumulated_output_tokens", "NULL"),
        col("working_dir", "NULL"),
        col("name", "NULL"),
        col("accumulated_total_tokens", &col("total_tokens", "NULL"))
    );
    struct S {
        id: String,
        model: Option<String>,
        created: i64,
        total: Sum,
        reported_total: u64,
        project: Option<String>,
        title: Option<String>,
    }
    let mut st = c.prepare(&sql).map_err(|e| e.to_string())?;
    let sessions: Vec<S> = st
        .query_map([], |r| {
            let model: Option<String> = r.get(1)?;
            let created: Option<String> = r.get(2)?;
            let (i, o, ai, ao): (Option<i64>, Option<i64>, Option<i64>, Option<i64>) = (r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?);
            let dir: Option<String> = r.get(7)?;
            let name: Option<String> = r.get(8)?;
            let tot: Option<i64> = r.get(9)?;
            Ok(S {
                id: r.get(0)?,
                model: model.as_deref().and_then(model_name),
                created: created.as_deref().map(created_ms).unwrap_or(0),
                total: Sum { input: nat(ai.or(i)), output: nat(ao.or(o)) },
                reported_total: nat(tot),
                project: dir.as_deref().and_then(basename),
                title: name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    // the ledger, when this Goose has one
    let lc = columns(&c, "usage_ledger");
    let has_ledger = ["id", "session_id", "created_timestamp", "model", "input_tokens", "output_tokens"].iter().all(|n| lc.contains(*n));
    let mut all: HashMap<String, Sum> = HashMap::new();
    let mut dated: HashMap<String, Sum> = HashMap::new();
    let mut events: Vec<Event> = Vec::new();
    // per session: (events, newest time, its model, per-model usage), filled as events are pushed
    let mut agg: HashMap<String, (usize, i64, String, SessionUsage)> = HashMap::new();
    let mut note = |sid: &str, ts: i64, model: &str, input: u64, output: u64| {
        let a = agg.entry(sid.to_string()).or_insert_with(|| (0, i64::MIN, String::new(), SessionUsage::new()));
        a.0 += 1;
        if ts >= a.1 {
            a.1 = ts;
            a.2 = model.to_string();
        }
        let u = a.3.entry(model.to_string()).or_default();
        u[0] = u[0].saturating_add(input);
        u[1] = u[1].saturating_add(output);
    };
    let by_id: HashMap<&str, &S> = sessions.iter().map(|s| (s.id.as_str(), s)).collect();
    if has_ledger {
        let cost_source = if lc.contains("cost_source") { "cost_source" } else { "NULL" };
        let total_col = if lc.contains("total_tokens") { "total_tokens" } else { "NULL" };
        let sql = format!("SELECT id, CAST(session_id AS TEXT), created_timestamp, model, input_tokens, output_tokens, {cost_source}, {total_col} FROM usage_ledger ORDER BY id");
        let mut st = c.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<i64>>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, Option<i64>>(7)?)))
            .map_err(|e| e.to_string())?;
        for (id, sid, ts, model, i, o, source, tot) in rows.flatten() {
            let Some(s) = sid.as_deref().and_then(|sid| by_id.get(sid)) else { continue };
            let (i, o) = (nat(i), nat(o));
            if i + o == 0 {
                continue;
            }
            let a = all.entry(s.id.clone()).or_default();
            a.input += i;
            a.output += o;
            let ts = ts.unwrap_or(0);
            if ts <= 0 || source.as_deref() == Some("carried_forward") {
                continue;
            }
            let Some(model) = model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).or_else(|| s.model.clone()) else { continue };
            let d = dated.entry(s.id.clone()).or_default();
            d.input += i;
            d.output += o;
            let ms = secs_to_ms(ts);
            note(&s.id, ms, &model, i, o);
            // the gap to the reported total is shown as reasoning, informational only (never priced or counted)
            let gap = nat(tot).saturating_sub(i + o);
            let mut e = Event::new(ms, model, i, o, 0, 0, 0, gap, format!("goose:{}:{id}", s.id));
            if let Some(p) = &s.project {
                e = e.with_project(p.clone());
            }
            events.push(e);
        }
    }
    for s in &sessions {
        let Some(model) = s.model.clone() else { continue };
        let (mut input, mut output) = (s.total.input, s.total.output);
        if has_ledger {
            let a = all.get(&s.id).copied().unwrap_or_default();
            let d = dated.get(&s.id).copied().unwrap_or_default();
            input = input.max(a.input).saturating_sub(d.input);
            output = output.max(a.output).saturating_sub(d.output);
        }
        if input + output == 0 {
            continue;
        }
        note(&s.id, s.created, &model, input, output);
        // with a ledger the dated calls already carry their own gaps; the session's would count them a second time
        let gap = if has_ledger { 0 } else { s.reported_total.saturating_sub(s.total.input + s.total.output) };
        let mut e = Event::new(s.created, model, input, output, 0, 0, 0, gap, format!("goose:{}", s.id));
        if let Some(p) = &s.project {
            e = e.with_project(p.clone());
        }
        events.push(e);
    }
    let mut out: Vec<Session> = sessions
        .iter()
        .filter_map(|s| {
            let (calls, last_ts, model, usage) = agg.get(&s.id)?;
            Some(Session { tools: Default::default(), id: Some(s.id.clone()), project: s.project.clone(), title: s.title.clone(), last_ts: *last_ts, model: model.clone(), context: 0, context_window: None, calls: *calls, usage: usage.clone(), branch: None })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions: out } })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn db() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("sessions.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, name TEXT, working_dir TEXT, model_config_json TEXT, provider_name TEXT, created_at TEXT,
               total_tokens INTEGER, input_tokens INTEGER, output_tokens INTEGER,
               accumulated_total_tokens INTEGER, accumulated_input_tokens INTEGER, accumulated_output_tokens INTEGER);
             CREATE TABLE usage_ledger (id INTEGER PRIMARY KEY AUTOINCREMENT, session_id TEXT, created_timestamp INTEGER, model TEXT,
               input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER, cost_source TEXT);
             INSERT INTO sessions VALUES ('s1','Chat one','/home/u/g1','{\"model_name\":\"claude-sonnet-4-5\",\"context_limit\":200000}','anthropic','2025-11-30T10:00:00Z',1500,900,150,1500,1000,200);
             INSERT INTO sessions VALUES ('s2','','C:\\work\\g2','{\"model_name\":\"gpt-5\"}','openai','2025-11-30 11:00:00',60,50,10,NULL,NULL,NULL);
             INSERT INTO sessions VALUES ('s3','','','NULL','x','2025-11-30',5,5,5,5,5,5);
             INSERT INTO sessions VALUES ('s4','','','{\"model_name\":\"gpt-5\"}','openai','2025-11-30',0,0,0,0,0,0);
             INSERT INTO usage_ledger(session_id, created_timestamp, model, input_tokens, output_tokens, total_tokens, cost_source) VALUES
               ('s1', 1764496800, 'claude-sonnet-4-5', 400, 80, 500, NULL),
               ('s1', 1764497100, NULL, 300, 60, 360, 'recorded'),
               ('s1', 1764497400, 'claude-sonnet-4-5', 100, 20, 120, 'carried_forward'),
               ('s9', 1764497400, 'gpt-5', 7, 7, 14, NULL);",
        )
        .unwrap();
        drop(c);
        dir
    }

    fn parsed(dir: &tempfile::TempDir) -> Parsed {
        let f = files_in(&[dir.path().join("sessions.db")]).remove(0);
        assert_eq!(f.min_interval_ms, 30_000);
        parse(&f.file).unwrap()
    }

    #[test]
    fn goose_totals() {
        let dir = db();
        let p = parsed(&dir);
        // s1: dated calls 400+300 in / 80+60 out, and what they do not cover (1000-700 in, 200-140 out) on the session; s2: the plain columns
        let s = p.events.iter().fold((0, 0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5, a.4 + e.7));
        // reasoning: only the dated call's own 500 - 400 - 80 gap; the session's 1500 - 1000 - 200 is not added again with a ledger
        assert_eq!(s, (1000 + 50, 200 + 10, 0, 0, 20), "the gap is display-only reasoning, not in output");
    }

    #[test]
    fn goose_models_and_times() {
        let dir = db();
        let p = parsed(&dir);
        let mut v: Vec<(i64, &str, &str)> = p.events.iter().map(|e| (e.0, e.1.as_str(), e.8.as_str())).collect();
        v.sort();
        assert_eq!(
            v,
            [
                (A1, "claude-sonnet-4-5", "goose:s1"), // the remainder sits at created_at, the same second as the first call
                (A1, "claude-sonnet-4-5", "goose:s1:1"),
                (A1 + 300_000, "claude-sonnet-4-5", "goose:s1:2"), // model from model_config_json
                (A1 + 3_600_000, "gpt-5", "goose:s2"),
            ]
        );
    }

    #[test]
    fn goose_projects_and_sessions() {
        let dir = db();
        let p = parsed(&dir);
        let s: Vec<_> = p.meta.sessions.iter().map(|s| (s.id.as_deref(), s.project.as_deref(), s.title.as_deref(), s.calls)).collect();
        assert_eq!(s, [(Some("s1"), Some("g1"), Some("Chat one"), 3), (Some("s2"), Some("g2"), None, 1)]);
        assert!(p.events.iter().filter(|e| e.8.starts_with("goose:s1")).all(|e| e.9 == "g1"));
    }

    #[test]
    fn goose_without_ledger_table() {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("sessions.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, model_config_json TEXT, provider_name TEXT, created_at TEXT, input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER);
             INSERT INTO sessions VALUES ('a','{\"model_name\":\"gpt-5\"}','openai','2025-11-30',12,3,20);",
        )
        .unwrap();
        drop(c);
        let p = parsed(&dir);
        assert_eq!(p.events.len(), 1);
        assert_eq!((p.events[0].0, p.events[0].2, p.events[0].3), (1_764_460_800_000, 12, 3));
        assert_eq!(p.events[0].7, 5, "no ledger: the session's 20 - 12 - 3 gap is the display-only reasoning");
        assert!(p.events[0].9.is_empty());
    }

    #[test]
    fn goose_missing_dir_is_empty() {
        let none = tempfile::tempdir().unwrap();
        assert!(files_in(&[none.path().join("nope").join("sessions.db")]).is_empty());
        assert!(files_in(&[]).is_empty());
        // a file that is not a Goose db is no data, not a panic
        let junk = none.path().join("sessions.db");
        rusqlite::Connection::open(&junk).unwrap().execute_batch("CREATE TABLE other(x)").unwrap();
        assert!(parse(&junk).unwrap().events.is_empty());
    }

    #[test]
    fn goose_paths_per_os() {
        let (h, dh) = (Path::new("/h"), Path::new("/h/.local/share"));
        let tail = |p: &PathBuf, n: usize| p.components().rev().take(n).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
        // Windows: dirs::data_dir() is %APPDATA% (Roaming)
        let roaming = Path::new("C:/Users/u/AppData/Roaming");
        let w = db_candidates(None, Some(roaming), dh, h);
        assert_eq!(w[0], roaming.join("Block").join("goose").join("data").join("sessions").join("sessions.db"));
        // macOS: Application Support is data_dir()
        let mac = Path::new("/Users/u/Library/Application Support");
        assert_eq!(tail(&db_candidates(None, Some(mac), dh, h)[1], 4), "Application Support/goose/sessions/sessions.db");
        // Linux: data_dir() equals the XDG data home, so the duplicates collapse
        let l = db_candidates(None, Some(dh), dh, h);
        assert!(l.contains(&dh.join("goose").join("sessions").join("sessions.db")));
        assert_eq!(l.iter().collect::<HashSet<_>>().len(), l.len());
        // GOOSE_PATH_ROOT (absolute) is authoritative; a relative one is ignored
        let abs = std::env::temp_dir().join("g");
        assert_eq!(db_candidates(abs.to_str(), Some(roaming), dh, h), vec![abs.join("data").join("sessions").join("sessions.db")]);
        assert_eq!(db_candidates(Some("rel"), None, dh, h).len(), 3);
    }
}
