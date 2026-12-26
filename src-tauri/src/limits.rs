//! Plan limits: Antigravity (its local language server), Codex (ChatGPT usage API), Claude (Claude Code login),
//! Gemini CLI (its Google sign-in), GitHub Copilot CLI (a plain-text sign-in only).
//! Login tokens are read from each tool's own local login store and sent only to that tool's own server.
//! They are never written to disk, logged or passed to the UI.

use crate::collectors::home;
use crate::prices::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
    ureq::AgentBuilder::new().timeout(Duration::from_secs(secs)).redirects(0).build()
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
            if !(1..=65535).contains(&port) {
                continue;
            }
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
                let remaining = b.get("remainingFraction").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1.0); // proto3 omits zero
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
    let mut main = codex_from_dir(&base);
    for (name, dir) in crate::collectors::extra_profiles("codex") {
        let extra = codex_from_dir(&dir);
        if extra.status == "ok" {
            let extra_ws: Vec<Window> = extra
                .windows
                .unwrap_or_default()
                .into_iter()
                .map(|mut w| {
                    w.scope = Some(match w.scope {
                        Some(s) => format!("{name} · {s}"),
                        None => name.clone(),
                    });
                    w
                })
                .collect();
            if main.status == "ok" {
                main.windows.get_or_insert_with(Vec::new).extend(extra_ws);
            } else {
                main = ToolLimits { windows: Some(extra_ws), ..extra };
            }
        }
    }
    main
}

fn codex_from_dir(base: &Path) -> ToolLimits {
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

/// The file a tool rewrites whenever its sign-in changes (Claude Code on every token refresh, Gemini CLI on
/// sign-in and refresh). None for tools without one (or on macOS for Claude, which uses the Keychain).
pub fn login_file(id: &str) -> Option<PathBuf> {
    match id {
        "claude" => Some(claude_credentials_file()),
        "gemini" => Some(gemini_creds_file()),
        _ => None,
    }
}

/// When the tool last wrote its sign-in file.
pub fn login_file_changed_at(id: &str) -> Option<i64> {
    let t = std::fs::metadata(login_file(id)?).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// Opens a terminal running a tool's own CLI (`claude`, `gemini`): starting it refreshes an expired sign-in (or
/// asks to sign in again). The new sign-in is picked up by `poll`, which re-reads the tool as soon as its login
/// file changes. `cmd` comes from the tool registry only (`login_cmd`), never from the UI.
pub fn open_login_terminal(cmd: &str) -> bool {
    if cmd.is_empty() || !cmd.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // `start` takes its first argument as the window title only when it is quoted: the space makes Rust quote it.
        let title = format!("{cmd} sign-in");
        return std::process::Command::new("cmd").args(["/c", "start", &title, "cmd", "/k", cmd]).creation_flags(CREATE_NO_WINDOW).spawn().is_ok();
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("osascript")
            .args(["-e", &format!("tell application \"Terminal\" to do script \"{cmd}\""), "-e", "tell application \"Terminal\" to activate"])
            .spawn()
            .is_ok();
    }
    #[allow(unreachable_code)]
    {
        for (bin, args) in [("x-terminal-emulator", &["-e", cmd][..]), ("gnome-terminal", &["--", cmd][..]), ("konsole", &["-e", cmd][..]), ("xterm", &["-e", cmd][..])] {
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

/// Claude limits: the OAuth usage endpoint, with the latest status-line reading laid over it (see statusline.rs).
/// Extra account folders configured in Settings → Layout → Tools are polled too, with scopes prefixed by profile name.
pub fn claude() -> ToolLimits {
    let r = claude_oauth_from_cred(claude_credentials());
    let mut main = match crate::statusline::read() {
        Some(sl) => crate::statusline::overlay(r, &sl, now_ms()),
        None => r,
    };
    for (name, dir) in crate::collectors::extra_profiles("claude") {
        let extra = claude_oauth_from_cred(read_json(&dir.join(".credentials.json")));
        if extra.status == "ok" {
            let extra_ws: Vec<Window> = extra
                .windows
                .unwrap_or_default()
                .into_iter()
                .map(|mut w| {
                    w.scope = Some(match w.scope {
                        Some(s) => format!("{name} · {s}"),
                        None => name.clone(),
                    });
                    w
                })
                .collect();
            if main.status == "ok" {
                main.windows.get_or_insert_with(Vec::new).extend(extra_ws);
            } else {
                main = ToolLimits { windows: Some(extra_ws), ..extra };
            }
        }
    }
    main
}

fn claude_oauth_from_cred(cred: Option<Value>) -> ToolLimits {
    let Some(cred) = cred else { return status("login") };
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

// ---------------------------------------------------------------- shared HTTP seam (tests feed recorded JSON)
#[derive(Debug)]
pub enum HttpErr {
    /// HTTP status and the response body (Google's error details say why a call was refused).
    Status(u16, String),
    Net(String),
}

fn to_http_err(e: ureq::Error) -> HttpErr {
    match e {
        ureq::Error::Status(c, r) => HttpErr::Status(c, r.into_string().unwrap_or_default()),
        e => HttpErr::Net(e.to_string()),
    }
}

/// A failed call as a limits status, the same way Claude's is reported.
fn http_fail(e: HttpErr, plan: Option<String>) -> ToolLimits {
    match e {
        HttpErr::Status(401, _) => ToolLimits { plan, ..status("expired") },
        HttpErr::Status(429, _) => ToolLimits { plan, ..status("busy") },
        HttpErr::Status(c, _) => ToolLimits { plan, detail: Some(format!("HTTP {c}")), ..status("error") },
        HttpErr::Net(e) => ToolLimits { plan, detail: Some(e), ..status("error") },
    }
}

// ---------------------------------------------------------------- Gemini CLI (its Google sign-in)
// Sources: CodexBar docs/gemini.md and Sources/CodexBarCore/Providers/Gemini/GeminiStatusProbe.swift
// (github.com/steipete/CodexBar). Login file `~/.gemini/oauth_creds.json` {access_token, refresh_token, expiry_date (ms)}.
// Tier + project: POST cloudcode-pa.googleapis.com/v1internal:loadCodeAssist {metadata:{ideType:GEMINI_CLI,pluginType:GEMINI}}
// -> {currentTier{id}, paidTier{name}, cloudaicompanionProject}. Quota: POST .../v1internal:retrieveUserQuota {project}
// -> {buckets:[{modelId, tokenType, remainingFraction, resetTime}]}; per model the lowest remainingFraction counts,
// grouped Pro / Flash / Flash Lite, 24 h windows. Unlike CodexBar, Tallyo never refreshes the token (no call to
// oauth2.googleapis.com, no client secret): an expired token shows "expired" and running `gemini` renews it.
const CODE_ASSIST: &str = "https://cloudcode-pa.googleapis.com/v1internal";

fn gemini_creds_file() -> PathBuf {
    // Gemini CLI's own home override (same rule as the usage reader).
    let base = std::env::var("GEMINI_CLI_HOME").ok().filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(home);
    base.join(".gemini").join("oauth_creds.json")
}

fn gemini_tier(m: &str) -> Option<&'static str> {
    let m = m.to_lowercase();
    if m.contains("flash-lite") {
        Some("Flash Lite")
    } else if m.contains("flash") {
        Some("Flash")
    } else if m.contains("pro") {
        Some("Pro")
    } else {
        None
    }
}

/// retrieveUserQuota response -> one daily window per model family (the most used model of the family counts).
pub fn parse_gemini_quota(j: &Value) -> Vec<Window> {
    let mut models: Vec<(String, f64, Option<i64>)> = Vec::new();
    for b in j.get("buckets").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(left)) = (b.get("modelId").and_then(Value::as_str), b.get("remainingFraction").and_then(Value::as_f64)) else { continue };
        let reset = parse_iso(b.get("resetTime"));
        match models.iter_mut().find(|m| m.0 == id) {
            Some(m) if left < m.1 => (m.1, m.2) = (left, reset),
            Some(_) => {}
            None => models.push((id.to_string(), left, reset)),
        }
    }
    models.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out: Vec<Window> = Vec::new();
    for (id, left, reset) in models {
        let scope = gemini_tier(&id).map(str::to_string).unwrap_or_else(|| id.clone());
        let used = ((1.0 - left.clamp(0.0, 1.0)) * 1000.0).round() / 10.0;
        match out.iter_mut().find(|w| w.scope.as_deref() == Some(scope.as_str())) {
            Some(w) => {
                w.models.push(id);
                if used > w.used_pct {
                    (w.used_pct, w.resets_at) = (used, reset);
                }
            }
            None => out.push(Window { kind: "daily".into(), hours: Some(24.0), scope: Some(scope), used_pct: used, resets_at: reset, models: vec![id], ..Default::default() }),
        }
    }
    let rank = |w: &Window| ["Pro", "Flash", "Flash Lite"].iter().position(|s| w.scope.as_deref() == Some(*s)).unwrap_or(3);
    out.sort_by_key(rank);
    out
}

fn gemini_plan(ca: &Value) -> Option<String> {
    if let Some(n) = ca.pointer("/paidTier/name").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        return Some(n.to_string());
    }
    Some(
        match ca.pointer("/currentTier/id").and_then(Value::as_str)? {
            "free-tier" => "Free",
            "standard-tier" => "Paid",
            "legacy-tier" => "Legacy",
            other => other,
        }
        .to_string(),
    )
}

/// `post(url, bearer token, body)`; the token goes to Google's Code Assist API only.
pub fn gemini_from(creds: Option<Value>, now: i64, post: &dyn Fn(&str, &str, &Value) -> Result<Value, HttpErr>) -> ToolLimits {
    let Some(c) = creds else { return status("login") };
    let Some(token) = c.get("access_token").and_then(Value::as_str).filter(|t| !t.is_empty()) else { return status("login") };
    if c.get("expiry_date").and_then(Value::as_f64).is_some_and(|t| (t as i64) < now) {
        return status("expired");
    }
    // Tier and project; a failure here still lets the quota call try (CodexBar does the same).
    let ca = match post(&format!("{CODE_ASSIST}:loadCodeAssist"), token, &json!({ "metadata": { "ideType": "GEMINI_CLI", "pluginType": "GEMINI" } })) {
        Ok(v) => v,
        Err(HttpErr::Status(401, _)) => return status("expired"),
        Err(_) => Value::Null,
    };
    let plan = gemini_plan(&ca);
    // Google's June 2026 shutdown of Gemini CLI sign-in for individual / AI Pro / Ultra accounts
    // (CodexBar docs/gemini.md "Consumer-tier migration", GeminiStatusProbe.swift isConsumerClientUnsupported):
    // a 200 loadCodeAssist with `ineligibleTiers[].reasonCode == "UNSUPPORTED_CLIENT"`. Not for a named paid tier
    // or a Workspace / education account (`hd` claim in the id token), which keep working.
    let covered = ca.pointer("/paidTier/name").and_then(Value::as_str).is_none_or(|n| n.trim().is_empty()) && id_token_hd(&c).is_none();
    let standard = ca.pointer("/currentTier/id").and_then(Value::as_str) == Some("standard-tier");
    let unsupported_client = ca.get("ineligibleTiers").and_then(Value::as_array).into_iter().flatten().any(|t| {
        ["reasonCode", "reasonMessage"].iter().filter_map(|k| t.get(*k).and_then(Value::as_str)).any(|v| v.to_lowercase().contains("unsupported_client"))
    });
    if covered && !standard && unsupported_client {
        return ToolLimits { plan, ..status("unsupported") };
    }
    let project = ca
        .get("cloudaicompanionProject")
        .and_then(|p| p.as_str().or_else(|| p.get("id").and_then(Value::as_str)))
        .map(str::to_string)
        .or_else(|| std::env::var("GOOGLE_CLOUD_PROJECT").ok().filter(|s| !s.trim().is_empty()));
    let body = project.map_or_else(|| json!({}), |p| json!({ "project": p }));
    match post(&format!("{CODE_ASSIST}:retrieveUserQuota"), token, &body) {
        Ok(j) => ToolLimits { status: "ok".into(), plan, windows: Some(parse_gemini_quota(&j)), ..Default::default() },
        // The same shutdown seen from the quota call: 403 with ErrorInfo reason SUBSCRIPTION_REQUIRED
        // (CodexBar GeminiAPITestHelpers.quotaSubscriptionRequiredResponse). A licensed account's 403 stays an error.
        Err(HttpErr::Status(403, body)) if covered && !standard && body.contains("SUBSCRIPTION_REQUIRED") => ToolLimits { plan, ..status("unsupported") },
        Err(e) => http_fail(e, plan),
    }
}

/// The `hd` (hosted domain: Workspace / education) claim of the id token Gemini CLI saved. The token is only
/// decoded locally, never verified or sent anywhere.
fn id_token_hd(creds: &Value) -> Option<String> {
    let payload = creds.get("id_token")?.as_str()?.split('.').nth(1)?;
    let mut bits = 0u32;
    let mut n = 0;
    let mut bytes = Vec::new();
    for ch in payload.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            bytes.push((bits >> n) as u8);
        }
    }
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    claims.get("hd").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

fn post_json(url: &str, token: &str, body: &Value) -> Result<Value, HttpErr> {
    agent(15).post(url).set("Authorization", &format!("Bearer {token}")).set("Content-Type", "application/json").send_json(body.clone()).map_err(to_http_err)?.into_json::<Value>().map_err(|e| HttpErr::Net(e.to_string()))
}

static GEMINI_MEM: Mutex<Option<(u64, String, i64)>> = Mutex::new(None);

fn hash_str(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Discovers Gemini CLI's OAuth client_id / client_secret from environment overrides or the local Gemini CLI
/// package's `oauth2.js`. Zero hardcoded credentials in source code.
fn discover_gemini_oauth_client() -> Option<(String, String)> {
    if let (Ok(id), Ok(sec)) = (std::env::var("GEMINI_OAUTH_CLIENT_ID"), std::env::var("GEMINI_OAUTH_CLIENT_SECRET")) {
        let (id, sec) = (id.trim(), sec.trim());
        if !id.is_empty() && !sec.is_empty() {
            return Some((id.to_string(), sec.to_string()));
        }
    }
    let mut candidates = Vec::new();
    if let Ok(p) = std::env::var("GEMINI_OAUTH2_JS_PATH") {
        let p = p.trim();
        if !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    let rel = Path::new("node_modules/@google/gemini-cli/node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js");
    if let Some(d) = dirs::data_dir() {
        candidates.push(d.join("npm").join(rel));
    }
    for root in ["/opt/homebrew/opt/gemini-cli/libexec/lib", "/usr/local/opt/gemini-cli/libexec/lib", "/usr/lib", "/usr/local/lib"] {
        candidates.push(Path::new(root).join(rel));
    }
    static RE_ID: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_SEC: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re_id = RE_ID.get_or_init(|| regex::Regex::new(r#"OAUTH_CLIENT_ID\s*=\s*['"]([^'"]+)['"]"#).unwrap());
    let re_sec = RE_SEC.get_or_init(|| regex::Regex::new(r#"OAUTH_CLIENT_SECRET\s*=\s*['"]([^'"]+)['"]"#).unwrap());
    for p in candidates {
        let Ok(txt) = std::fs::read_to_string(&p) else { continue };
        if let (Some(id), Some(sec)) = (re_id.captures(&txt).and_then(|c| c.get(1)), re_sec.captures(&txt).and_then(|c| c.get(1))) {
            return Some((id.as_str().to_string(), sec.as_str().to_string()));
        }
    }
    None
}

fn refresh_gemini_token_http(refresh_token: &str) -> Option<(String, i64)> {
    let (client_id, client_secret) = discover_gemini_oauth_client()?;
    let resp = agent(15)
        .post("https://oauth2.googleapis.com/token")
        .send_form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .ok()?
        .into_json::<Value>()
        .ok()?;
    let access = resp.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty())?.to_string();
    let expires_in = resp.get("expires_in").and_then(Value::as_i64).unwrap_or(3600).clamp(60, 86_400);
    Some((access, now_ms() + expires_in * 1000))
}

/// Refreshes expired Gemini OAuth tokens strictly in memory (never writes to `oauth_creds.json`).
fn gemini_from_with_refresh(
    mut creds: Option<Value>,
    now: i64,
    post: &dyn Fn(&str, &str, &Value) -> Result<Value, HttpErr>,
    refresh: &dyn Fn(&str) -> Option<(String, i64)>,
) -> ToolLimits {
    if let Some(c) = creds.as_mut() {
        let rt = c.get("refresh_token").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let exp = c.get("expiry_date").and_then(Value::as_f64).map(|t| t as i64).unwrap_or(i64::MAX);
        if let Some(ref rt_val) = rt {
            let h = hash_str(rt_val);
            if exp < now + 60_000 {
                let cached = GEMINI_MEM.lock().unwrap().clone().filter(|(kh, _, ce)| *kh == h && *ce > now + 60_000);
                let fresh = cached.map(|(_, tok, ce)| (tok, ce)).or_else(|| {
                    let next = refresh(rt_val)?;
                    *GEMINI_MEM.lock().unwrap() = Some((h, next.0.clone(), next.1));
                    Some(next)
                });
                if let Some((tok, ce)) = fresh {
                    c["access_token"] = json!(tok);
                    c["expiry_date"] = json!(ce);
                }
            }
        }
    }
    let out = gemini_from(creds.clone(), now, post);
    if out.status == "expired" {
        if let Some(rt_val) = creds.as_ref().and_then(|c| c.get("refresh_token")).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            if let Some((tok, ce)) = refresh(rt_val) {
                *GEMINI_MEM.lock().unwrap() = Some((hash_str(rt_val), tok.clone(), ce));
                let mut c = creds.unwrap_or_else(|| json!({}));
                c["access_token"] = json!(tok);
                c["expiry_date"] = json!(ce);
                return gemini_from(Some(c), now, post);
            }
        }
    }
    out
}

pub fn gemini() -> ToolLimits {
    gemini_from_with_refresh(read_json(&gemini_creds_file()), now_ms(), &post_json, &refresh_gemini_token_http)
}

// ---------------------------------------------------------------- Windsurf (local SQLite cache, no cookies)
pub fn windsurf_from_db(db_path: &Path) -> ToolLimits {
    let Ok(copy) = crate::collectors::common::sqlite_copy(db_path) else {
        return status("offline");
    };
    let raw: Result<String, _> = copy.query_row("SELECT CAST(value AS TEXT) FROM ItemTable WHERE key = 'windsurf.settings.cachedPlanInfo'", [], |r| r.get(0));
    let Ok(text) = raw else { return status("login") };
    let Ok(j) = serde_json::from_str::<Value>(&text) else { return status("error") };
    let plan = j
        .get("planName")
        .or_else(|| j.pointer("/planStatus/planInfo/planName"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let ps = j.get("planStatus").unwrap_or(&j);
    let resets_at = parse_iso(ps.get("planEnd").or_else(|| ps.get("billingCycleEnd")).or_else(|| j.get("planEnd")));
    let mut windows = Vec::new();
    let push_pair = |ws: &mut Vec<Window>, scope: &str, used_keys: &[&str], max_keys: &[&str]| {
        let used = used_keys.iter().find_map(|k| ps.get(*k).or_else(|| j.get(*k)).and_then(Value::as_f64));
        let max = max_keys.iter().find_map(|k| ps.get(*k).or_else(|| j.get(*k)).or_else(|| ps.pointer(&format!("/planInfo/{k}"))).and_then(Value::as_f64));
        if let (Some(u), Some(m)) = (used, max) {
            if m > 0.0 {
                let pct = ((u / m) * 1000.0).round() / 10.0;
                ws.push(Window { kind: "monthly".into(), hours: Some(720.0), scope: Some(scope.into()), used_pct: pct.clamp(0.0, 100.0), resets_at, ..Default::default() });
            }
        }
    };
    push_pair(&mut windows, "Prompts", &["usedPromptCredits", "usedMessages"], &["promptCredits", "availablePromptCredits", "monthlyPromptCredits", "messages"]);
    push_pair(&mut windows, "Flow", &["usedFlowCredits", "usedFlowActions"], &["flowCredits", "availableFlowCredits", "monthlyFlowCredits", "flowActions"]);
    if windows.is_empty() {
        return ToolLimits { plan, ..status("login") };
    }
    ToolLimits { status: "ok".into(), plan, windows: Some(windows), ..Default::default() }
}

pub fn windsurf() -> ToolLimits {
    for db in crate::collectors::windsurf::state_dbs() {
        if db.is_file() {
            return windsurf_from_db(&db);
        }
    }
    status("offline")
}

// ---------------------------------------------------------------- GitHub Copilot CLI
// Sources: CodexBar docs/copilot.md, Sources/CodexBarCore/Providers/Copilot/CopilotUsageFetcher.swift and
// Sources/CodexBarCore/CopilotUsageModels.swift. GET https://api.github.com/copilot_internal/user with
// `Authorization: token <GitHub OAuth token>` -> {copilot_plan, quota_reset_date (YYYY-MM-DD or ISO),
// quota_snapshots:{premium_interactions|chat|completions:{entitlement, remaining, percent_remaining, unlimited}}}.
// Token: Copilot CLI keeps its sign-in in the OS keychain; only when the user agreed to plain-text storage
// (`storeTokenPlaintext` / `store_token_plaintext`: github/copilot-cli changelog.md, github/CopilotForXcode
// .agent-plugin/.acp.json) is it in `$COPILOT_HOME|~/.copilot/config.json` under `copilot_tokens` ("<origin>:<login>"
// -> token). Account selection and key format as vercel/ai packages/harness-github-copilot/src/
// github-copilot-subscription.ts (which tries the keychain first, then this plain-text map). Tallyo reads only the
// file, never the keychain, and never starts a device sign-in.
// Only github.com tokens are used, and only sent to api.github.com.
const GITHUB: &str = "https://github.com";

fn copilot_config_file() -> PathBuf {
    std::env::var("COPILOT_HOME").ok().filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".copilot")).join("config.json")
}

/// A host as Copilot CLI saves it ("github.com", "https://github.com/") -> origin ("https://github.com"),
/// as vercel/ai `normalizeGitHubOrigin` does.
fn github_origin(host: &str) -> Option<String> {
    let h = host.trim();
    let (scheme, rest) = h.split_once("://").unwrap_or(("https", h));
    let authority = rest.split(['/', '?', '#']).next()?.to_lowercase();
    (!authority.is_empty() && !scheme.is_empty()).then(|| format!("{}://{authority}", scheme.to_lowercase()))
}

/// The github.com token from Copilot CLI's config.json text (which starts with `//` comment lines), if stored there.
/// Account: `last_logged_in_user` / `lastLoggedInUser`, else the first valid entry of `logged_in_users` /
/// `loggedInUsers` ({host, login}); token: `copilot_tokens` / `copilotTokens["<origin>:<login>"]` (vercel/ai).
pub fn copilot_token(text: &str) -> Option<String> {
    let body: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let j: Value = serde_json::from_str(&body).ok()?;
    let account = |u: &Value| -> Option<(String, String)> {
        let host = github_origin(u.get("host")?.as_str().filter(|s| !s.trim().is_empty())?)?;
        let login = u.get("login")?.as_str().filter(|s| !s.is_empty())?;
        Some((host, login.to_string()))
    };
    let (host, login) = ["last_logged_in_user", "lastLoggedInUser"]
        .iter()
        .find_map(|k| j.get(*k).and_then(account))
        .or_else(|| ["logged_in_users", "loggedInUsers"].iter().find_map(|k| j.get(*k)?.as_array()?.iter().find_map(account)))?;
    if host != GITHUB {
        return None; // GitHub Enterprise: its token must not go to api.github.com
    }
    let key = format!("{host}:{login}");
    ["copilot_tokens", "copilotTokens"].iter().find_map(|k| j.get(*k)?.get(&key)?.as_str().filter(|t| !t.is_empty()).map(str::to_string))
}

fn copilot_reset(v: Option<&Value>) -> Option<i64> {
    let s = v?.as_str()?;
    parse_iso(v).or_else(|| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0).map(|d| d.and_utc().timestamp_millis()))
}

/// copilot_internal/user response -> monthly windows (premium requests, chat, completions).
pub fn parse_copilot(j: &Value) -> ToolLimits {
    let reset = copilot_reset(j.get("quota_reset_date"));
    // Length of the month that ends at the reset (for the pace forecast).
    let hours = reset.and_then(|r| {
        let end = chrono::DateTime::from_timestamp_millis(r)?;
        let start = end.checked_sub_months(chrono::Months::new(1))?;
        Some((end - start).num_hours() as f64)
    });
    let mut windows = Vec::new();
    for (key, scope) in [("premium_interactions", "Premium requests"), ("chat", "Chat"), ("completions", "Completions")] {
        let Some(q) = j.pointer(&format!("/quota_snapshots/{key}")).filter(|q| q.is_object()) else { continue };
        if q.get("unlimited").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let num = |k: &str| q.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
        let left = match (num("percent_remaining"), num("entitlement"), num("remaining")) {
            (_, Some(e), Some(r)) if e == 0.0 && r == 0.0 => continue, // placeholder: no quota on this seat
            (Some(p), _, _) => p,
            (None, Some(e), Some(r)) if e > 0.0 => r / e * 100.0,
            _ => continue,
        };
        windows.push(Window { kind: "monthly".into(), hours, scope: Some(scope.into()), used_pct: ((100.0 - left).clamp(0.0, 100.0) * 10.0).round() / 10.0, resets_at: reset, ..Default::default() });
    }
    ToolLimits { status: "ok".into(), plan: j.get("copilot_plan").and_then(Value::as_str).map(str::to_string), windows: Some(windows), ..Default::default() }
}

/// `get(url, token)`; the token goes to api.github.com only.
pub fn copilot_from(token: Option<String>, get: &dyn Fn(&str, &str) -> Result<Value, HttpErr>) -> ToolLimits {
    let Some(token) = token else { return status("login") };
    match get("https://api.github.com/copilot_internal/user", &token) {
        Ok(j) => parse_copilot(&j),
        // CodexBar CopilotUsageFetcher: 401 and 403 both mean the sign-in is no longer accepted.
        Err(HttpErr::Status(403, _)) => status("expired"),
        Err(e) => http_fail(e, None),
    }
}

fn github_get(url: &str, token: &str) -> Result<Value, HttpErr> {
    agent(15)
        .get(url)
        .set("Authorization", &format!("token {token}"))
        .set("Accept", "application/json")
        .set("Editor-Version", "vscode/1.96.2")
        .set("Editor-Plugin-Version", "copilot-chat/0.26.7")
        .set("User-Agent", "GitHubCopilotChat/0.26.7")
        .set("X-Github-Api-Version", "2025-04-01")
        .call()
        .map_err(to_http_err)?
        .into_json::<Value>()
        .map_err(|e| HttpErr::Net(e.to_string()))
}

pub fn copilot() -> ToolLimits {
    let token = std::fs::read_to_string(copilot_config_file()).ok().and_then(|t| copilot_token(&t));
    copilot_from(token, &github_get)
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
    mem.announced.retain(|_, r| *r > now - 35 * 86_400_000);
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

/// Weekly and monthly windows that renew within 6 h while more than half is still unused: worth using first.
/// Each renewal is announced once (`announced`: "tool|kind|scope" -> resetsAt); entries older than a week go.
pub fn unused_soon(limits: &HashMap<String, ToolLimits>, announced: &mut HashMap<String, i64>, now: i64) -> Vec<(String, Window)> {
    const SOON: i64 = 6 * 3_600_000;
    announced.retain(|_, r| *r > now - 7 * 24 * 3_600_000);
    let mut out = Vec::new();
    let mut tools: Vec<_> = limits.iter().filter(|(_, l)| l.status == "ok").collect();
    tools.sort_by(|a, b| a.0.cmp(b.0));
    for (tool, l) in tools {
        for w in l.windows.iter().flatten().filter(|w| !w.paused && (w.kind == "weekly" || w.kind == "monthly")) {
            let Some(r) = w.resets_at else { continue };
            let key = format!("{tool}|{}", win_key(w));
            if r > now && r - now <= SOON && w.used_pct < 50.0 && announced.get(&key) != Some(&r) {
                announced.insert(key, r);
                out.push((tool.clone(), w.clone()));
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
            sources: sources.unwrap_or_else(|| crate::tools::all().iter().filter_map(|t| t.limits.map(|(f, ms)| (t.id, f, ms))).collect()),
        }
    }

    pub fn json(&self) -> Value {
        serde_json::to_value(&*self.state.lock().unwrap()).unwrap_or(Value::Null)
    }

    pub fn get(&self) -> HashMap<String, ToolLimits> {
        self.state.lock().unwrap().clone()
    }

    /// Polls each source that is due (forced refreshes: at most one per 30 s per source). Returns true if anything changed.
    /// Ids in `off` (the limitsOff setting) are not polled and their stored numbers are dropped.
    pub fn poll(&self, force: bool, off: &[String]) -> bool {
        let now = now_ms();
        let is_off = |k: &str| off.iter().any(|o| o == k);
        let mut dropped = false;
        // Accounts the provider has shut out ("unsupported"): asked at most once an hour, unless the sign-in changes.
        let shut: Vec<String>;
        {
            let mut state = self.state.lock().unwrap();
            shut = state.iter().filter(|(_, v)| v.status == "unsupported").map(|(k, _)| k.clone()).collect();
            let before = state.len();
            state.retain(|k, _| !is_off(k));
            if state.len() != before {
                dropped = true;
                let _ = crate::collectors::common::write_private_atomic(&self.file, serde_json::to_string(&*state).unwrap_or_default().as_bytes());
            }
        }
        let due: Vec<(&'static str, SourceFn)> = {
            let mut lr = self.last_run.lock().unwrap();
            let due: Vec<(&'static str, SourceFn)> = self
                .sources
                .iter()
                .filter(|(k, _, _)| !is_off(k))
                // Also as soon as the tool's login file changes (a refreshed sign-in): no waiting out the 3 minutes.
                .filter(|(k, _, every)| {
                    let wait = if shut.iter().any(|s| s == k) { (*every).max(3_600_000) } else if force { 30_000 } else { *every };
                    lr.get(*k).is_none_or(|t| now - t >= wait || login_file_changed_at(k).is_some_and(|m| m > *t))
                })
                .map(|(k, f, _)| (*k, *f))
                .collect();
            for (k, _) in &due {
                lr.insert(k.to_string(), now);
            }
            due
        };
        // A new Claude status-line reading between two reads: laid over the last numbers at once, no request.
        let claude_due = due.iter().any(|(k, _)| *k == "claude");
        let reading = if !claude_due && !is_off("claude") && !crate::demo::on() && self.sources.iter().any(|(k, _, _)| *k == "claude") {
            crate::statusline::read().filter(|r| {
                let mut lr = self.last_run.lock().unwrap();
                let fresh = lr.get("claude-statusline").is_none_or(|t| r.at > *t);
                lr.insert("claude-statusline".into(), r.at);
                fresh
            })
        } else {
            None
        };
        if due.is_empty() && reading.is_none() {
            return dropped;
        }
        let mut results: Vec<(&str, ToolLimits)> = std::thread::scope(|s| {
            let hs: Vec<_> = due.iter().map(|(k, f)| (*k, s.spawn(*f))).collect();
            hs.into_iter().map(|(k, h)| (k, h.join().unwrap_or_else(|_| ToolLimits { detail: Some("crashed".into()), ..status("error") }))).collect()
        });
        if let Some(r) = reading {
            let base = self.state.lock().unwrap().get("claude").cloned().unwrap_or_else(|| status("login"));
            let out = crate::statusline::overlay(base, &r, now);
            if out.status == "ok" {
                results.push(("claude", out));
            }
        }
        let mut changed = dropped;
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
                r.checked_at = r.checked_at.or(Some(now));
                r.last_ok_at = r.last_ok_at.or(Some(now));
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
            let _ = crate::collectors::common::write_private_atomic(&self.file, serde_json::to_string(&*state).unwrap_or_default().as_bytes());
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: i64 = 3_600_000;

    #[test]
    fn unused_soon_once_per_renewal_and_only_long_windows() {
        let now = 1_000 * H;
        let win = |kind: &str, used: f64, r: i64| Window { kind: kind.into(), used_pct: used, resets_at: Some(now + r), ..Default::default() };
        let mut lim = HashMap::new();
        lim.insert("claude".to_string(), ToolLimits { status: "ok".into(), windows: Some(vec![
            win("weekly", 30.0, 5 * H),   // renews soon, 70 % left: remind
            win("5h", 0.0, H),            // short window: never
            Window { scope: Some("Opus".into()), ..win("weekly", 80.0, 2 * H) }, // mostly used: no
        ]), ..Default::default() });
        lim.insert("codex".to_string(), ToolLimits { status: "ok".into(), windows: Some(vec![win("weekly", 0.0, 30 * H)]), ..Default::default() }); // not soon
        lim.insert("copilot".to_string(), ToolLimits { status: "expired".into(), windows: Some(vec![win("monthly", 0.0, H)]), ..Default::default() }); // stale data
        let mut seen = HashMap::new();
        let got = unused_soon(&lim, &mut seen, now);
        assert_eq!(got.iter().map(|(t, w)| (t.as_str(), w.kind.as_str())).collect::<Vec<_>>(), vec![("claude", "weekly")]);
        assert!(unused_soon(&lim, &mut seen, now + H).is_empty(), "announced once per renewal");
        // next week: the same window again
        lim.get_mut("claude").unwrap().windows.as_mut().unwrap()[0].resets_at = Some(now + 7 * 24 * H + 5 * H);
        assert_eq!(unused_soon(&lim, &mut seen, now + 7 * 24 * H).len(), 1);
        // already renewed: no
        assert!(unused_soon(&lim, &mut HashMap::new(), now + 8 * 24 * H).is_empty());
    }

    #[test]
    fn forecast_runs_out_before_renewal() {
        let now = now_ms();
        let w = Window { kind: "5h".into(), hours: Some(5.0), used_pct: 50.0, resets_at: Some(now + 3 * H), ..Default::default() };
        let h = add_samples(None, &[Window { used_pct: 30.0, ..w.clone() }], now - H);
        let h = add_samples(Some(&h), std::slice::from_ref(&w), now);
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
        let h = add_samples(None, std::slice::from_ref(&wk), now - 20 * H);
        let h = add_samples(Some(&h), std::slice::from_ref(&wk), now - 2 * H);
        let w = Window { used_pct: 10.0, ..wk.clone() };
        let h = add_samples(Some(&h), std::slice::from_ref(&w), now);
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
        l.poll(false, &[]);
        assert_eq!(l.get()["claude"].windows.as_ref().unwrap()[0].used_pct, 40.0);
        unsafe { NEXT = 1 };
        l.poll(false, &[]);
        assert_eq!(l.get()["claude"].status, "ok");
        unsafe { NEXT = 2 };
        l.poll(false, &[]);
        let c = &l.get()["claude"];
        assert_eq!(c.status, "expired");
        assert_eq!(c.windows.as_ref().unwrap()[0].used_pct, 40.0);
        assert!(c.last_ok_at.is_some());
    }

    // ---------------------------------------------------------------- Gemini CLI / Copilot (recorded responses, no network)
    use std::cell::RefCell;

    fn gemini_creds(expiry: i64) -> Value {
        json!({ "access_token": "ya29.test", "refresh_token": "1//refresh", "expiry_date": expiry, "token_type": "Bearer" })
    }

    // Shape from CodexBar Tests/CodexBarTests/GeminiAPITestHelpers.swift (sampleQuotaResponse) + docs/gemini.md.
    fn gemini_quota() -> Value {
        json!({ "buckets": [
            { "modelId": "gemini-2.5-pro", "tokenType": "REQUESTS", "remainingFraction": 0.6, "resetTime": "2026-12-04T00:00:00Z" },
            { "modelId": "gemini-2.5-flash", "tokenType": "REQUESTS", "remainingFraction": 0.9, "resetTime": "2026-12-04T00:00:00Z" },
            { "modelId": "gemini-2.5-flash", "tokenType": "INPUT_TOKENS", "remainingFraction": 0.75, "resetTime": "2026-12-04T01:00:00Z" },
            { "modelId": "gemini-2.5-flash-lite", "remainingFraction": 1.0, "resetTime": "2026-12-04T00:00:00Z" },
            { "modelId": "gemini-3-pro-preview", "remainingFraction": 0.25, "resetTime": "2026-12-04T02:00:00Z" }
        ] })
    }

    #[test]
    fn gemini_quota_windows() {
        let ws = parse_gemini_quota(&gemini_quota());
        let by = |scope: &str| ws.iter().find(|w| w.scope.as_deref() == Some(scope)).unwrap_or_else(|| panic!("no {scope} window in {ws:?}"));
        assert_eq!(ws.len(), 3);
        let pro = by("Pro");
        assert_eq!((pro.kind.as_str(), pro.hours, pro.used_pct), ("daily", Some(24.0), 75.0), "lowest remaining among Pro models wins");
        assert_eq!(pro.resets_at, Some(1_796_349_600_000)); // 2026-12-04T02:00:00Z
        assert_eq!(pro.models, vec!["gemini-2.5-pro".to_string(), "gemini-3-pro-preview".to_string()]);
        let flash = by("Flash");
        assert_eq!((flash.used_pct, flash.resets_at), (25.0, Some(1_796_346_000_000)));
        assert_eq!(by("Flash Lite").used_pct, 0.0);
        assert!(parse_gemini_quota(&json!({})).is_empty());
    }

    #[test]
    fn gemini_reads_plan_and_project() {
        let calls = RefCell::new(Vec::<(String, Value)>::new());
        let http = |url: &str, token: &str, body: &Value| -> Result<Value, HttpErr> {
            assert_eq!(token, "ya29.test");
            calls.borrow_mut().push((url.to_string(), body.clone()));
            Ok(if url.ends_with(":loadCodeAssist") { json!({ "currentTier": { "id": "free-tier" }, "cloudaicompanionProject": "proj-1" }) } else { gemini_quota() })
        };
        let l = gemini_from(Some(gemini_creds(now_ms() + H)), now_ms(), &http);
        assert_eq!(l.status, "ok");
        assert_eq!(l.plan.as_deref(), Some("Free"));
        assert_eq!(l.windows.as_ref().unwrap().len(), 3);
        let c = calls.borrow();
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].0, "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota");
        assert_eq!(c[1].1, json!({ "project": "proj-1" }));
        assert!(c.iter().all(|(u, _)| u.starts_with("https://cloudcode-pa.googleapis.com/")), "token only goes to Google's Code Assist API");
    }

    #[test]
    fn gemini_expired_token_status() {
        let calls = RefCell::new(Vec::<String>::new());
        let http = |url: &str, _: &str, _: &Value| -> Result<Value, HttpErr> {
            calls.borrow_mut().push(url.to_string());
            Err(HttpErr::Status(401, String::new()))
        };
        // token still valid on paper, server says 401
        let l = gemini_from(Some(gemini_creds(now_ms() + H)), now_ms(), &http);
        assert_eq!(l.status, "expired");
        assert!(calls.borrow().iter().all(|u| !u.contains("oauth2.googleapis.com") && !u.contains("/token")), "never refreshes: {:?}", calls.borrow());
        // expired on paper: no request at all
        calls.borrow_mut().clear();
        assert_eq!(gemini_from(Some(gemini_creds(now_ms() - 1000)), now_ms(), &http).status, "expired");
        assert!(calls.borrow().is_empty());
        // not signed in
        assert_eq!(gemini_from(None, now_ms(), &http).status, "login");
        assert_eq!(gemini_from(Some(json!({ "refresh_token": "x" })), now_ms(), &http).status, "login");
        assert!(calls.borrow().is_empty());
        assert_eq!(crate::tools::get("gemini").unwrap().login_cmd, Some("gemini"));
        assert!(crate::tools::get("gemini").unwrap().limits.is_some());
    }

    // Shape from CodexBar Tests/CodexBarTests/CopilotUsageModelsTests.swift + docs/copilot.md.
    #[test]
    fn copilot_quota_windows() {
        let j = json!({
            "copilot_plan": "individual",
            "quota_reset_date": "2027-01-01",
            "quota_snapshots": {
                "premium_interactions": { "entitlement": 300, "remaining": 255, "percent_remaining": 85, "quota_id": "premium_interactions", "unlimited": false },
                "chat": { "entitlement": 0, "remaining": 0, "percent_remaining": 100, "quota_id": "chat", "unlimited": true },
                "completions": { "entitlement": 0, "remaining": 0, "quota_id": "completions" }
            }
        });
        let l = parse_copilot(&j);
        assert_eq!(l.status, "ok");
        assert_eq!(l.plan.as_deref(), Some("individual"));
        let ws = l.windows.unwrap();
        assert_eq!(ws.len(), 1, "unlimited and empty snapshots are not limits: {ws:?}");
        assert_eq!((ws[0].kind.as_str(), ws[0].scope.as_deref(), ws[0].used_pct), ("monthly", Some("Premium requests"), 15.0));
        assert_eq!(ws[0].resets_at, Some(1_798_761_600_000)); // 2027-01-01T00:00:00Z
        assert_eq!(ws[0].hours, Some(31.0 * 24.0)); // December
        // percent derived from entitlement/remaining when percent_remaining is missing; ISO reset date
        let j2 = json!({ "quota_reset_date": "2027-01-01T00:00:00Z", "quota_snapshots": { "chat": { "entitlement": 50, "remaining": 10 } } });
        let w = &parse_copilot(&j2).windows.unwrap()[0];
        assert_eq!((w.scope.as_deref(), w.used_pct, w.resets_at), (Some("Chat"), 80.0, Some(1_798_761_600_000)));
    }

    #[test]
    fn copilot_token_only_from_plaintext_config() {
        // Copilot CLI writes config.json with // comment lines at the top.
        let cfg = "// User settings belong in settings.json.\n// This file is managed automatically.\n{\n  \"firstLaunchAt\": \"2026-09-08T14:44:00.000Z\"\n}\n";
        assert_eq!(copilot_token(cfg), None);
        let cfg = r#"// managed
{ "last_logged_in_user": { "host": "https://github.com", "login": "b" },
  "copilot_tokens": { "https://github.com:a": "gho_a", "https://github.com:b": "gho_b", "https://ghe.example.com:b": "ghu_x" } }"#;
        assert_eq!(copilot_token(cfg).as_deref(), Some("gho_b"));
        // only GitHub.com sign-ins: an enterprise account gets no limits
        assert_eq!(copilot_token(r#"{ "last_logged_in_user": { "host": "https://ghe.example.com", "login": "b" }, "copilot_tokens": { "https://ghe.example.com:b": "ghu_x" } }"#), None);
        // no signed-in account named: no guessing among stored tokens (as vercel/ai)
        assert_eq!(copilot_token(r#"{ "copilot_tokens": { "https://github.com:a": "gho_a" } }"#), None);
        let http = |_: &str, _: &str| -> Result<Value, HttpErr> { panic!("no token, no request") };
        assert_eq!(copilot_from(None, &http).status, "login");
        for code in [401, 403] {
            let http = |url: &str, tok: &str| -> Result<Value, HttpErr> {
                assert_eq!((url, tok), ("https://api.github.com/copilot_internal/user", "gho_a"));
                Err(HttpErr::Status(code, String::new()))
            };
            assert_eq!(copilot_from(Some("gho_a".into()), &http).status, "expired", "HTTP {code} = sign in again (CodexBar)");
        }
    }

    #[test]
    fn copilot_account_fallbacks() {
        // camelCase keys, bare host normalised to an origin
        assert_eq!(copilot_token(r#"{ "lastLoggedInUser": { "host": "github.com", "login": "a" }, "copilotTokens": { "https://github.com:a": "gho_a" } }"#).as_deref(), Some("gho_a"));
        // no last user: first valid entry of logged_in_users / loggedInUsers
        assert_eq!(copilot_token(r#"{ "logged_in_users": [ { "host": "" }, { "host": "https://github.com/", "login": "c" } ], "copilot_tokens": { "https://github.com:c": "gho_c" } }"#).as_deref(), Some("gho_c"));
        assert_eq!(copilot_token(r#"{ "loggedInUsers": [ { "host": "github.com", "login": "d" } ], "copilot_tokens": { "https://github.com:d": "gho_d" } }"#).as_deref(), Some("gho_d"));
        assert_eq!(github_origin("github.com").as_deref(), Some("https://github.com"));
        assert_eq!(github_origin("https://GitHub.com/login").as_deref(), Some("https://github.com"));
        assert_eq!(github_origin("http://github.com").as_deref(), Some("http://github.com"));
    }

    // loadCodeAssist / retrieveUserQuota bodies from CodexBar Tests/CodexBarTests/GeminiAPITestHelpers.swift
    // (loadCodeAssistUnsupportedClientResponse, quotaSubscriptionRequiredResponse).
    fn unsupported_ca() -> Value {
        json!({
            "allowedTiers": [ { "id": "standard-tier", "name": "Gemini Code Assist", "isDefault": true } ],
            "ineligibleTiers": [ { "reasonCode": "UNSUPPORTED_CLIENT", "reasonMessage": "This client is no longer supported for Gemini Code Assist for individuals. To continue using Gemini, please migrate to the Antigravity suite of products: https://antigravity.google", "tierId": "free-tier", "tierName": "Gemini Code Assist for individuals" } ]
        })
    }
    fn subscription_required() -> String {
        json!({ "error": { "code": 403, "message": "You do not have a valid license of this product. Please contact your administrator to request a license. (#3501)", "status": "PERMISSION_DENIED",
            "details": [ { "@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "SUBSCRIPTION_REQUIRED", "domain": "cloudaicompanion.googleapis.com" } ] } }).to_string()
    }
    fn id_token(claims: Value) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let b = claims.to_string().into_bytes();
        let mut out = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..=c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        format!("eyJhbGciOiJSUzI1NiJ9.{out}.sig")
    }

    #[test]
    fn gemini_unsupported_client_skips_quota() {
        let calls = RefCell::new(Vec::<String>::new());
        let ca = RefCell::new(unsupported_ca());
        let http = |url: &str, _: &str, _: &Value| -> Result<Value, HttpErr> {
            calls.borrow_mut().push(url.to_string());
            Ok(if url.ends_with(":loadCodeAssist") { ca.borrow().clone() } else { gemini_quota() })
        };
        let creds = gemini_creds(now_ms() + H);
        assert_eq!(gemini_from(Some(creds.clone()), now_ms(), &http).status, "unsupported");
        assert_eq!(calls.borrow().len(), 1, "quota not asked: {:?}", calls.borrow());
        // a Workspace / education account (hd claim) is outside the shutdown
        calls.borrow_mut().clear();
        let mut ws = creds.clone();
        ws["id_token"] = json!(id_token(json!({ "email": "a@school.edu", "hd": "school.edu" })));
        assert_eq!(gemini_from(Some(ws), now_ms(), &http).status, "ok");
        assert_eq!(calls.borrow().len(), 2);
        // so is a named paid tier
        ca.borrow_mut()["paidTier"] = json!({ "name": "Gemini Code Assist Standard" });
        let l = gemini_from(Some(creds), now_ms(), &http);
        assert_eq!((l.status.as_str(), l.plan.as_deref()), ("ok", Some("Gemini Code Assist Standard")));
    }

    #[test]
    fn gemini_quota_403_subscription_required() {
        let tier = RefCell::new("free-tier");
        let body = RefCell::new(subscription_required());
        let http = |url: &str, _: &str, _: &Value| -> Result<Value, HttpErr> {
            if url.ends_with(":loadCodeAssist") {
                Ok(json!({ "currentTier": { "id": *tier.borrow() } }))
            } else {
                Err(HttpErr::Status(403, body.borrow().clone()))
            }
        };
        let creds = gemini_creds(now_ms() + H);
        assert_eq!(gemini_from(Some(creds.clone()), now_ms(), &http).status, "unsupported");
        // a licensed (standard) account's 403 stays an ordinary error
        *tier.borrow_mut() = "standard-tier";
        let l = gemini_from(Some(creds.clone()), now_ms(), &http);
        assert_eq!((l.status.as_str(), l.detail.as_deref()), ("error", Some("HTTP 403")));
        // another 403 stays an ordinary error
        *tier.borrow_mut() = "free-tier";
        *body.borrow_mut() = json!({ "error": { "code": 403, "status": "PERMISSION_DENIED" } }).to_string();
        assert_eq!(gemini_from(Some(creds), now_ms(), &http).status, "error");
    }

    static UNSUPPORTED_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn fake_unsupported() -> ToolLimits {
        UNSUPPORTED_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        status("unsupported")
    }

    #[test]
    fn unsupported_polled_hourly() {
        let dir = tempfile::tempdir().unwrap();
        let l = Limits::new(dir.path(), Some(vec![("gemini", fake_unsupported as SourceFn, 0)]));
        let n = || UNSUPPORTED_CALLS.load(std::sync::atomic::Ordering::SeqCst);
        l.poll(false, &[]);
        assert_eq!((n(), l.get()["gemini"].status.as_str()), (1, "unsupported"));
        l.poll(false, &[]);
        l.poll(true, &[]);
        assert_eq!(n(), 1, "at most once an hour while the account is shut out");
        l.last_run.lock().unwrap().insert("gemini".into(), now_ms() - 3_600_001);
        l.poll(false, &[]);
        assert_eq!(n(), 2);
    }

    static GEMINI_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn fake_gemini() -> ToolLimits {
        GEMINI_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        ToolLimits { status: "ok".into(), windows: Some(vec![]), ..Default::default() }
    }
    fn fake_ok() -> ToolLimits {
        ToolLimits { status: "ok".into(), windows: Some(vec![]), ..Default::default() }
    }

    #[test]
    fn limits_off_skips_poll() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("limits.json"), r#"{"gemini":{"status":"ok","windows":[]}}"#).unwrap();
        let l = Limits::new(dir.path(), Some(vec![("gemini", fake_gemini as SourceFn, 0), ("codex", fake_ok as SourceFn, 0)]));
        let off = vec!["gemini".to_string()];
        l.poll(false, &off);
        assert_eq!(GEMINI_CALLS.load(std::sync::atomic::Ordering::SeqCst), 0, "switched-off source is not called");
        assert!(l.get().contains_key("codex"));
        assert!(!l.get().contains_key("gemini"), "its old numbers are dropped too");
        l.poll(true, &off);
        assert_eq!(GEMINI_CALLS.load(std::sync::atomic::Ordering::SeqCst), 0, "not even on a forced refresh");
        l.poll(false, &[]);
        assert_eq!(GEMINI_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1, "back on: polled again");
    }

    #[test]
    fn login_file_fast_path_ids() {
        assert!(login_file("claude").is_some());
        assert!(login_file("gemini").is_some_and(|p| p.ends_with("oauth_creds.json")));
        assert!(login_file("codex").is_none());
    }

    #[test]
    fn gemini_refreshes_expired_token_in_memory_only() {
        let now = 1_800_000_000_000i64;
        let expired = json!({ "access_token": "old", "refresh_token": "rt-test-mem-1", "expiry_date": now - 10_000 });
        let calls = std::cell::Cell::new(0usize);
        let r = gemini_from_with_refresh(
            Some(expired),
            now,
            &|url, tok, _| {
                assert_eq!(tok, "fresh-tok");
                if url.contains("loadCodeAssist") {
                    Ok(json!({ "currentTier": { "id": "standard-tier" } }))
                } else {
                    Ok(json!({ "buckets": [{ "modelId": "gemini-2.5-pro", "remainingFraction": 0.75, "resetTime": "2030-01-01T00:00:00Z" }] }))
                }
            },
            &|rt| {
                assert_eq!(rt, "rt-test-mem-1");
                calls.set(calls.get() + 1);
                Some(("fresh-tok".into(), now + 3_600_000))
            },
        );
        assert_eq!(r.status, "ok");
        assert_eq!(calls.get(), 1);
        assert_eq!(r.windows.unwrap()[0].used_pct, 25.0);
    }

    #[test]
    fn windsurf_reads_cached_plan_info() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.vscdb");
        let c = rusqlite::Connection::open(&db).unwrap();
        let info = json!({
            "planName": "Pro",
            "planStatus": {
                "planEnd": "2030-02-01T00:00:00Z",
                "usedMessages": 250,
                "messages": 500,
                "usedFlowActions": 100,
                "flowActions": 1000
            }
        });
        c.execute_batch("CREATE TABLE ItemTable (key TEXT UNIQUE, value TEXT);").unwrap();
        c.execute("INSERT INTO ItemTable VALUES ('windsurf.settings.cachedPlanInfo', ?1)", [info.to_string()]).unwrap();
        drop(c);
        let l = windsurf_from_db(&db);
        assert_eq!(l.status, "ok");
        assert_eq!(l.plan.as_deref(), Some("Pro"));
        let ws = l.windows.unwrap();
        assert_eq!(ws.len(), 2);
        assert_eq!((ws[0].scope.as_deref(), ws[0].used_pct), (Some("Prompts"), 50.0));
        assert_eq!((ws[1].scope.as_deref(), ws[1].used_pct), (Some("Flow"), 10.0));
    }
}
