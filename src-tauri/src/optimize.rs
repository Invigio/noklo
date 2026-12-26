//! "Where tokens leak" & subscription ROI optimizer: analyzes the last 30 days of rows, live sessions,
//! and plan limits to split plan-covered vs pay-as-you-go spend and surface concrete savings findings.

use crate::engine::{PriceSnap, Row, Settings};
use crate::limits::ToolLimits;
use crate::prices::Price;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub kind: String,
    pub save_usd: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub count: usize,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CostBasis {
    pub plan_covered_usd: f64,
    pub payg_usd: f64,
    pub monthly_plan_cost_usd: f64,
    pub estimated_saved_usd: f64,
}

pub type CostFn<'a> = &'a dyn Fn(&Row, &[PriceSnap], &HashMap<String, Price>) -> f64;

#[allow(clippy::too_many_arguments)]
pub fn analyze(
    rows: &[Row],
    sessions: &[Value],
    settings: &Settings,
    limits: &HashMap<String, ToolLimits>,
    hist: &[PriceSnap],
    current: &HashMap<String, Price>,
    fx: Option<&crate::fx::Fx>,
    now: i64,
    cost_of: CostFn<'_>,
) -> Value {
    let from = now - 30 * DAY;
    let mut tool_cost: HashMap<&str, f64> = HashMap::new();
    let mut tool_days: HashMap<&str, HashSet<i64>> = HashMap::new();
    let mut proj_in: HashMap<&str, u64> = HashMap::new();
    let mut proj_cr: HashMap<&str, u64> = HashMap::new();
    let mut proj_cost: HashMap<&str, f64> = HashMap::new();
    let (mut tot_in, mut tot_cr) = (0u64, 0u64);

    for r in rows.iter().filter(|r| r.0 >= from && r.0 <= now && crate::engine::tool_visible(settings, &r.1)) {
        let c = cost_of(r, hist, current);
        *tool_cost.entry(r.1.as_str()).or_default() += c;
        tool_days.entry(r.1.as_str()).or_default().insert(r.0.div_euclid(DAY));
        let in_all = r.3 + r.5 + r.6 + r.7;
        tot_in += in_all;
        tot_cr += r.5;
        if !r.10.is_empty() {
            *proj_in.entry(r.10.as_str()).or_default() += in_all;
            *proj_cr.entry(r.10.as_str()).or_default() += r.5;
            *proj_cost.entry(r.10.as_str()).or_default() += c;
        }
    }

    // 1. Cost basis split: subscription-covered vs PAYG/API
    let (mut plan_covered_usd, mut payg_usd, mut monthly_plan_cost_usd) = (0.0, 0.0, 0.0);
    for (tool, cost) in &tool_cost {
        let has_plan_price = settings.plans.get(*tool).copied().unwrap_or(0.0) > 0.0;
        let has_oauth_plan = limits
            .get(*tool)
            .and_then(|l| l.plan.as_deref())
            .is_some_and(|p| !p.trim().is_empty() && !p.eq_ignore_ascii_case("free"));
        if has_plan_price || has_oauth_plan {
            plan_covered_usd += cost;
        } else {
            payg_usd += cost;
        }
    }
    for tool in settings.plans.keys() {
        if crate::engine::tool_visible(settings, tool) {
            if let Some(price_usd) = settings.plan_price_usd(tool, fx) {
                monthly_plan_cost_usd += price_usd;
            }
        }
    }
    let cost_basis = CostBasis {
        plan_covered_usd,
        payg_usd,
        monthly_plan_cost_usd,
        estimated_saved_usd: (plan_covered_usd - monthly_plan_cost_usd).max(0.0),
    };

    let mut findings: Vec<Finding> = Vec::new();

    // 2. High-context sessions (>=75% context window and meaningful cost)
    let session_usd = |s: &Value| -> f64 {
        let ts = s.get("lastTs").and_then(Value::as_i64).unwrap_or(0);
        let Some(usage) = s.get("usage").and_then(Value::as_object) else { return 0.0 };
        let mut total = 0.0;
        for (model, arr) in usage {
            let Some(a) = arr.as_array().filter(|x| x.len() >= 5) else { continue };
            let p = hist
                .iter()
                .rev()
                .filter(|sn| sn.from <= ts)
                .find_map(|sn| sn.models.get(model))
                .or_else(|| current.get(model));
            if let Some(p) = p {
                let g = |i: usize| a[i].as_u64().unwrap_or(0) as f64;
                total += (g(0) * p.inp + g(1) * p.out + g(2) * p.cache_read + g(3) * p.cache_write5m + g(4) * p.cache_write1h) / 1e6;
            }
        }
        total
    };

    let mut hc_count = 0usize;
    let mut hc_save = 0.0f64;
    let mut loop_count = 0usize;
    let mut loop_save = 0.0f64;
    for s in sessions {
        let ts = s.get("lastTs").and_then(Value::as_i64).unwrap_or(0);
        if ts < from {
            continue;
        }
        let cost = session_usd(s);
        let ctx = s.get("context").and_then(Value::as_u64).unwrap_or(0);
        let win = s.get("contextWindow").and_then(Value::as_u64).unwrap_or(0);
        if win >= 32_000 && ctx as f64 / win as f64 >= 0.75 && cost > 0.50 {
            hc_count += 1;
            hc_save += cost * 0.35;
        }
        let model = s.get("model").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let calls: u64 = s.get("tools").and_then(Value::as_object).map(|m| m.values().filter_map(Value::as_u64).sum()).unwrap_or(0);
        let is_premium = ["opus", "gpt-5", "o3", "pro", "neon"].iter().any(|k| model.contains(k));
        if is_premium && calls >= 35 && cost > 0.50 {
            loop_count += 1;
            loop_save += cost * 0.30;
        }
    }
    if hc_count > 0 && hc_save >= 0.25 {
        findings.push(Finding { kind: "highContext".into(), save_usd: hc_save, tool: None, project: None, count: hc_count, pct: 35.0 });
    }
    if loop_count > 0 && loop_save >= 0.25 {
        findings.push(Finding { kind: "heavyLoop".into(), save_usd: loop_save, tool: None, project: None, count: loop_count, pct: 30.0 });
    }

    // 3. Low cache-hit project compared to overall 30-day average
    if tot_in > 0 {
        let avg_hit = tot_cr as f64 / tot_in as f64;
        let mut worst: Option<(&str, f64, f64)> = None;
        for (proj, &in_all) in &proj_in {
            if in_all < 1_000_000 {
                continue;
            }
            let hit = *proj_cr.get(proj).unwrap_or(&0) as f64 / in_all as f64;
            let gap = avg_hit - hit;
            if gap >= 0.15 {
                let save = *proj_cost.get(proj).unwrap_or(&0.0) * (gap * 0.45);
                if worst.is_none_or(|w| save > w.2) {
                    worst = Some((proj, hit * 100.0, save));
                }
            }
        }
        if let Some((proj, hit_pct, save)) = worst.filter(|w| w.2 >= 0.25) {
            findings.push(Finding { kind: "lowCache".into(), save_usd: save, tool: None, project: Some(proj.to_string()), count: 1, pct: hit_pct.round() });
        }
    }

    // 4. Cheaper-plan advisor: >=$80/mo plan, >=10 active days, API spend <65% of plan price, live long limit <45%
    for tool in settings.plans.keys() {
        let Some(price) = settings.plan_price_usd(tool, fx) else { continue };
        if price < 80.0 || !crate::engine::tool_visible(settings, tool) {
            continue;
        }
        let active_days = tool_days.get(tool.as_str()).map_or(0, HashSet::len);
        let spend = tool_cost.get(tool.as_str()).copied().unwrap_or(0.0);
        let max_long_pct = limits
            .get(tool)
            .and_then(|l| l.windows.as_deref())
            .into_iter()
            .flatten()
            .filter(|w| !w.paused && (w.kind == "weekly" || w.kind == "monthly") && w.resets_at.is_none_or(|r| r > now))
            .map(|w| w.used_pct)
            .fold(0.0f64, f64::max);
        if active_days >= 10 && spend < price * 0.65 && max_long_pct < 45.0 {
            findings.push(Finding {
                kind: "cheaperPlan".into(),
                save_usd: price * 0.5,
                tool: Some(tool.clone()),
                project: None,
                count: active_days,
                pct: max_long_pct.round(),
            });
        }
    }

    findings.sort_by(|a, b| b.save_usd.total_cmp(&a.save_usd));
    findings.truncate(4);
    json!({ "costBasis": cost_basis, "findings": findings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;

    fn price() -> Price {
        Price { inp: 10.0, out: 30.0, cache_read: 1.0, cache_write5m: 12.5, cache_write1h: 20.0, source: "manual".into(), id: None }
    }

    #[test]
    fn computes_cost_basis_and_all_four_findings() {
        let now = 1_800_000_000_000i64;
        let mut settings = Settings::default();
        settings.plans.insert("claude".into(), 200.0);
        let mut current = HashMap::new();
        current.insert("claude-opus-5-5".into(), price());

        let mut rows = Vec::new();
        for d in 1..=12 {
            rows.push(Row(now - d * DAY, "claude".into(), "claude-opus-5-5".into(), 100_000, 10_000, 900_000, 0, 0, 0, 1, "good".into()));
        }
        // low-cache project on PAYG tool (1M+ input, 0% cache read)
        rows.push(Row(now - DAY, "grok".into(), "claude-opus-5-5".into(), 1_200_000, 10_000, 0, 0, 0, 0, 1, "leaky".into()));

        let mut limits = HashMap::new();
        limits.insert(
            "claude".into(),
            ToolLimits {
                status: "ok".into(),
                plan: Some("max".into()),
                windows: Some(vec![Window { kind: "weekly".into(), used_pct: 20.0, resets_at: Some(now + DAY), ..Default::default() }]),
                ..Default::default()
            },
        );

        let sessions = vec![json!({
            "lastTs": now - 1000,
            "model": "claude-opus-5-5",
            "context": 180_000,
            "contextWindow": 200_000,
            "tools": { "Edit": 40 },
            "usage": { "claude-opus-5-5": [500_000, 50_000, 0, 0, 0] }
        })];

        let cost_of = |r: &Row, _: &[PriceSnap], cur: &HashMap<String, Price>| cur.get(&r.2).map(|p| crate::engine::row_cost(r, p)).unwrap_or(0.0);
        let out = analyze(&rows, &sessions, &settings, &limits, &[], &current, None, now, &cost_of);
        assert!(out["costBasis"]["planCoveredUsd"].as_f64().unwrap() > 20.0);
        assert!(out["costBasis"]["paygUsd"].as_f64().unwrap() > 10.0);
        let kinds: HashSet<&str> = out["findings"].as_array().unwrap().iter().filter_map(|f| f["kind"].as_str()).collect();
        assert!(kinds.contains("highContext"));
        assert!(kinds.contains("heavyLoop"));
        assert!(kinds.contains("lowCache"));
        assert!(kinds.contains("cheaperPlan"));
    }

    #[test]
    fn converts_non_usd_plan_currencies_via_fx() {
        let now = 1_800_000_000_000i64;
        let dir = tempfile::tempdir().unwrap();
        let fx = crate::fx::Fx::new(dir.path());
        assert!(fx.apply_for_test(&json!({
            "base": "USD",
            "date": "2026-12-26",
            "rates": { "EUR": 0.9, "PLN": 4.0, "GBP": 0.8 }
        })));
        let mut settings = Settings::default();
        settings.plans.insert("claude".into(), 400.0);
        settings.plan_currencies.insert("claude".into(), "PLN".into());
        let mut current = HashMap::new();
        current.insert("claude-opus-5-5".into(), price());
        let rows: Vec<Row> = (1..=12)
            .map(|d| Row(now - d * DAY, "claude".into(), "claude-opus-5-5".into(), 100_000, 10_000, 900_000, 0, 0, 0, 1, "p".into()))
            .collect();
        let limits = HashMap::new();
        let cost_of = |r: &Row, _: &[PriceSnap], cur: &HashMap<String, Price>| cur.get(&r.2).map(|p| crate::engine::row_cost(r, p)).unwrap_or(0.0);
        let out = analyze(&rows, &[], &settings, &limits, &[], &current, Some(&fx), now, &cost_of);
        let plan_usd = out["costBasis"]["monthlyPlanCostUsd"].as_f64().unwrap();
        assert!((plan_usd - 100.0).abs() < 1e-6, "400 PLN at 4.0 PLN/USD should be 100 USD, got {plan_usd}");
        assert!(out["findings"].as_array().unwrap().iter().any(|f| f["kind"] == "cheaperPlan" && f["tool"] == "claude"));
    }
}
