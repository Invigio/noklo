//! `tallyo-cli`: Tallyo's numbers in a terminal, for scripts, tmux, status bars and the like.
//! It reads `status.json`, which the running app rewrites whenever usage or limits change.
//!
//!   tallyo-cli            today, this week and this month, and the limits
//!   tallyo-cli today      one period (today | week | month)
//!   tallyo-cli limits     the plan limits
//!   add --json            the same as JSON (the whole file without an argument)

use serde_json::Value;
use std::path::PathBuf;

/// Where the app keeps its data: TT_DATA_DIR, demo-data (TT_DEMO=1), the portable folder next to this program, else the app-data folder.
fn data_dir(app_data: PathBuf) -> PathBuf {
    if let Ok(d) = std::env::var("TT_DATA_DIR") {
        let trimmed = d.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if std::env::var_os("TT_DEMO").is_some_and(|v| !v.is_empty() && v != "0") {
        return app_data.join("io.github.tokentracker").join("demo-data");
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        if dir.join("TokenTracker-data").is_dir() {
            return dir.join("TokenTracker-data");
        }
        if dir.join("Tallyo-data").is_dir() || dir.join("portable").exists() {
            return dir.join("Tallyo-data");
        }
    }
    app_data.join("io.github.tokentracker").join("data")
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
        Some(x) => return Err(format!("unknown: {x} (use today, week, month or limits)")),
    }
    if let Some(at) = v["updatedAt"].as_i64().filter(|at| now - at > 15 * 60_000) {
        out.push(format!("(from {} min ago: is Tallyo running?)", (now - at) / 60_000));
    }
    Ok(out.join("\n"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let what = args.iter().find(|a| !a.starts_with("--")).map(String::as_str);
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("tallyo-cli [today|week|month|limits] [--json]\nReads {}", data_dir(dirs::data_dir().unwrap_or_else(|| PathBuf::from("."))).join("status.json").display());
        return;
    }
    let periods = ["today", "week", "month"];
    if let Some(x) = what.filter(|w| *w != "limits" && !periods.contains(w)) {
        eprintln!("unknown: {x} (use today, week, month or limits)");
        std::process::exit(2);
    }
    let file = data_dir(dirs::data_dir().unwrap_or_else(|| PathBuf::from("."))).join("status.json");
    let v: Value = match std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(v) => v,
        None => {
            eprintln!("No {} yet: start Tallyo once.", file.display());
            std::process::exit(1);
        }
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    if json {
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
    use serde_json::json;
    const NOW: i64 = 1_800_000_000_000;

    fn status() -> Value {
        json!({"updatedAt": NOW, "currency": "PLN", "periods": {
            "today": {"tokens": 1_234_567, "cost": 34.5},
            "week": {"tokens": 98_765_432, "cost": 410.0},
            "month": {"tokens": 1_200_000_000u64, "cost": 1840.25}},
          "limits": [{"tool": "claude", "name": "Claude Code", "kind": "5h", "scope": null, "usedPct": 62.4, "resetsAt": NOW + 80 * 60_000},
                     {"tool": "codex", "name": "Codex", "kind": "weekly", "scope": "GPT", "usedPct": 7.0, "resetsAt": NOW + 50 * 3_600_000}]})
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
        assert_eq!(limit_line(&v["limits"][1], NOW), "Codex  GPT weekly  7%  renews in 2 d 2 h");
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
        assert!(render(&v, Some("today"), NOW + 20 * 60_000).unwrap().ends_with("is Tallyo running?)"), "an old file says so");
    }
}
