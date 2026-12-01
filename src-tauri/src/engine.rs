//! Engine: scans local usage logs (cached per file), aggregates hourly buckets, resolves prices,
//! polls plan limits and exchange rates, and produces the state the UI renders.

use crate::collectors::{self, Event, Meta, Parsed};
use crate::fx::Fx;
use crate::limits::Limits;
use crate::prices::{now_ms, Price, Prices};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

const HOUR: i64 = 3_600_000;
const CACHE_VERSION: u32 = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutItem {
    pub id: String,
    pub visible: bool,
}

fn items(ids: &[&str]) -> Vec<LayoutItem> {
    ids.iter().map(|i| LayoutItem { id: (*i).into(), visible: true }).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: String,
    pub currency: String,
    pub theme: String,
    pub close_action: String,
    pub daily_budget: f64,
    pub monthly_budget: f64,
    pub alerts: bool,
    /// Order and visibility of the tools (Antigravity, Claude Code, Codex).
    pub tools: Vec<LayoutItem>,
    /// Order and visibility of the side menu.
    pub nav: Vec<LayoutItem>,
    /// Limit windows shown on Overview ("tool|kind|scope"); None = sensible default.
    pub overview_limits: Option<Vec<String>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "auto".into(),
            currency: "USD".into(),
            theme: "system".into(),
            close_action: "tray".into(),
            daily_budget: 0.0,
            monthly_budget: 0.0,
            alerts: true,
            tools: items(&["antigravity", "claude", "codex"]),
            nav: items(&["overview", "projects", "limits", "sessions", "prices", "settings"]),
            overview_limits: None,
        }
    }
}

/// Prices in force from `from` (ms) on. The first snapshot covers everything before it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceSnap {
    pub from: i64,
    pub models: HashMap<String, Price>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    sig: String,
    app: String,
    events: Vec<Event>,
    meta: Meta,
}

#[derive(Serialize, Deserialize, Default)]
struct CacheFile {
    v: u32,
    files: HashMap<String, CacheEntry>,
}

/// [hourStart, app, model, input, output, cacheRead, cacheWrite5m, cacheWrite1h, reasoning, calls, project]
#[derive(Debug, Clone, Serialize)]
pub struct Row(pub i64, pub String, pub String, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub String);

#[derive(Default)]
struct Snapshot {
    rows: Vec<Row>,
    sessions: Vec<Value>,
    codex_limits: Option<Value>,
    scanned_at: i64,
    scan_ms: i64,
    files: usize,
    errors: Vec<String>,
}

pub struct Engine {
    pub data_dir: PathBuf,
    cache_file: PathBuf,
    settings_file: PathBuf,
    cache: Mutex<HashMap<String, CacheEntry>>,
    snapshot: RwLock<Snapshot>,
    settings: RwLock<Settings>,
    pub prices: Prices,
    pub fx: Fx,
    pub limits: Limits,
    scan_lock: Mutex<()>,
    history_file: PathBuf,
    history: RwLock<Vec<PriceSnap>>,
}

pub fn row_cost(r: &Row, p: &Price) -> f64 {
    (r.3 as f64 * p.inp + r.4 as f64 * p.out + r.5 as f64 * p.cache_read + r.6 as f64 * p.cache_write5m + r.7 as f64 * p.cache_write1h) / 1e6
}

impl Engine {
    pub fn new(data_dir: PathBuf, default_rules: &str, limit_sources: Option<Vec<(&'static str, crate::limits::SourceFn, i64)>>) -> Self {
        let _ = std::fs::create_dir_all(&data_dir);
        let rules_file = data_dir.join("pricing.json");
        if !rules_file.exists() {
            let _ = std::fs::write(&rules_file, default_rules);
        }
        let cache_file = data_dir.join("cache-v4.json");
        let cache = std::fs::read(&cache_file).ok().and_then(|b| serde_json::from_slice::<CacheFile>(&b).ok()).filter(|c| c.v == CACHE_VERSION).map(|c| c.files).unwrap_or_default();
        let settings_file = data_dir.join("settings.json");
        let history_file = data_dir.join("price-history.json");
        let history = std::fs::read(&history_file).ok().and_then(|b| serde_json::from_slice::<Vec<PriceSnap>>(&b).ok()).unwrap_or_default();
        let settings = std::fs::read_to_string(&settings_file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| merge_settings(&Settings::default(), &v)).unwrap_or_default();
        Engine {
            prices: Prices::new(&data_dir, rules_file),
            fx: Fx::new(&data_dir),
            limits: Limits::new(&data_dir, limit_sources),
            data_dir,
            cache_file,
            settings_file,
            cache: Mutex::new(cache),
            snapshot: RwLock::new(Snapshot::default()),
            settings: RwLock::new(settings),
            scan_lock: Mutex::new(()),
            history_file,
            history: RwLock::new(history),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn set_settings(&self, patch: &Value) -> Settings {
        let next = merge_settings(&self.settings(), patch);
        let _ = std::fs::write(&self.settings_file, serde_json::to_string_pretty(&next).unwrap_or_default());
        *self.settings.write().unwrap() = next.clone();
        next
    }

    /// Re-parses only files whose size/mtime changed. Returns true if usage data changed.
    pub fn scan_with(&self, sources: &[(&'static str, collectors::ListFn, collectors::ParseFn)]) -> bool {
        let _guard = self.scan_lock.lock().unwrap();
        let t0 = now_ms();
        let mut errors = Vec::new();
        let mut seen = HashSet::new();
        let mut dirty = false;
        for (_, list, parse) in sources {
            for f in list() {
                let key = f.file.to_string_lossy().to_string();
                seen.insert(key.clone());
                let unchanged = self.cache.lock().unwrap().get(&key).is_some_and(|e| e.sig == f.sig);
                if unchanged {
                    continue;
                }
                match parse(&f.file) {
                    Ok(Parsed { events, meta }) => {
                        self.cache.lock().unwrap().insert(key, CacheEntry { sig: f.sig, app: f.app.into(), events, meta });
                        dirty = true;
                    }
                    // Locked or half-written file: keep the previous data and retry next scan.
                    Err(e) => errors.push(format!("{}: {e}", f.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
                }
            }
        }
        {
            let mut c = self.cache.lock().unwrap();
            let before = c.len();
            c.retain(|k, _| seen.contains(k));
            dirty |= c.len() != before;
            if dirty {
                let file = CacheFile { v: CACHE_VERSION, files: c.clone() };
                if let Ok(b) = serde_json::to_vec(&file) {
                    let _ = std::fs::write(&self.cache_file, b);
                }
            }
        }
        let mut snap = self.aggregate();
        snap.scanned_at = now_ms();
        snap.scan_ms = snap.scanned_at - t0;
        snap.errors = errors;
        *self.snapshot.write().unwrap() = snap;
        dirty
    }

    pub fn scan(&self) -> bool {
        self.scan_with(&collectors::sources())
    }

    fn aggregate(&self) -> Snapshot {
        let cache = self.cache.lock().unwrap();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut buckets: HashMap<(i64, &str, &str, &str), Row> = HashMap::new();
        let mut sessions: Vec<Value> = Vec::new();
        let mut codex_limits: Option<Value> = None;
        for (file, e) in cache.iter() {
            if let Some(l) = &e.meta.codex_limits {
                let newer = codex_limits.as_ref().map_or(true, |c| l.get("ts").and_then(Value::as_i64) > c.get("ts").and_then(Value::as_i64));
                if newer {
                    codex_limits = Some(l.clone());
                }
            }
            let project = e.meta.project.as_deref().unwrap_or("");
            if let Some(s) = &e.meta.session {
                let id: String = Path::new(file).file_name().map(|n| n.to_string_lossy().split('.').next().unwrap_or("").chars().take(12).collect()).unwrap_or_default();
                let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
                v["app"] = json!(e.app);
                v["id"] = json!(id);
                v["project"] = json!(e.meta.project.clone().or_else(|| s.project.clone()).unwrap_or_default());
                sessions.push(v);
            }
            for ev in &e.events {
                if ev.0 <= 0 || !seen.insert(ev.8.as_str()) {
                    continue;
                }
                let hour = ev.0.div_euclid(HOUR) * HOUR;
                let b = buckets.entry((hour, e.app.as_str(), ev.1.as_str(), project)).or_insert_with(|| Row(hour, e.app.clone(), ev.1.clone(), 0, 0, 0, 0, 0, 0, 0, project.to_string()));
                b.3 += ev.2;
                b.4 += ev.3;
                b.5 += ev.4;
                b.6 += ev.5;
                b.7 += ev.6;
                b.8 += ev.7;
                b.9 += 1;
            }
        }
        sessions.sort_by_key(|s| std::cmp::Reverse(s.get("lastTs").and_then(Value::as_i64).unwrap_or(0)));
        sessions.truncate(60);
        Snapshot { rows: buckets.into_values().collect(), sessions, codex_limits, files: cache.len(), ..Default::default() }
    }

    fn models_in_use(&self) -> Vec<String> {
        let snap = self.snapshot.read().unwrap();
        let mut v: Vec<String> = snap.rows.iter().map(|r| r.2.clone()).collect::<HashSet<_>>().into_iter().collect();
        v.sort();
        v
    }

    pub fn price_table(&self) -> (HashMap<String, Price>, Value) {
        self.prices.table(&self.models_in_use())
    }

    /// Records today's downloaded prices if they differ from the last snapshot, so usage is always
    /// priced at the rate of the day it happened. Manual prices are not part of history (they apply to all dates).
    pub fn record_prices(&self) {
        if self.prices.fetched_at().is_none() {
            return;
        }
        let (table, _) = self.price_table();
        let now = now_ms();
        let mut hist = self.history.write().unwrap();
        let current: HashMap<String, Price> = table.into_iter().filter(|(_, p)| p.source != "manual" && p.source != "none").collect();
        let effective = |m: &str| hist.iter().rev().find_map(|s| s.models.get(m));
        let changed: HashMap<String, Price> = current.iter().filter(|(m, p)| effective(m).map_or(true, |old| (old.inp, old.out, old.cache_read) != (p.inp, p.out, p.cache_read))).map(|(m, p)| (m.clone(), p.clone())).collect();
        if changed.is_empty() {
            return;
        }
        // A model seen for the first time gets its price for all earlier usage too (we can't know older prices).
        let (new_models, moved): (HashMap<_, _>, HashMap<_, _>) = changed.into_iter().partition(|(m, _)| effective(m).is_none());
        if !new_models.is_empty() {
            match hist.first_mut() {
                Some(first) => first.models.extend(new_models),
                None => hist.push(PriceSnap { from: 0, models: new_models }),
            }
        }
        if !moved.is_empty() {
            let day = now - now.rem_euclid(HOUR);
            hist.push(PriceSnap { from: day, models: moved });
        }
        let _ = std::fs::write(&self.history_file, serde_json::to_vec(&*hist).unwrap_or_default());
    }

    /// Price for `model` at hour `ts`: manual override > the snapshot in force then > today's.
    fn price_at<'a>(&self, hist: &'a [PriceSnap], current: &'a HashMap<String, Price>, model: &str, ts: i64) -> Option<&'a Price> {
        let cur = current.get(model)?;
        if cur.source == "manual" {
            return Some(cur);
        }
        hist.iter().rev().filter(|s| s.from <= ts).find_map(|s| s.models.get(model)).or(Some(cur))
    }

    pub fn cost_of(&self, r: &Row, hist: &[PriceSnap], current: &HashMap<String, Price>) -> f64 {
        self.price_at(hist, current, &r.2, r.0).map(|p| row_cost(r, p)).unwrap_or(0.0)
    }

    /// Tokens and USD cost in [from, to).
    pub fn totals(&self, from: i64, to: i64) -> (u64, f64) {
        let (t, _) = self.price_table();
        let hist = self.history.read().unwrap();
        let snap = self.snapshot.read().unwrap();
        let (mut tokens, mut cost) = (0u64, 0f64);
        for r in snap.rows.iter().filter(|r| r.0 >= from && r.0 < to) {
            tokens += r.3 + r.4 + r.5 + r.6 + r.7;
            cost += self.cost_of(r, &hist, &t);
        }
        (tokens, cost)
    }

    /// 1 USD in the chosen currency (None = USD or no rate yet).
    pub fn usd_rate(&self) -> Option<f64> {
        let c = self.settings().currency;
        if c == "USD" {
            None
        } else {
            self.fx.usd_to(&c)
        }
    }

    pub fn state(&self) -> Value {
        let (_, prices) = self.price_table();
        let snap = self.snapshot.read().unwrap();
        json!({
            "rows": snap.rows,
            "meta": { "codexLimits": snap.codex_limits },
            "sessions": snap.sessions,
            "scannedAt": snap.scanned_at,
            "scanMs": snap.scan_ms,
            "files": snap.files,
            "errors": snap.errors,
            "prices": prices,
            "priceHistory": *self.history.read().unwrap(),
            "limits": self.limits.json(),
            "fx": self.fx.json(),
            "settings": self.settings(),
            "dataDir": self.data_dir.to_string_lossy(),
        })
    }

    pub fn export_csv(&self, from: i64, to: i64) -> String {
        let (t, _) = self.price_table();
        let hist = self.history.read().unwrap();
        let s = self.settings();
        let rate = self.usd_rate();
        let q = |v: &str| if v.contains([',', ';', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
        let num = |v: f64| format!("{v:.4}").replace('.', ",");
        let mut head = vec!["date", "hour", "tool", "model", "project", "input", "output", "cache_read", "cache_write", "reasoning", "calls", "cost_usd"].into_iter().map(String::from).collect::<Vec<_>>();
        if rate.is_some() {
            head.push(format!("cost_{}", s.currency.to_lowercase()));
        }
        let mut lines = vec![head.join(";")];
        let snap = self.snapshot.read().unwrap();
        let mut rows: Vec<&Row> = snap.rows.iter().filter(|r| r.0 >= from && r.0 < to).collect();
        rows.sort_by_key(|r| r.0);
        for r in rows {
            let d = chrono::DateTime::from_timestamp_millis(r.0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_default();
            let cost = self.cost_of(r, &hist, &t);
            let mut cells = vec![d.format("%Y-%m-%d").to_string(), d.format("%-H:00").to_string(), r.1.clone(), q(&r.2), q(&r.10), r.3.to_string(), r.4.to_string(), r.5.to_string(), (r.6 + r.7).to_string(), r.8.to_string(), r.9.to_string(), num(cost)];
            if let Some(k) = rate {
                cells.push(num(cost * k));
            }
            lines.push(cells.join(";"));
        }
        format!("\u{feff}{}", lines.join("\r\n")) // BOM so Excel reads UTF-8
    }
}

fn merge_settings(base: &Settings, patch: &Value) -> Settings {
    let mut v = serde_json::to_value(base).unwrap_or(Value::Null);
    if let (Some(dst), Some(src)) = (v.as_object_mut(), patch.as_object()) {
        for (k, val) in src {
            let Some(cur) = dst.get(k) else { continue };
            let same = std::mem::discriminant(cur) == std::mem::discriminant(val) || (cur.is_number() && val.is_number());
            let nullable = k == "overviewLimits" && (val.is_null() || val.is_array());
            if same || nullable {
                dst.insert(k.clone(), val.clone());
            }
        }
    }
    serde_json::from_value(v).unwrap_or_else(|_| base.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collectors::{FileRef, Session};
    const T0: i64 = 1_795_000_000_000;

    fn ev(ts: i64, key: &str) -> Event {
        Event(ts, "claude-opus-5-5".into(), 100, 10, 1000, 0, 0, 0, key.into())
    }
    fn list() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "a".into(), sig: "1".into() }, FileRef { app: "claude", file: "b".into(), sig: "1".into() }]
    }
    fn parse(p: &Path) -> Result<Parsed, String> {
        let (events, project) = if p == Path::new("a") { (vec![ev(T0, "k1"), ev(T0 + 60_000, "k2")], "alpha") } else { (vec![ev(T0, "k1"), ev(T0 + 2 * HOUR, "k3")], "beta") };
        Ok(Parsed { events, meta: Meta { project: Some(project.into()), session: Some(Session::default()), codex_limits: None } })
    }

    #[test]
    fn buckets_dedupe_totals_csv() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list, parse)]);
        let st = e.state();
        let rows = st["rows"].as_array().unwrap();
        assert_eq!(rows.iter().map(|r| r[9].as_u64().unwrap()).sum::<u64>(), 3, "duplicate message counted once");
        let (tokens, cost) = e.totals(T0 - HOUR, T0 + 3 * HOUR);
        assert_eq!(tokens, 3 * 1110);
        assert!(cost > 0.0);
        let csv = e.export_csv(0, T0 + 10 * HOUR);
        assert!(csv.starts_with("\u{feff}date;hour;tool"));
        assert_eq!(csv.split("\r\n").count(), 1 + rows.len());
        assert!(!e.scan_with(&[("claude", list, parse)]), "unchanged files are not parsed again");
    }

    #[test]
    fn usage_is_priced_at_the_rate_of_its_day() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list, parse)]);
        let p = |inp: f64| Price { inp, out: 0.0, cache_read: 0.0, cache_write5m: 0.0, cache_write1h: 0.0, source: "LiteLLM".into(), id: None };
        let hist = vec![PriceSnap { from: 0, models: HashMap::from([("claude-opus-5-5".to_string(), p(3.0))]) }, PriceSnap { from: T0 + HOUR, models: HashMap::from([("claude-opus-5-5".to_string(), p(4.0))]) }];
        let cur = HashMap::from([("claude-opus-5-5".to_string(), p(4.0))]);
        let r_old = Row(T0, "claude".into(), "claude-opus-5-5".into(), 1_000_000, 0, 0, 0, 0, 0, 1, String::new());
        let mut r_new = r_old.clone();
        r_new.0 = T0 + 2 * HOUR;
        assert_eq!(e.cost_of(&r_old, &hist, &cur), 3.0);
        assert_eq!(e.cost_of(&r_new, &hist, &cur), 4.0);
        let manual = HashMap::from([("claude-opus-5-5".to_string(), Price { source: "manual".into(), ..p(1.0) })]);
        assert_eq!(e.cost_of(&r_old, &hist, &manual), 1.0, "a manual price applies to every date");
    }

    #[test]
    fn settings_merge_ignores_unknown_and_wrong_types() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), "{\"models\":[]}", Some(vec![]));
        let s = e.set_settings(&json!({"currency":"PLN","dailyBudget":40,"alerts":"nope","evil":1}));
        assert_eq!((s.currency.as_str(), s.daily_budget, s.alerts), ("PLN", 40.0, true));
        let s = e.set_settings(&json!({"tools":[{"id":"codex","visible":false},{"id":"claude","visible":true},{"id":"antigravity","visible":true}],"overviewLimits":["claude|5h|"]}));
        assert_eq!(s.tools[0], LayoutItem { id: "codex".into(), visible: false });
        assert_eq!(s.overview_limits, Some(vec!["claude|5h|".to_string()]));
        assert_eq!(e.set_settings(&json!({"overviewLimits": null})).overview_limits, None);
    }
}
