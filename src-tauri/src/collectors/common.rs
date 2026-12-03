//! Helpers shared by the tool readers.
// Readers arrive in the next tasks; until then some helpers have no caller outside tests.
#![allow(dead_code)]

use serde_json::Value;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", p.to_string_lossy()))
}

/// Opens a private copy of a SQLite database (with its -wal and -shm) so a tool that has it open is never
/// blocked or touched. The copy lives in temp_dir()/tallyo-sqlite/<hash of path>/ and is overwritten each call.
pub fn sqlite_copy(db: &Path) -> Result<rusqlite::Connection, String> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    db.hash(&mut h);
    let dir = std::env::temp_dir().join("tallyo-sqlite").join(format!("{:016x}", h.finish()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = db.file_name().ok_or("no file name")?;
    let copy = dir.join(name);
    fs::copy(db, &copy).map_err(|e| e.to_string())?;
    let wal = with_suffix(db, "-wal");
    let wal_copy = with_suffix(&copy, "-wal");
    if wal.exists() {
        fs::copy(&wal, &wal_copy).map_err(|e| e.to_string())?;
    } else {
        let _ = fs::remove_file(&wal_copy); // a stale -wal would be replayed onto the fresh copy
    }
    // The -shm is only an index of the -wal; SQLite rebuilds it when it is missing (and drops it anyway when it
    // is the only user). On Windows a writer's byte locks can make it unreadable, so it is copied when possible.
    let shm_copy = with_suffix(&copy, "-shm");
    let shm = with_suffix(db, "-shm");
    if !(shm.exists() && fs::copy(&shm, &shm_copy).is_ok()) {
        let _ = fs::remove_file(&shm_copy);
    }
    // Read-write on our own copy: rebuilding the WAL index needs it. The original is never opened.
    use rusqlite::OpenFlags as F;
    let c = rusqlite::Connection::open_with_flags(&copy, F::SQLITE_OPEN_READ_WRITE | F::SQLITE_OPEN_NO_MUTEX).map_err(|e| e.to_string())?;
    c.execute_batch("PRAGMA query_only = 1;").map_err(|e| e.to_string())?;
    Ok(c)
}

/// Cumulative totals → per-step amounts. A drop (counter reset) restarts from the new value; never negative.
pub fn deltas(totals: &[(i64, u64)]) -> Vec<(i64, u64)> {
    let mut prev = 0u64;
    totals
        .iter()
        .map(|&(t, v)| {
            let d = if v >= prev { v - prev } else { v };
            prev = v;
            (t, d)
        })
        .collect()
}

/// Every line of a JSON Lines file that parses (a half-written last line is skipped). Strips a BOM.
pub fn jsonl_lines(path: &Path) -> Result<Vec<Value>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect())
}

/// globalStorage/<ext_id> of every VS Code flavour (Code, Code - Insiders, VSCodium, Cursor, Windsurf) in the
/// OS config folder (%APPDATA%, ~/Library/Application Support, ~/.config), plus VS Code Server's. Not checked for existence.
pub fn vscode_storage_roots(ext_id: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        for app in ["Code", "Code - Insiders", "VSCodium", "Cursor", "Windsurf"] {
            out.push(cfg.join(app).join("User").join("globalStorage").join(ext_id));
        }
    }
    out.push(super::home().join(".vscode-server").join("data").join("User").join("globalStorage").join(ext_id));
    out
}

/// The folder in env var `var` when it is set and non-empty, else `default`.
pub fn env_dir(var: &str, default: PathBuf) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => default,
    }
}

/// $XDG_DATA_HOME or ~/.local/share, on every OS (the tools that use it do the same).
pub fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME", super::home().join(".local").join("share"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_never_negative() {
        assert_eq!(deltas(&[(1, 100), (2, 250), (3, 40), (4, 90)]), vec![(1, 100), (2, 150), (3, 40), (4, 50)]);
        assert!(deltas(&[]).is_empty());
    }

    #[test]
    fn jsonl_skips_partial_line() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.jsonl");
        std::fs::write(&f, "\u{feff}{\"a\":1}\r\n\n{\"a\":2}\n{\"a\":").unwrap();
        let v = jsonl_lines(&f).unwrap();
        assert_eq!(v, vec![serde_json::json!({"a":1}), serde_json::json!({"a":2})]);
        assert!(jsonl_lines(&dir.path().join("missing.jsonl")).is_err());
    }

    #[test]
    fn sqlite_copy_reads_wal_while_writer_open() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        let a = rusqlite::Connection::open(&db).unwrap();
        a.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0)).unwrap();
        a.execute_batch("PRAGMA wal_autocheckpoint=0; CREATE TABLE t(x INTEGER); INSERT INTO t VALUES (1);").unwrap();
        let b = rusqlite::Connection::open(&db).unwrap();
        b.execute("INSERT INTO t VALUES (2)", []).unwrap();
        b.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (3);").unwrap();
        assert!(Path::new(&format!("{}-wal", db.to_string_lossy())).exists());
        let c = sqlite_copy(&db).unwrap();
        let rows: Vec<i64> = c.prepare("SELECT x FROM t ORDER BY x").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(rows, vec![1, 2], "committed rows seen, the open transaction is not");
        drop(c);
        // the writer is untouched and can still commit
        b.execute_batch("COMMIT").unwrap();
        let n: i64 = a.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 3);
        // a later copy sees the new row
        let c = sqlite_copy(&db).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn env_dir_and_roots() {
        assert_eq!(env_dir("TALLYO_TEST_UNSET_VAR_X", PathBuf::from("d")), PathBuf::from("d"));
        let roots = vscode_storage_roots("publisher.ext");
        assert!(roots.len() >= 6);
        assert!(roots.iter().all(|r| r.ends_with("publisher.ext")));
        assert!(roots.iter().any(|r| r.to_string_lossy().contains(".vscode-server")));
    }
}
