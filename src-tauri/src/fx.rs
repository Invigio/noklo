//! Exchange rates with USD as the base: every rate says how many units of a currency one USD buys.
//! Prices are in USD, so one multiplication converts to any currency, with no cross rate through a third one.
//! Source: open.er-api.com (daily, no key); fallback: Frankfurter (ECB reference rates). Refreshed every 12 h.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Top 50 world currencies plus every official currency used by speakers of all 50 supported languages (149 ISO 4217 codes).
/// All 149 codes are served live by open.er-api.com. `renderer/app.js` mirrors this list.
pub const CURRENCIES: [&str; 149] = [
    // Top 50 global / traded / populated currencies
    "USD", "EUR", "GBP", "PLN", "CHF", "JPY", "CNY", "KRW", "BRL", "CAD", "AUD", "INR", "MXN", "SEK", "NOK", "DKK", "CZK", "HUF", "UAH", "TRY", "HKD", "SGD", "NZD", "ZAR",
    "TWD", "THB", "IDR", "MYR", "PHP", "VND", "ILS", "AED", "SAR", "RUB", "CLP", "COP", "PEN", "ARS", "EGP", "NGN", "PKR", "BDT", "RON", "BGN", "RSD", "ISK", "QAR", "KWD", "MAD", "KES",
    // Lusophone (pt), Hispanosphere (es), Francophonie (fr), Arab League (ar), Anglosphere (en), Dutch (nl), Asia, Africa, Europe
    "AOA", "MZN", "CVE", "STN", "XOF", "XAF", "MOP", "VES", "GTQ", "BOB", "CUP", "DOP", "HNL", "PYG", "NIO", "CRC", "PAB", "UYU",
    "XPF", "CDF", "MGA", "HTG", "RWF", "BIF", "DJF", "KMF", "GNF", "MRU", "DZD", "TND", "MUR", "SCR", "VUV",
    "BHD", "OMR", "JOD", "IQD", "LBP", "LYD", "SDG", "YER", "SYP", "SOS",
    "GHS", "UGX", "TZS", "ZMW", "MWK", "BWP", "NAD", "SZL", "LSL", "LRD", "SLE", "GMD", "JMD", "TTD", "BBD", "BSD", "BZD", "GYD", "XCD", "FJD", "PGK", "SBD", "WST", "TOP", "BMD", "KYD", "SSP", "ZWG",
    "SRD", "AWG", "XCG", "LKR", "NPR", "BTN", "MVR", "IRR", "AFN", "TJS", "BYN", "KZT", "UZS", "AZN", "KGS", "TMT", "MDL", "GEL", "AMD", "BND", "MMK", "KHR", "LAK", "ETB", "ERN", "BAM", "ALL", "MKD",
];
/// A download without these is not used (the fallback source has fewer currencies than the main one).
const CORE: [&str; 4] = ["USD", "EUR", "PLN", "GBP"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub date: String,
    /// Units of each currency per 1 USD.
    #[serde(default)]
    pub per_usd: HashMap<String, f64>,
    #[serde(default)]
    pub source: String,
    pub fetched_at: i64,
}

pub struct Fx {
    file: PathBuf,
    table: Mutex<Option<Table>>,
}

impl Fx {
    pub fn new(data_dir: &std::path::Path) -> Self {
        let file = data_dir.join("fx.json");
        // A cache from the old PLN-based format has no perUsd: drop it and download again.
        let table = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Table>(&s).ok()).filter(|t| !t.per_usd.is_empty());
        Fx { file, table: Mutex::new(table) }
    }

    pub fn refresh(&self, force: bool) {
        if !force && self.table.lock().unwrap().as_ref().is_some_and(|t| crate::prices::now_ms() - t.fetched_at < 12 * 3_600_000) {
            return;
        }
        let get = |url: &str| crate::prices::http().get(url).set("Accept", "application/json").call().ok().and_then(|r| r.into_json::<Value>().ok());
        if let Some(v) = get("https://open.er-api.com/v6/latest/USD") {
            if self.apply_er(&v) {
                return;
            }
        }
        if let Some(v) = get("https://api.frankfurter.app/latest?from=USD") {
            self.apply_frankfurter(&v);
        }
    }

    fn rates(v: &Value) -> HashMap<String, f64> {
        let mut per: HashMap<String, f64> = v
            .get("rates")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(k, r)| r.as_f64().filter(|x| *x > 0.0).map(|x| (k.clone(), x)))
            .collect();
        per.insert("USD".into(), 1.0);
        per
    }

    /// open.er-api.com: {"result":"success","base_code":"USD","time_last_update_utc":"...","rates":{...}}
    fn apply_er(&self, v: &Value) -> bool {
        if v.get("result").and_then(Value::as_str) != Some("success") || v.get("base_code").and_then(Value::as_str) != Some("USD") {
            return false;
        }
        let date = v
            .get("time_last_update_unix")
            .and_then(Value::as_i64)
            .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        self.store(date, Self::rates(v), "open.er-api.com")
    }

    /// Frankfurter: {"base":"USD","date":"2026-11-30","rates":{...}}
    fn apply_frankfurter(&self, v: &Value) -> bool {
        if v.get("base").and_then(Value::as_str) != Some("USD") {
            return false;
        }
        let date = v.get("date").and_then(Value::as_str).unwrap_or("").to_string();
        self.store(date, Self::rates(v), "ECB")
    }

    fn store(&self, date: String, per_usd: HashMap<String, f64>, source: &str) -> bool {
        if !CORE.iter().all(|c| per_usd.contains_key(*c)) {
            return false;
        }
        let table = Table { date, per_usd, source: source.into(), fetched_at: crate::prices::now_ms() };
        let _ = crate::collectors::common::write_private_atomic(&self.file, serde_json::to_string(&table).unwrap_or_default().as_bytes());
        *self.table.lock().unwrap() = Some(table);
        true
    }

    /// How many units of `code` one USD buys.
    pub fn usd_to(&self, code: &str) -> Option<f64> {
        if code == "USD" {
            return Some(1.0);
        }
        self.table.lock().unwrap().as_ref()?.per_usd.get(code).copied()
    }

    pub fn json(&self) -> Value {
        let g = self.table.lock().unwrap();
        let Some(t) = g.as_ref() else { return Value::Null };
        let per: HashMap<&str, f64> = CURRENCIES.iter().filter_map(|c| t.per_usd.get(*c).map(|v| (*c, *v))).collect();
        json!({ "date": t.date, "source": t.source, "fetchedAt": t.fetched_at, "perUsd": per })
    }

    #[cfg(test)]
    pub fn apply_for_test(&self, v: &Value) -> bool {
        self.apply_er(v) || self.apply_frankfurter(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usd_base_rates() {
        let dir = tempfile::tempdir().unwrap();
        let fx = Fx::new(dir.path());
        assert_eq!(fx.usd_to("EUR"), None);
        assert!(fx.apply_for_test(&json!({"result":"success","base_code":"USD","time_last_update_unix":1796083200,"rates":{"USD":1,"EUR":0.9,"PLN":4.1,"GBP":0.78,"JPY":150.0}})));
        assert_eq!(fx.usd_to("PLN"), Some(4.1));
        assert_eq!(fx.usd_to("EUR"), Some(0.9));
        assert_eq!(fx.usd_to("JPY"), Some(150.0));
        assert_eq!(fx.usd_to("USD"), Some(1.0));
        // a cache in the old PLN-based format is ignored
        std::fs::write(dir.path().join("fx.json"), r#"{"date":"2026-11-30","mids":{"PLN":1,"USD":4.0},"fetchedAt":1}"#).unwrap();
        assert_eq!(Fx::new(dir.path()).usd_to("PLN"), None);
    }

    #[test]
    fn frankfurter_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let fx = Fx::new(dir.path());
        assert!(fx.apply_for_test(&json!({"base":"USD","date":"2026-11-30","rates":{"EUR":0.9,"PLN":4.1,"GBP":0.78}})));
        assert_eq!(fx.usd_to("GBP"), Some(0.78));
    }

    #[test]
    fn currency_list_is_valid_unique_and_covers_language_zones() {
        use std::collections::HashSet;
        assert_eq!(CURRENCIES.len(), 149);
        let mut seen = HashSet::new();
        for c in CURRENCIES {
            assert_eq!(c.len(), 3, "not 3 letters: {c}");
            assert!(c.bytes().all(|b| b.is_ascii_uppercase()), "not uppercase ASCII: {c}");
            assert!(seen.insert(c), "duplicate currency: {c}");
        }
        for must in ["BRL", "AOA", "MZN", "CVE", "STN", "MOP", "SAR", "AED", "NGN", "PKR", "BDT", "TWD", "ILS", "XCG", "ETB", "UZS", "KZT"] {
            assert!(seen.contains(must), "missing {must}");
        }
    }
}
