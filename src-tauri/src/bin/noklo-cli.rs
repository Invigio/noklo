//! `noklo-cli`: Noklo's numbers in a terminal, for scripts, tmux, status bars, agent hooks and MCP servers.
//! It reads `status.json`, which the running app rewrites whenever usage or limits change.
//!
//!   noklo-cli                         today, this week and this month, and the limits
//!   noklo-cli today|week|month|limits one period or the plan limits (add --json)
//!   noklo-cli check [--tool <id>] [--warn <pct>] [--max <pct>] [--json]
//!                                     exit 0 ok, 10 warn, 11 limit hit, 20 no/stale data
//!   noklo-cli mcp                     stdio JSON-RPC 2.0 MCP server (get_quota_status, get_usage_summary)

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

fn resolve_data_dir(default_dir: &Path, env_dir: Option<&str>, demo: bool) -> PathBuf {
    if let Some(trimmed) = env_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(trimmed);
    }
    if demo {
        return default_dir.join("demo-data");
    }
    if let Ok(raw) = std::fs::read_to_string(default_dir.join("location.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            if let Some(custom) = v.get("dataDir").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                let p = PathBuf::from(custom);
                if p.is_absolute() {
                    return p;
                }
            }
        }
    }
    default_dir.to_path_buf()
}

/// Where the app keeps its data: `NOKLO_DATA_DIR`/`TT_DATA_DIR`, demo-data (`TT_DEMO=1`),
/// custom folder in `%APPDATA%/Noklo/location.json`, else OS app-data `Noklo`.
fn data_dir(app_data: PathBuf) -> PathBuf {
    let env_dir = std::env::var("NOKLO_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("TT_DATA_DIR").ok().filter(|s| !s.trim().is_empty()));
    let demo = std::env::var_os("TT_DEMO").is_some_and(|v| !v.is_empty() && v != "0");
    resolve_data_dir(&app_data.join("Noklo"), env_dir.as_deref(), demo)
}

fn status_path() -> PathBuf {
    data_dir(dirs::data_dir().unwrap_or_else(|| PathBuf::from("."))).join("status.json")
}

fn read_status() -> Option<Value> {
    std::fs::read(status_path()).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn tokens(n: f64) -> String {
    match n {
        n if n >= 1e9 => format!("{:.1}B", n / 1e9),
        n if n >= 1e6 => format!("{:.1}M", n / 1e6),
        n if n >= 1e4 => format!("{:.1}K", n / 1e3),
        n => format!("{n:.0}"),
    }
}

fn left(ms: i64) -> String {
    let m = (ms.max(0) + 30_000) / 60_000;
    let (d, h, m) = (m / 1440, m % 1440 / 60, m % 60);
    if d > 0 {
        format!("{d} d {h} h")
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

/// One period as a line: "today   1.2M tokens   8.50 USD".
fn period_line(name: &str, p: &Value, currency: &str) -> String {
    format!("{name}   {} tokens   {:.2} {currency}", tokens(p["tokens"].as_f64().unwrap_or(0.0)), p["cost"].as_f64().unwrap_or(0.0))
}

/// One limit as a line: "Claude Code  5h       62%  renews in 1 h 20 min".
fn limit_line(l: &Value, now: i64) -> String {
    let scope = l["scope"].as_str().map(|s| format!("{s} ")).unwrap_or_default();
    let renews = l["resetsAt"].as_i64().map(|r| if r <= now { "  renewed".into() } else { format!("  renews in {}", left(r - now)) }).unwrap_or_default();
    format!("{}  {scope}{}  {:.0}%{renews}", l["name"].as_str().unwrap_or("?"), l["kind"].as_str().unwrap_or(""), l["usedPct"].as_f64().unwrap_or(0.0))
}

fn render(v: &Value, what: Option<&str>, now: i64) -> Result<String, String> {
    let cur = v["currency"].as_str().unwrap_or("USD");
    let mut out = Vec::new();
    let periods = ["today", "week", "month"];
    match what {
        None => {
            for p in periods {
                out.push(period_line(p, &v["periods"][p], cur));
            }
            for l in v["limits"].as_array().into_iter().flatten() {
                out.push(limit_line(l, now));
            }
        }
        Some("limits") => {
            for l in v["limits"].as_array().into_iter().flatten() {
                out.push(limit_line(l, now));
            }
        }
        Some(p) if periods.contains(&p) => out.push(period_line(p, &v["periods"][p], cur)),
        Some(x) => return Err(format!("unknown: {x} (use today, week, month, limits, check or mcp)")),
    }
    if let Some(at) = v["updatedAt"].as_i64().filter(|at| now - at > 15 * 60_000) {
        out.push(format!("(from {} min ago: is Noklo running?)", (now - at) / 60_000));
    }
    Ok(out.join("\n"))
}

/// Evaluates quota guard thresholds against a status snapshot.
/// Returns `(exit_code, json_payload)`. Codes: 0 = ok, 10 = warn, 11 = max/hit, 20 = missing/stale.
pub fn evaluate_check(status: Option<&Value>, tool: Option<&str>, warn: f64, max: f64, now: i64) -> (i32, Value) {
    let Some(v) = status else {
        return (20, json!({ "ok": false, "exitCode": 20, "reason": "no_status", "shouldThrottle": false }));
    };
    let updated_at = v["updatedAt"].as_i64().unwrap_or(0);
    if now - updated_at > 30 * 60_000 {
        return (20, json!({ "ok": false, "exitCode": 20, "reason": "stale", "updatedAt": updated_at, "shouldThrottle": false }));
    }
    let live: Vec<&Value> = v["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| tool.is_none_or(|t| l["tool"].as_str() == Some(t)))
        .filter(|l| l["resetsAt"].as_i64().is_none_or(|r| r > now))
        .collect();
    let tightest = live.into_iter().max_by(|a, b| a["usedPct"].as_f64().unwrap_or(0.0).total_cmp(&b["usedPct"].as_f64().unwrap_or(0.0)));
    let pct = tightest.and_then(|l| l["usedPct"].as_f64()).unwrap_or(0.0);
    let code = if pct >= max { 11 } else if pct >= warn { 10 } else { 0 };
    let payload = json!({
        "ok": code == 0,
        "exitCode": code,
        "shouldThrottle": pct >= warn,
        "tightestPct": pct,
        "tool": tightest.and_then(|l| l["tool"].as_str()),
        "kind": tightest.and_then(|l| l["kind"].as_str()),
        "scope": tightest.and_then(|l| l["scope"].as_str()),
        "resetsAt": tightest.and_then(|l| l["resetsAt"].as_i64()),
        "advice": v.get("advice").cloned().unwrap_or(Value::Null),
    });
    (code, payload)
}

/// Handles one JSON-RPC 2.0 MCP request line. Returns `None` for notifications (requests without `id`).
pub fn handle_mcp_request(req: &Value, status: Option<&Value>, now: i64) -> Option<Value> {
    let id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "noklo", "version": env!("CARGO_PKG_VERSION") }
        }),
        "ping" => json!({}),
        "tools/list" => json!({
            "tools": [
                {
                    "name": "get_quota_status",
                    "description": "Return current AI coding plan limits, throttle status (warn >= 80%, hit >= 95%), and switch advice from Noklo.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "tool": { "type": "string", "description": "Optional tool id filter (e.g. claude, codex, antigravity, gemini, copilot, windsurf)." }
                        }
                    }
                },
                {
                    "name": "get_usage_summary",
                    "description": "Return token usage and API-equivalent cost summary from Noklo.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "period": { "type": "string", "enum": ["today", "week", "month", "all"] }
                        }
                    }
                }
            ]
        }),
        "tools/call" => {
            let name = req.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = req.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            match name {
                "get_quota_status" => {
                    let tool = args.get("tool").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
                    let (_, check) = evaluate_check(status, tool, 80.0, 95.0, now);
                    let limits = status
                        .and_then(|v| v["limits"].as_array())
                        .map(|arr| arr.iter().filter(|l| tool.is_none_or(|t| l["tool"].as_str() == Some(t))).cloned().collect::<Vec<_>>())
                        .unwrap_or_default();
                    let body = json!({ "check": check, "limits": limits, "advice": status.and_then(|v| v.get("advice")) });
                    json!({ "content": [{ "type": "text", "text": body.to_string() }] })
                }
                "get_usage_summary" => {
                    let period = args.get("period").and_then(Value::as_str).unwrap_or("today");
                    let body = match status {
                        Some(v) if period == "all" => json!({ "currency": v["currency"], "periods": v["periods"], "updatedAt": v["updatedAt"] }),
                        Some(v) => json!({ "currency": v["currency"], "period": period, "data": v["periods"][period], "updatedAt": v["updatedAt"] }),
                        None => json!({ "error": "status.json not found; start Noklo once" }),
                    };
                    json!({ "content": [{ "type": "text", "text": body.to_string() }] })
                }
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32602, "message": format!("Unknown tool: {name}") }
                    }));
                }
            }
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn run_mcp() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else { continue };
        let status = read_status();
        if let Some(resp) = handle_mcp_request(&req, status.as_ref(), now_ms()) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "noklo-cli [today|week|month|limits] [--json]\nnoklo-cli check [--tool <id>] [--warn <pct>] [--max <pct>] [--json]\nnoklo-cli mcp\nReads {}",
            status_path().display()
        );
        return;
    }
    let json_flag = args.iter().any(|a| a == "--json");
    let what = args.first().filter(|a| !a.starts_with("--")).map(String::as_str);

    if what == Some("mcp") {
        run_mcp();
        return;
    }
    if what == Some("check") {
        let tool = flag_value(&args, "--tool");
        let warn = flag_value(&args, "--warn").and_then(|s| s.parse::<f64>().ok()).unwrap_or(80.0);
        let max = flag_value(&args, "--max").and_then(|s| s.parse::<f64>().ok()).unwrap_or(95.0);
        let status = read_status();
        let (code, payload) = evaluate_check(status.as_ref(), tool, warn, max, now_ms());
        if json_flag {
            println!("{payload}");
        } else if code == 20 {
            println!("no fresh Noklo status (exit 20)");
        } else {
            let lbl = match code {
                11 => "LIMIT HIT",
                10 => "WARN",
                _ => "OK",
            };
            println!("{lbl}: {:.0}% used (warn {warn:.0}%, max {max:.0}%)", payload["tightestPct"].as_f64().unwrap_or(0.0));
        }
        std::process::exit(code);
    }

    let periods = ["today", "week", "month"];
    if let Some(x) = what.filter(|w| *w != "limits" && !periods.contains(w)) {
        eprintln!("unknown: {x} (use today, week, month, limits, check or mcp)");
        std::process::exit(2);
    }
    let v: Value = match read_status() {
        Some(v) => v,
        None => {
            eprintln!("No {} yet: start Noklo once.", status_path().display());
            std::process::exit(1);
        }
    };
    let now = now_ms();
    if json_flag {
        let part = match what {
            None => v.clone(),
            Some("limits") => v["limits"].clone(),
            Some(p) => v["periods"][p].clone(),
        };
        println!("{part}");
        return;
    }
    match render(&v, what, now) {
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000_000;

    fn status() -> Value {
        json!({"updatedAt": NOW, "currency": "PLN", "periods": {
            "today": {"tokens": 1_234_567, "cost": 34.5},
            "week": {"tokens": 98_765_432, "cost": 410.0},
            "month": {"tokens": 1_200_000_000u64, "cost": 1840.25}},
          "limits": [{"tool": "claude", "name": "Claude Code", "kind": "5h", "scope": null, "usedPct": 62.4, "resetsAt": NOW + 80 * 60_000},
                     {"tool": "codex", "name": "Codex", "kind": "weekly", "scope": "GPT", "usedPct": 88.0, "resetsAt": NOW + 50 * 3_600_000}]})
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(tokens(950.0), "950");
        assert_eq!(tokens(1_234_567.0), "1.2M");
        assert_eq!(tokens(12_300.0), "12.3K");
        assert_eq!(tokens(1_200_000_000.0), "1.2B");
        let v = status();
        assert_eq!(period_line("today", &v["periods"]["today"], "PLN"), "today   1.2M tokens   34.50 PLN");
        assert_eq!(limit_line(&v["limits"][0], NOW), "Claude Code  5h  62%  renews in 1 h 20 min");
        assert_eq!(limit_line(&v["limits"][1], NOW), "Codex  GPT weekly  88%  renews in 2 d 2 h");
        assert_eq!(limit_line(&v["limits"][0], NOW + 90 * 60_000), "Claude Code  5h  62%  renewed");
    }

    #[test]
    fn render_picks_what_was_asked() {
        let v = status();
        let all = render(&v, None, NOW).unwrap();
        assert_eq!(all.lines().count(), 5);
        assert_eq!(render(&v, Some("month"), NOW).unwrap(), "month   1.2B tokens   1840.25 PLN");
        assert_eq!(render(&v, Some("limits"), NOW).unwrap().lines().count(), 2);
        assert!(render(&v, Some("year"), NOW).is_err());
        assert!(render(&v, Some("today"), NOW + 20 * 60_000).unwrap().ends_with("is Noklo running?)"), "an old file says so");
    }

    #[test]
    fn check_exit_codes_and_filtering() {
        let v = status();
        assert_eq!(evaluate_check(None, None, 80.0, 95.0, NOW).0, 20);
        assert_eq!(evaluate_check(Some(&v), None, 80.0, 95.0, NOW + 40 * 60_000).0, 20);
        assert_eq!(evaluate_check(Some(&v), None, 80.0, 95.0, NOW).0, 10);
        assert_eq!(evaluate_check(Some(&v), Some("claude"), 80.0, 95.0, NOW).0, 0);
        assert_eq!(evaluate_check(Some(&v), Some("codex"), 80.0, 85.0, NOW).0, 11);
    }

    #[test]
    fn mcp_initialize_list_and_call() {
        let v = status();
        let init = handle_mcp_request(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"}), Some(&v), NOW).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "noklo");
        let list = handle_mcp_request(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), Some(&v), NOW).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 2);
        let call = handle_mcp_request(
            &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_quota_status","arguments":{"tool":"claude"}}}),
            Some(&v),
            NOW,
        )
        .unwrap();
        let text = call["result"]["content"][0]["text"].as_str().unwrap();
        let body: Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["check"]["tightestPct"], 62.4);
        assert_eq!(body["check"]["shouldThrottle"], false);
        assert!(handle_mcp_request(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}), Some(&v), NOW).is_none());
    }

    #[test]
    fn data_dir_follows_location_json_and_env() {
        let tmp = tempfile::tempdir().unwrap();
        let def = tmp.path().join("Noklo");
        let custom = tmp.path().join("CustomNoklo");
        std::fs::create_dir_all(&def).unwrap();
        assert_eq!(resolve_data_dir(&def, None, false), def);
        std::fs::write(def.join("location.json"), json!({"dataDir": custom.to_string_lossy()}).to_string()).unwrap();
        assert_eq!(resolve_data_dir(&def, None, false), custom);
        assert_eq!(resolve_data_dir(&def, Some("C:/Override"), false), PathBuf::from("C:/Override"));
        assert_eq!(resolve_data_dir(&def, None, true), def.join("demo-data"));
    }
}
