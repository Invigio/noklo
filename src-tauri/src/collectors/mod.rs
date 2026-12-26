//! Reads the usage logs AI coding tools keep on disk.
//! Every parser turns one file into events plus a little metadata (project, session).
//! One file per tool; shared types and helpers live here.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

mod amp;
mod antigravity;
pub mod common;
mod claude;
mod droid;
mod gemini;
mod grok;
mod kimi;
mod opencode;
mod pi;
mod qwen;
mod codex;
mod copilot;
mod cline;
mod kiro;
mod mux;
mod zed;
mod goose;
mod kilo;
mod kilocode;
mod roocode;
mod vscode_task;
mod cursor;
mod cowork;
pub mod windsurf;

pub use amp::{files as amp_files, parse as parse_amp, watch as watch_amp};
pub use antigravity::{antigravity_files, parse_antigravity, AG_DIRS};
pub use claude::{claude_files, parse_claude, watch_claude};
pub use cline::{files as cline_files, parse as parse_cline, watch as watch_cline};
pub use codex::{codex_files, parse_codex, watch_codex};
pub use copilot::{files as copilot_files, parse as parse_copilot, watch as watch_copilot};
pub use cowork::{files as cowork_files, parse as parse_cowork, watch as watch_cowork};
pub use cursor::{files as cursor_files, parse as parse_cursor, watch as watch_cursor};
pub use droid::{files as droid_files, parse as parse_droid, watch as watch_droid};
pub use gemini::{files as gemini_files, parse as parse_gemini, watch as watch_gemini};
pub use goose::{files as goose_files, parse as parse_goose, watch as watch_goose};
pub use grok::{files as grok_files, parse as parse_grok, watch as watch_grok};
pub use kimi::{files as kimi_files, parse as parse_kimi, watch as watch_kimi};
pub use kilo::{files as kilo_files, parse as parse_kilo, watch as watch_kilo};
pub use kiro::{files as kiro_files, parse as parse_kiro, watch as watch_kiro};
pub use mux::{files as mux_files, parse as parse_mux, watch as watch_mux};
pub use opencode::{files as opencode_files, parse as parse_opencode, watch as watch_opencode};
pub use pi::{files as pi_files, parse as parse_pi, watch as watch_pi};
pub use roocode::{files as roo_files, parse as parse_roo, watch as watch_roo};
pub use windsurf::{files as windsurf_files, parse as parse_windsurf, watch as watch_windsurf};
pub use zed::{files as zed_files, parse as parse_zed, watch as watch_zed};
pub use qwen::{files as qwen_files, parse as parse_qwen, watch as watch_qwen};

static EXTRA_PROFILES: std::sync::RwLock<Vec<(String, String, PathBuf)>> = std::sync::RwLock::new(Vec::new());

pub fn set_extra_profiles(list: Vec<(String, String, PathBuf)>) {
    *EXTRA_PROFILES.write().unwrap_or_else(|e| e.into_inner()) = list;
}

pub fn extra_profiles(tool: &str) -> Vec<(String, PathBuf)> {
    EXTRA_PROFILES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(t, _, _)| t == tool)
        .map(|(_, name, path)| (name.clone(), path.clone()))
        .collect()
}

/// [tsMs, model, input, output, cacheRead, cacheWrite5m, cacheWrite1h, reasoning, dedupeKey, project]
/// `project` ("" = the file's `Meta.project`) lets one file hold several projects. Caches written before it
/// existed hold 9-element arrays; the missing element defaults to "".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event(pub i64, pub String, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub String, #[serde(default)] pub String);

impl Event {
    #[allow(clippy::too_many_arguments)]
    pub fn new(ts: i64, model: impl Into<String>, input: u64, output: u64, cache_read: u64, cw5m: u64, cw1h: u64, reasoning: u64, key: impl Into<String>) -> Event {
        Event(ts, model.into(), input, output, cache_read, cw5m, cw1h, reasoning, key.into(), String::new())
    }

    /// The same event, counted under `project` instead of the file's project.
    pub fn with_project(mut self, project: impl Into<String>) -> Event {
        self.9 = project.into();
        self
    }
}

/// Tokens per model for a session: [input, output, cacheRead, cacheWrite5m, cacheWrite1h].
pub type SessionUsage = std::collections::BTreeMap<String, [u64; 5]>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Shown id; None = taken from the file name (one session per file).
    #[serde(default)]
    pub id: Option<String>,
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub last_ts: i64,
    pub model: String,
    pub context: u64,
    pub context_window: Option<u64>,
    pub calls: usize,
    /// Tool calls by tool name (Claude Code, Codex), e.g. Edit 34, Bash 20. Subagents are the "Task"/"Agent" calls.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tools: std::collections::BTreeMap<String, u32>,
    /// Per-model token totals (multi-session readers populate this so "Sessions → Most expensive" can price them).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub usage: SessionUsage,
    /// Git branch reported by the session log (Claude Code / Codex), if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub project: Option<String>,
    pub session: Option<Session>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_limits: Option<Value>,
    /// Extra sessions, for files that hold many (SQLite stores, one log per day...). Each should set `id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<Session>,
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
    /// A changed file is parsed at most once per this many ms (0 for log files, 30 000 or more for SQLite stores: `common::sqlite_interval_ms`).
    pub min_interval_ms: i64,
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
            Ok(t) if t.is_file() && test(&e.file_name().to_string_lossy()) => acc.push(p),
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
    p.split(['/', '\\']).rfind(|s| !s.is_empty()).map(str::to_string)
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

pub(super) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16)) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub type ListFn = fn() -> Vec<FileRef>;
pub type ParseFn = fn(&Path) -> Result<Parsed, String>;

pub fn sources() -> Vec<(&'static str, ListFn, ParseFn)> {
    crate::tools::all().iter().map(|t| (t.id, t.files, t.parse)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decode_handles_multibyte_utf8_after_percent() {
        assert_eq!(percent_decode("%aż"), "%aż");
        assert_eq!(percent_decode("100%é"), "100%é");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("%2"), "%2");
        assert_eq!(percent_decode("%ZZ"), "%ZZ");
        assert_eq!(percent_decode("C%3A%5Cwork%5C%C5%BC%C3%B3%C5%82%C4%87"), r"C:\work\żółć");
    }
}
