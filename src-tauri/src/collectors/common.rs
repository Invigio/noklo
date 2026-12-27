//! Helpers shared by the tool readers.

use serde_json::Value;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", p.to_string_lossy()))
}

/// Copy attempts before `sqlite_copy` gives up on a database that keeps changing under it.
const COPY_TRIES: usize = 3;

/// (size, mtime) of the db and its -wal, taken before and after a copy.
#[derive(Debug, PartialEq)]
struct Stamp {
    db: Option<(u64, std::time::SystemTime)>,
    wal: Option<(u64, std::time::SystemTime)>,
}

fn stamp_of(p: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// A copy is consistent only if neither file moved while it was made (a checkpoint rewrites the db and then
/// restarts the -wal; copies taken across that would mix old and new pages).
fn unchanged(before: &Stamp, after: &Stamp) -> bool {
    before.db.is_some() && before == after
}

/// A connection to a private copy of a SQLite database. Derefs to the `Connection`; when dropped it closes the
/// connection and deletes the copy (db, -wal, -shm and its folder), so a multi-GB store is not left on disk.
pub struct SqliteCopy {
    conn: Option<rusqlite::Connection>,
    dir: PathBuf,
}

impl std::ops::Deref for SqliteCopy {
    type Target = rusqlite::Connection;
    fn deref(&self) -> &rusqlite::Connection {
        self.conn.as_ref().expect("connection is only taken on drop")
    }
}

impl Drop for SqliteCopy {
    fn drop(&mut self) {
        drop(self.conn.take()); // close first: Windows cannot delete open files
        remove_copy_dir(&self.dir);
    }
}

/// Deletes one copy's folder, then the copies folder and `Noklo` above it if they are now empty (remove_dir
/// refuses a folder with anything in it), so no empty folder is left behind.
fn remove_copy_dir(d: &Path) {
    let _ = fs::remove_dir_all(d);
    for up in d.ancestors().skip(1).take(2) {
        if fs::remove_dir(up).is_err() {
            break;
        }
    }
}

/// Deletes the folder on drop; guards the copy until the connection is open.
struct DirGuard(Option<PathBuf>);

impl Drop for DirGuard {
    fn drop(&mut self) {
        if let Some(d) = self.0.take() {
            remove_copy_dir(&d);
        }
    }
}

/// Per-user Noklo cache folder (`<cache dir>/Noklo`), falling back to a per-user temp directory when no cache dir exists.
pub fn app_cache_dir() -> PathBuf {
    match dirs::cache_dir() {
        Some(c) => c.join("Noklo"),
        None => std::env::temp_dir().join(format!("noklo-{}", whoami_hash())),
    }
}

/// `<cache dir>/Noklo/sqlite` (`~/.cache`, `~/Library/Caches`, `%LOCALAPPDATA%`), else a per-user temp folder.
fn copies_root() -> PathBuf {
    app_cache_dir().join("sqlite")
}

/// Something per user for the rare system without a cache folder (the temp folder may be shared).
fn whoami_hash() -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    super::home().hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Creates `dir` and its parents; on Unix tightens permissions to `0700` on `dir` (and its parent when owned by Noklo).
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        if let Some(p) = dir.parent() {
            if p.file_name().is_some_and(|n| n == "Noklo" || n == "noklo") {
                let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

/// Writes `bytes` atomically to `path` via a PID+counter temp sibling. Preserves existing file permissions on Unix,
/// or sets `0600` for newly created files.
pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing_perms = fs::symlink_metadata(path).ok().map(|m| m.permissions());
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}.{seq}.noklo-tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        use std::io::Write;
        f.write_all(bytes)?;
        drop(f);
        #[cfg(unix)]
        if let Some(perms) = existing_perms {
            let _ = fs::set_permissions(&tmp, perms);
        }
        let _ = &existing_perms;
        fs::rename(&tmp, path)
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

/// Creates `dir` and its parents; on Unix the folders are private (0700), since they hold copies of chat stores.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    ensure_private_dir(dir)
}

/// Removes copies a crashed run left behind (older than an hour; a live copy lasts one parse), and the shared
/// temp folder older versions used. Once per process.
fn sweep_stale(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = fs::remove_dir_all(std::env::temp_dir().join("tallyo-sqlite"));
        let _ = fs::remove_dir_all(std::env::temp_dir().join("noklo-sqlite"));
        let Ok(rd) = fs::read_dir(root) else { return };
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for e in rd.flatten() {
            if e.metadata().and_then(|m| m.modified()).map(|t| t < hour_ago).unwrap_or(false) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    });
}

/// Opens a private copy of a SQLite database (with its -wal and -shm) so a tool that has it open is never
/// blocked or touched. The copy lives in `<cache dir>/Noklo/sqlite/<pid>-<n>-<hash of path>/` (private to the
/// user, 0700 on Unix) and is deleted when the returned `SqliteCopy` is dropped.
/// If the db or -wal changes while being copied it tries again, and after `COPY_TRIES` returns Err (the engine
/// then keeps the previous data). No locks are taken on the original.
pub fn sqlite_copy(db: &Path) -> Result<SqliteCopy, String> {
    sqlite_copy_in(&copies_root(), db, &|| {})
}

/// `sqlite_copy` into `root`, with a hook run between the db and -wal copies (tests use it to write mid-copy).
fn sqlite_copy_in(root: &Path, db: &Path, between: &dyn Fn()) -> Result<SqliteCopy, String> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    sweep_stale(root);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    db.hash(&mut h);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = root.join(format!("{}-{n}-{:016x}", std::process::id(), h.finish()));
    let _ = fs::remove_dir_all(&dir);
    create_private_dir(&dir).map_err(|e| e.to_string())?;
    let mut guard = DirGuard(Some(dir.clone()));
    let name = db.file_name().ok_or("no file name")?;
    let copy = dir.join(name);
    let wal = with_suffix(db, "-wal");
    let wal_copy = with_suffix(&copy, "-wal");
    let stamp = || Stamp { db: stamp_of(db), wal: stamp_of(&wal) };
    let mut consistent = false;
    for _ in 0..COPY_TRIES {
        let before = stamp();
        fs::copy(db, &copy).map_err(|e| e.to_string())?;
        between();
        if before.wal.is_some() {
            fs::copy(&wal, &wal_copy).map_err(|e| e.to_string())?;
        } else {
            let _ = fs::remove_file(&wal_copy); // a stale -wal would be replayed onto the fresh copy
        }
        if unchanged(&before, &stamp()) {
            consistent = true;
            break;
        }
    }
    if !consistent {
        return Err(format!("{} kept changing while being copied", name.to_string_lossy()));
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
    c.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA query_only = 1;").map_err(|e| e.to_string())?;
    guard.0 = None; // SqliteCopy owns the folder from here
    Ok(SqliteCopy { conn: Some(c), dir })
}

/// How often a changed SQLite store may be re-read: 30 s, plus 1 s per 10 MB of db + -wal (each read copies it
/// whole), at most 5 min.
pub fn sqlite_interval_ms(bytes: u64) -> i64 {
    (30_000 + (bytes / 10_000_000) as i64 * 1_000).min(300_000)
}

/// `FileRef` for a SQLite store: its sig covers the -wal, and the read interval scales with the size.
pub fn sqlite_ref(app: &'static str, db: PathBuf) -> super::FileRef {
    let wal = with_suffix(&db, "-wal");
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let min_interval_ms = sqlite_interval_ms(size(&db) + size(&wal));
    super::FileRef { app, sig: super::sig(&[db.clone(), wal]), file: db, min_interval_ms }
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
    fn copy_counts_only_when_files_did_not_move() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(5);
        let t2 = t + std::time::Duration::from_millis(1);
        let s = |db: Option<(u64, std::time::SystemTime)>, wal| Stamp { db, wal };
        assert!(unchanged(&s(Some((10, t)), Some((5, t))), &s(Some((10, t)), Some((5, t)))));
        assert!(unchanged(&s(Some((10, t)), None), &s(Some((10, t)), None)));
        assert!(!unchanged(&s(Some((10, t)), Some((5, t))), &s(Some((10, t2)), Some((5, t)))), "db rewritten by a checkpoint");
        assert!(!unchanged(&s(Some((10, t)), Some((5, t))), &s(Some((10, t)), Some((0, t2)))), "wal restarted");
        assert!(!unchanged(&s(Some((10, t)), None), &s(Some((10, t)), Some((5, t)))), "wal appeared");
        assert!(!unchanged(&s(None, None), &s(None, None)), "no db at all is never a good copy");
    }

    #[test]
    fn torn_copy_is_retried_then_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        let a = rusqlite::Connection::open(&db).unwrap();
        a.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0)).unwrap();
        a.execute_batch("PRAGMA wal_autocheckpoint=0; CREATE TABLE t(x INTEGER); INSERT INTO t VALUES (1);").unwrap();
        // the tool writes between our db and -wal copies every time: no consistent copy, so Err
        let n = std::cell::Cell::new(0);
        let always = || {
            n.set(n.get() + 1);
            a.execute("INSERT INTO t VALUES (9)", []).unwrap();
        };
        assert!(sqlite_copy_in(&dir.path().join("copies"), &db, &always).is_err());
        assert_eq!(n.get(), COPY_TRIES);
        // it writes only during the first try: the retry gives a good copy with everything committed
        let n = std::cell::Cell::new(0);
        let once = || {
            n.set(n.get() + 1);
            if n.get() == 1 {
                a.execute("INSERT INTO t VALUES (9)", []).unwrap();
            }
        };
        let c = sqlite_copy_in(&dir.path().join("copies"), &db, &once).unwrap();
        assert_eq!(n.get(), 2);
        let rows: i64 = c.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1 + COPY_TRIES as i64 + 1);
    }

    #[test]
    fn sqlite_copy_deleted_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        let a = rusqlite::Connection::open(&db).unwrap();
        a.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0)).unwrap();
        a.execute_batch("PRAGMA wal_autocheckpoint=0; CREATE TABLE t(x INTEGER); INSERT INTO t VALUES (1);").unwrap();
        let root = dir.path().join("copies");
        let c = sqlite_copy_in(&root, &db, &|| {}).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let copy_dir = fs::read_dir(&root).unwrap().flatten().next().unwrap().path();
        assert!(copy_dir.join("state.db").exists() && copy_dir.join("state.db-wal").exists());
        assert!(copy_dir.file_name().unwrap().to_string_lossy().starts_with(&format!("{}-", std::process::id())));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&copy_dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        drop(c);
        assert!(!copy_dir.exists(), "db, -wal, -shm and their folder are gone");
        assert!(!root.exists(), "the copies folder goes too once empty (no empty folder left behind)");
        // a refused (torn) copy leaves nothing either
        let always = || {
            a.execute("INSERT INTO t VALUES (9)", []).unwrap();
        };
        assert!(sqlite_copy_in(&root, &db, &always).is_err());
        assert!(!root.exists(), "nothing left behind");
        assert!(db.exists(), "the original is untouched");
    }

    #[test]
    fn sqlite_interval_scales_with_size() {
        assert_eq!(sqlite_interval_ms(0), 30_000);
        assert_eq!(sqlite_interval_ms(9_999_999), 30_000);
        assert_eq!(sqlite_interval_ms(10_000_000), 31_000);
        assert_eq!(sqlite_interval_ms(1_000_000_000), 130_000, "1 GB: 30 s + 100 s");
        assert_eq!(sqlite_interval_ms(2_700_000_000), 300_000);
        assert_eq!(sqlite_interval_ms(u64::MAX), 300_000, "capped at 5 min");
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.db");
        fs::write(&db, vec![0u8; 6_000_000]).unwrap();
        fs::write(with_suffix(&db, "-wal"), vec![0u8; 5_000_000]).unwrap();
        let f = sqlite_ref("t", db.clone());
        assert_eq!((f.min_interval_ms, f.file, f.app), (31_000, db, "t"), "db + -wal counted");
    }

    #[test]
    fn env_dir_and_roots() {
        assert_eq!(env_dir("NOKLO_TEST_UNSET_VAR_X", PathBuf::from("d")), PathBuf::from("d"));
        let roots = vscode_storage_roots("publisher.ext");
        assert!(roots.len() >= 6);
        assert!(roots.iter().all(|r| r.ends_with("publisher.ext")));
        assert!(roots.iter().any(|r| r.to_string_lossy().contains(".vscode-server")));
    }
}
