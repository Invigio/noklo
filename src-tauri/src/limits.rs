//! Plan limits: Antigravity (its local language server), Codex (ChatGPT usage API), Claude (Claude Code login).
//! Login tokens are read from each tool's own local login store and sent only to that tool's own server.
//! They are never written to disk, logged or passed to the UI.

use crate::collectors::home;
use crate::prices::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub kind: String,
    pub hours: Option<f64>,
    pub scope: Option<String>,
    pub used_pct: f64,
    pub resets_at: Option<i64>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    #[serde(default)]
    pub rate_per_hour: Option<f64>,
    #[serde(default)]
    pub runs_out_at: Option<i64>,
}

pub type Sample = (i64, f64, Option<i64>);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolLimits {
    pub status: String,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub windows: Option<Vec<Window>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub credits: Option<Value>,
    #[serde(default)]
    pub reset_credits: Option<u64>,
    /// Codex reset credits: title, what they reset, when granted and when they expire.
    #[serde(default)]
    pub reset_list: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
    #[serde(default)]
    pub history: Option<HashMap<String, Vec<Sample>>>,
    #[serde(default)]
    pub checked_at: Option<i64>,
    #[serde(default)]
    pub last_ok_at: Option<i64>,
}

fn status(s: &str) -> ToolLimits {
    ToolLimits { status: s.into(), ..Default::default() }
}

pub fn kind_from_hours(h: f64) -> (&'static str, Option<f64>) {
    if h <= 0.0 {
        ("span", None)
    } else if (h - 5.0).abs() < 0.6 {
        ("5h", Some(5.0))
    } else if (h - 24.0).abs() < 1.0 {
        ("daily", Some(24.0))
    } else if (144.0..=192.0).contains(&h) {
        ("weekly", Some(h))
    } else if (648.0..=768.0).contains(&h) {
        ("monthly", Some(h))
    } else {
        ("span", Some(h))
    }
}

fn agent(secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(secs)).build()
}

fn read_json(p: &std::path::Path) -> Option<Value> {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn parse_iso(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_str).and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp_millis())
}

// ---------------------------------------------------------------- Antigravity
struct Hub {
    port: u64,
    csrf: String,
}

fn antigravity_hubs() -> Vec<Hub> {
    let mut out: Vec<(f64, Hub, u64)> = Vec::new();
    for d in crate::collectors::AG_DIRS {
        let dir = home().join(".gemini").join(d).join("daemon");
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(j) = read_json(&p) else { continue };
            let (Some(port), Some(csrf), Some(pid)) = (j.get("httpPort").and_then(Value::as_u64), j.get("csrfToken").and_then(Value::as_str), j.get("pid").and_then(Value::as_u64)) else { continue };
            let mtime = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            out.push((mtime, Hub { port, csrf: csrf.into() }, pid));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0)); // newest first: PIDs get reused, stale files linger
    // A refused connection means that copy is gone; the CSRF token guards against a reused port.
    out.into_iter().take(4).map(|(_, h, _)| h).collect()
}

fn ls_call(hub: &Hub, method: &str) -> Result<Value, String> {
    agent(6)
        .post(&format!("http://127.0.0.1:{}/exa.language_server_pb.LanguageServerService/{method}", hub.port))
        .set("Content-Type", "application/json")
        .set("Connect-Protocol-Version", "1")
        .set("X-Codeium-Csrf-Token", &hub.csrf)
        .send_json(json!({ "metadata": { "ideName": "antigravity", "extensionName": "antigravity", "locale": "en" } }))
        .map_err(|e| e.to_string())?
        .into_json::<Value>()
        .map_err(|e| e.to_string())
}

fn ag_scope(name: &str) -> String {
    let l = name.to_lowercase();
    if l.contains("gemini") {
        "Gemini".into()
    } else if l.contains("claude") || l.contains("gpt") {
        "Claude + GPT-OSS".into()
    } else {
        name.into()
    }
}

pub fn antigravity() -> ToolLimits {
    let mut last_err: Option<String> = None;
    for hub in antigravity_hubs() {
        let sum = match ls_call(&hub, "RetrieveUserQuotaSummary") {
            Ok(v) => v,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };
        let st = ls_call(&hub, "GetUserStatus").unwrap_or(Value::Null);
        let mut windows = Vec::new();
        for g in sum.pointer("/response/groups").and_then(Value::as_array).into_iter().flatten() {
            let name = g.get("displayName").and_then(Value::as_str).unwrap_or("");
            let desc = g.get("description").and_then(Value::as_str).unwrap_or("");
            let models: Vec<String> = desc.split_once(':').map(|(_, m)| m.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            for b in g.get("buckets").and_then(Value::as_array).into_iter().flatten() {
                let remaining = b.get("remainingFraction").and_then(Value::as_f64).unwrap_or(0.0); // proto3 omits zero
                let kind = match b.get("window").and_then(Value::as_str).unwrap_or("") {
                    "5h" => "5h",
                    "weekly" => "weekly",
                    "daily" => "daily",
                    "monthly" => "monthly",
                    _ => "span",
                };
                windows.push(Window {
                    kind: kind.into(),
                    hours: match kind { "5h" => Some(5.0), "weekly" => Some(168.0), _ => None },
                    scope: Some(ag_scope(name)),
                    used_pct: ((1.0 - remaining) * 1000.0).round() / 10.0,
                    resets_at: parse_iso(b.get("resetTime")),
                    paused: b.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                    models: models.clone(),
                    ..Default::default()
                });
            }
        }
        let ps = st.pointer("/userStatus/planStatus").cloned().unwrap_or(Value::Null);
        let credits = ps.get("availablePromptCredits").map(|p| json!({ "prompt": p, "flow": ps.get("availableFlowCredits") }));
        return ToolLimits { status: "ok".into(), plan: ps.pointer("/planInfo/planName").and_then(Value::as_str).map(str::to_string), windows: Some(windows), credits, ..Default::default() };
    }
    match last_err {
        // Nothing answering = Antigravity is closed (stale daemon files are normal after it exits).
        None => status("offline"),
        Some(e) if e.contains("onnection") || e.contains("refused") || e.contains("timed out") || e.contains("reset") => status("offline"),
        Some(e) => ToolLimits { detail: Some(e), ..status("error") },
    }
}

// ---------------------------------------------------------------- Codex (ChatGPT)
fn http_status(e: &ureq::Error) -> Option<u16> {
    match e {
        ureq::Error::Status(c, _) => Some(*c),
        _ => None,
    }
}

pub fn codex() -> ToolLimits {
    let base = std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".codex"));
    let Some(auth) = read_json(&base.join("auth.json")) else { return status("login") };
    let (Some(token), account) = (auth.pointer("/tokens/access_token").and_then(Value::as_str), auth.pointer("/tokens/account_id").and_then(Value::as_str).unwrap_or("")) else { return status("login") };
    let res = agent(15).get("https://chatgpt.com/backend-api/wham/usage").set("Authorization", &format!("Bearer {token}")).set("ChatGPT-Account-Id", account).set("User-Agent", "codex_cli_rs").call();
    let j: Value = match res {
        Ok(r) => match r.into_json() {
            Ok(v) => v,
            Err(e) => return ToolLimits { detail: Some(e.to_string()), ..status("error") },
        },
        Err(e) => {
            return match http_status(&e) {
                Some(401 | 403) => status("expired"),
                Some(429) => status("busy"),
                Some(c) => ToolLimits { detail: Some(format!("HTTP {c}")), ..status("error") },
                None => ToolLimits { detail: Some(e.to_string()), ..status("error") },
            }
        }
    };
    let win = |w: &Value, scope: Option<String>| {
        let (kind, hours) = kind_from_hours(w.get("limit_window_seconds").and_then(Value::as_f64).unwrap_or(0.0) / 3600.0);
        let resets_at = w.get("reset_at").and_then(Value::as_i64).map(|s| s * 1000).or_else(|| w.get("reset_after_seconds").and_then(Value::as_i64).map(|s| now_ms() + s * 1000));
        Window { kind: kind.into(), hours, scope, used_pct: w.get("used_percent").and_then(Value::as_f64).unwrap_or(0.0), resets_at, ..Default::default() }
    };
    let mut windows = Vec::new();
    for k in ["primary_window", "secondary_window"] {
        if let Some(w) = j.pointer(&format!("/rate_limit/{k}")).filter(|w| w.is_object()) {
            windows.push(win(w, None));
        }
    }
    for extra in j.get("additional_rate_limits").and_then(Value::as_array).into_iter().flatten() {
        let r = extra.get("rate_limit").unwrap_or(extra);
        let name = extra.get("limit_name").or_else(|| extra.get("metered_feature")).and_then(Value::as_str).map(str::to_string);
        for k in ["primary_window", "secondary_window"] {
            if let Some(w) = r.get(k).filter(|w| w.is_object()) {
                windows.push(win(w, name.clone()));
            }
        }
    }
    if let Some(w) = j.pointer("/code_review_rate_limit/primary_window").filter(|w| w.is_object()) {
        windows.push(win(w, Some("Code review".into())));
    }
    // Details of the free limit resets (same source the Codex app uses).
    let reset_list = agent(15)
        .get("https://chatgpt.com/backend-api/wham/rate-limit-reset-credits")
        .set("Authorization", &format!("Bearer {token}"))
        .set("ChatGPT-Account-Id", account)
        .set("User-Agent", "codex_cli_rs")
        .call()
        .ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .map(|v| {
            v.get("credits").and_then(Value::as_array).into_iter().flatten().map(|c| json!({
                "title": c.get("title"),
                "type": c.get("reset_type"),
                "status": c.get("status"),
                "supported": c.get("is_supported_by_plan"),
                "grantedAt": parse_iso(c.get("granted_at")),
                "expiresAt": parse_iso(c.get("expires_at")),
            })).collect::<Vec<_>>()
        });
    let available = reset_list.as_ref().map(|l| l.iter().filter(|c| c["status"] == "available").count() as u64);
    ToolLimits {
        status: "ok".into(),
        plan: j.get("plan_type").and_then(Value::as_str).map(str::to_string),
        windows: Some(windows),
        reset_credits: available.or_else(|| j.pointer("/rate_limit_reset_credits/available_count").and_then(Value::as_u64)),
        reset_list,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- Claude (Claude Code login)
fn claude_credentials_file() -> PathBuf {
    std::env::var("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| home().join(".claude")).join(".credentials.json")
}

/// When Claude Code last wrote its login (it does so on every token refresh). None on macOS (Keychain).
pub fn claude_credentials_changed_at() -> Option<i64> {
    let t = std::fs::metadata(claude_credentials_file()).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// Opens a terminal running `claude`: starting it refreshes an expired login (or asks to log in again).
/// The new login is picked up by `poll`, which re-reads Claude as soon as the login file changes.
pub fn open_claude_terminal() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        return std::process::Command::new("cmd").args(["/c", "start", "Claude Code", "cmd", "/k", "claude"]).creation_flags(CREATE_NO_WINDOW).spawn().is_ok();
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("osascript")
            .args(["-e", "tell application \"Terminal\" to do script \"claude\"", "-e", "tell application \"Terminal\" to activate"])
            .spawn()
            .is_ok();
    }
    #[allow(unreachable_code)]
    {
        for (bin, args) in [("x-terminal-emulator", &["-e", "claude"][..]), ("gnome-terminal", &["--", "claude"][..]), ("konsole", &["-e", "claude"][..]), ("xterm", &["-e", "claude"][..])] {
            if std::process::Command::new(bin).args(args).spawn().is_ok() {
                return true;
            }
        }
        false
    }
}

fn claude_credentials() -> Option<Value> {
    if let Some(v) = read_json(&claude_credentials_file()) {
        return Some(v);
    }
    #[cfg(target_os = "macos")]
    {
        // macOS: Claude Code keeps its login in the Keychain.
        let out = std::process::Command::new("security").args(["find-generic-password", "-s", "Claude Code-credentials", "-w"]).output().ok()?;
        return serde_json::from_slice(String::from_utf8_lossy(&out.stdout).trim().as_bytes()).ok();
    }
    #[allow(unreachable_code)]
    None
}

pub fn claude() -> ToolLimits {
    let Some(cred) = claude_credentials() else { return status("login") };
    let o = cred.get("claudeAiOauth").cloned().unwrap_or(Value::Null);
    let Some(token) = o.get("accessToken").and_then(Value::as_str) else { return status("login") };
    let plan = o.get("subscriptionType").and_then(Value::as_str).map(str::to_string);
    if o.get("expiresAt").and_then(Value::as_i64).is_some_and(|t| t < now_ms()) {
        return ToolLimits { plan, ..status("expired") };
    }
    let res = agent(15).get("https://api.anthropic.com/api/oauth/usage").set("Authorization", &format!("Bearer {token}")).set("anthropic-beta", "oauth-2025-04-20").set("Content-Type", "application/json").call();
    let j: Value = match res {
        Ok(r) => match r.into_json() {
            Ok(v) => v,
            Err(e) => return ToolLimits { plan, detail: Some(e.to_string()), ..status("error") },
        },
        Err(e) => {
            return match http_status(&e) {
                Some(401) => ToolLimits { plan, ..status("expired") },
                Some(429) => ToolLimits { plan, ..status("busy") },
                Some(c) => ToolLimits { plan, detail: Some(format!("HTTP {c}")), ..status("error") },
                None => ToolLimits { plan, detail: Some(e.to_string()), ..status("error") },
            }
        }
    };
    let mut windows = Vec::new();
    for (k, v) in j.as_object().into_iter().flatten() {
        let Some(util) = v.get("utilization").and_then(Value::as_f64) else { continue };
        let (kind, scope) = match k.as_str() {
            "five_hour" => ("5h", None),
            "seven_day" => ("weekly", None),
            "seven_day_opus" => ("weekly", Some("Opus".to_string())),
            "seven_day_sonnet" => ("weekly", Some("Sonnet".to_string())),
            "seven_day_oauth_apps" => ("weekly", Some("Apps".to_string())),
            other => ("span", Some(other.replace('_', " "))),
        };
        windows.push(Window { kind: kind.into(), hours: Some(if kind == "5h" { 5.0 } else { 168.0 }), scope, used_pct: (util * 10.0).round() / 10.0, resets_at: parse_iso(v.get("resets_at")), ..Default::default() });
    }
    let extra = j.get("extra_usage").filter(|e| e.get("is_enabled").and_then(Value::as_bool) == Some(true)).map(|e| json!({ "used": e.get("used_credits"), "limit": e.get("monthly_limit") }));
    ToolLimits { status: "ok".into(), plan, windows: Some(windows), extra, ..Default::default() }
}

// ---------------------------------------------------------------- history + forecast
fn win_key(w: &Window) -> String {
    format!("{}|{}", w.kind, w.scope.clone().unwrap_or_default())
}

/// What the renewal check remembers between runs, per "tool|kind|scope".
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct RenewMemory {
    /// Last read of the window: (resetsAt, usedPct).
    #[serde(default)]
    pub last: HashMap<String, (i64, f64)>,
    /// The renewal (resetsAt) already announced.
    #[serde(default)]
    pub announced: HashMap<String, i64>,
}

/// Windows that renewed since the last check: their renewal time has passed and they had been used (>= 1 %).
/// Looks at both the window as read now and as remembered from before, so a renewal is caught even when the
/// next read (already showing the fresh period) comes in before this check runs. Renewals older than 6 h
/// (app closed, computer asleep) are not announced.
pub fn renewals(limits: &HashMap<String, ToolLimits>, mem: &mut RenewMemory, now: i64) -> Vec<(String, Window)> {
    const STALE: i64 = 6 * 3_600_000;
    let mut out = Vec::new();
    let mut tools: Vec<_> = limits.iter().collect();
    tools.sort_by(|a, b| a.0.cmp(b.0));
    for (tool, l) in tools {
        for w in l.windows.iter().flatten().filter(|w| !w.paused) {
            let key = format!("{tool}|{}", win_key(w));
            let mut seen = vec![];
            if let Some(&(r, used)) = mem.last.get(&key) {
                seen.push((r, used));
            }
            if let Some(r) = w.resets_at {
                seen.push((r, w.used_pct));
            }
            for (r, used) in seen {
                if r <= now && now - r <= STALE && used >= 1.0 && mem.announced.get(&key) != Some(&r) {
                    mem.announced.insert(key.clone(), r);
                    out.push((tool.clone(), w.clone()));
                    break;
                }
            }
            if let Some(r) = w.resets_at {
                mem.last.insert(key, (r, w.used_pct));
            }
        }
    }
    out
}

/// Samples (ts, usedPct, resetsAt) per window, kept for the current reset period only (max 400 points).
pub fn add_samples(history: Option<&HashMap<String, Vec<Sample>>>, windows: &[Window], now: i64) -> HashMap<String, Vec<Sample>> {
    let mut out = HashMap::new();
    for w in windows.iter().filter(|w| !w.paused) {
        let key = win_key(w);
        let mut h: Vec<Sample> = history.and_then(|h| h.get(&key)).cloned().unwrap_or_default().into_iter().filter(|(ts, _, reset)| *reset == w.resets_at && now - ts < 8 * 86_400_000).collect();
        let push = match h.last() {
            None => true,
            Some(l) => l.1 != w.used_pct || now - l.0 > 15 * 60_000,
        };
        if push {
            h.push((now, w.used_pct, w.resets_at));
        }
        let skip = h.len().saturating_sub(400);
        out.insert(key, h.split_off(skip));
    }
    out
}

/// Burn rate and when the window would run out at that pace (None if it lasts until it renews).
pub fn forecast(samples: &[Sample], w: &Window, now: i64) -> (Option<f64>, Option<i64>) {
    if w.paused || w.used_pct >= 100.0 {
        return (None, None);
    }
    let h = 3_600_000.0;
    let min_span = if w.kind == "5h" { 0.5 * h } else { 6.0 * h }; // shorter history is too noisy to extrapolate
    if samples.len() < 2 || ((samples[samples.len() - 1].0 - samples[0].0) as f64) < min_span {
        // Not enough history: average pace since this window started (resetsAt - length).
        let (Some(hours), Some(reset)) = (w.hours, w.resets_at) else { return (None, None) };
        if w.used_pct <= 0.0 {
            return (None, None);
        }
        let elapsed = (now as f64 - (reset as f64 - hours * h)) / h;
        if elapsed < 0.25 {
            return (None, None);
        }
        let rate = w.used_pct / elapsed;
        let out = now + ((100.0 - w.used_pct) / rate * h) as i64;
        return (Some(rate), (out < reset).then_some(out));
    }
    // 5 h: the pace of the last 2 hours. Longer windows: the average over the whole period so far, so nights,
    // breaks and time spent locked out by the 5-hour limit count too (one busy day is not extrapolated to the week).
    let first = if w.kind == "5h" {
        let recent: Vec<&Sample> = samples.iter().filter(|s| (now - s.0) as f64 <= 2.0 * h).collect();
        if recent.len() >= 2 { recent[0] } else { &samples[samples.len() - 2] }
    } else {
        &samples[0]
    };
    let last = &samples[samples.len() - 1];
    let hours = (last.0 - first.0) as f64 / h;
    if hours < 0.1 {
        return (None, None);
    }
    let rate = (last.1 - first.1) / hours;
    if rate <= 0.05 {
        return (Some(rate.max(0.0)), None);
    }
    let out = now + ((100.0 - w.used_pct) / rate * h) as i64;
    (Some(rate), if w.resets_at.is_some_and(|r| out > r) { None } else { Some(out) })
}

/// While the 5-hour limit of the same group is used up, nothing is spent from the longer limits.
/// That pause (from when the 5 h limit runs out until it renews) pushes their run-out time back.
pub fn pause_for_5h(ws: &mut [Window], now: i64) {
    let short: Vec<(Option<String>, i64)> = ws
        .iter()
        .filter(|w| w.kind == "5h" && !w.paused)
        .filter_map(|w| {
            let reset = w.resets_at?;
            let start = if w.used_pct >= 100.0 { now } else { w.runs_out_at? };
            (reset > start).then_some((w.scope.clone(), reset - start))
        })
        .collect();
    for w in ws.iter_mut().filter(|w| w.kind != "5h") {
        let Some(out) = w.runs_out_at else { continue };
        let Some((_, gap)) = short.iter().find(|(s, _)| *s == w.scope) else { continue };
        let out = out + gap;
        w.runs_out_at = if w.resets_at.is_some_and(|r| out > r) { None } else { Some(out) };
    }
}

// ---------------------------------------------------------------- poller
pub type SourceFn = fn() -> ToolLimits;

pub struct Limits {
    file: PathBuf,
    state: Mutex<HashMap<String, ToolLimits>>,
    last_run: Mutex<HashMap<String, i64>>,
    sources: Vec<(&'static str, SourceFn, i64)>,
}

impl Limits {
    pub fn new(data_dir: &std::path::Path, sources: Option<Vec<(&'static str, SourceFn, i64)>>) -> Self {
        let file = data_dir.join("limits.json");
        let mut state: HashMap<String, ToolLimits> = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        state.retain(|_, v| v.windows.iter().flatten().all(|w| !w.kind.is_empty()));
        Limits {
            file,
            state: Mutex::new(state),
            last_run: Mutex::new(HashMap::new()),
            sources: sources.unwrap_or_else(|| vec![("antigravity", antigravity as SourceFn, 60_000), ("codex", codex as SourceFn, 180_000), ("claude", claude as SourceFn, 180_000)]),
        }
    }

    pub fn json(&self) -> Value {
        serde_json::to_value(&*self.state.lock().unwrap()).unwrap_or(Value::Null)
    }

    pub fn get(&self) -> HashMap<String, ToolLimits> {
        self.state.lock().unwrap().clone()
    }

    /// Polls each source that is due (forced refreshes: at most one per 30 s per source). Returns true if anything changed.
    pub fn poll(&self, force: bool) -> bool {
        let now = now_ms();
        let due: Vec<(&'static str, SourceFn)> = {
            let mut lr = self.last_run.lock().unwrap();
            let due: Vec<(&'static str, SourceFn)> = self
                .sources
                .iter()
                // Claude also as soon as its login file changes (a refreshed login): no waiting out the 3 minutes.
                .filter(|(k, _, every)| {
                    lr.get(*k).map_or(true, |t| {
                        now - t >= if force { 30_000 } else { *every } || (*k == "claude" && claude_credentials_changed_at().is_some_and(|m| m > *t))
                    })
                })
                .map(|(k, f, _)| (*k, *f))
                .collect();
            for (k, _) in &due {
                lr.insert(k.to_string(), now);
            }
            due
        };
        if due.is_empty() {
            return false;
        }
        let results: Vec<(&str, ToolLimits)> = std::thread::scope(|s| {
            let hs: Vec<_> = due.iter().map(|(k, f)| (*k, s.spawn(*f))).collect();
            hs.into_iter().map(|(k, h)| (k, h.join().unwrap_or_else(|_| ToolLimits { detail: Some("crashed".into()), ..status("error") }))).collect()
        });
        let mut changed = false;
        let mut state = self.state.lock().unwrap();
        for (k, mut r) in results {
            let now = now_ms();
            let prev = state.get(k).cloned();
            // Throttled (429) right after a good read: not worth an error, keep showing the numbers.
            let throttled = r.status == "busy" || (r.status == "error" && r.detail.as_deref().is_some_and(|d| d.contains("429")));
            if throttled && prev.as_ref().is_some_and(|p| p.status == "ok" && p.last_ok_at.is_some_and(|t| now - t < 30 * 60_000)) {
                continue;
            }
            if r.status == "ok" {
                let wins = r.windows.clone().unwrap_or_default();
                let history = add_samples(prev.as_ref().and_then(|p| p.history.as_ref()), &wins, now);
                if let Some(ws) = r.windows.as_mut() {
                    for w in ws.iter_mut() {
                        let (rate, out) = forecast(history.get(&win_key(w)).map(Vec::as_slice).unwrap_or(&[]), w, now);
                        w.rate_per_hour = rate;
                        w.runs_out_at = out;
                    }
                    pause_for_5h(ws, now);
                }
                r.history = Some(history);
                r.checked_at = Some(now);
                r.last_ok_at = Some(now);
            } else {
                // Keep the last good numbers so the UI can show "last known state from ...".
                if let Some(p) = prev.filter(|p| p.windows.is_some()) {
                    r.windows = p.windows;
                    r.history = p.history;
                    r.credits = p.credits;
                    r.reset_credits = p.reset_credits;
                    r.reset_list = p.reset_list;
                    r.last_ok_at = p.last_ok_at;
                    if r.plan.is_none() {
                        r.plan = p.plan;
                    }
                }
                r.checked_at = Some(now);
            }
            state.insert(k.to_string(), r);
            changed = true;
        }
        if changed {
            let _ = std::fs::write(&self.file, serde_json::to_string(&*state).unwrap_or_default());
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: i64 = 3_600_000;

    #[test]
    fn forecast_runs_out_before_renewal() {
        let now = now_ms();
        let w = Window { kind: "5h".into(), hours: Some(5.0), used_pct: 50.0, resets_at: Some(now + 3 * H), ..Default::default() };
        let h = add_samples(None, &[Window { used_pct: 30.0, ..w.clone() }], now - H);
        let h = add_samples(Some(&h), &[w.clone()], now);
        let (rate, out) = forecast(&h["5h|"], &w, now);
        assert_eq!(rate, Some(20.0));
        assert_eq!((out.unwrap() - now) / 60_000, 150);
        let w2 = Window { resets_at: Some(now + H), ..w.clone() };
        assert_eq!(forecast(&h["5h|"], &w2, now).1, None);
        let fresh = add_samples(Some(&h), &[Window { resets_at: Some(now + 9 * H), ..w }], now);
        assert_eq!(fresh["5h|"].len(), 1);
    }

    #[test]
    fn weekly_uses_whole_period_and_waits_for_5h() {
        let now = now_ms();
        let wk = Window { kind: "weekly".into(), hours: Some(168.0), used_pct: 0.0, resets_at: Some(now + 100 * H), ..Default::default() };
        // 0 -> 10 % over 20 h, but 0 -> 10 % only in the last 2 of them: the pace is 0.5 %/h, not 5 %/h
        let h = add_samples(None, &[wk.clone()], now - 20 * H);
        let h = add_samples(Some(&h), &[wk.clone()], now - 2 * H);
        let w = Window { used_pct: 10.0, ..wk.clone() };
        let h = add_samples(Some(&h), &[w.clone()], now);
        let (rate, out) = forecast(&h["weekly|"], &w, now);
        assert_eq!(rate, Some(0.5));
        assert_eq!(out, None); // 180 h needed, renews in 100 h
        // 5 h limit used up for the next 3 h: the weekly run-out moves 3 h later
        let mut ws = vec![
            Window { kind: "5h".into(), hours: Some(5.0), used_pct: 100.0, resets_at: Some(now + 3 * H), ..Default::default() },
            Window { kind: "weekly".into(), used_pct: 90.0, resets_at: Some(now + 50 * H), runs_out_at: Some(now + 10 * H), ..Default::default() },
        ];
        pause_for_5h(&mut ws, now);
        assert_eq!(ws[1].runs_out_at, Some(now + 13 * H));
    }

    fn lim(windows: Vec<Window>) -> HashMap<String, ToolLimits> {
        HashMap::from([("claude".to_string(), ToolLimits { status: "ok".into(), windows: Some(windows), ..Default::default() })])
    }

    #[test]
    fn renewal_announced_once_when_time_passes() {
        let now = now_ms();
        let w = Window { kind: "5h".into(), used_pct: 70.0, resets_at: Some(now + H), ..Default::default() };
        let mut mem = RenewMemory::default();
        assert!(renewals(&lim(vec![w.clone()]), &mut mem, now).is_empty(), "not yet");
        // an hour later, before the next read: the stored window's renewal time has passed
        let got = renewals(&lim(vec![w.clone()]), &mut mem, now + H + 1000);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "claude");
        assert!(renewals(&lim(vec![w.clone()]), &mut mem, now + H + 20_000).is_empty(), "announced only once");
        // the next read shows the fresh period: nothing new
        let fresh = Window { used_pct: 0.0, resets_at: Some(now + 6 * H), ..w };
        assert!(renewals(&lim(vec![fresh]), &mut mem, now + H + 60_000).is_empty());
    }

    #[test]
    fn renewal_caught_when_fresh_read_comes_first() {
        let now = now_ms();
        let w = Window { kind: "weekly".into(), used_pct: 40.0, resets_at: Some(now + H), ..Default::default() };
        let mut mem = RenewMemory::default();
        renewals(&lim(vec![w.clone()]), &mut mem, now);
        // the API already reports the new week when we look again
        let fresh = Window { used_pct: 0.0, resets_at: Some(now + 169 * H), ..w };
        assert_eq!(renewals(&lim(vec![fresh.clone()]), &mut mem, now + H + 5000).len(), 1);
        assert!(renewals(&lim(vec![fresh]), &mut mem, now + H + 25_000).is_empty());
    }

    #[test]
    fn renewal_skips_unused_paused_and_stale() {
        let now = now_ms();
        let unused = Window { kind: "5h".into(), used_pct: 0.0, resets_at: Some(now - 1000), ..Default::default() };
        let paused = Window { kind: "weekly".into(), used_pct: 50.0, resets_at: Some(now - 1000), paused: true, ..Default::default() };
        let stale = Window { kind: "daily".into(), used_pct: 50.0, resets_at: Some(now - 7 * H), ..Default::default() };
        let no_time = Window { kind: "monthly".into(), used_pct: 50.0, resets_at: None, ..Default::default() };
        let mut mem = RenewMemory::default();
        assert!(renewals(&lim(vec![unused, paused, stale, no_time]), &mut mem, now).is_empty());
        // round-trips through JSON (kept in window.json between runs)
        let back: RenewMemory = serde_json::from_value(serde_json::to_value(&mem).unwrap()).unwrap();
        assert_eq!(back, mem);
    }

    static mut NEXT: u8 = 0;
    fn fake() -> ToolLimits {
        match unsafe { NEXT } {
            0 => ToolLimits { status: "ok".into(), plan: Some("pro".into()), windows: Some(vec![Window { kind: "5h".into(), used_pct: 40.0, resets_at: Some(now_ms() + H), ..Default::default() }]), ..Default::default() },
            1 => status("busy"),
            _ => status("expired"),
        }
    }

    #[test]
    fn keeps_last_good_and_tolerates_429() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("limits.json"), r#"{"codex":{"status":"ok","windows":[{"name":"x","usedPct":1}]}}"#).unwrap();
        let l = Limits::new(dir.path(), Some(vec![("claude", fake as SourceFn, 0)]));
        assert!(!l.get().contains_key("codex"), "old format dropped");
        l.poll(false);
        assert_eq!(l.get()["claude"].windows.as_ref().unwrap()[0].used_pct, 40.0);
        unsafe { NEXT = 1 };
        l.poll(false);
        assert_eq!(l.get()["claude"].status, "ok");
        unsafe { NEXT = 2 };
        l.poll(false);
        let c = &l.get()["claude"];
        assert_eq!(c.status, "expired");
        assert_eq!(c.windows.as_ref().unwrap()[0].used_pct, 40.0);
        assert!(c.last_ok_at.is_some());
    }
}
