//! Cursor IDE: local SQLite store `<user dir>/globalStorage/state.vscdb` (`cursorDiskKV`).
//!
//! Reads ONLY `composerData:` (session metadata) and `bubbleId:` (message records with `tokenCount`) ranges.
//! NEVER queries `cursorAuth/*` or any token/credential tables. Zero browser cookies, zero text-length estimation:
//! bubbles whose `tokenCount` is missing or all zero are skipped.

use super::common::{sqlite_copy, sqlite_ref};
use super::*;
use std::collections::{HashMap, HashSet};

/// Databases larger than this are opened read-only directly instead of copied into cache.
const MAX_COPY_BYTES: u64 = 128 * 1024 * 1024;

fn dbs_from(env_override: Option<&str>, config_dir: Option<&Path>, data_dir: Option<&Path>, home: &Path) -> Vec<PathBuf> {
    if let Some(d) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
        return d
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .map(|p| if p.extension().is_some() { p } else { p.join("User").join("globalStorage").join("state.vscdb") })
            .collect();
    }
    let mut v = Vec::new();
    for base in [config_dir, data_dir].into_iter().flatten() {
        v.push(base.join("Cursor").join("User").join("globalStorage").join("state.vscdb"));
    }
    v.push(home.join("Library").join("Application Support").join("Cursor").join("User").join("globalStorage").join("state.vscdb"));
    v.push(home.join(".config").join("Cursor").join("User").join("globalStorage").join("state.vscdb"));
    v.push(home.join("AppData").join("Roaming").join("Cursor").join("User").join("globalStorage").join("state.vscdb"));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

fn candidates() -> Vec<PathBuf> {
    dbs_from(
        std::env::var("CURSOR_DATA_DIR").ok().as_deref(),
        dirs::config_dir().as_deref(),
        dirs::data_dir().as_deref(),
        &home(),
    )
}

pub fn files() -> Vec<FileRef> {
    let mut dbs: Vec<PathBuf> = candidates().into_iter().filter(|p| p.is_file()).collect();
    dbs.sort();
    dbs.dedup();
    dbs.into_iter().map(|f| sqlite_ref("cursor", f)).collect()
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    candidates().into_iter().filter_map(|p| p.parent().map(|d| (d.to_path_buf(), false))).collect()
}

struct ComposerMeta {
    title: Option<String>,
    model: Option<String>,
    ts: i64,
    ctx_window: Option<u64>,
    project: Option<String>,
}

fn num(v: Option<&Value>) -> u64 {
    v.and_then(|x| x.as_u64().or_else(|| x.as_f64().filter(|f| f.is_finite()).map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn ts_ms(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f <= 0.0 {
                0
            } else if f < 1e11 {
                (f * 1000.0) as i64
            } else {
                f as i64
            }
        }
        Some(Value::String(s)) => chrono::DateTime::parse_from_rfc3339(s.trim()).ok().map(|d| d.timestamp_millis()).unwrap_or(0),
        _ => 0,
    }
}

fn db_size(file: &Path) -> u64 {
    let wal = PathBuf::from(format!("{}-wal", file.to_string_lossy()));
    let s = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    s(file).saturating_add(s(&wal))
}

fn parse_conn(c: &rusqlite::Connection, fallback_ts: i64) -> Result<Parsed, String> {
    let has: i64 = c
        .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'cursorDiskKV'", [], |r| r.get(0))
        .unwrap_or(0);
    if has == 0 {
        return Ok(Parsed::default());
    }
    let mut composers: HashMap<String, ComposerMeta> = HashMap::new();
    if let Ok(mut st) = c.prepare("SELECT key, CAST(value AS TEXT) FROM cursorDiskKV WHERE key >= 'composerData:' AND key < 'composerData;'") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))) {
            for (k, val) in rows.flatten() {
                let Some(cid) = k.strip_prefix("composerData:") else { continue };
                let Some(val) = val else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&val) else { continue };
                let ts = ts_ms(v.get("lastUpdatedAt")).max(ts_ms(v.get("createdAt")));
                let model = v.pointer("/modelConfig/modelName").and_then(Value::as_str).or_else(|| text(&v, "model")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                let project = text(&v, "workspacePath").or_else(|| v.pointer("/workspaceIdentifier/uri/path").and_then(Value::as_str)).and_then(basename);
                composers.insert(
                    cid.to_string(),
                    ComposerMeta {
                        title: text(&v, "name").map(str::to_string),
                        model,
                        ts,
                        ctx_window: v.get("contextTokenLimit").and_then(Value::as_u64).filter(|n| *n > 0),
                        project,
                    },
                );
            }
        }
    }

    let mut events = Vec::new();
    let mut sessions: HashMap<String, Session> = HashMap::new();
    let mut seen = HashSet::new();
    let mut st = c
        .prepare("SELECT key, CAST(value AS TEXT) FROM cursorDiskKV WHERE key >= 'bubbleId:' AND key < 'bubbleId;'")
        .map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))).map_err(|e| e.to_string())?;
    for (k, val) in rows.flatten() {
        let Some(rest) = k.strip_prefix("bubbleId:") else { continue };
        let Some((cid, bid)) = rest.split_once(':') else { continue };
        let Some(val) = val else { continue };
        // Quick skip: most bubbles have empty/zero tokenCount
        if !val.contains("\"tokenCount\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&val) else { continue };
        let Some(tc) = v.get("tokenCount").filter(|t| t.is_object()) else { continue };
        let inp = num(tc.get("inputTokens"));
        let out = num(tc.get("outputTokens"));
        let cr = num(tc.get("cachedTokens").or_else(|| tc.get("cacheReadInputTokens")));
        let cw = num(tc.get("cacheWriteInputTokens"));
        if inp == 0 && out == 0 && cr == 0 && cw == 0 {
            continue;
        }
        let comp = composers.get(cid);
        let model = v
            .pointer("/modelInfo/modelName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| comp.and_then(|m| m.model.clone()))
            .unwrap_or_else(|| "cursor-unknown".to_string());
        let ts = match ts_ms(v.get("createdAt")).max(ts_ms(v.pointer("/timingInfo/clientStartTime"))) {
            0 => comp.map(|m| m.ts).filter(|t| *t > 0).unwrap_or(fallback_ts),
            t => t,
        };
        let key = match text(&v, "usageUuid") {
            Some(u) => format!("cursor:{u}"),
            None => format!("cursor:{cid}:{bid}"),
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let project = comp.and_then(|m| m.project.clone());
        let mut e = Event::new(ts, model.clone(), inp, out, cr, cw, 0, 0, key);
        if let Some(p) = &project {
            e = e.with_project(p.clone());
        }
        events.push(e);

        let s = sessions.entry(cid.to_string()).or_insert_with(|| Session {
            id: Some(cid.to_string()),
            project: project.clone(),
            title: comp.and_then(|m| m.title.clone()),
            context_window: comp.and_then(|m| m.ctx_window),
            ..Session::default()
        });
        s.calls += 1;
        let su = s.usage.entry(model.clone()).or_default();
        su[0] = su[0].saturating_add(inp);
        su[1] = su[1].saturating_add(out);
        su[2] = su[2].saturating_add(cr);
        su[3] = su[3].saturating_add(cw);
        if ts >= s.last_ts {
            s.last_ts = ts;
            s.model = model;
            s.context = inp.saturating_add(cr);
        }
    }
    let mut sessions: Vec<Session> = sessions.into_values().collect();
    sessions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Parsed { events, meta: Meta { project: None, session: None, codex_limits: None, sessions } })
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let fallback_ts = fs::metadata(file).map(|m| mtime_ms(&m) as i64).unwrap_or(0);
    if db_size(file) <= MAX_COPY_BYTES {
        let copy = sqlite_copy(file)?;
        parse_conn(&copy, fallback_ts)
    } else {
        use rusqlite::{Connection, OpenFlags};
        let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| e.to_string())?;
        let _ = db.busy_timeout(std::time::Duration::from_millis(500));
        db.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA query_only = 1;").map_err(|e| e.to_string())?;
        parse_conn(&db, fallback_ts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_reads_nonzero_bubbles_and_skips_auth() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("state.vscdb");
        let c = rusqlite::Connection::open(&db_path).unwrap();
        c.execute_batch(
            "CREATE TABLE ItemTable (key TEXT UNIQUE, value BLOB);
             CREATE TABLE cursorDiskKV (key TEXT UNIQUE, value BLOB);
             INSERT INTO ItemTable VALUES ('cursorAuth/accessToken', 'secret-token');",
        )
        .unwrap();
        let comp = serde_json::json!({
            "name": "Fix routing",
            "createdAt": 1_764_496_800_000i64,
            "lastUpdatedAt": 1_764_497_000_000i64,
            "contextTokenLimit": 200_000,
            "workspacePath": "/home/u/my-cursor-app",
            "modelConfig": {"modelName": "claude-4.5-sonnet"}
        });
        let b1 = serde_json::json!({"tokenCount": {"inputTokens": 0, "outputTokens": 0}});
        let b2 = serde_json::json!({
            "tokenCount": {"inputTokens": 1200, "outputTokens": 300, "cachedTokens": 400},
            "modelInfo": {"modelName": "claude-4.5-opus-high"},
            "usageUuid": "u-1",
            "createdAt": 1_764_496_900_000i64
        });
        let b3 = serde_json::json!({
            "tokenCount": {"inputTokens": 500, "outputTokens": 100},
            "usageUuid": "u-1"
        });
        c.execute("INSERT INTO cursorDiskKV VALUES (?1, ?2)", ["composerData:c1", comp.to_string().as_str()]).unwrap();
        c.execute("INSERT INTO cursorDiskKV VALUES (?1, ?2)", ["bubbleId:c1:b1", b1.to_string().as_str()]).unwrap();
        c.execute("INSERT INTO cursorDiskKV VALUES (?1, ?2)", ["bubbleId:c1:b2", b2.to_string().as_str()]).unwrap();
        c.execute("INSERT INTO cursorDiskKV VALUES (?1, ?2)", ["bubbleId:c1:b3", b3.to_string().as_str()]).unwrap();
        drop(c);

        let p = parse(&db_path).unwrap();
        assert_eq!(p.events.len(), 1, "zero and duplicate usageUuid skipped");
        let e = &p.events[0];
        assert_eq!((e.1.as_str(), e.2, e.3, e.4, e.8.as_str(), e.9.as_str()), ("claude-4.5-opus-high", 1200, 300, 400, "cursor:u-1", "my-cursor-app"));
        assert_eq!(p.meta.sessions.len(), 1);
        let s = &p.meta.sessions[0];
        assert_eq!((s.title.as_deref(), s.project.as_deref(), s.calls, s.context_window), (Some("Fix routing"), Some("my-cursor-app"), 1, Some(200_000)));
        assert_eq!(s.usage["claude-4.5-opus-high"], [1200, 300, 400, 0, 0]);
    }
}
