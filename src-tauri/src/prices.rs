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
/// Every list price with the dates it applied (Simon Willison's llm-prices, Apache-2.0): lets old usage be priced
/// at the rate of its day even from before the app was installed.
pub const LLM_PRICES_HISTORY: &str = "https://www.llm-prices.com/historical-v1.json";
const DAY_MS: i64 = 86_400_000;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn http() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("tallyo").build()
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
    hist_file: PathBuf,
    hist: Mutex<Option<HistCatalog>>,
}

/// One list price of llm-prices.com: per 1M tokens, valid from `from_date` (none = since launch) to `to_date` (none = still).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistEntry {
    pub id: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub name: String,
    pub input: f64,
    pub output: f64,
    #[serde(default)]
    pub input_cached: Option<f64>,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistCatalog {
    pub fetched_at: i64,
    pub prices: Vec<HistEntry>,
}

/// A price that held from `from` to `to` (ms; UTC midnight of the dates; `to` none = still in force).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub from: i64,
    pub to: Option<i64>,
    #[serde(rename = "in")]
    pub inp: f64,
    pub out: f64,
    pub cache_read: Option<f64>,
    pub id: String,
}

pub fn day_ms(s: &str) -> Option<i64> {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc().timestamp_millis())
}

fn per_m(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0) * 1e6
}

/// "Gemini 4 Hydrogen (High)" -> gemini-4-hydrogen; "gemini-3.8-flash-tiered" -> gemini-3.8-flash; adds dotted/dashed variants.
pub fn candidates(model: &str) -> Vec<String> {
    use std::sync::OnceLock;
    static PAREN: OnceLock<regex::Regex> = OnceLock::new();
    static WS: OnceLock<regex::Regex> = OnceLock::new();
    static SUFFIX: OnceLock<regex::Regex> = OnceLock::new();
    static DATED: OnceLock<regex::Regex> = OnceLock::new();
    let paren = PAREN.get_or_init(|| regex::Regex::new(r"\s*\([^)]*\)\s*").unwrap());
    let ws = WS.get_or_init(|| regex::Regex::new(r"\s+").unwrap());
    let suffix = SUFFIX.get_or_init(|| regex::Regex::new(r"-(tiered|latest|preview)$").unwrap());
    let dated = DATED.get_or_init(|| regex::Regex::new(r"-\d{8}$").unwrap());
    let base = model.to_lowercase();
    let base = paren.replace_all(&base, "").trim().to_string();
    let base = ws.replace_all(&base, "-").to_string();
    let base = suffix.replace(&base, "").to_string();
    let swap = |s: &str, from: u8, to: u8, only_single: bool| {
        let b = s.as_bytes();
        let mut out = b.to_vec();
        for i in 1..b.len().saturating_sub(1) {
            let next_digit = b.get(i + 2).is_some_and(u8::is_ascii_digit);
            if b[i] == from && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit() && !(only_single && next_digit) {
                out[i] = to;
            }
        }
        String::from_utf8(out).unwrap_or_default()
    };
    let mut v = vec![base.clone(), swap(&base, b'.', b'-', false), swap(&base, b'-', b'.', true)];
    let stripped = dated.replace(&base, "").to_string();
    if stripped != base {
        v.push(stripped.clone());
        v.push(swap(&stripped, b'.', b'-', false));
        v.push(swap(&stripped, b'-', b'.', true));
    }
    let mut seen = Vec::new();
    v.retain(|x| if seen.contains(x) { false } else { seen.push(x.clone()); true });
    v
}

fn vendor_of(m: &str) -> Option<&'static str> {
    use std::sync::OnceLock;
    static ANTHROPIC: OnceLock<regex::Regex> = OnceLock::new();
    static GOOGLE: OnceLock<regex::Regex> = OnceLock::new();
    static OPENAI: OnceLock<regex::Regex> = OnceLock::new();
    static XAI: OnceLock<regex::Regex> = OnceLock::new();
    static QWEN: OnceLock<regex::Regex> = OnceLock::new();
    static MOONSHOT: OnceLock<regex::Regex> = OnceLock::new();
    static DEEPSEEK: OnceLock<regex::Regex> = OnceLock::new();
    static ZAI: OnceLock<regex::Regex> = OnceLock::new();
    static MISTRAL: OnceLock<regex::Regex> = OnceLock::new();
    static MINIMAX: OnceLock<regex::Regex> = OnceLock::new();
    if ANTHROPIC.get_or_init(|| regex::Regex::new("claude|opus|sonnet|haiku|fable|mythos").unwrap()).is_match(m) {
        Some("anthropic")
    } else if GOOGLE.get_or_init(|| regex::Regex::new("gemini").unwrap()).is_match(m) {
        Some("google")
    } else if OPENAI.get_or_init(|| regex::Regex::new(r"gpt|codex|^o\d").unwrap()).is_match(m) {
        Some("openai")
    } else if XAI.get_or_init(|| regex::Regex::new("grok").unwrap()).is_match(m) {
        Some("x-ai")
    } else if QWEN.get_or_init(|| regex::Regex::new("qwen|qwq").unwrap()).is_match(m) {
        Some("qwen")
    } else if MOONSHOT.get_or_init(|| regex::Regex::new("kimi|moonshot").unwrap()).is_match(m) {
        Some("moonshotai")
    } else if DEEPSEEK.get_or_init(|| regex::Regex::new("deepseek").unwrap()).is_match(m) {
        Some("deepseek")
    } else if ZAI.get_or_init(|| regex::Regex::new("glm|zhipu").unwrap()).is_match(m) {
        Some("z-ai")
    } else if MISTRAL.get_or_init(|| regex::Regex::new("mistral|codestral|devstral").unwrap()).is_match(m) {
        Some("mistralai")
    } else if MINIMAX.get_or_init(|| regex::Regex::new("minimax").unwrap()).is_match(m) {
        Some("minimax")
    } else {
        None
    }
}

impl Prices {
    pub fn new(data_dir: &std::path::Path, rules_file: PathBuf) -> Self {
        let file = data_dir.join("prices.json");
        let catalog = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok());
        let hist_file = data_dir.join("llm-prices-history.json");
        let hist = std::fs::read_to_string(&hist_file).ok().and_then(|s| serde_json::from_str(&s).ok());
        Prices { file, rules_file, catalog: Mutex::new(catalog), last_error: Mutex::new(None), hist_file, hist: Mutex::new(hist) }
    }

    pub fn hist_fetched_at(&self) -> Option<i64> {
        self.hist.lock().unwrap().as_ref().map(|c| c.fetched_at)
    }

    /// The historical list prices of one of our models (matched by name like the catalogs), oldest first.
    pub fn segments(&self, model: &str) -> Vec<Segment> {
        let guard = self.hist.lock().unwrap();
        let Some(h) = guard.as_ref() else { return Vec::new() };
        static DATED: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let dated = DATED.get_or_init(|| regex::Regex::new(r"-\d{8}$").unwrap());
        let mut cands = candidates(model);
        cands.extend(candidates(&dated.replace(&model.to_lowercase(), "")));
        for c in cands {
            let mut v: Vec<Segment> = h
                .prices
                .iter()
                .filter(|e| e.id.to_lowercase() == c)
                .map(|e| Segment {
                    from: e.from_date.as_deref().and_then(day_ms).unwrap_or(0),
                    to: e.to_date.as_deref().and_then(day_ms),
                    inp: e.input,
                    out: e.output,
                    cache_read: e.input_cached,
                    id: e.id.clone(),
                })
                .collect();
            if !v.is_empty() {
                v.sort_by_key(|s| s.from);
                return v;
            }
        }
        Vec::new()
    }

    /// All historical list prices, for browsing.
    pub fn history_json(&self) -> Value {
        let g = self.hist.lock().unwrap();
        json!({ "fetchedAt": g.as_ref().map(|c| c.fetched_at), "prices": g.as_ref().map(|c| c.prices.clone()).unwrap_or_default(), "source": LLM_PRICES_HISTORY })
    }

    fn refresh_history(&self, agent: &ureq::Agent, errs: &mut Vec<String>) {
        match agent.get(LLM_PRICES_HISTORY).call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string())) {
            Ok(v) => match serde_json::from_value::<Vec<HistEntry>>(v.get("prices").cloned().unwrap_or(Value::Null)) {
                Ok(prices) if !prices.is_empty() => {
                    let c = HistCatalog { fetched_at: now_ms(), prices };
                    let _ = crate::collectors::common::write_private_atomic(&self.hist_file, serde_json::to_string(&c).unwrap_or_default().as_bytes());
                    *self.hist.lock().unwrap() = Some(c);
                }
                _ => errs.push("llm-prices: unexpected format".to_string()),
            },
            Err(e) => errs.push(format!("llm-prices: {e}")),
        }
    }

    pub fn fetched_at(&self) -> Option<i64> {
        self.catalog.lock().unwrap().as_ref().map(|c| c.fetched_at)
    }

    /// Downloads both catalogs if the cached one is older than a day (or `force`).
    pub fn refresh(&self, force: bool) {
        // the price history is fetched on its own clock: an update brings it in at once, not a day later
        let fresh = |t: Option<i64>| t.is_some_and(|t| now_ms() - t < DAY_MS);
        let mut errs = Vec::new();
        if !force && !fresh(self.hist_fetched_at()) {
            self.refresh_history(&http(), &mut errs);
        }
        if !force && fresh(self.fetched_at()) {
            if !errs.is_empty() {
                *self.last_error.lock().unwrap() = Some(errs.join("; "));
            }
            return;
        }
        let agent = http();
        let mut next = Catalog { fetched_at: now_ms(), ..Default::default() };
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
                    let completion = per_m(p.get("completion"));
                    if id.contains(':') || p.get("prompt").is_none() || prompt < 0.0 || completion < 0.0 {
                        continue;
                    }
                    next.openrouter.insert(id.to_lowercase(), [prompt, completion, per_m(p.get("input_cache_read")), per_m(p.get("input_cache_write")), 0.0]);
                }
            }
            Err(e) => errs.push(format!("OpenRouter: {e}")),
        }
        if force {
            self.refresh_history(&agent, &mut errs);
        }
        *self.last_error.lock().unwrap() = if errs.is_empty() { None } else { Some(errs.join("; ")) };
        if !next.litellm.is_empty() || !next.openrouter.is_empty() {
            let _ = crate::collectors::common::write_private_atomic(&self.file, serde_json::to_string(&next).unwrap_or_default().as_bytes());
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
                let hit = vendor.and_then(|v| cat.openrouter.get(&format!("{v}/{c}"))).or_else(|| {
                    let suffix = format!("/{c}");
                    cat.openrouter.iter().filter(|(k, _)| k.ends_with(&suffix)).min_by(|a, b| a.0.cmp(b.0)).map(|(_, v)| v)
                });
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
        crate::collectors::common::write_private_atomic(&self.rules_file, serde_json::to_string_pretty(rules).unwrap_or_default().as_bytes()).map_err(|e| e.to_string())
    }

    #[cfg(test)]
    pub fn set_catalog(&self, c: Catalog) {
        *self.catalog.lock().unwrap() = Some(c);
    }

    #[cfg(test)]
    pub fn set_history(&self, prices: Vec<HistEntry>) {
        *self.hist.lock().unwrap() = Some(HistCatalog { fetched_at: now_ms(), prices });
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
