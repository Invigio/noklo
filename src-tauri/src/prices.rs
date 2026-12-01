//! Model prices: LiteLLM + OpenRouter catalogs downloaded once a day, plus local regex rules
//! (fallbacks and the user's own overrides).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

const LITELLM: &str = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const OPENROUTER: &str = "https://openrouter.ai/api/v1/models";
const DAY_MS: i64 = 86_400_000;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn http() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("token-tracker").build()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub fetched_at: i64,
    /// id -> [in, out, cacheRead, cacheWrite5m, cacheWrite1h] in USD per 1M tokens
    pub litellm: HashMap<String, [f64; 5]>,
    pub openrouter: HashMap<String, [f64; 5]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    #[serde(rename = "in")]
    pub inp: f64,
    pub out: f64,
    pub cache_read: f64,
    pub cache_write5m: f64,
    pub cache_write1h: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

pub struct Prices {
    file: PathBuf,
    rules_file: PathBuf,
    catalog: Mutex<Option<Catalog>>,
    last_error: Mutex<Option<String>>,
}

fn per_m(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0) * 1e6
}

/// "Gemini 4 Hydrogen (High)" -> gemini-4-hydrogen; "gemini-3.8-flash-tiered" -> gemini-3.8-flash; adds dotted/dashed variants.
pub fn candidates(model: &str) -> Vec<String> {
    let paren = regex::Regex::new(r"\s*\([^)]*\)\s*").unwrap();
    let ws = regex::Regex::new(r"\s+").unwrap();
    let suffix = regex::Regex::new(r"-(tiered|latest|preview)$").unwrap();
    let base = model.to_lowercase();
    let base = paren.replace_all(&base, "").trim().to_string();
    let base = ws.replace_all(&base, "-").to_string();
    let base = suffix.replace(&base, "").to_string();
    let swap = |from: u8, to: u8, only_single: bool| {
        let b = base.as_bytes();
        let mut out = b.to_vec();
        for i in 1..b.len().saturating_sub(1) {
            let next_digit = b.get(i + 2).is_some_and(u8::is_ascii_digit);
            if b[i] == from && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit() && !(only_single && next_digit) {
                out[i] = to;
            }
        }
        String::from_utf8(out).unwrap_or_default()
    };
    let mut v = vec![base.clone(), swap(b'.', b'-', false), swap(b'-', b'.', true)];
    v.dedup();
    let mut seen = Vec::new();
    v.retain(|x| if seen.contains(x) { false } else { seen.push(x.clone()); true });
    v
}

fn vendor_of(m: &str) -> Option<&'static str> {
    let has = |re: &str| regex::Regex::new(re).unwrap().is_match(m);
    if has("claude|opus|sonnet|haiku|fable|mythos") {
        Some("anthropic")
    } else if has("gemini") {
        Some("google")
    } else if has(r"gpt|codex|^o\d") {
        Some("openai")
    } else {
        None
    }
}

impl Prices {
    pub fn new(data_dir: &std::path::Path, rules_file: PathBuf) -> Self {
        let file = data_dir.join("prices.json");
        let catalog = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok());
        Prices { file, rules_file, catalog: Mutex::new(catalog), last_error: Mutex::new(None) }
    }

    pub fn fetched_at(&self) -> Option<i64> {
        self.catalog.lock().unwrap().as_ref().map(|c| c.fetched_at)
    }

    /// Downloads both catalogs if the cached one is older than a day (or `force`).
    pub fn refresh(&self, force: bool) {
        if !force && self.fetched_at().is_some_and(|t| now_ms() - t < DAY_MS) {
            return;
        }
        let agent = http();
        let mut next = Catalog { fetched_at: now_ms(), ..Default::default() };
        let mut errs = Vec::new();
        match agent.get(LITELLM).call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string())) {
            Ok(Value::Object(map)) => {
                for (id, e) in map {
                    if e.get("input_cost_per_token").and_then(Value::as_f64).is_none() {
                        continue;
                    }
                    next.litellm.insert(
                        id.to_lowercase(),
                        [per_m(e.get("input_cost_per_token")), per_m(e.get("output_cost_per_token")), per_m(e.get("cache_read_input_token_cost")), per_m(e.get("cache_creation_input_token_cost")), per_m(e.get("cache_creation_input_token_cost_above_1hr"))],
                    );
                }
            }
            Ok(_) => errs.push("LiteLLM: unexpected format".to_string()),
            Err(e) => errs.push(format!("LiteLLM: {e}")),
        }
        match agent.get(OPENROUTER).call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string())) {
            Ok(v) => {
                for m in v.get("data").and_then(Value::as_array).into_iter().flatten() {
                    let id = m.get("id").and_then(Value::as_str).unwrap_or("");
                    let p = m.get("pricing").cloned().unwrap_or(Value::Null);
                    let prompt = per_m(p.get("prompt"));
                    if id.contains(':') || p.get("prompt").is_none() || prompt < 0.0 {
                        continue;
                    }
                    next.openrouter.insert(id.to_lowercase(), [prompt, per_m(p.get("completion")), per_m(p.get("input_cache_read")), per_m(p.get("input_cache_write")), 0.0]);
                }
            }
            Err(e) => errs.push(format!("OpenRouter: {e}")),
        }
        *self.last_error.lock().unwrap() = if errs.is_empty() { None } else { Some(errs.join("; ")) };
        if !next.litellm.is_empty() || !next.openrouter.is_empty() {
            let _ = std::fs::write(&self.file, serde_json::to_string(&next).unwrap_or_default());
            *self.catalog.lock().unwrap() = Some(next);
        }
    }

    pub fn rules(&self) -> Value {
        std::fs::read_to_string(&self.rules_file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({ "models": [] }))
    }

    pub fn resolve_with(&self, model: &str, rules: &Value, re_cache: &mut HashMap<String, Option<regex::Regex>>) -> Price {
        let list = rules.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut matches = |x: &Value| -> bool {
            let pat = x.get("match").and_then(Value::as_str).unwrap_or("");
            let re = re_cache.entry(pat.to_string()).or_insert_with(|| regex::RegexBuilder::new(pat).case_insensitive(true).build().ok());
            re.as_ref().is_some_and(|r| r.is_match(model))
        };
        let pin = list.iter().find(|x| x.get("override").and_then(Value::as_bool) == Some(true) && matches(x)).cloned();
        let m5 = rules.get("cacheWrite5mMultiplier").and_then(Value::as_f64).unwrap_or(1.25);
        let m1 = rules.get("cacheWrite1hMultiplier").and_then(Value::as_f64).unwrap_or(2.0);
        let from_rule = |x: &Value, source: &str| {
            let i = x.get("in").and_then(Value::as_f64).unwrap_or(0.0);
            Price { inp: i, out: x.get("out").and_then(Value::as_f64).unwrap_or(0.0), cache_read: x.get("cacheRead").and_then(Value::as_f64).unwrap_or(i * 0.1), cache_write5m: i * m5, cache_write1h: i * m1, source: source.into(), id: None }
        };
        if let Some(p) = pin {
            return from_rule(&p, "manual");
        }
        if let Some(cat) = self.catalog.lock().unwrap().as_ref() {
            let cands = candidates(model);
            let from_arr = |a: &[f64; 5], source: &str, id: &str| Price {
                inp: a[0],
                out: a[1],
                cache_read: if a[2] > 0.0 { a[2] } else { a[0] * 0.1 },
                cache_write5m: if a[3] > 0.0 { a[3] } else { a[0] * 1.25 },
                cache_write1h: if a[4] > 0.0 { a[4] } else if a[3] > 0.0 { a[3] * 1.6 } else { a[0] * 2.0 },
                source: source.into(),
                id: Some(id.into()),
            };
            for c in &cands {
                if let Some(a) = cat.litellm.get(c) {
                    return from_arr(a, "LiteLLM", c);
                }
            }
            let vendor = vendor_of(&cands[0]);
            for c in &cands {
                let hit = vendor.and_then(|v| cat.openrouter.get(&format!("{v}/{c}"))).or_else(|| cat.openrouter.iter().find(|(k, _)| k.ends_with(&format!("/{c}"))).map(|(_, v)| v));
                if let Some(a) = hit {
                    return from_arr(a, "OpenRouter", c);
                }
            }
        }
        match list.iter().find(|x| matches(x)) {
            Some(fb) => from_rule(fb, "estimate"),
            None => Price { inp: 0.0, out: 0.0, cache_read: 0.0, cache_write5m: 0.0, cache_write1h: 0.0, source: "none".into(), id: None },
        }
    }

    pub fn table(&self, models: &[String]) -> (HashMap<String, Price>, Value) {
        let rules = self.rules();
        let mut cache = HashMap::new();
        let map: HashMap<String, Price> = models.iter().map(|m| (m.clone(), self.resolve_with(m, &rules, &mut cache))).collect();
        let json = json!({ "fetchedAt": self.fetched_at(), "error": *self.last_error.lock().unwrap(), "models": map });
        (map, json)
    }

    pub fn set_rules(&self, rules: &Value) -> Result<(), String> {
        if !rules.get("models").is_some_and(Value::is_array) {
            return Err("models[] required".into());
        }
        std::fs::write(&self.rules_file, serde_json::to_string_pretty(rules).unwrap_or_default()).map_err(|e| e.to_string())
    }

    #[cfg(test)]
    pub fn set_catalog(&self, c: Catalog) {
        *self.catalog.lock().unwrap() = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_overrides() {
        assert_eq!(candidates("Gemini 4 Hydrogen (High)")[0], "gemini-4-hydrogen");
        assert!(candidates("Claude Opus 5.5 (Medium)").contains(&"claude-opus-5-5".to_string()));
        assert!(candidates("gemini-3.8-flash-tiered").contains(&"gemini-3.8-flash".to_string()));
        let dir = tempfile::tempdir().unwrap();
        let rules = dir.path().join("rules.json");
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/pricing-defaults.json"), &rules).unwrap();
        let p = Prices::new(dir.path(), rules.clone());
        let mut c = Catalog { fetched_at: now_ms(), ..Default::default() };
        c.litellm.insert("claude-opus-5-5".into(), [4.0, 20.0, 0.2, 5.0, 8.0]);
        c.openrouter.insert("google/gemini-4-hydrogen".into(), [1.5, 7.5, 0.075, 0.0, 0.0]);
        p.set_catalog(c);
        let (t, _) = p.table(&["claude-opus-5-5".into(), "Claude Opus 5.5 (Medium)".into(), "Gemini 4 Hydrogen (High)".into(), "some-new-model".into()]);
        assert_eq!(t["claude-opus-5-5"].source, "LiteLLM");
        assert_eq!(t["Claude Opus 5.5 (Medium)"].inp, 4.0);
        assert_eq!(t["Gemini 4 Hydrogen (High)"].source, "OpenRouter");
        assert_eq!(t["Gemini 4 Hydrogen (High)"].cache_read, 0.075);
        assert_eq!(t["some-new-model"].source, "estimate");
        let mut r = p.rules();
        r["models"].as_array_mut().unwrap().insert(0, json!({"match":"^claude-opus-5-5$","in":1,"out":2,"cacheRead":0.1,"override":true}));
        p.set_rules(&r).unwrap();
        let (t, _) = p.table(&["claude-opus-5-5".into()]);
        assert_eq!((t["claude-opus-5-5"].source.as_str(), t["claude-opus-5-5"].inp), ("manual", 1.0));
    }
}
