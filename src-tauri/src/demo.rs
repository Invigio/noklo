//! Demo mode (`TT_DEMO=1`): every supported tool shows made-up usage, sessions and plan limits, so the whole app
//! can be tried without the tools installed. Nothing is read from the real logs, no limit is asked from a provider,
//! and the data folder is a separate one (see `lib.rs::data_dir`), so real settings stay as they are.

use crate::collectors::{Event, FileRef, Meta, Parsed, Session};
use crate::limits::{ToolLimits, Window};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn on() -> bool {
    std::env::var_os("TT_DEMO").is_some_and(|v| !v.is_empty() && v != "0")
}

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// Sessions per tool; session 0 is today's.
const SESSIONS: usize = 14;
const PROJECTS: &[&str] = &["shop-api", "landing-page", "mobile-app", "data-pipeline", "docs-site", "game-jam"];

/// Models each tool reports, roughly as the tool would name them.
fn models(tool: &str) -> &'static [&'static str] {
    match tool {
        "antigravity" => &["gemini-3-pro", "claude-sonnet-4-5"],
        "claude" => &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"],
        "codex" => &["gpt-5.2-codex", "gpt-5.2"],
        "gemini" => &["gemini-3-pro", "gemini-3-flash"],
        "qwen" => &["qwen3-coder-plus"],
        "opencode" => &["claude-sonnet-5-5", "gpt-5.2"],
        "pi" => &["claude-sonnet-5-5"],
        "kimi" => &["kimi-k2"],
        "droid" => &["claude-opus-5-5", "gpt-5.2"],
        "grok" => &["grok-code-fast-1", "grok-4"],
        "amp" => &["claude-sonnet-5-5"],
        "copilot" => &["gpt-5.2", "claude-sonnet-4-5"],
        "cline" => &["claude-sonnet-5-5", "gemini-3-flash"],
        "roo" => &["claude-sonnet-5-5"],
        "kilo" => &["gpt-5.2-mini", "claude-haiku-5-5"],
        "goose" => &["gpt-5.2"],
        "zed" => &["claude-sonnet-5-5"],
        "mux" => &["claude-opus-5-5"],
        "kiro" => &["claude-sonnet-4-5"],
        "cursor" => &["claude-4.5-sonnet", "gpt-5.2"],
        "cowork" => &["claude-sonnet-5-5", "claude-opus-5-5"],
        "windsurf" => &["claude-sonnet-4-5"],
        _ => &["demo-model"],
    }
}

/// How much a tool is used, relative: the three main tools a lot, the rest less.
fn weight(i: usize) -> f64 {
    match i {
        0..=2 => 2.5,
        3..=5 => 0.8,
        _ => 0.2 + (i % 4) as f64 * 0.08,
    }
}

/// Small deterministic generator, so the same day gives the same data.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
}

fn now_ms() -> i64 {
    crate::prices::now_ms()
}

fn root() -> PathBuf {
    PathBuf::from("demo")
}

fn day_sig() -> String {
    format!("demo-{}", now_ms() / HOUR) // made again every hour, so "today" keeps moving
}

/// One "file" per tool and session; nothing is on disk, the parser makes the data from the name.
fn files() -> Vec<FileRef> {
    let sig = day_sig();
    crate::tools::all()
        .iter()
        .flat_map(|t| (0..SESSIONS).map(move |n| (t.id, n)))
        .map(|(id, n)| FileRef { app: id, file: root().join(id).join(format!("{n}.json")), sig: sig.clone(), min_interval_ms: 0 })
        .collect()
}

fn parse(path: &Path) -> Result<Parsed, String> {
    let tool = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let n: usize = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse().ok()).ok_or("bad demo name")?;
    let i = crate::tools::all().iter().position(|t| t.id == tool).ok_or("unknown tool")?;
    Ok(session(&tool, i, n, now_ms()))
}

fn session(tool: &str, i: usize, n: usize, now: i64) -> Parsed {
    let mut r = Rng::new((i as u64 + 1) * 1000 + n as u64 + 7);
    let ms = models(tool);
    let project = PROJECTS[(i * 2 + n) % PROJECTS.len()];
    let w = weight(i);
    // session 0 ends now-ish; the others go back up to ~4 months, most recent first
    let end = if n == 0 { now - (r.range(0.0, 0.6) * HOUR as f64) as i64 } else { now - (((n - 1) as f64 * 8.0 + (i % 8) as f64 + 1.0 + r.range(0.0, 0.9)) * DAY as f64) as i64 };
    let hours = if n == 0 { r.range(1.5, 4.0) } else { r.range(2.0, 30.0) };
    let start = end - (hours * HOUR as f64) as i64;
    let calls = ((hours * 60.0 * w).max(4.0) * r.range(0.6, 1.3)) as usize;
    let step = (end - start) / calls.max(1) as i64;
    let mut events = Vec::with_capacity(calls);
    let mut ctx = 0u64;
    for k in 0..calls {
        let ts = start + step * k as i64 + (r.next() * step as f64 * 0.8) as i64;
        let model = if r.next() < 0.75 { ms[0] } else { ms[(k % ms.len().max(1)).min(ms.len() - 1)] };
        let input = r.range(800.0, 9_000.0) as u64;
        let output = r.range(200.0, 3_500.0) as u64;
        ctx = (ctx + input + output).min(180_000);
        let cache_read = (ctx as f64 * r.range(0.7, 0.95)) as u64;
        let cw = if k % 6 == 0 { r.range(4_000.0, 20_000.0) as u64 } else { 0 };
        let reasoning = if model.contains("gpt") || model.contains("grok") { output / 3 } else { 0 };
        events.push(Event::new(ts, model, input, output, cache_read, cw, 0, reasoning, format!("demo-{tool}-{n}-{k}")));
    }
    let names: &[&str] = match tool {
        "codex" => &["shell", "apply_patch", "update_plan"],
        _ => &["Read", "Edit", "Bash", "Grep", "Write", "Task", "mcp__browser__click"],
    };
    let mut tools = BTreeMap::new();
    if matches!(tool, "claude" | "codex") {
        for (j, name) in names.iter().enumerate() {
            let c = (calls as f64 * r.range(0.05, 0.6) / (j as f64 + 1.0)) as u32;
            if c > 0 {
                tools.insert(name.to_string(), c);
            }
        }
    }
    let title = TITLES[(i + n * 3) % TITLES.len()];
    let s = Session {
        id: Some(format!("{tool}-{n}")),
        project: Some(project.into()),
        title: Some(title.into()),
        last_ts: events.last().map_or(end, |e| e.0),
        model: ms[0].into(),
        context: ctx,
        context_window: Some(if ms[0].starts_with("gemini") { 1_000_000 } else { 200_000 }),
        calls: events.len(),
        tools,
        usage: Default::default(),
        branch: matches!(tool, "claude" | "codex").then(|| ["main", "feat/updater", "fix/touchbar"][n % 3].to_string()),
    };
    Parsed { events, meta: Meta { project: Some(project.into()), session: Some(s), ..Default::default() } }
}

const TITLES: &[&str] = &[
    "Add a cart endpoint with tests",
    "Fix the flaky login test",
    "Rewrite the hero section",
    "Move CSV import to a worker",
    "Dark mode for the settings page",
    "Explain the retry logic",
    "Speed up the nightly job",
    "Upgrade to the new router",
    "Write the README quick start",
    "Level two: enemies and score",
    "Find why images load twice",
];

pub fn sources() -> Vec<(&'static str, crate::collectors::ListFn, crate::collectors::ParseFn)> {
    vec![("demo", files, parse)]
}

fn win(kind: &str, hours: f64, used: f64, resets_in_h: f64, scope: Option<&str>) -> Window {
    Window {
        kind: kind.into(),
        hours: Some(hours),
        scope: scope.map(Into::into),
        used_pct: used,
        resets_at: Some(now_ms() + (resets_in_h * HOUR as f64) as i64),
        ..Default::default()
    }
}

fn ok(plan: &str, windows: Vec<Window>) -> ToolLimits {
    ToolLimits { status: "ok".into(), plan: Some(plan.into()), windows: Some(windows), ..Default::default() }
}

fn l_antigravity() -> ToolLimits {
    let mut a = win("5h", 5.0, 42.0, 2.2, Some("Gemini"));
    a.models = vec!["gemini-3-pro".into()];
    ok("pro", vec![a, win("weekly", 168.0, 18.0, 90.0, Some("Gemini"))])
}
fn l_claude() -> ToolLimits {
    ok("max", vec![win("5h", 5.0, 81.0, 1.2, None), win("weekly", 168.0, 56.0, 50.0, None), win("weekly", 168.0, 34.0, 50.0, Some("Opus"))])
}
fn l_codex() -> ToolLimits {
    ok("plus", vec![win("5h", 5.0, 12.0, 4.0, None), win("weekly", 168.0, 38.0, 3.5, None)])
}
fn l_gemini() -> ToolLimits {
    ok("free", vec![win("daily", 24.0, 64.0, 9.0, None)])
}
fn l_copilot() -> ToolLimits {
    ok("pro", vec![win("monthly", 720.0, 27.0, 400.0, None)])
}
fn l_windsurf() -> ToolLimits {
    ok("pro", vec![win("monthly", 720.0, 31.0, 320.0, Some("Prompts")), win("monthly", 720.0, 18.0, 320.0, Some("Flow"))])
}

/// Made-up limits for the tools that have them; each source is read on the usual schedule but asks nobody.
pub fn limit_sources() -> Vec<(&'static str, crate::limits::SourceFn, i64)> {
    let f = |id: &str| -> Option<crate::limits::SourceFn> {
        Some(match id {
            "antigravity" => l_antigravity,
            "claude" => l_claude,
            "codex" => l_codex,
            "gemini" => l_gemini,
            "copilot" => l_copilot,
            "windsurf" => l_windsurf,
            _ => return None,
        })
    };
    crate::tools::all().iter().filter(|t| t.limits.is_some()).filter_map(|t| f(t.id).map(|s| (t.id, s, 60_000))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_gets_sessions_today_and_before() {
        let now = 1_796_000_000_000;
        for (i, t) in crate::tools::all().iter().enumerate() {
            let today = session(t.id, i, 0, now);
            assert!(!today.events.is_empty(), "{}", t.id);
            assert!(today.events.iter().all(|e| e.0 <= now && e.0 > now - DAY), "{}", t.id);
            let old = session(t.id, i, SESSIONS - 1, now);
            assert!(old.events.iter().all(|e| e.0 < now - 60 * DAY), "{}", t.id);
            // same input, same data
            assert_eq!(session(t.id, i, 3, now).events, session(t.id, i, 3, now).events);
        }
        assert_eq!(files().len(), crate::tools::all().len() * SESSIONS);
    }

    #[test]
    fn every_tool_with_limits_has_demo_limits() {
        let want = crate::tools::all().iter().filter(|t| t.limits.is_some()).count();
        assert_eq!(limit_sources().len(), want);
        for (_, f, _) in limit_sources() {
            assert_eq!(f().status, "ok");
        }
    }
}
