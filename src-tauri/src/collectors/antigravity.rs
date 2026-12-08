//! Antigravity: SQLite conversation databases under ~/.gemini

use super::*;
use crate::protobuf as pb;
use std::collections::BTreeMap;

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
                out.push(FileRef { app: "antigravity", sig: sig(&[p.clone(), wal]), file: p, min_interval_ms: 0 });
            }
        }
    }
    out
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
        events.push(Event::new(time_for(step), model, input, output, cache_read, 0, 0, reasoning, format!("a:{key}")));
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
    let session = events.last().map(|l| Session { tools: Default::default(),
        id: None,
        project: project.clone(),
        title: None,
        last_ts: l.0.max(file_mtime - 1),
        model: l.1.clone(),
        context: l.2 + l.4,
        context_window: None,
        calls: events.len(),
    });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protobuf::enc;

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
