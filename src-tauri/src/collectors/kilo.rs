//! Kilo: the VS Code extension's task logs (`kilocode.rs`) and the Kilo CLI database `kilo.db`, one tool id `kilo`.
//!
//! Field map for the CLI database (sources: tokscale `sessions/{kilo,opencode_schema}.rs`, ccusage `rust/adapters/kilo/{paths,parser,loader}.rs`
//! and `docs/guide/kilo/index.md`):
//! - Root: `$KILO_DATA_DIR` (ccusage; one directory or a comma-separated list) else `<XDG_DATA_HOME or ~/.local/share>/kilo` (tokscale and ccusage
//!   use that path on every OS); the file is `kilo.db`. Read only through `common::sqlite_copy`, at most every 30 s.
//! - Kilo stores assistant turns in OpenCode's message schema (table `message`: `id`, `session_id`, `data` JSON with `role == "assistant"`,
//!   `modelID`, `tokens {input, output, reasoning, cache {read, write}}`, `time.created`), so the OpenCode reader parses it
//!   (`opencode::parse_db_as`): reasoning is its own counter beside `output` and is added to output, a missing cache object counts as 0, any
//!   `cost` is ignored. Project = `session.directory` when a `session` table exists. Dedupe key `kilo:<embedded message id>`.
//!   tokscale skips the all-zero `legacy` rows Kilo CLI writes when it imports extension history; all-zero rows are skipped here anyway.
//! - A message without a time uses the row's `time_created`, else the file's mtime (tokscale keeps such messages too).

use super::common::data_home;
use super::*;

fn roots_from(kilo_data_dir: Option<&str>, data_home: &Path) -> Vec<PathBuf> {
    match kilo_data_dir.filter(|s| !s.trim().is_empty()).map(|d| d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect::<Vec<_>>()).filter(|v| !v.is_empty()) {
        Some(v) => v,
        None => vec![data_home.join("kilo")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("KILO_DATA_DIR").ok().as_deref(), &data_home())
}

fn db_files(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut dbs: Vec<PathBuf> = roots.iter().map(|r| r.join("kilo.db")).filter(|p| p.is_file()).collect();
    dbs.sort();
    dbs.dedup();
    dbs.into_iter()
        .map(|f| {
            let wal = PathBuf::from(format!("{}-wal", f.to_string_lossy()));
            FileRef { app: "kilo", sig: sig(&[f.clone(), wal]), file: f, min_interval_ms: 30_000 }
        })
        .collect()
}

pub fn files() -> Vec<FileRef> {
    let mut out = super::kilocode::files();
    out.extend(db_files(&roots()));
    out
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    let mut w = super::kilocode::watch();
    w.extend(roots().into_iter().map(|r| (r, false)));
    w
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    if file.extension().and_then(|e| e.to_str()) == Some("db") {
        super::opencode::parse_db_as(file, "kilo")
    } else {
        super::kilocode::parse(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const A1: i64 = 1_764_496_800_000; // 2025-11-30T10:00:00Z

    fn tasks() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("kilo").join("tasks")
    }

    fn msg(id: &str, role: &str, model: &str, t: (i64, i64, i64, i64, i64), created: i64) -> String {
        format!(
            r#"{{"id":"{id}","role":"{role}","modelID":"{model}","providerID":"kilo","cost":9.9,"time":{{"created":{created}}},"tokens":{{"input":{},"output":{},"reasoning":{},"cache":{{"read":{},"write":{}}}}}}}"#,
            t.0, t.1, t.2, t.3, t.4
        )
    }

    /// `<tmp>/kilo.db` with two sessions, a fork, a legacy import row and a damaged row.
    fn db() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let c = rusqlite::Connection::open(dir.path().join("kilo.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE session(id TEXT PRIMARY KEY, directory TEXT, title TEXT);
             CREATE TABLE message(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, data TEXT NOT NULL);
             INSERT INTO session VALUES ('ses_k1','/home/u/kproj','Fix it'),('ses_k2','C:\\work\\other','');",
        )
        .unwrap();
        let ins = |id: &str, ses: &str, data: String| {
            c.execute("INSERT INTO message(id, session_id, data) VALUES (?1, ?2, ?3)", rusqlite::params![id, ses, data]).unwrap();
        };
        ins("r1", "ses_k1", msg("m1", "assistant", "claude-sonnet-4-5", (100, 50, 10, 400, 20), A1));
        ins("r2", "ses_k1", msg("m2", "assistant", "gpt-5", (200, 80, 0, 0, 0), A1 + 300_000));
        ins("r3", "ses_k1", msg("mu", "user", "gpt-5", (5, 5, 0, 0, 0), A1));
        ins("r4", "ses_k2", msg("m3", "assistant", "minimax/m2.5", (300, 30, 5, 100, 0), A1 + 3_600_000));
        // a fork of ses_k1: the same embedded message id copied into ses_k2 under a new row id
        ins("r5", "ses_k2", msg("m2", "assistant", "gpt-5", (200, 80, 0, 0, 0), A1 + 300_000));
        ins("r6", "ses_migrated_1", msg("m6", "assistant", "legacy", (0, 0, 0, 0, 0), 1));
        ins("r7", "ses_k2", "{not json".into());
        drop(c);
        dir
    }

    fn parsed_db(dir: &tempfile::TempDir) -> Parsed {
        let f = db_files(&[dir.path().to_path_buf()]).remove(0);
        assert_eq!(f.min_interval_ms, 30_000);
        parse(&f.file).unwrap()
    }

    fn kilo_events(p: &Parsed) -> Vec<(i64, &str, u64, u64, u64, u64, u64)> {
        let mut v: Vec<_> = p.events.iter().map(|e| (e.0, e.1.as_str(), e.2, e.3, e.4, e.5, e.7)).collect();
        v.sort();
        v
    }

    #[test]
    fn kilo_totals() {
        let dir = db();
        let p = parsed_db(&dir);
        // output carries the reasoning (additive in this schema): (50 + 10) + 80 + (30 + 5); the fork row m2 is in the db twice and counts once
        let s = p.events.iter().fold((0, 0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5, a.4 + e.7));
        assert_eq!(s, (600, 175, 500, 20, 15), "{s:?}");
        // task logs: 500 gross - 150 cache = 350, plus 80
        let t = super::super::kilocode::parse(&tasks().join("kilo-1").join("ui_messages.json")).unwrap();
        assert_eq!(t.events.iter().fold((0, 0, 0, 0), |a, e| (a.0 + e.2, a.1 + e.3, a.2 + e.4, a.3 + e.5)), (430, 28, 100, 50));
    }

    #[test]
    fn kilo_models_and_times() {
        let dir = db();
        let p = parsed_db(&dir);
        assert_eq!(
            kilo_events(&p).iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(A1, "claude-sonnet-4-5"), (A1 + 300_000, "gpt-5"), (A1 + 3_600_000, "minimax/m2.5")]
        );
        assert!(p.events.iter().all(|e| e.8.starts_with("kilo:")));
        let t = super::super::kilocode::parse(&tasks().join("kilo-1").join("ui_messages.json")).unwrap();
        assert_eq!(t.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(A1, "kilo-auto/balanced"), (A1 + 60_000, "minimax/m2.5")]);
        assert_eq!(t.events[0].8, format!("kilo:kilo-1:{A1}"));
    }

    #[test]
    fn kilo_projects_and_sessions() {
        let dir = db();
        let p = parsed_db(&dir);
        let by: Vec<(Option<&str>, Option<&str>, usize)> = p.meta.sessions.iter().map(|s| (s.id.as_deref(), s.project.as_deref(), s.calls)).collect();
        // the fork's m2 is attributed to the first session that holds it, so ses_k2 has only m3
        assert_eq!(by, [(Some("ses_k1"), Some("kproj"), 2), (Some("ses_k2"), Some("other"), 1)]);
        assert_eq!(p.meta.sessions[0].title.as_deref(), Some("Fix it"));
        assert!(p.events.iter().any(|e| e.9 == "kproj") && p.events.iter().any(|e| e.9 == "other"));
        let t = super::super::kilocode::parse(&tasks().join("kilo-1").join("ui_messages.json")).unwrap();
        assert_eq!(t.meta.session.unwrap().id.as_deref(), Some("kilo-1"));
    }

    #[test]
    fn kilo_fork_counted_once() {
        let dir = db();
        let p = parsed_db(&dir);
        let keys: HashSet<&str> = p.events.iter().map(|e| e.8.as_str()).collect();
        assert_eq!(keys.len(), p.events.len());
        assert_eq!(p.events.len(), 3);
        assert!(keys.contains("kilo:m2"));
    }

    #[test]
    fn kilo_missing_dir_is_empty() {
        let none = tempfile::tempdir().unwrap();
        assert!(db_files(&[none.path().join("nope")]).is_empty());
        assert!(db_files(&[none.path().to_path_buf()]).is_empty(), "a folder without kilo.db");
        assert!(db_files(&[]).is_empty());
        assert!(super::super::vscode_task::task_files("kilo", &[tasks().join("nope")]).is_empty());
        assert_eq!(super::super::vscode_task::task_files("kilo", &[tasks()]).len(), 1);
    }

    #[test]
    fn kilo_env_roots() {
        let d = Path::new("/d");
        assert_eq!(roots_from(None, d), vec![d.join("kilo")]);
        assert_eq!(roots_from(Some(" , "), d), vec![d.join("kilo")]);
        assert_eq!(roots_from(Some("/a, /b"), d), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}
