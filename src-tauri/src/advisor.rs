//! "Switch tools" advice: one tool's plan limit is nearly used up while another one's has plenty left.

use crate::limits::ToolLimits;
use serde::Serialize;

/// Advice shown on Overview: `from` is at `from_pct` % until `until` (ms), `to` is at `to_pct` %.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub from: String,
    pub from_pct: f64,
    pub until: Option<i64>,
    pub to: String,
    pub to_pct: f64,
}

/// A tool is "full" from this %, and a good one to switch to below `ROOM`.
pub const FULL: f64 = 85.0;
pub const ROOM: f64 = 50.0;

/// The tightest live window of a tool that reads fine: (used %, renews at). Paused windows count as full
/// (they wait for another limit), renewed ones not at all.
fn tightest(l: &ToolLimits, now: i64) -> Option<(f64, Option<i64>)> {
    if l.status != "ok" {
        return None;
    }
    l.windows.as_deref()?.iter().filter(|w| w.resets_at.map_or(true, |r| r > now)).map(|w| (if w.paused { 100.0 } else { w.used_pct }, w.resets_at)).max_by(|a, b| a.0.total_cmp(&b.0))
}

pub fn switch_advice(limits: &[(String, ToolLimits)], now: i64) -> Option<Advice> {
    let t: Vec<(&str, f64, Option<i64>)> = limits.iter().filter_map(|(id, l)| tightest(l, now).map(|(p, r)| (id.as_str(), p, r))).collect();
    let full = t.iter().filter(|x| x.1 >= FULL).max_by(|a, b| a.1.total_cmp(&b.1))?;
    let free = t.iter().filter(|x| x.0 != full.0 && x.1 < ROOM).min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(Advice { from: full.0.into(), from_pct: full.1, until: full.2, to: free.0.into(), to_pct: free.1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;
    const NOW: i64 = 1_800_000_000_000;
    const H: i64 = 3_600_000;

    fn tool(id: &str, wins: &[(&str, f64, i64)]) -> (String, ToolLimits) {
        let windows = wins.iter().map(|(k, p, r)| Window { kind: (*k).into(), used_pct: *p, resets_at: Some(*r), ..Default::default() }).collect();
        (id.into(), ToolLimits { status: "ok".into(), windows: Some(windows), ..Default::default() })
    }

    #[test]
    fn advises_the_tool_with_the_most_room() {
        let l = vec![tool("claude", &[("5h", 94.0, NOW + 2 * H), ("weekly", 40.0, NOW + 72 * H)]), tool("codex", &[("5h", 30.0, NOW + H)]), tool("gemini", &[("daily", 12.0, NOW + H)])];
        let a = switch_advice(&l, NOW).unwrap();
        assert_eq!(a, Advice { from: "claude".into(), from_pct: 94.0, until: Some(NOW + 2 * H), to: "gemini".into(), to_pct: 12.0 });
    }

    #[test]
    fn no_advice_without_a_full_tool_or_a_free_one() {
        assert!(switch_advice(&[tool("claude", &[("5h", 70.0, NOW + H)]), tool("codex", &[("5h", 5.0, NOW + H)])], NOW).is_none(), "nothing is full");
        assert!(switch_advice(&[tool("claude", &[("5h", 95.0, NOW + H)]), tool("codex", &[("weekly", 60.0, NOW + H)])], NOW).is_none(), "nothing has room");
        assert!(switch_advice(&[tool("claude", &[("5h", 95.0, NOW + H)])], NOW).is_none(), "one tool only");
    }

    #[test]
    fn renewed_paused_and_failed_limits_are_ignored() {
        // the full window has already renewed
        assert!(switch_advice(&[tool("claude", &[("5h", 99.0, NOW - 1)]), tool("codex", &[("5h", 5.0, NOW + H)])], NOW).is_none());
        // a tool whose limits can't be read is no target
        let mut bad = tool("codex", &[("5h", 5.0, NOW + H)]);
        bad.1.status = "expired".into();
        assert!(switch_advice(&[tool("claude", &[("5h", 99.0, NOW + H)]), bad], NOW).is_none());
        // a paused window (5h waiting for the weekly) doesn't make room
        let mut paused = tool("codex", &[("5h", 5.0, NOW + H), ("weekly", 100.0, NOW + 50 * H)]);
        paused.1.windows.as_mut().unwrap()[0].paused = true;
        assert!(switch_advice(&[tool("claude", &[("5h", 99.0, NOW + H)]), paused], NOW).is_none());
    }
}
