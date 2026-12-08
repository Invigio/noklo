//! Provider outages from their public status pages (Atlassian Statuspage format: `/api/v2/status.json`).
//! Opt-in (Settings → Behaviour). Only the pages of tools in use are asked, at most every 5 minutes; nothing
//! about you is sent, only a plain GET.

use serde_json::Value;
use std::time::Duration;

/// (page id, shown name, the tools it covers, status JSON, page for people)
pub const PAGES: &[(&str, &str, &[&str], &str, &str)] = &[
    ("claude", "Claude", &["claude"], "https://status.claude.com/api/v2/status.json", "status.claude.com"),
    ("openai", "OpenAI", &["codex"], "https://status.openai.com/api/v2/status.json", "status.openai.com"),
    ("github", "GitHub", &["copilot"], "https://www.githubstatus.com/api/v2/status.json", "githubstatus.com"),
];

/// Statuspage's indicator ("none", "minor", "major", "critical", "maintenance") and its description.
pub fn parse(v: &Value) -> Option<(String, String)> {
    let s = v.get("status")?;
    Some((s.get("indicator")?.as_str()?.to_string(), s.get("description").and_then(Value::as_str).unwrap_or("").to_string()))
}

pub fn fetch(url: &str) -> Option<(String, String)> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();
    let v: Value = agent.get(url).set("User-Agent", "Tallyo").call().ok()?.into_json().ok()?;
    parse(&v)
}

#[derive(Debug, PartialEq)]
pub enum Change {
    /// A major or critical problem started (minor ones are too frequent to interrupt you for).
    Down,
    /// The problem we told you about is over.
    Up,
}

/// What to say when the indicator goes from `prev` (None = first read) to `now`.
pub fn change(prev: Option<&str>, now: &str) -> Option<Change> {
    let bad = |i: &str| i == "major" || i == "critical";
    match prev {
        None => bad(now).then_some(Change::Down),
        Some(p) if !bad(p) && bad(now) => Some(Change::Down),
        Some(p) if bad(p) && !bad(now) => Some(Change::Up),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_statuspage_json() {
        let v = serde_json::json!({"page":{"name":"Claude"},"status":{"indicator":"major","description":"Partial System Outage"}});
        assert_eq!(parse(&v), Some(("major".into(), "Partial System Outage".into())));
        assert_eq!(parse(&serde_json::json!({"page":{}})), None);
    }

    #[test]
    fn only_big_problems_and_their_end_are_told() {
        assert_eq!(change(None, "none"), None);
        assert_eq!(change(None, "critical"), Some(Change::Down));
        assert_eq!(change(Some("none"), "minor"), None, "minor problems are not worth a notification");
        assert_eq!(change(Some("minor"), "major"), Some(Change::Down));
        assert_eq!(change(Some("major"), "critical"), None, "already told");
        assert_eq!(change(Some("critical"), "minor"), Some(Change::Up));
        assert_eq!(change(Some("none"), "maintenance"), None);
    }
}
