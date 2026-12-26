//! The one list of supported tools. Everything else (collectors, limits, watcher, settings, UI) reads it.

use crate::{collectors, limits};
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    /// (light, dark) hex "#RRGGBB"
    pub color: (&'static str, &'static str),
    pub beta: bool,
    pub files: collectors::ListFn,
    pub parse: collectors::ParseFn,
    /// (root, recursive)
    pub watch: fn() -> Vec<(PathBuf, bool)>,
    /// (source, poll interval ms)
    pub limits: Option<(limits::SourceFn, i64)>,
    /// Run in a terminal to refresh the sign-in.
    pub login_cmd: Option<&'static str>,
}

fn watch_antigravity() -> Vec<(PathBuf, bool)> {
    let home = collectors::home();
    collectors::AG_DIRS.iter().map(|d| (home.join(".gemini").join(d).join("conversations"), false)).collect()
}

static TOOLS: &[Tool] = &[
    Tool {
        id: "antigravity",
        name: "Antigravity",
        color: ("#2E5BE6", "#6B8FF5"),
        beta: false,
        files: collectors::antigravity_files,
        parse: collectors::parse_antigravity,
        watch: watch_antigravity,
        limits: Some((limits::antigravity, 60_000)),
        login_cmd: None,
    },
    Tool {
        id: "claude",
        name: "Claude Code",
        color: ("#C7860E", "#E2A43A"),
        beta: false,
        files: collectors::claude_files,
        parse: collectors::parse_claude,
        watch: collectors::watch_claude,
        limits: Some((limits::claude, 180_000)),
        login_cmd: Some("claude"),
    },
    Tool {
        id: "codex",
        name: "Codex",
        color: ("#0B8A73", "#33B596"),
        beta: false,
        files: collectors::codex_files,
        parse: collectors::parse_codex,
        watch: collectors::watch_codex,
        limits: Some((limits::codex, 180_000)),
        login_cmd: None,
    },
    Tool {
        id: "gemini",
        name: "Gemini CLI",
        color: ("#8E44D6", "#B58CF2"),
        beta: true,
        files: collectors::gemini_files,
        parse: collectors::parse_gemini,
        watch: collectors::watch_gemini,
        limits: Some((limits::gemini, 180_000)),
        login_cmd: Some("gemini"),
    },
    Tool {
        id: "qwen",
        name: "Qwen Code",
        color: ("#C2255C", "#F06595"),
        beta: true,
        files: collectors::qwen_files,
        parse: collectors::parse_qwen,
        watch: collectors::watch_qwen,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "opencode",
        name: "OpenCode",
        color: ("#5F6B7A", "#A5B1C2"),
        beta: true,
        files: collectors::opencode_files,
        parse: collectors::parse_opencode,
        watch: collectors::watch_opencode,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "pi",
        name: "Pi",
        color: ("#D9480F", "#FF8A4C"),
        beta: true,
        files: collectors::pi_files,
        parse: collectors::parse_pi,
        watch: collectors::watch_pi,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "kimi",
        name: "Kimi",
        color: ("#0B7285", "#3BC9DB"),
        beta: true,
        files: collectors::kimi_files,
        parse: collectors::parse_kimi,
        watch: collectors::watch_kimi,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "droid",
        name: "Factory Droid",
        color: ("#4F7F0B", "#A9E34B"),
        beta: true,
        files: collectors::droid_files,
        parse: collectors::parse_droid,
        watch: collectors::watch_droid,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "grok",
        name: "Grok CLI",
        color: ("#343A40", "#DEE2E6"),
        beta: true,
        files: collectors::grok_files,
        parse: collectors::parse_grok,
        watch: collectors::watch_grok,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "amp",
        name: "Amp",
        color: ("#C92A2A", "#FF6B6B"),
        beta: true,
        files: collectors::amp_files,
        parse: collectors::parse_amp,
        watch: collectors::watch_amp,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "copilot",
        name: "GitHub Copilot CLI",
        color: ("#1971C2", "#74C0FC"),
        beta: true,
        files: collectors::copilot_files,
        parse: collectors::parse_copilot,
        watch: collectors::watch_copilot,
        limits: Some((limits::copilot, 180_000)),
        login_cmd: None,
    },
    Tool {
        id: "cline",
        name: "Cline",
        color: ("#8B5A2B", "#C69C6D"),
        beta: true,
        files: collectors::cline_files,
        parse: collectors::parse_cline,
        watch: collectors::watch_cline,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "roo",
        name: "Roo Code",
        color: ("#9C36B5", "#DA77F2"),
        beta: true,
        files: collectors::roo_files,
        parse: collectors::parse_roo,
        watch: collectors::watch_roo,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "kilo",
        name: "Kilo Code",
        color: ("#946F00", "#FCC419"),
        beta: true,
        files: collectors::kilo_files,
        parse: collectors::parse_kilo,
        watch: collectors::watch_kilo,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "goose",
        name: "Goose",
        color: ("#2B8A3E", "#69DB7C"),
        beta: true,
        files: collectors::goose_files,
        parse: collectors::parse_goose,
        watch: collectors::watch_goose,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "zed",
        name: "Zed Agent",
        color: ("#0B5394", "#5C9EE6"),
        beta: true,
        files: collectors::zed_files,
        parse: collectors::parse_zed,
        watch: collectors::watch_zed,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "mux",
        name: "Mux",
        color: ("#C8368A", "#FAA2C1"),
        beta: true,
        files: collectors::mux_files,
        parse: collectors::parse_mux,
        watch: collectors::watch_mux,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "kiro",
        name: "Kiro CLI",
        color: ("#5F3DC4", "#9775FA"),
        beta: true,
        files: collectors::kiro_files,
        parse: collectors::parse_kiro,
        watch: collectors::watch_kiro,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "cursor",
        name: "Cursor",
        color: ("#1864AB", "#4DABF7"),
        beta: true,
        files: collectors::cursor_files,
        parse: collectors::parse_cursor,
        watch: collectors::watch_cursor,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "cowork",
        name: "Claude Desktop",
        color: ("#B45309", "#F59E0B"),
        beta: true,
        files: collectors::cowork_files,
        parse: collectors::parse_cowork,
        watch: collectors::watch_cowork,
        limits: None,
        login_cmd: None,
    },
    Tool {
        id: "windsurf",
        name: "Windsurf",
        color: ("#087F5B", "#20C997"),
        beta: true,
        files: collectors::windsurf_files,
        parse: collectors::parse_windsurf,
        watch: collectors::watch_windsurf,
        limits: Some((limits::windsurf, 180_000)),
        login_cmd: None,
    },
];

pub fn all() -> &'static [Tool] {
    TOOLS
}

pub fn get(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

/// Display name; "" if unknown.
pub fn name(id: &str) -> &'static str {
    get(id).map(|t| t.name).unwrap_or("")
}

/// Any watch root exists, i.e. the tool is installed / has been used.
pub fn detected(t: &Tool) -> bool {
    (t.watch)().iter().any(|(p, _)| p.is_dir())
}

/// `detected` for every tool, re-checked at most once a minute: a check stats a few folders per tool (the VS Code
/// extensions several per editor), ~3 ms in all, and `json()` goes out with every state.
fn detected_all() -> Vec<bool> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Vec<bool>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*c {
        Some((at, v)) if at.elapsed() < Duration::from_secs(60) => v.clone(),
        _ => {
            let v: Vec<bool> = TOOLS.iter().map(|t| crate::demo::on() || detected(t)).collect();
            *c = Some((Instant::now(), v.clone()));
            v
        }
    }
}

pub fn json() -> Value {
    let found = detected_all();
    Value::Array(
        TOOLS
            .iter()
            .zip(found)
            .map(|(t, found)| {
                json!({
                    "id": t.id,
                    "name": t.name,
                    "color": [t.color.0, t.color.1],
                    "beta": t.beta,
                    "detected": found,
                    "hasLimits": t.limits.is_some(),
                    "loginCmd": t.login_cmd,
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_unique_and_lowercase() {
        let mut seen = HashSet::new();
        for t in all() {
            assert!(seen.insert(t.id), "duplicate id {}", t.id);
            assert!(!t.id.is_empty() && t.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'), "bad id {}", t.id);
        }
    }

    #[test]
    fn colors_are_hex_and_distinct() {
        let hex = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
        let (mut l, mut d) = (HashSet::new(), HashSet::new());
        for t in all() {
            assert!(hex(t.color.0) && hex(t.color.1), "bad colour for {}", t.id);
            assert!(l.insert(t.color.0.to_uppercase()), "light colour reused by {}", t.id);
            assert!(d.insert(t.color.1.to_uppercase()), "dark colour reused by {}", t.id);
        }
    }

    #[test]
    fn first_three_are_the_old_tools() {
        let a = all();
        let want = [("antigravity", "#2E5BE6", "#6B8FF5"), ("claude", "#C7860E", "#E2A43A"), ("codex", "#0B8A73", "#33B596")];
        for (t, w) in a.iter().zip(want) {
            assert_eq!((t.id, t.color.0, t.color.1), w);
        }
        assert_eq!(name("claude"), "Claude Code");
        assert_eq!(name("nope"), "");
    }

    #[test]
    fn sources_match_registry() {
        let s: Vec<&str> = collectors::sources().iter().map(|x| x.0).collect();
        let a: Vec<&str> = all().iter().map(|t| t.id).collect();
        assert_eq!(s, a);
    }
}
