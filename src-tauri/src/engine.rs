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
/// `rowsFrom` when no row changed (any date beyond the last one JS can hold).
pub const ROWS_UNCHANGED: i64 = 8_640_000_000_000_000;

/// Which hours changed in each recent scan, so a window that already holds version v gets only the rows
/// from the earliest changed hour on instead of all of them (a long history is megabytes of JSON).
#[derive(Default)]
struct RowsLog {
    version: u64,
    changes: std::collections::VecDeque<(u64, i64)>,
}

/// Earliest hour whose rows differ between two snapshots (added, removed or changed), or None.
fn first_changed_hour(old: &[Row], new: &[Row]) -> Option<i64> {
    let key = |r: &Row| (r.0, r.1.clone(), r.2.clone(), r.10.clone());
    let before: HashMap<_, &Row> = old.iter().map(|r| (key(r), r)).collect();
    let mut min: Option<i64> = None;
    let mut low = |h: i64| min = Some(min.map_or(h, |m: i64| m.min(h)));
    let mut matched = 0;
    for r in new {
        match before.get(&key(r)) {
            Some(o) if *o == r => matched += 1,
            Some(_) => { matched += 1; low(r.0) }
            None => low(r.0),
        }
    }
    if matched < old.len() {
        let now: HashSet<_> = new.iter().map(key).collect();
        for r in old.iter().filter(|r| !now.contains(&key(r))) {
            low(r.0);
        }
    }
    min
}
    /// Earliest hour whose rows differ between two tagged snapshots (or None).
fn first_changed_hour_tagged(old_rows: &[Row], old_tagged: &[(Row, String)], new_rows: &[Row], new_tagged: &[(Row, String)]) -> Option<i64> {
    if old_tagged.is_empty() && new_tagged.is_empty() {
        return first_changed_hour(old_rows, new_rows);
    }
    let key = |r: &Row, mid: &str| (r.0, r.1.clone(), r.2.clone(), r.10.clone(), mid.to_string());
    let old_iter: Vec<(&Row, &str)> = if old_tagged.is_empty() {
        old_rows.iter().map(|r| (r, "")).collect()
    } else {
        old_tagged.iter().map(|(r, m)| (r, m.as_str())).collect()
    };
    let new_iter: Vec<(&Row, &str)> = if new_tagged.is_empty() {
        new_rows.iter().map(|r| (r, "")).collect()
    } else {
        new_tagged.iter().map(|(r, m)| (r, m.as_str())).collect()
    };
    let before: HashMap<_, &Row> = old_iter.iter().map(|&(r, m)| (key(r, m), r)).collect();
    let mut min: Option<i64> = None;
    let mut low = |h: i64| min = Some(min.map_or(h, |m: i64| m.min(h)));
    // Switching between tagged (12-elem) and untagged (11-elem) shapes must refresh every row from hour 0.
    if old_tagged.is_empty() != new_tagged.is_empty() {
        return Some(i64::MIN);
    }
    let mut matched = 0;
    for &(r, m) in &new_iter {
        match before.get(&key(r, m)) {
            Some(o) if *o == r => matched += 1,
            Some(_) => { matched += 1; low(r.0) }
            None => low(r.0),
        }
    }
    if matched < old_iter.len() {
        let now: HashSet<_> = new_iter.iter().map(|&(r, m)| key(r, m)).collect();
        for &(r, m) in &old_iter {
            if !now.contains(&key(r, m)) {
                low(r.0);
            }
        }
    }
    min
}
const CACHE_VERSION: u32 = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutItem {
    pub id: String,
    pub visible: bool,
}

fn items(ids: &[&str]) -> Vec<LayoutItem> {
    ids.iter().map(|i| LayoutItem { id: (*i).into(), visible: true }).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: String,
    pub currency: String,
    pub theme: String,
    pub close_action: String,
    pub daily_budget: f64,
    pub monthly_budget: f64,
    pub alerts: bool,
    /// System notification when a plan limit renews.
    pub renew_alerts: bool,
    /// System notification when a weekly or monthly limit renews within 6 h and more than half is unused.
    pub use_it_alerts: bool,
    /// System notification when today costs 3x a usual day (an agent stuck in a loop).
    pub spike_alerts: bool,
    /// Monday notification with last week's cost and tokens.
    pub weekly_summary: bool,
    /// Notification when a provider's status page reports a major outage (asks those pages, so off by default).
    pub status_alerts: bool,
    /// Order and visibility of the tools (Antigravity, Claude Code, Codex).
    pub tools: Vec<LayoutItem>,
    /// Order and visibility of the side menu.
    pub nav: Vec<LayoutItem>,
    /// Limit windows shown on Overview ("tool|kind|scope"); None = sensible default.
    pub overview_limits: Option<Vec<String>>,
    /// Folders that merge several projects into one ("app" = "app-web" + "app-api").
    pub project_groups: Vec<ProjectGroup>,
    /// Currencies in the switch at the top, in order (ISO codes).
    pub currencies: Vec<String>,
    /// Ask GitHub now and then whether a newer version is out.
    pub update_check: bool,
    /// Tools whose plan limits are not read (ids); empty = all on.
    pub limits_off: Vec<String>,
    /// Keep the usage of logs that were deleted (Claude Code removes its logs after 30 days).
    pub keep_history: bool,
    /// Plan-limit notification levels in % (at most 4, rising).
    pub alert_at: Vec<u32>,
    /// What each plan costs per month (tool id → price in `plan_currencies[id]`, or USD if unset).
    pub plans: HashMap<String, f64>,
    /// Currency ISO code per plan price (tool id → e.g. "PLN", "EUR", "USD").
    pub plan_currencies: HashMap<String, String>,
    /// Tray icon with a ring for the tightest plan limit.
    pub tray_ring: bool,
    /// Global shortcut that opens or closes the mini window, e.g. "Ctrl+Alt+KeyT"; empty = off.
    pub shortcut: String,
    /// Short notes pinned to a day ("switched to Opus", "big refactor"), for one project or all.
    pub notes: Vec<Note>,
    /// A folder shared between computers (OneDrive, Dropbox, Syncthing…); empty = off.
    pub sync_dir: String,
    /// This computer's name in that folder.
    pub machine_name: String,
    /// This install's id (made once, never changed by the UI).
    pub machine_id: String,
    /// Remote machine IDs excluded from merged totals and views (shared folder).
    pub sync_hidden_machines: Vec<String>,
    /// Show live quota pill on MacBook Pro Touch Bar Control Strip (macOS only).
    pub touch_bar: bool,
    /// Show compact quota + spend text beside the tray icon (macOS menu bar).
    pub tray_text: bool,
    /// Show always-on-top compact pill at the top center of the screen (near the MacBook notch).
    pub notch_bar: bool,
    /// Items shown in the Notch HUD pill (canonical subset of tool, short, long, cost, tokens, context).
    pub notch_items: Vec<String>,
    /// Show remaining % instead of used % on the Notch HUD pill.
    pub notch_left: bool,
    /// Period for spend/tokens on the Notch HUD pill ("today", "week", "month").
    pub notch_period: String,
    /// Tools excluded from the Notch HUD pill (limits, cost, tokens, and context alerts).
    pub notch_hidden_tools: Vec<String>,
    /// Items shown on the MacBook Touch Bar Control Strip pill (canonical subset of tool, short, long, cost, tokens, context).
    pub touch_bar_items: Vec<String>,
    /// Show remaining % instead of used % on the MacBook Touch Bar.
    pub touch_bar_left: bool,
    /// Period for spend/tokens on the MacBook Touch Bar ("today", "week", "month").
    pub touch_bar_period: String,
    /// Tools excluded from the MacBook Touch Bar (limits, cost, tokens, and context alerts).
    pub touch_bar_hidden_tools: Vec<String>,
    /// Optional elements shown in the Mini window (subset of sub, limits, context, hideZero).
    pub mini_items: Vec<String>,
    /// Tools hidden only in the Mini window.
    pub mini_hidden_tools: Vec<String>,
    /// Notify when an active session crosses `context_alert_at`% of its context window.
    pub context_alerts: bool,
    /// Context window warning threshold percentage (30..=99, default 82).
    pub context_alert_at: u32,
    /// Extra account config folders for Claude Code and Codex (e.g. Work vs Personal).
    pub profiles: Vec<ToolProfile>,
    /// Automatically match currency to language (silent + undo for single-currency languages, prompt for multi-currency).
    pub auto_currency: bool,
    /// Whether the interactive onboarding tour has been shown/completed.
    pub tour_done: bool,
    /// Last `major.minor` release highlights shown to the user (e.g. "0.3").
    pub seen_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolProfile {
    pub tool: String,
    pub name: String,
    pub dir: String,
}

fn clean_profiles(profiles: &[ToolProfile]) -> Vec<ToolProfile> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in profiles {
        let tool = p.tool.trim().to_ascii_lowercase();
        if tool != "claude" && tool != "codex" {
            continue;
        }
        let name: String = p.name.trim().chars().take(30).collect();
        let dir = p.dir.trim().to_string();
        if name.is_empty() || dir.is_empty() {
            continue;
        }
        if seen.insert((tool.clone(), dir.clone())) {
            out.push(ToolProfile { tool, name, dir });
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Note {
    /// Local day, "YYYY-MM-DD".
    pub day: String,
    /// Project key; empty = every project.
    pub project: String,
    pub text: String,
}

/// Notes as the UI may rely on them: a real day, trimmed text of at most 140 characters, no exact repeats,
/// sorted by day, the newest 500 kept.
fn clean_notes(notes: &[Note]) -> Vec<Note> {
    let mut seen = HashSet::new();
    let mut out: Vec<Note> = notes
        .iter()
        .filter_map(|n| {
            let day = n.day.trim();
            chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
            let text: String = n.text.trim().chars().take(140).collect();
            if text.is_empty() {
                return None;
            }
            let note = Note { day: day.to_string(), project: n.project.trim().chars().take(300).collect(), text };
            seen.insert((note.day.clone(), note.project.clone(), note.text.clone())).then_some(note)
        })
        .collect();
    out.sort_by(|a, b| a.day.cmp(&b.day));
    if out.len() > 500 {
        out.drain(..out.len() - 500);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectGroup {
    pub name: String,
    pub members: Vec<String>,
}

/// Folders as the UI may rely on them: a trimmed, non-empty, unique name; each project in one folder at most
/// (the first one wins); no empty folders.
fn clean_groups(groups: &[ProjectGroup]) -> Vec<ProjectGroup> {
    let mut out: Vec<ProjectGroup> = Vec::new();
    let mut taken = HashSet::new();
    for g in groups {
        let name: String = g.name.trim().chars().take(60).collect();
        if name.is_empty() {
            continue;
        }
        let members: Vec<String> = g.members.iter().filter(|m| taken.insert((*m).clone())).cloned().collect();
        match out.iter_mut().find(|o| o.name == name) {
            Some(o) => o.members.extend(members),
            None => out.push(ProjectGroup { name, members }),
        }
    }
    out.retain(|g| !g.members.is_empty());
    out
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
            renew_alerts: false,
            use_it_alerts: false,
            spike_alerts: true,
            weekly_summary: true,
            status_alerts: false,
            tools: items(&crate::tools::all().iter().map(|t| t.id).collect::<Vec<_>>()),
            nav: items(&["overview", "projects", "limits", "sessions", "prices", "settings"]),
            overview_limits: None,
            project_groups: Vec::new(),
            currencies: ["USD", "EUR", "PLN", "GBP"].iter().map(|s| s.to_string()).collect(),
            update_check: true,
            limits_off: Vec::new(),
            keep_history: true,
            alert_at: vec![80, 95],
            plans: HashMap::new(),
            plan_currencies: HashMap::new(),
            tray_ring: true,
            shortcut: String::new(),
            notes: Vec::new(),
            sync_dir: String::new(),
            machine_name: String::new(),
            machine_id: String::new(),
            sync_hidden_machines: Vec::new(),
            touch_bar: true,
            tray_text: false,
            notch_bar: false,
            notch_items: ["tool", "short", "long", "cost", "context"].iter().map(|s| s.to_string()).collect(),
            notch_left: false,
            notch_period: "today".into(),
            notch_hidden_tools: Vec::new(),
            touch_bar_items: ["tool", "short", "cost", "context"].iter().map(|s| s.to_string()).collect(),
            touch_bar_left: false,
            touch_bar_period: "today".into(),
            touch_bar_hidden_tools: Vec::new(),
            mini_items: ["sub", "limits", "context"].iter().map(|s| s.to_string()).collect(),
            mini_hidden_tools: Vec::new(),
            context_alerts: true,
            context_alert_at: 82,
            profiles: Vec::new(),
            auto_currency: true,
            tour_done: false,
            seen_version: String::new(),
        }
    }
}

impl Settings {
    /// Monthly plan price converted to USD using `plan_currencies` (defaults to USD when unset).
    /// Returns `None` if no positive price is set or if a non-USD currency has no loaded FX rate yet.
    pub fn plan_price_usd(&self, tool: &str, fx: Option<&Fx>) -> Option<f64> {
        let amount = *self.plans.get(tool).filter(|v| v.is_finite() && **v > 0.0)?;
        let cur = self.plan_currencies.get(tool).map(String::as_str).unwrap_or("USD");
        if cur == "USD" {
            Some(amount)
        } else {
            let rate = fx.and_then(|f| f.usd_to(cur)).filter(|r| r.is_finite() && *r > 0.0)?;
            Some(amount / rate)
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
    /// When the file was last parsed (ms); 0 in caches written before throttling existed.
    #[serde(default)]
    parsed_at: i64,
    /// The log is gone from disk; its events are kept as history (archive), its sessions are not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    gone: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct CacheFile {
    v: u32,
    files: HashMap<String, CacheEntry>,
}

#[derive(Serialize)]
struct CacheFileRef<'a> {
    v: u32,
    files: &'a HashMap<String, CacheEntry>,
}

/// [hourStart, app, model, input, output, cacheRead, cacheWrite5m, cacheWrite1h, reasoning, calls, project]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Row(pub i64, pub String, pub String, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub u64, pub String);

#[derive(Default)]
struct Snapshot {
    rows: Vec<Row>,
    /// Per-machine rows when `sync_dir` has remote machines (empty when single-machine).
    tagged_rows: Vec<(Row, String)>,
    sessions: Vec<Value>,
    codex_limits: Option<Value>,
    scanned_at: i64,
    scan_ms: i64,
    files: usize,
    /// Other computers (shared folder), and this one's own rows' tokens.
    machines: Vec<Value>,
    /// Logs gone from disk whose usage is kept.
    archived: usize,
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
    rows_log: Mutex<RowsLog>,
    history_file: PathBuf,
    history: RwLock<Vec<PriceSnap>>,
    remotes: Mutex<crate::sync::Remotes>,
    /// (last export ms, local rows changed since)
    export: Mutex<(i64, bool)>,
    /// True when neither settings.json nor cache-v4.json existed at startup.
    pub fresh_install: bool,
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
        let fresh_install = !settings_file.exists() && !cache_file.exists();
        let history_file = data_dir.join("price-history.json");
        let history = std::fs::read(&history_file).ok().and_then(|b| serde_json::from_slice::<Vec<PriceSnap>>(&b).ok()).unwrap_or_default();
        let settings = std::fs::read_to_string(&settings_file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| merge_settings(&Settings::default(), &v)).unwrap_or_default();
        let eng = Engine {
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
            rows_log: Mutex::new(RowsLog::default()),
            history_file,
            history: RwLock::new(history),
            remotes: Mutex::new(crate::sync::Remotes::default()),
            export: Mutex::new((0, true)),
            fresh_install,
        }
        .with_machine_id();
        eng.sync_profiles();
        eng
    }

    pub fn sync_profiles(&self) {
        let list = self
            .settings()
            .profiles
            .into_iter()
            .map(|p| (p.tool, p.name, PathBuf::from(p.dir)))
            .collect();
        crate::collectors::set_extra_profiles(list);
    }

    /// Gives a new install its id (once; saved with the settings).
    fn with_machine_id(self) -> Self {
        if self.settings().machine_id.is_empty() {
            let mut s = self.settings.write().unwrap();
            s.machine_id = crate::sync::new_id(&self.data_dir);
            let _ = crate::collectors::common::write_private_atomic(&self.settings_file, serde_json::to_string_pretty(&*s).unwrap_or_default().as_bytes());
        }
        self
    }

    pub fn sync_dir(&self) -> Option<PathBuf> {
        let d = self.settings().sync_dir;
        (!d.trim().is_empty()).then(|| PathBuf::from(d.trim())).filter(|p| p.is_dir())
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    /// Applies a partial update. Read, merge and save happen under one lock, so patches sent at the same
    /// time (fast clicks, two windows) are all kept and the file always matches the last one applied.
    pub fn set_settings(&self, patch: &Value) -> Settings {
        let mut cur = self.settings.write().unwrap();
        let next = merge_settings(&cur, patch);
        if next != *cur {
            if (&next.machine_name, &next.sync_dir) != (&cur.machine_name, &cur.sync_dir) {
                *self.export.lock().unwrap() = (0, true); // the shared file shows the change on the next scan
            }
            let profiles_changed = next.profiles != cur.profiles;
            let _ = crate::collectors::common::write_private_atomic(&self.settings_file, serde_json::to_string_pretty(&next).unwrap_or_default().as_bytes());
            *cur = next.clone();
            drop(cur);
            if profiles_changed {
                self.sync_profiles();
            }
            return next;
        }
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
                // Unchanged, or changed again too soon (a busy SQLite store): keep the old entry and its sig,
                // so a later scan picks the change up.
                let skip = {
                    let mut c = self.cache.lock().unwrap();
                    match c.get_mut(&key) {
                        // an archived log is back: parse it again (it may have changed while away)
                        Some(e) if e.gone => false,
                        Some(e) => e.sig == f.sig || now_ms() - e.parsed_at < f.min_interval_ms,
                        None => false,
                    }
                };
                if skip {
                    continue;
                }
                match parse(&f.file) {
                    Ok(Parsed { events, meta }) => {
                        self.cache.lock().unwrap().insert(key, CacheEntry { sig: f.sig, app: f.app.into(), events, meta, parsed_at: now_ms(), gone: false });
                        dirty = true;
                    }
                    // Locked or half-written file: keep the previous data and retry next scan.
                    Err(e) => errors.push(format!("{}: {e}", f.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
                }
            }
        }
        {
            let mut c = self.cache.lock().unwrap();
            let keep = self.settings().keep_history;
            let before = c.len();
            if keep {
                // A log that is gone (Claude Code deletes logs after 30 days) keeps its usage, so "Year" and "All"
                // don't shrink. Its sessions go: they are no longer anywhere to open.
                for (k, e) in c.iter_mut() {
                    if !e.gone && !seen.contains(k) {
                        e.gone = true;
                        e.meta = Meta { project: e.meta.project.take(), ..Default::default() };
                        dirty = true;
                    }
                }
            } else {
                c.retain(|k, _| seen.contains(k));
            }
            dirty |= c.len() != before;
            if dirty {
                self.save_cache(&c);
            }
        }
        let s = self.settings();
        dirty |= self.remotes.lock().unwrap().refresh(self.sync_dir().as_deref(), &s.machine_id);
        self.export.lock().unwrap().1 |= dirty;
        self.publish(t0, errors);
        dirty
    }

    fn save_cache(&self, c: &HashMap<String, CacheEntry>) {
        let file = CacheFileRef { v: CACHE_VERSION, files: c };
        if let Ok(b) = serde_json::to_vec(&file) {
            let _ = crate::collectors::common::write_private_atomic(&self.cache_file, &b);
        }
    }

    /// Drops the usage kept from deleted logs. Returns how many logs it was.
    pub fn clear_archive(&self) -> usize {
        let _guard = self.scan_lock.lock().unwrap();
        let t0 = now_ms();
        let n = {
            let mut c = self.cache.lock().unwrap();
            let before = c.len();
            c.retain(|_, e| !e.gone);
            let n = before - c.len();
            if n > 0 {
                self.save_cache(&c);
            }
            n
        };
        if n > 0 {
            self.export.lock().unwrap().1 = true;
            let errors = self.snapshot.read().unwrap().errors.clone();
            self.publish(t0, errors);
        }
        n
    }

    /// Rebuilds the snapshot from the cache and records which hours changed.
    fn publish(&self, t0: i64, errors: Vec<String>) {
        let mut snap = self.aggregate();
        // shared folder: write this computer's rows (at most once a minute, or when its file is missing), add the others'
        let s = self.settings();
        if let Some(dir) = self.sync_dir() {
            let now = now_ms();
            let mut ex = self.export.lock().unwrap();
            let missing = !crate::sync::file_for(&dir, &s.machine_id).exists();
            if (missing || (ex.1 && now - ex.0 >= 60_000)) && crate::sync::export(&dir, &s.machine_id, &s.machine_name, &snap.rows, now).is_ok() {
                *ex = (now, false);
            }
            let remotes = self.remotes.lock().unwrap();
            let remote_list = remotes.machines();
            snap.machines = std::iter::once(json!({ "id": s.machine_id, "name": s.machine_name, "this": true, "hidden": false, "updatedAt": (ex.0 > 0).then_some(ex.0), "tokens": crate::sync::tokens(&snap.rows) }))
                .chain(remote_list.iter().map(|m| json!({ "id": m.id, "name": m.name, "this": false, "hidden": s.sync_hidden_machines.iter().any(|h| h == &m.id), "updatedAt": m.updated_at, "tokens": crate::sync::tokens(&m.rows) })))
                .collect();
            if !remote_list.is_empty() {
                snap.tagged_rows = crate::sync::collect_tagged(&snap.rows, &s.machine_id, &remotes, &s.sync_hidden_machines);
            }
            snap.rows = crate::sync::merge_filtered(std::mem::take(&mut snap.rows), &remotes, &s.sync_hidden_machines);
        }
        snap.scanned_at = now_ms();
        snap.scan_ms = snap.scanned_at - t0;
        snap.errors = errors;
        let mut cur = self.snapshot.write().unwrap();
        if let Some(h) = first_changed_hour_tagged(&cur.rows, &cur.tagged_rows, &snap.rows, &snap.tagged_rows) {
            let mut log = self.rows_log.lock().unwrap();
            log.version += 1;
            let v = log.version;
            log.changes.push_back((v, h));
            if log.changes.len() > 64 {
                log.changes.pop_front();
            }
        }
        *cur = snap;
    }

    pub fn scan(&self) -> bool {
        if crate::demo::on() {
            return self.scan_with(&crate::demo::sources());
        }
        self.scan_with(&collectors::sources())
    }

    fn aggregate(&self) -> Snapshot {
        let cache = self.cache.lock().unwrap();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut buckets: HashMap<(i64, &str, &str, &str), Row> = HashMap::new();
        let mut found: Vec<FoundSession> = Vec::new();
        let mut codex_limits: Option<Value> = None;
        // logs on disk first, so a message also kept in the archive is booked under the live copy
        let mut entries: Vec<(&String, &CacheEntry)> = cache.iter().collect();
        entries.sort_by_key(|(_, e)| e.gone);
        let archived = entries.iter().filter(|(_, e)| e.gone).count();
        for (file, e) in entries {
            if let Some(l) = &e.meta.codex_limits {
                let newer = codex_limits.as_ref().is_none_or(|c| l.get("ts").and_then(Value::as_i64) > c.get("ts").and_then(Value::as_i64));
                if newer {
                    codex_limits = Some(l.clone());
                }
            }
            let file_project = e.meta.project.as_deref().unwrap_or("");
            let file_id: String = Path::new(file).file_name().map(|n| n.to_string_lossy().split('.').next().unwrap_or("").chars().take(12).collect()).unwrap_or_default();
            let mut push = |s: &crate::collectors::Session, project: Option<String>, usage: Usage| {
                found.push(FoundSession { app: e.app.as_str(), shown_id: s.id.clone().unwrap_or_else(|| file_id.clone()), project: project.unwrap_or_default(), session: s.clone(), file: file.as_str(), usage });
            };
            // a file with many sessions: each one's own project first
            for s in &e.meta.sessions {
                push(s, s.project.clone().or_else(|| e.meta.project.clone()), s.usage.clone());
            }
            // one session per file: its tokens per model (counted like the totals, each message once), so the UI
            // can price it for "most expensive sessions"
            let mut usage = Usage::new();
            for ev in &e.events {
                if ev.0 <= 0 || !seen.insert(ev.8.as_str()) {
                    continue;
                }
                let project = if ev.9.is_empty() { file_project } else { ev.9.as_str() };
                let hour = ev.0.div_euclid(HOUR) * HOUR;
                let b = buckets.entry((hour, e.app.as_str(), ev.1.as_str(), project)).or_insert_with(|| Row(hour, e.app.clone(), ev.1.clone(), 0, 0, 0, 0, 0, 0, 0, project.to_string()));
                b.3 += ev.2;
                b.4 += ev.3;
                b.5 += ev.4;
                b.6 += ev.5;
                b.7 += ev.6;
                b.8 += ev.7;
                b.9 += 1;
                if e.meta.session.is_some() {
                    let u = usage.entry(ev.1.clone()).or_default();
                    for (i, v) in [ev.2, ev.3, ev.4, ev.5, ev.6].into_iter().enumerate() {
                        u[i] += v;
                    }
                }
            }
            if let Some(s) = &e.meta.session {
                push(s, e.meta.project.clone().or_else(|| s.project.clone()), usage);
            }
        }
        let mut sessions = merge_sessions(found);
        sessions.sort_by_key(|s| std::cmp::Reverse(s.get("lastTs").and_then(Value::as_i64).unwrap_or(0)));
        sessions.truncate(60);
        Snapshot { rows: buckets.into_values().collect(), sessions, codex_limits, files: cache.len() - archived, archived, ..Default::default() }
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
        let changed: HashMap<String, Price> = current.iter().filter(|(m, p)| effective(m).is_none_or(|old| (old.inp, old.out, old.cache_read) != (p.inp, p.out, p.cache_read))).map(|(m, p)| (m.clone(), p.clone())).collect();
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
        let _ = crate::collectors::common::write_private_atomic(&self.history_file, &serde_json::to_vec(&*hist).unwrap_or_default());
    }

    /// The price history used for every cost: for each model the list price of the day, from llm-prices.com for
    /// periods that ended before today (so usage from before the app was installed is not priced at today's rate),
    /// otherwise the prices this app recorded, otherwise today's. Manual prices apply to every date. Snapshots hold
    /// a model only when its price changes, so `price_at` (the newest snapshot at or before the hour) reads it.
    pub fn effective_history(&self, current: &HashMap<String, Price>) -> Vec<PriceSnap> {
        let recorded = self.history.read().unwrap().clone();
        let now = now_ms();
        let mut models: Vec<&String> = current.keys().collect();
        models.sort();
        let segs: HashMap<&String, Vec<crate::prices::Segment>> = models.iter().map(|m| (*m, self.prices.segments(m))).collect();
        let at = |m: &String, ts: i64| -> Price {
            let cur = &current[m];
            if cur.source == "manual" {
                return cur.clone();
            }
            if let Some(s) = segs[m].iter().find(|s| s.from <= ts && s.to.is_some_and(|t| ts < t && t <= now)) {
                // llm-prices has no cache-write price: keep today's ratio to the input price
                let k = if cur.inp > 0.0 { s.inp / cur.inp } else { 0.0 };
                let or = |v: f64, d: f64| if k > 0.0 && v > 0.0 { v * k } else { d };
                return Price {
                    inp: s.inp,
                    out: s.out,
                    cache_read: s.cache_read.unwrap_or_else(|| or(cur.cache_read, s.inp * 0.1)),
                    cache_write5m: or(cur.cache_write5m, s.inp * 1.25),
                    cache_write1h: or(cur.cache_write1h, s.inp * 2.0),
                    source: "llm-prices.com".into(),
                    id: Some(s.id.clone()),
                };
            }
            self.price_at(&recorded, current, m, ts).cloned().unwrap_or_else(|| cur.clone())
        };
        let mut points: Vec<i64> = vec![0];
        for s in segs.values().flatten() {
            points.push(s.from.max(0));
            if let Some(t) = s.to.filter(|t| *t <= now) {
                points.push(t);
            }
        }
        points.extend(recorded.iter().map(|s| s.from));
        points.sort_unstable();
        points.dedup();
        let mut out = Vec::new();
        let mut last: HashMap<&String, Price> = HashMap::new();
        for p in points {
            let mut snap = HashMap::new();
            for m in &models {
                let pr = at(m, p);
                if last.get(*m) != Some(&pr) {
                    snap.insert((*m).clone(), pr.clone());
                    last.insert(*m, pr);
                }
            }
            if !snap.is_empty() {
                out.push(PriceSnap { from: p, models: snap });
            }
        }
        out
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
    /// Sessions active in the last 15 minutes whose context window is >= `context_alert_at`% full.
    /// Returns `(app, id, title, context, context_window, pct)`.
    pub fn high_context_sessions(&self, now: i64) -> Vec<(String, String, String, u64, u64, u32)> {
        let min_pct = self.settings().context_alert_at.clamp(30, 99);
        let snap = self.snapshot.read().unwrap();
        snap.sessions
            .iter()
            .filter_map(|s| {
                let last_ts = s.get("lastTs").and_then(Value::as_i64).unwrap_or(0);
                if now - last_ts > 15 * 60_000 {
                    return None;
                }
                let ctx = s.get("context").and_then(Value::as_u64).unwrap_or(0);
                let win = s.get("contextWindow").and_then(Value::as_u64).unwrap_or(0);
                if win < 32_000 {
                    return None;
                }
                let pct = ((ctx as f64 / win as f64) * 100.0).round() as u32;
                if pct < min_pct {
                    return None;
                }
                let app = s.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                let id = s.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let title = s.get("title").or_else(|| s.get("project")).and_then(Value::as_str).unwrap_or("").to_string();
                Some((app, id, title, ctx, win, pct.min(100)))
            })
            .collect()
    }

    /// What `status.json` holds (for other programs and `noklo-cli`): totals per period, the currency and every
    /// live limit window.
    pub fn status_json(&self, periods: &[(&str, i64, i64)], now: i64) -> Value {
        let rate = self.usd_rate();
        let currency = if rate.is_some() { self.settings().currency } else { "USD".into() };
        let mut ps = serde_json::Map::new();
        for (name, from, to) in periods {
            let (tokens, usd) = self.totals(*from, *to);
            ps.insert((*name).into(), json!({ "tokens": tokens, "costUsd": usd, "cost": usd * rate.unwrap_or(1.0), "from": from, "to": to }));
        }
        let off = self.settings().limits_off;
        let mut limits: Vec<Value> = Vec::new();
        let mut all: Vec<(String, crate::limits::ToolLimits)> = self.limits.get().into_iter().filter(|(k, _)| !off.contains(k)).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let advice = crate::advisor::switch_advice(&all, now);
        for (tool, l) in all {
            for w in l.windows.iter().flatten().filter(|w| !w.paused && w.resets_at.is_none_or(|r| r > now)) {
                limits.push(json!({ "tool": tool, "name": crate::tools::name(&tool), "status": l.status, "kind": w.kind, "scope": w.scope, "usedPct": w.used_pct, "resetsAt": w.resets_at, "runsOutAt": w.runs_out_at }));
            }
        }
        json!({ "updatedAt": now, "currency": currency, "periods": ps, "limits": limits, "advice": advice })
    }

    /// Writes `status.json` in the data folder (whole, then renamed: readers never see half a file).
    pub fn write_status(&self, periods: &[(&str, i64, i64)], now: i64) {
        let file = self.data_dir.join("status.json");
        let _ = crate::collectors::common::write_private_atomic(&file, &serde_json::to_vec_pretty(&self.status_json(periods, now)).unwrap_or_default());
    }

    pub fn totals(&self, from: i64, to: i64) -> (u64, f64) {
        self.totals_for(from, to, &[])
    }

    /// Tokens and USD cost in [from, to), excluding both globally hidden tools and `hidden_tools`.
    pub fn totals_for(&self, from: i64, to: i64, hidden_tools: &[String]) -> (u64, f64) {
        let (t, _) = self.price_table();
        let hist = self.effective_history(&t);
        let s = self.settings();
        let snap = self.snapshot.read().unwrap();
        let (mut tokens, mut cost) = (0u64, 0f64);
        for r in snap
            .rows
            .iter()
            .filter(|r| r.0 >= from && r.0 < to && tool_visible(&s, &r.1) && !hidden_tools.iter().any(|h| h == &r.1))
        {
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
        self.state_since(None)
    }

    /// The UI state. With `since` = the `rowsVersion` the caller already has, `rows` holds only the rows from
    /// `rowsFrom` (an hour) on and the caller keeps its own rows before that hour; `rowsFrom` = ROWS_UNCHANGED
    /// means none changed. Without it (or when that version is too old) `rows` is everything and `rowsFrom` null.
    pub fn state_since(&self, since: Option<u64>) -> Value {
        let (table, prices) = self.price_table();
        let effective = self.effective_history(&table);
        let snap = self.snapshot.read().unwrap();
        let log = self.rows_log.lock().unwrap();
        let from: Option<i64> = match since {
            Some(v) if v == log.version => Some(ROWS_UNCHANGED),
            Some(v) if v < log.version && log.changes.front().is_some_and(|c| c.0 <= v + 1) => log.changes.iter().filter(|c| c.0 > v).map(|c| c.1).min(),
            _ => None,
        };
        let now = now_ms();
        let cur_settings = self.settings();
        let lim_map = self.limits.get();
        let advice = {
            let off = &cur_settings.limits_off;
            let mut l: Vec<(String, crate::limits::ToolLimits)> = lim_map.iter().filter(|(k, _)| !off.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
            l.sort_by(|a, b| a.0.cmp(&b.0));
            crate::advisor::switch_advice(&l, now)
        };
        let optimize = crate::optimize::analyze(
            &snap.rows,
            &snap.sessions,
            &cur_settings,
            &lim_map,
            &effective,
            &table,
            Some(&self.fx),
            now,
            &|r, h, cur| self.cost_of(r, h, cur),
        );
        let rows: Vec<Value> = if !snap.tagged_rows.is_empty() {
            snap.tagged_rows
                .iter()
                .filter(|(r, _)| from.is_none_or(|h| r.0 >= h))
                .map(|(r, mid)| json!([r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, mid]))
                .collect()
        } else {
            snap.rows
                .iter()
                .filter(|r| from.is_none_or(|h| r.0 >= h))
                .map(|r| serde_json::to_value(r).unwrap_or(Value::Null))
                .collect()
        };
        json!({
            "rows": rows,
            "rowsFrom": from,
            "rowsVersion": log.version,
            "meta": { "codexLimits": snap.codex_limits },
            "sessions": snap.sessions,
            "scannedAt": snap.scanned_at,
            "scanMs": snap.scan_ms,
            "files": snap.files,
            "archive": { "files": snap.archived },
            "machines": snap.machines,
            "errors": snap.errors,
            "prices": prices,
            "priceHistory": effective,
            "priceHistoryAt": self.prices.hist_fetched_at(),
            "limits": self.limits.json(),
            "advice": advice,
            "optimize": optimize,
            "touchBarSupported": crate::touchbar::supported(),
            "freshInstall": self.fresh_install,
            "testMode": std::env::var_os("TT_NO_NOTIFY").is_some(),
            "fx": self.fx.json(),
            "settings": cur_settings,
            "tools": crate::tools::json(),
            "dataDir": self.data_dir.to_string_lossy(),
        })
    }

    #[cfg(test)]
    pub fn export_csv(&self, from: i64, to: i64) -> String {
        self.export_csv_for(from, to, None)
    }

    pub fn export_csv_for(&self, from: i64, to: i64, machine: Option<&str>) -> String {
        let (t, _) = self.price_table();
        let hist = self.effective_history(&t);
        let s = self.settings();
        let rate = self.usd_rate();
        let q = |v: &str| {
            let safe = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{v}") } else { v.to_string() };
            if safe.contains([',', ';', '"', '\n', '\r']) { format!("\"{}\"", safe.replace('"', "\"\"")) } else { safe }
        };
        let num = |v: f64| format!("{v:.4}").replace('.', ",");
        let snap = self.snapshot.read().unwrap();
        let tagged = !snap.tagged_rows.is_empty();
        let mut head = vec!["date", "hour", "tool", "model", "project"];
        if tagged {
            head.push("machine");
        }
        head.extend(["input", "output", "cache_read", "cache_write", "reasoning", "calls", "cost_usd"]);
        let mut head: Vec<String> = head.into_iter().map(String::from).collect();
        if rate.is_some() {
            head.push(format!("cost_{}", s.currency.to_lowercase()));
        }
        let mut lines = vec![head.join(";")];
        if tagged {
            let names: HashMap<&str, &str> = snap
                .machines
                .iter()
                .filter_map(|m| Some((m.get("id")?.as_str()?, m.get("name")?.as_str()?)))
                .collect();
            let filter_mid = machine.map(str::trim).filter(|m| !m.is_empty() && *m != "all");
            let mut rows: Vec<(&Row, &str)> = snap
                .tagged_rows
                .iter()
                .filter(|(r, mid)| r.0 >= from && r.0 < to && filter_mid.is_none_or(|fm| fm == mid))
                .map(|(r, mid)| (r, mid.as_str()))
                .collect();
            rows.sort_by_key(|(r, mid)| (r.0, *mid));
            for (r, mid) in rows {
                let d = chrono::DateTime::from_timestamp_millis(r.0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_default();
                let cost = self.cost_of(r, &hist, &t);
                let mname = names.get(mid).copied().unwrap_or(mid);
                let mut cells = vec![
                    d.format("%Y-%m-%d").to_string(),
                    d.format("%-H:00").to_string(),
                    r.1.clone(),
                    q(&r.2),
                    q(&r.10),
                    q(mname),
                    r.3.to_string(),
                    r.4.to_string(),
                    r.5.to_string(),
                    (r.6 + r.7).to_string(),
                    r.8.to_string(),
                    r.9.to_string(),
                    num(cost),
                ];
                if let Some(k) = rate {
                    cells.push(num(cost * k));
                }
                lines.push(cells.join(";"));
            }
        } else {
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
        }
        format!("\u{feff}{}", lines.join("\r\n")) // BOM so Excel reads UTF-8
    }
}

pub fn tool_visible(s: &Settings, app: &str) -> bool {
    !s.tools.iter().any(|t| t.id == app && !t.visible)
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
    let mut s: Settings = serde_json::from_value(v).unwrap_or_else(|_| base.clone());
    s.shortcut = s.shortcut.trim().chars().take(60).collect();
    s.seen_version = s
        .seen_version
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(20)
        .collect();
    s.project_groups = clean_groups(&s.project_groups);
    s.notes = clean_notes(&s.notes);
    s.profiles = clean_profiles(&s.profiles);
    // tools: drop unknown ids and repeats, append registry tools the saved list lacks (visible)
    let mut seen = HashSet::new();
    s.tools.retain(|t| crate::tools::get(&t.id).is_some() && seen.insert(t.id.clone()));
    for t in crate::tools::all() {
        if seen.insert(t.id.to_string()) {
            s.tools.push(LayoutItem { id: t.id.into(), visible: true });
        }
    }
    // currency codes: three letters, upper case, each once, at most 8; never none
    let mut seen = HashSet::new();
    let codes: Vec<String> = s.currencies.iter().map(|c| c.trim().to_uppercase()).filter(|c| c.len() == 3 && c.chars().all(|x| x.is_ascii_alphabetic()) && seen.insert(c.clone())).take(8).collect();
    s.currencies = if codes.is_empty() { Settings::default().currencies } else { codes };
    // limits switched off: known tools with limits only, each once
    let mut seen = HashSet::new();
    s.limits_off.retain(|id| crate::tools::get(id).is_some_and(|t| t.limits.is_some()) && seen.insert(id.clone()));
    // computers: the id is made once and never patched; a name of at most 40 characters, else the host name
    if !base.machine_id.is_empty() {
        s.machine_id = base.machine_id.clone();
    } else if !(s.machine_id.len() == 16 && s.machine_id.chars().all(|c| c.is_ascii_hexdigit())) {
        s.machine_id = String::new();
    }
    s.machine_name = s.machine_name.trim().chars().take(40).collect();
    if s.machine_name.is_empty() {
        s.machine_name = crate::sync::host_name();
    }
    s.sync_dir = s.sync_dir.trim().to_string();
    let mut seen_mid = HashSet::new();
    s.sync_hidden_machines = s
        .sync_hidden_machines
        .into_iter()
        .map(|id| id.trim().chars().take(64).collect::<String>())
        .filter(|id| !id.is_empty() && id != &s.machine_id && seen_mid.insert(id.clone()))
        .collect();
    // plan prices: known tools, a price above 0
    s.plans.retain(|id, v| crate::tools::get(id).is_some() && v.is_finite() && *v > 0.0);
    s.plan_currencies = s
        .plan_currencies
        .into_iter()
        .filter_map(|(id, c)| {
            let code = c.trim().to_ascii_uppercase();
            (crate::tools::get(&id).is_some() && crate::fx::CURRENCIES.contains(&code.as_str())).then_some((id, code))
        })
        .collect();
    // alert levels: 1..=100, each once, rising, at most 4; never none
    s.alert_at.retain(|v| (1..=100).contains(v));
    s.alert_at.sort_unstable();
    s.alert_at.dedup();
    s.alert_at.truncate(4);
    if s.alert_at.is_empty() {
        s.alert_at = Settings::default().alert_at;
    }
    s.context_alert_at = s.context_alert_at.clamp(30, 99);
    const HUD_ITEMS: &[&str] = &["tool", "short", "long", "cost", "tokens", "context"];
    let clean_hud_items = |raw: &[String]| -> Vec<String> {
        let mut out: Vec<String> = HUD_ITEMS.iter().filter(|&&k| raw.iter().any(|x| x == k)).map(|&k| k.to_string()).collect();
        if !out.iter().any(|x| x != "tool") {
            out = vec!["cost".into()];
        }
        out
    };
    let clean_hud_period = |p: &str| -> String {
        match p {
            "week" | "month" => p.to_string(),
            _ => "today".to_string(),
        }
    };
    s.notch_items = clean_hud_items(&s.notch_items);
    s.notch_period = clean_hud_period(&s.notch_period);
    let mut seen = HashSet::new();
    s.notch_hidden_tools.retain(|id| crate::tools::get(id).is_some() && seen.insert(id.clone()));
    s.touch_bar_items = clean_hud_items(&s.touch_bar_items);
    s.touch_bar_period = clean_hud_period(&s.touch_bar_period);
    let mut seen = HashSet::new();
    s.touch_bar_hidden_tools.retain(|id| crate::tools::get(id).is_some() && seen.insert(id.clone()));
    const MINI_ITEMS: &[&str] = &["sub", "limits", "context", "hideZero"];
    s.mini_items = MINI_ITEMS
        .iter()
        .filter(|&&k| s.mini_items.iter().any(|x| x == k))
        .map(|&k| k.to_string())
        .collect();
    let mut seen = HashSet::new();
    s.mini_hidden_tools.retain(|id| crate::tools::get(id).is_some() && seen.insert(id.clone()));
    s
}

/// A usual day's cost (USD): the mean of the days with usage among `past` (e.g. the last 14 days, today left out).
/// None below 5 such days, too little to say what is usual.
pub fn usual_day(past: &[f64]) -> Option<f64> {
    let used: Vec<f64> = past.iter().copied().filter(|c| *c >= 0.01).collect();
    (used.len() >= 5).then(|| used.iter().sum::<f64>() / used.len() as f64)
}

/// Today is unusual when it costs at least 3x a usual day and at least $5 (small days are noise).
pub fn is_spike(today: f64, usual: f64) -> bool {
    today >= 5.0 && today >= 3.0 * usual
}

/// "+12%" / "-8%" for last week against the week before; None when the week before had nothing.
pub fn change_pct(now: f64, before: f64) -> Option<String> {
    (before >= 0.01).then(|| {
        let p = ((now - before) / before * 100.0).round() as i64;
        if p > 0 { format!("+{p}%") } else { format!("{p}%") }
    })
}

/// The highest notification level a limit at `pct` % has reached; 0 = none.
pub fn alert_level(pct: f64, levels: &[u32]) -> u32 {
    levels.iter().copied().filter(|l| pct >= *l as f64).max().unwrap_or(0)
}

/// One entry per session for the UI. Sessions whose reader set an explicit id are merged per (app, id): a tool can
/// spread one session over many files (OpenCode's one-JSON-per-message store, Kimi's per-agent logs, Copilot's
/// session-state + OTEL). The merged entry takes model, context and context window from the newest part, the first
/// non-empty title and project (newest first), and the sum of the calls. Sessions without an id (one per file, id from
/// the file name: Antigravity, Claude Code, Codex) are never merged, since shortened file names can repeat.
/// A session as one file reports it, before merging.
struct FoundSession<'a> {
    app: &'a str,
    /// The reader's id, else the shortened file name.
    shown_id: String,
    project: String,
    session: crate::collectors::Session,
    file: &'a str,
    usage: Usage,
}
/// Tokens per model: input, output, cache read, cache write 5 m, cache write 1 h.
type Usage = std::collections::BTreeMap<String, [u64; 5]>;

fn merge_sessions(found: Vec<FoundSession>) -> Vec<Value> {
    let to_value = |app: &str, id: &str, project: &str, s: &crate::collectors::Session, usage: &Usage| {
        let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
        v["app"] = json!(app);
        v["id"] = json!(id);
        v["project"] = json!(project);
        if usage.is_empty() {
            if let Some(o) = v.as_object_mut() {
                o.remove("usage");
            }
        } else {
            v["usage"] = json!(usage);
        }
        v
    };
    let mut out = Vec::new();
    let mut groups: HashMap<(&str, String), Vec<FoundSession>> = HashMap::new();
    for f in found {
        match f.session.id.clone() {
            Some(id) => groups.entry((f.app, id)).or_default().push(f),
            None => out.push(to_value(f.app, &f.shown_id, &f.project, &f.session, &f.usage)),
        }
    }
    for ((app, id), mut parts) in groups {
        // newest first; the file path breaks ties so the result does not depend on map order
        parts.sort_by(|a, b| b.session.last_ts.cmp(&a.session.last_ts).then_with(|| a.file.cmp(b.file)));
        let mut merged = parts[0].session.clone();
        merged.calls = parts.iter().map(|p| p.session.calls).sum();
        merged.title = parts.iter().find_map(|p| p.session.title.clone().filter(|t| !t.is_empty()));
        merged.branch = parts.iter().find_map(|p| p.session.branch.clone().filter(|b| !b.is_empty()));
        merged.tools = Default::default();
        let mut usage = Usage::new();
        for p in &parts {
            for (k, n) in &p.session.tools {
                *merged.tools.entry(k.clone()).or_default() += n;
            }
            for (m, u) in &p.usage {
                let x = usage.entry(m.clone()).or_default();
                for i in 0..5 {
                    x[i] += u[i];
                }
            }
        }
        let project = parts.iter().map(|p| p.project.as_str()).find(|p| !p.is_empty()).unwrap_or("");
        out.push(to_value(app, &id, project, &merged, &usage));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collectors::{FileRef, Session};
    const T0: i64 = 1_795_000_000_000;

    #[test]
    fn notes_are_cleaned_on_save() {
        let long = "x".repeat(200);
        let patch = serde_json::json!({ "notes": [
            { "day": "2026-12-08", "project": "", "text": "  switched to Opus  " },
            { "day": "2026-12-08", "project": "", "text": "switched to Opus" },
            { "day": "2026-13-40", "text": "bad day" },
            { "day": "2026-12-01", "project": "C:/app", "text": long },
            { "day": "2026-12-02", "text": "   " },
            { "day": "2026-11-30", "text": "only a day and text" }
        ]});
        let s = merge_settings(&Settings::default(), &patch);
        assert_eq!(s.notes.len(), 3);
        assert_eq!(s.notes[0].day, "2026-11-30");
        assert_eq!(s.notes[1].text.chars().count(), 140);
        assert_eq!(s.notes[2].text, "switched to Opus");
    }

    #[test]
    fn week_change_reads_like_a_person_would() {
        assert_eq!(change_pct(112.0, 100.0).as_deref(), Some("+12%"));
        assert_eq!(change_pct(92.0, 100.0).as_deref(), Some("-8%"));
        assert_eq!(change_pct(5.0, 0.0), None);
        assert!(Settings::default().weekly_summary);
    }

    #[test]
    fn spike_needs_history_and_a_real_jump() {
        assert_eq!(usual_day(&[1.0, 2.0, 0.0, 3.0]), None, "under 5 days with usage");
        let u = usual_day(&[2.0, 2.0, 0.0, 2.0, 2.0, 2.0, 0.001]).unwrap();
        assert!((u - 2.0).abs() < 1e-9, "empty days don't pull the usual day down");
        assert!(!is_spike(5.9, u), "under 3x");
        assert!(is_spike(6.0, u));
        assert!(!is_spike(4.0, 1.0), "under $5 is never a spike");
    }

    #[test]
    fn old_settings_get_new_tools_appended() {
        let patch = json!({"tools":[{"id":"codex","visible":false},{"id":"claude","visible":true},{"id":"antigravity","visible":true}]});
        let s = merge_settings(&Settings::default(), &patch);
        let ids: Vec<&str> = s.tools.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(&ids[..3], ["codex", "claude", "antigravity"]);
        assert!(!s.tools[0].visible);
        let rest: Vec<&str> = crate::tools::all().iter().map(|t| t.id).filter(|i| !["codex", "claude", "antigravity"].contains(i)).collect();
        assert_eq!(&ids[3..], rest.as_slice());
        assert!(s.tools[3..].iter().all(|t| t.visible));
    }

    #[test]
    fn unknown_tool_ids_dropped() {
        let patch = json!({"tools":[{"id":"ghost","visible":true},{"id":"claude","visible":false}]});
        let s = merge_settings(&Settings::default(), &patch);
        assert!(s.tools.iter().all(|t| t.id != "ghost"));
        assert_eq!(s.tools[0].id, "claude");
        assert_eq!(s.tools.len(), crate::tools::all().len());
    }

    fn ev(ts: i64, key: &str) -> Event {
        Event::new(ts, "claude-opus-5-5", 100, 10, 1000, 0, 0, 0, key)
    }
    fn list() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "a".into(), sig: "1".into(), min_interval_ms: 0 }, FileRef { app: "claude", file: "b".into(), sig: "1".into(), min_interval_ms: 0 }]
    }
    fn parse(p: &Path) -> Result<Parsed, String> {
        let (events, project) = if p == Path::new("a") { (vec![ev(T0, "k1"), ev(T0 + 60_000, "k2")], "alpha") } else { (vec![ev(T0, "k1"), ev(T0 + 2 * HOUR, "k3")], "beta") };
        Ok(Parsed { events, meta: Meta { project: Some(project.into()), session: Some(Session::default()), ..Default::default() } })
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

    fn list_a() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "a".into(), sig: "1".into(), min_interval_ms: 0 }]
    }
    fn new_engine(dir: &Path) -> Engine {
        Engine::new(dir.into(), include_str!("../pricing-defaults.json"), Some(vec![]))
    }

    fn list_b() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "b".into(), sig: "1".into(), min_interval_ms: 0 }]
    }

    #[test]
    fn a_new_name_is_written_at_once() {
        let (d, shared) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let e = new_engine(d.path());
        e.set_settings(&json!({"syncDir": shared.path().to_string_lossy(), "machineName": "PC"}));
        e.scan_with(&[("claude", list_a, parse)]);
        e.set_settings(&json!({"machineName": "Desk"}));
        e.scan_with(&[("claude", list_a, parse)]);
        let f: crate::sync::MachineFile = serde_json::from_slice(&std::fs::read(crate::sync::file_for(shared.path(), &e.settings().machine_id)).unwrap()).unwrap();
        assert_eq!(f.name, "Desk");
    }

    #[test]
    fn machines_share_usage_through_a_folder() {
        let (d1, d2, shared) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = shared.path().to_string_lossy().to_string();
        let pc = new_engine(d1.path());
        let laptop = new_engine(d2.path());
        pc.set_settings(&json!({"syncDir": folder, "machineName": "PC"}));
        laptop.set_settings(&json!({"syncDir": folder, "machineName": "Laptop"}));
        assert_ne!(pc.settings().machine_id, laptop.settings().machine_id, "each install has its own id");
        assert_eq!(pc.settings().machine_id.len(), 16);
        pc.scan_with(&[("claude", list_a, parse)]); // k1, k2
        laptop.scan_with(&[("claude", list_b, parse)]); // k1, k3 (other computer: its own k1)
        assert_eq!(laptop.totals(0, T0 + 10 * HOUR).0, 4 * 1110, "its own two calls and the PC's two");
        assert!(!laptop.scan_with(&[("claude", list_b, parse)]), "nothing new");
        // a third computer turns up: data changed
        let row = Row(T0, "codex".into(), "gpt-5".into(), 5, 5, 0, 0, 0, 0, 1, String::new());
        crate::sync::export(shared.path(), "00000000000000aa", "Work", &[row], T0).unwrap();
        assert!(laptop.scan_with(&[("claude", list_b, parse)]));
        assert_eq!(laptop.totals(0, T0 + 10 * HOUR).0, 4 * 1110 + 10);
        std::fs::remove_file(crate::sync::file_for(shared.path(), "00000000000000aa")).unwrap();
        assert!(laptop.scan_with(&[("claude", list_b, parse)]), "and goes");
        pc.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(pc.totals(0, T0 + 10 * HOUR).0, 4 * 1110);
        let m = pc.state()["machines"].clone();
        let names: Vec<&str> = m.as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["PC", "Laptop"], "this computer first");
        assert_eq!(m[0]["this"], true);
        assert_eq!(m[1]["tokens"], 2 * 1110);
        // its own file is never read back as another computer
        pc.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(pc.totals(0, T0 + 10 * HOUR).0, 4 * 1110);
        // a broken file is skipped
        std::fs::write(shared.path().join("noklo-0000000000000bad.json"), "{nope").unwrap();
        pc.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(pc.totals(0, T0 + 10 * HOUR).0, 4 * 1110);
        // off: only this computer again, and nothing written
        pc.set_settings(&json!({"syncDir": ""}));
        pc.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(pc.totals(0, T0 + 10 * HOUR).0, 2 * 1110);
        assert_eq!(pc.state()["machines"].as_array().unwrap().len(), 0);
        assert_eq!(pc.state()["rows"][0].as_array().unwrap().len(), 11, "single machine uses 11-tuple rows");
    }

    #[test]
    fn tagged_rows_hidden_machines_and_csv_machine_column() {
        let (d1, d2, shared) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = shared.path().to_string_lossy().to_string();
        let pc = new_engine(d1.path());
        let laptop = new_engine(d2.path());
        pc.set_settings(&json!({"syncDir": folder, "machineName": "PC"}));
        laptop.set_settings(&json!({"syncDir": folder, "machineName": "Laptop"}));
        pc.scan_with(&[("claude", list_a, parse)]);
        laptop.scan_with(&[("claude", list_b, parse)]);
        pc.scan_with(&[("claude", list_a, parse)]);
        let pc_id = pc.settings().machine_id;
        let lap_id = laptop.settings().machine_id;

        // 12-element tagged rows present when 2+ machines exist
        let st = pc.state();
        let rows = st["rows"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.as_array().unwrap().len() == 12));
        assert!(rows.iter().any(|r| r[11] == pc_id));
        assert!(rows.iter().any(|r| r[11] == lap_id));

        // CSV includes machine column and filters cleanly by machine id
        let csv_all = pc.export_csv_for(0, T0 + 10 * HOUR, None);
        assert!(csv_all.contains("project;machine;input"));
        assert!(csv_all.contains(";PC;") && csv_all.contains(";Laptop;"));
        let csv_lap = pc.export_csv_for(0, T0 + 10 * HOUR, Some(&lap_id));
        assert!(csv_lap.contains(";Laptop;") && !csv_lap.contains(";PC;"));

        // Hiding remote machine excludes it from rows & totals while keeping it listed with hidden:true
        pc.set_settings(&json!({"syncHiddenMachines": [lap_id.clone(), pc_id.clone()]}));
        assert!(!pc.settings().sync_hidden_machines.contains(&pc_id), "own machine cannot be hidden");
        pc.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(pc.totals(0, T0 + 10 * HOUR).0, 2 * 1110);
        let st2 = pc.state();
        let lap_meta = st2["machines"].as_array().unwrap().iter().find(|m| m["id"] == lap_id).unwrap();
        assert_eq!(lap_meta["hidden"], true);
        assert!(st2["rows"].as_array().unwrap().iter().all(|r| r[11] == pc_id));
    }

    #[test]
    fn machine_id_cannot_be_changed_by_a_patch() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        let id = e.settings().machine_id;
        e.set_settings(&json!({"machineId": "x"}));
        assert_eq!(e.settings().machine_id, id);
        drop(e);
        assert_eq!(new_engine(dir.path()).settings().machine_id, id, "kept across restarts");
    }

    #[test]
    fn status_file_has_periods_and_limits() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        e.scan_with(&[("claude", list, parse)]);
        let periods = [("today", T0 - HOUR, T0 + HOUR), ("month", 0, T0 + 10 * HOUR)];
        let v = e.status_json(&periods, T0 + 3 * HOUR);
        assert_eq!(v["updatedAt"], T0 + 3 * HOUR);
        assert_eq!(v["periods"]["today"]["tokens"], 2 * 1110, "k1 and k2 in the first hour");
        assert_eq!(v["periods"]["month"]["tokens"], 3 * 1110);
        assert!(v["periods"]["month"]["costUsd"].as_f64().unwrap() > 0.0);
        assert_eq!(v["currency"], "USD");
        assert!(v["limits"].as_array().unwrap().is_empty());
        // written whole to status.json
        e.write_status(&periods, T0);
        let back: Value = serde_json::from_slice(&std::fs::read(dir.path().join("status.json")).unwrap()).unwrap();
        assert_eq!(back["periods"]["today"]["tokens"], 2 * 1110);
    }

    #[test]
    fn plan_prices_are_cleaned() {
        let s = merge_settings(&Settings::default(), &json!({"plans": {"claude": 200, "codex": -5, "ghost": 20, "gemini": 0, "copilot": 10.5}}));
        assert_eq!(s.plans.len(), 2, "known tools, more than 0");
        assert_eq!(s.plans.get("claude"), Some(&200.0));
        assert_eq!(s.plans.get("copilot"), Some(&10.5));
        assert!(Settings::default().plans.is_empty());

        let s = merge_settings(
            &Settings::default(),
            &json!({"plans": {"claude": 400, "codex": 20}, "planCurrencies": {"claude": "pln", "codex": "ZZZ", "ghost": "EUR", "antigravity": "eur"}}),
        );
        assert_eq!(s.plan_currencies.get("claude").map(String::as_str), Some("PLN"));
        assert_eq!(s.plan_currencies.get("antigravity").map(String::as_str), Some("EUR"));
        assert!(!s.plan_currencies.contains_key("codex"));
        assert!(!s.plan_currencies.contains_key("ghost"));
        assert_eq!(s.plan_price_usd("codex", None), Some(20.0));
        assert_eq!(s.plan_price_usd("claude", None), None, "non-USD needs loaded FX");
    }

    #[test]
    fn alert_levels_are_cleaned() {
        let s = merge_settings(&Settings::default(), &json!({"alertAt": [95, 0, 50, 50, 120, 70, 90]}));
        assert_eq!(s.alert_at, vec![50, 70, 90, 95], "1..=100, each once, sorted, at most 4");
        let s = merge_settings(&Settings::default(), &json!({"alertAt": []}));
        assert_eq!(s.alert_at, vec![80, 95], "never none: back to the default");
        assert_eq!(Settings::default().alert_at, vec![80, 95]);
    }

    #[test]
    fn fresh_install_and_onboarding_settings() {
        let dir = tempfile::tempdir().unwrap();
        let e1 = Engine::new(dir.path().to_path_buf(), "{\"models\":[]}", Some(vec![]));
        assert_eq!(e1.state()["freshInstall"], json!(true));
        let e2 = Engine::new(dir.path().to_path_buf(), "{\"models\":[]}", Some(vec![]));
        assert_eq!(e2.state()["freshInstall"], json!(false));

        let s = merge_settings(&Settings::default(), &json!({"tourDone": true, "seenVersion": " 0.3<script>! "}));
        assert!(s.tour_done);
        assert_eq!(s.seen_version, "0.3script");
        assert!(s.auto_currency);
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert!(empty.auto_currency);
        let off = merge_settings(&Settings::default(), &json!({"autoCurrency": false}));
        assert!(!off.auto_currency);
    }

    #[test]
    fn alert_level_is_the_highest_level_reached() {
        assert_eq!(alert_level(79.9, &[80, 95]), 0);
        assert_eq!(alert_level(80.0, &[80, 95]), 80);
        assert_eq!(alert_level(99.0, &[80, 95]), 95);
        assert_eq!(alert_level(60.0, &[50, 70, 90]), 50);
    }

    #[test]
    fn deleted_log_keeps_its_usage() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        e.scan_with(&[("claude", list, parse)]);
        let before = e.totals(0, T0 + 10 * HOUR);
        assert_eq!(e.state()["sessions"].as_array().unwrap().len(), 2);
        // b is deleted (Claude Code removes logs after 30 days)
        e.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(e.totals(0, T0 + 10 * HOUR), before, "usage of the deleted log stays");
        assert_eq!(e.state()["sessions"].as_array().unwrap().len(), 1, "a deleted log's session is not listed");
        assert_eq!(e.state()["archive"]["files"], 1);
        // and after a restart
        drop(e);
        let e = new_engine(dir.path());
        e.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(e.totals(0, T0 + 10 * HOUR), before, "kept across restarts");
        // the file comes back: counted once, no longer archived
        e.scan_with(&[("claude", list, parse)]);
        assert_eq!(e.totals(0, T0 + 10 * HOUR), before);
        assert_eq!(e.state()["archive"]["files"], 0);
    }

    #[test]
    fn archive_off_drops_deleted_logs() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        e.set_settings(&json!({"keepHistory": false}));
        e.scan_with(&[("claude", list, parse)]);
        e.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(e.totals(0, T0 + 10 * HOUR).0, 2 * 1110, "only a's two calls");
        assert_eq!(e.state()["archive"]["files"], 0);
    }

    #[test]
    fn clear_archive_drops_only_deleted_logs() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        e.scan_with(&[("claude", list, parse)]);
        e.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(e.clear_archive(), 1);
        assert_eq!(e.totals(0, T0 + 10 * HOUR).0, 2 * 1110);
        assert_eq!(e.state()["archive"]["files"], 0);
        drop(e);
        let e = new_engine(dir.path());
        e.scan_with(&[("claude", list_a, parse)]);
        assert_eq!(e.totals(0, T0 + 10 * HOUR).0, 2 * 1110, "the cleared archive stays cleared");
    }

    fn list2() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "a".into(), sig: "1".into(), min_interval_ms: 0 }, FileRef { app: "claude", file: "b".into(), sig: "2".into(), min_interval_ms: 0 }]
    }
    fn parse2(p: &Path) -> Result<Parsed, String> {
        let mut r = parse(p)?;
        if p == Path::new("b") {
            r.events.push(ev(T0 + 5 * HOUR, "k4"));
        }
        Ok(r)
    }

    #[test]
    fn only_changed_rows_are_sent_again() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list, parse)]);
        let full = e.state();
        let v = full["rowsVersion"].as_u64().unwrap();
        assert!(full["rowsFrom"].is_null());
        let n = full["rows"].as_array().unwrap().len();
        // nothing changed: no rows at all
        let same = e.state_since(Some(v));
        assert_eq!(same["rowsFrom"].as_i64(), Some(ROWS_UNCHANGED));
        assert!(same["rows"].as_array().unwrap().is_empty());
        // file b grows by one call 5 h later: only that hour comes back
        e.scan_with(&[("claude", list2, parse2)]);
        let d = e.state_since(Some(v));
        assert_eq!(d["rowsFrom"].as_i64(), Some((T0 + 5 * HOUR).div_euclid(HOUR) * HOUR));
        assert_eq!(d["rows"].as_array().unwrap().len(), 1);
        assert_eq!(d["rowsVersion"].as_u64(), Some(v + 1));
        // a caller that doesn't say (or is too far behind) gets everything
        assert_eq!(e.state()["rows"].as_array().unwrap().len(), n + 1);
        assert!(e.state_since(Some(v + 99))["rowsFrom"].is_null());
        // the call disappears again (file rewritten): that hour is resent and is now empty
        e.scan_with(&[("claude", list, parse)]);
        let back = e.state_since(Some(v + 1));
        assert_eq!(back["rowsFrom"].as_i64(), Some((T0 + 5 * HOUR).div_euclid(HOUR) * HOUR));
        assert!(back["rows"].as_array().unwrap().is_empty());
    }

    #[test]
    fn old_usage_uses_the_historical_list_price() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list, parse)]);
        let model = "claude-opus-5-5".to_string();
        let mut c = crate::prices::Catalog { fetched_at: now_ms(), ..Default::default() };
        c.litellm.insert(model.clone(), [4.0, 20.0, 0.4, 5.0, 8.0]);
        e.prices.set_catalog(c);
        let change = crate::prices::day_ms("2026-12-01").unwrap();
        let h = |input: f64, output: f64, from: Option<&str>, to: Option<&str>| crate::prices::HistEntry {
            id: "claude-opus-5-5".into(), vendor: "anthropic".into(), name: String::new(), input, output, input_cached: None,
            from_date: from.map(String::from), to_date: to.map(String::from),
        };
        e.prices.set_history(vec![h(4.0, 20.0, Some("2026-12-01"), None), h(2.0, 10.0, None, Some("2026-12-01"))]);
        let (t, _) = e.price_table();
        let hist = e.effective_history(&t);
        let row = |ts: i64| Row(ts, "claude".into(), model.clone(), 1_000_000, 0, 0, 1_000_000, 0, 0, 1, String::new());
        // before the change: the old list price, cache writes scaled the same way (5 * 2/4)
        assert_eq!(e.cost_of(&row(change - HOUR), &hist, &t), 2.0 + 2.5);
        assert_eq!(e.cost_of(&row(change + HOUR), &hist, &t), 4.0 + 5.0);
        assert_eq!(hist[0].models[&model].source, "llm-prices.com");
        // a price change that is only announced (future) does not touch anything yet
        e.prices.set_history(vec![h(9.0, 9.0, Some("2999-01-01"), None), h(4.0, 20.0, None, Some("2999-01-01"))]);
        let hist = e.effective_history(&t);
        assert_eq!(e.cost_of(&row(change - HOUR), &hist, &t), 4.0 + 5.0);
        // your own price applies to every date
        let mut r = e.prices.rules();
        r["models"].as_array_mut().unwrap().insert(0, json!({"match":"^claude-opus-5-5$","in":1,"out":1,"override":true}));
        e.prices.set_rules(&r).unwrap();
        e.prices.set_history(vec![h(2.0, 10.0, None, Some("2026-12-01"))]);
        let (t, _) = e.price_table();
        assert_eq!(e.cost_of(&row(change - HOUR), &e.effective_history(&t), &t), 1.0 + 1.25);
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
    fn limits_off_setting() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), "{\"models\":[]}", Some(vec![]));
        assert!(e.settings().limits_off.is_empty(), "every tool's limits on by default");
        assert_eq!(serde_json::to_value(e.settings()).unwrap()["limitsOff"], json!([]));
        let s = e.set_settings(&json!({"limitsOff": ["gemini", "nope", "gemini", "copilot"]}));
        assert_eq!(s.limits_off, vec!["gemini", "copilot"], "known tools only, once each");
        assert_eq!(e.set_settings(&json!({"limitsOff": "gemini"})).limits_off, vec!["gemini", "copilot"], "wrong type ignored");
        assert!(e.set_settings(&json!({"limitsOff": []})).limits_off.is_empty());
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
        assert!(!s.renew_alerts, "renewal notifications are opt-in");
        assert!(e.set_settings(&json!({"renewAlerts": true})).renew_alerts);
        assert!(!s.use_it_alerts, "use-it reminders are opt-in");
        assert!(e.set_settings(&json!({"useItAlerts": true})).use_it_alerts);
        let s = e.set_settings(&json!({"currencies": ["chf", "JPY", "jpy", "x", "EURO", "PLN"]}));
        assert_eq!(s.currencies, vec!["CHF", "JPY", "PLN"]);
        assert_eq!(e.set_settings(&json!({"currencies": []})).currencies, vec!["USD", "EUR", "PLN", "GBP"]);
        assert!(s.update_check);
    }

    #[test]
    fn project_groups_are_cleaned() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), "{\"models\":[]}", Some(vec![]));
        let s = e.set_settings(&json!({"projectGroups": [
            {"name": " app ", "members": ["app-web", "app-api"]},
            {"name": "", "members": ["lost"]},
            {"name": "other", "members": ["app-web", "x"]},
            {"name": "app", "members": ["app-cli"]},
            {"name": "empty", "members": []}
        ]}));
        let g = |n: &str, m: &[&str]| ProjectGroup { name: n.into(), members: m.iter().map(|x| x.to_string()).collect() };
        assert_eq!(s.project_groups, vec![g("app", &["app-web", "app-api", "app-cli"]), g("other", &["x"])]);
        // a malformed patch changes nothing
        let same = e.set_settings(&json!({"projectGroups": [{"name": 5}]}));
        assert_eq!(same.project_groups, s.project_groups);
    }

    #[test]
    fn concurrent_settings_patches_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let e = std::sync::Arc::new(Engine::new(dir.path().into(), "{\"models\":[]}", Some(vec![])));
        // 8 threads hammer different fields at once; a lost update would leave one of them at its default
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let e = e.clone();
                std::thread::spawn(move || {
                    for n in 0..200 {
                        let patch = match i {
                            0 => json!({"dailyBudget": n}),
                            1 => json!({"monthlyBudget": n}),
                            2 => json!({"currency": if n % 2 == 0 { "EUR" } else { "PLN" }}),
                            3 => json!({"theme": if n % 2 == 0 { "light" } else { "dark" }}),
                            4 => json!({"language": if n % 2 == 0 { "en" } else { "pl" }}),
                            5 => json!({"alerts": n % 2 == 0}),
                            6 => json!({"renewAlerts": n % 2 == 1}),
                            _ => json!({"closeAction": if n % 2 == 0 { "tray" } else { "quit" }}),
                        };
                        e.set_settings(&patch);
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        let s = e.settings();
        assert_eq!((s.daily_budget, s.monthly_budget), (199.0, 199.0));
        assert_eq!((s.currency.as_str(), s.theme.as_str(), s.language.as_str(), s.close_action.as_str()), ("PLN", "dark", "pl", "quit"));
        assert!(!s.alerts && s.renew_alerts);
        // what is on disk is what is in memory
        let disk: Settings = serde_json::from_str(&std::fs::read_to_string(dir.path().join("settings.json")).unwrap()).unwrap();
        assert_eq!(disk, s);
    }

    #[test]
    fn old_cache_entries_still_load() {
        let raw = r#"{"v":4,"files":{"C:\\x\\a.jsonl":{"sig":"1:2","app":"claude","events":[[1795000000000,"claude-opus-5-5",100,10,1000,0,0,0,"c:k1:r"]],"meta":{"project":"alpha","session":{"project":"alpha","lastTs":1795000000000,"model":"claude-opus-5-5","context":1110,"contextWindow":1000000,"calls":1}}}}}"#;
        let c: CacheFile = serde_json::from_str(raw).unwrap();
        assert_eq!(c.v, 4);
        let e = &c.files[r"C:\x\a.jsonl"];
        assert_eq!(e.events.len(), 1);
        assert_eq!(e.events[0].0, 1_795_000_000_000);
        assert_eq!(e.events[0].9, "");
        assert!(e.meta.sessions.is_empty());
        assert_eq!(e.parsed_at, 0);
        assert_eq!(e.meta.session.as_ref().unwrap().id, None);
    }

    fn list_one() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "a".into(), sig: "1".into(), min_interval_ms: 0 }]
    }
    fn parse_web(_: &Path) -> Result<Parsed, String> {
        let events = vec![ev(T0, "k1"), ev(T0 + 60_000, "k2").with_project("web")];
        Ok(Parsed { events, meta: Meta { project: Some("alpha".into()), ..Default::default() } })
    }

    #[test]
    fn event_project_overrides_meta() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list_one, parse_web)]);
        let st = e.state();
        let mut projects: Vec<&str> = st["rows"].as_array().unwrap().iter().map(|r| r[10].as_str().unwrap()).collect();
        projects.sort();
        assert_eq!(projects, ["alpha", "web"]);
    }

    fn parse_many(_: &Path) -> Result<Parsed, String> {
        let s = |id: &str, ts: i64| Session { tools: Default::default(), id: Some(id.into()), project: Some("p".into()), last_ts: ts, model: "m".into(), calls: 1, ..Default::default() };
        Ok(Parsed { events: vec![ev(T0, "k1")], meta: Meta { project: Some("p".into()), sessions: vec![s("s1", T0), s("s2", T0 + 1), s("s3", T0 + 2)], ..Default::default() } })
    }

    #[test]
    fn many_sessions_from_one_file() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list_one, parse_many)]);
        let st = e.state();
        let mut ids: Vec<&str> = st["sessions"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
        ids.sort();
        assert_eq!(ids, ["s1", "s2", "s3"]);
        assert!(st["sessions"].as_array().unwrap().iter().all(|s| s["app"] == "claude"));
    }

    fn parse_shared_session(f: &Path) -> Result<Parsed, String> {
        // file "a": an older part with title and project; file "b": the newest part, no title or project
        let a = f == Path::new("a");
        let s = Session { tools: Default::default(),
            id: Some("ses_1".into()),
            project: a.then(|| "proj".into()),
            title: a.then(|| "Fix bug".into()),
            last_ts: if a { T0 } else { T0 + 5 },
            model: if a { "old-model" } else { "new-model" }.into(),
            context: if a { 10 } else { 20 },
            calls: if a { 2 } else { 1 },
            ..Default::default()
        };
        let other = Session { tools: Default::default(), id: Some("ses_2".into()), last_ts: T0 + 1, model: "m".into(), calls: 1, ..Default::default() };
        let mut meta = Meta { session: Some(s), ..Default::default() };
        if a {
            meta.sessions = vec![other];
        }
        Ok(Parsed { events: vec![ev(T0, if a { "k1" } else { "k2" })], meta })
    }

    #[test]
    fn sessions_merged_by_app_and_id() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list, parse_shared_session)]);
        let st = e.state();
        let ss = st["sessions"].as_array().unwrap();
        assert_eq!(ss.len(), 2, "{ss:?}");
        let s = ss.iter().find(|s| s["id"] == "ses_1").unwrap();
        assert_eq!((s["calls"].as_u64(), s["lastTs"].as_i64(), s["model"].as_str(), s["context"].as_u64()), (Some(3), Some(T0 + 5), Some("new-model"), Some(20)));
        assert_eq!((s["title"].as_str(), s["project"].as_str(), s["app"].as_str()), (Some("Fix bug"), Some("proj"), Some("claude")));
        assert_eq!(ss[0]["id"], "ses_1", "newest first");
    }

    fn parse_no_id(_: &Path) -> Result<Parsed, String> {
        let s = Session { tools: Default::default(), id: None, last_ts: T0, model: "m".into(), calls: 1, ..Default::default() };
        Ok(Parsed { events: vec![], meta: Meta { session: Some(s), ..Default::default() } })
    }
    fn list_same_prefix() -> Vec<FileRef> {
        // Codex file names share their first 12 characters; sessions without an id must stay one per file
        let f = |n: &str| FileRef { app: "codex", file: n.into(), sig: "1".into(), min_interval_ms: 0 };
        vec![f("rollout-2025-11-30T10-00-00-aaa.jsonl"), f("rollout-2025-11-30T11-00-00-bbb.jsonl")]
    }

    #[test]
    fn sessions_without_id_never_merged() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("codex", list_same_prefix, parse_no_id)]);
        let st = e.state();
        let ss = st["sessions"].as_array().unwrap();
        assert_eq!(ss.len(), 2);
        assert!(ss.iter().all(|s| s["id"] == "rollout-2025" && s["calls"] == 1));
    }

    fn parse_session_usage(_: &Path) -> Result<Parsed, String> {
        let ev = |k: &str, m: &str| crate::collectors::Event::new(T0, m, 10, 20, 100, 1, 0, 0, k);
        let mut s = Session { id: None, last_ts: T0, model: "m".into(), calls: 3, ..Default::default() };
        s.tools.insert("Edit".into(), 2);
        // the same message written twice (Claude Code splits a message over lines) counts once
        Ok(Parsed { events: vec![ev("c:a", "m1"), ev("c:a", "m1"), ev("c:b", "m2")], meta: Meta { session: Some(s), ..Default::default() } })
    }
    fn list_usage_file() -> Vec<FileRef> {
        vec![FileRef { app: "claude", file: "one.jsonl".into(), sig: "1".into(), min_interval_ms: 0 }]
    }

    #[test]
    fn session_usage_and_tools_reach_the_ui() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list_usage_file, parse_session_usage)]);
        let st = e.state();
        let s = &st["sessions"][0];
        assert_eq!(s["usage"], json!({"m1": [10, 20, 100, 1, 0], "m2": [10, 20, 100, 1, 0]}));
        assert_eq!(s["tools"], json!({"Edit": 2}));
    }

    static SQL_SIG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SQL_PARSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    fn list_sql() -> Vec<FileRef> {
        let n = SQL_SIG.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        vec![FileRef { app: "claude", file: "db".into(), sig: n.to_string(), min_interval_ms: 30_000 }]
    }
    fn parse_sql(_: &Path) -> Result<Parsed, String> {
        SQL_PARSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Parsed { events: vec![ev(T0, "k1")], meta: Meta::default() })
    }

    #[test]
    fn csv_neutralizes_spreadsheet_formulas() {
        let dir = tempfile::tempdir().unwrap();
        let e = new_engine(dir.path());
        fn list_f() -> Vec<FileRef> {
            vec![FileRef { app: "claude", file: "f".into(), sig: "1".into(), min_interval_ms: 0 }]
        }
        fn parse_f(_: &Path) -> Result<Parsed, String> {
            Ok(Parsed { events: vec![ev(T0, "k1")], meta: Meta { project: Some("=CMD|' /C calc'!A0".into()), ..Default::default() } })
        }
        e.scan_with(&[("claude", list_f, parse_f)]);
        let csv = e.export_csv(0, T0 + 10 * HOUR);
        assert!(csv.contains("'=CMD|' /C calc'!A0"));
    }

    #[test]
    fn sqlite_throttled_to_30s() {
        use std::sync::atomic::Ordering::SeqCst;
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        e.scan_with(&[("claude", list_sql, parse_sql)]);
        e.scan_with(&[("claude", list_sql, parse_sql)]);
        e.scan_with(&[("claude", list_sql, parse_sql)]);
        assert_eq!(SQL_PARSES.load(SeqCst), 1, "sig changed twice within 30 s: parsed once");
        // the old sig is kept, so once 30 s have passed the next scan parses again
        assert_eq!(e.cache.lock().unwrap()["db"].sig, "0");
        e.cache.lock().unwrap().get_mut("db").unwrap().parsed_at -= 31_000;
        e.scan_with(&[("claude", list_sql, parse_sql)]);
        assert_eq!(SQL_PARSES.load(SeqCst), 2);
    }

    #[test]
    fn settings_custom_hud_and_context_threshold_sanitize() {
        let base = Settings::default();
        assert_eq!(base.context_alert_at, 82);
        assert_eq!(base.notch_items, vec!["tool", "short", "long", "cost", "context"]);
        assert!(!base.notch_left);
        assert_eq!(base.notch_period, "today");
        assert!(base.notch_hidden_tools.is_empty());
        assert_eq!(base.touch_bar_items, vec!["tool", "short", "cost", "context"]);
        assert!(!base.touch_bar_left);
        assert_eq!(base.touch_bar_period, "today");
        assert!(base.touch_bar_hidden_tools.is_empty());
        assert_eq!(base.mini_items, vec!["sub", "limits", "context"]);
        assert!(base.mini_hidden_tools.is_empty());

        let low = merge_settings(&base, &json!({ "contextAlertAt": 10 }));
        assert_eq!(low.context_alert_at, 30);
        let high = merge_settings(&base, &json!({ "contextAlertAt": 120 }));
        assert_eq!(high.context_alert_at, 99);
        let ok = merge_settings(&base, &json!({ "contextAlertAt": 75 }));
        assert_eq!(ok.context_alert_at, 75);

        let notch_empty = merge_settings(&base, &json!({ "notchItems": [] }));
        assert_eq!(notch_empty.notch_items, vec!["cost"]);
        let notch_tool_only = merge_settings(&base, &json!({ "notchItems": ["tool"] }));
        assert_eq!(notch_tool_only.notch_items, vec!["cost"]);
        let notch_canon = merge_settings(&base, &json!({ "notchItems": ["tokens", " bogus ", "short", "tool", "tokens"], "notchPeriod": "year", "notchHiddenTools": ["codex", "bad_id", "codex"] }));
        assert_eq!(notch_canon.notch_items, vec!["tool", "short", "tokens"]);
        assert_eq!(notch_canon.notch_period, "today");
        assert_eq!(notch_canon.notch_hidden_tools, vec!["codex"]);

        let tb = merge_settings(&base, &json!({ "touchBarItems": ["tokens", "tool"], "touchBarLeft": true, "touchBarPeriod": "week", "touchBarHiddenTools": ["claude", "nope"] }));
        assert_eq!(tb.touch_bar_items, vec!["tool", "tokens"]);
        assert!(tb.touch_bar_left);
        assert_eq!(tb.touch_bar_period, "week");
        assert_eq!(tb.touch_bar_hidden_tools, vec!["claude"]);

        let mini_empty = merge_settings(&base, &json!({ "miniItems": [] }));
        assert!(mini_empty.mini_items.is_empty());
        let mini_canon = merge_settings(&base, &json!({ "miniItems": ["hideZero", "bad", "sub"] }));
        assert_eq!(mini_canon.mini_items, vec!["sub", "hideZero"]);

        let hidden = merge_settings(&base, &json!({ "miniHiddenTools": ["codex", "unknown_tool", "codex", "claude"] }));
        assert_eq!(hidden.mini_hidden_tools, vec!["codex", "claude"]);
    }

    #[test]
    fn totals_for_excludes_hidden_tools() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        let now = now_ms();
        {
            let mut snap = e.snapshot.write().unwrap();
            snap.rows = vec![
                Row(now - 1_000, "claude".into(), "claude-sonnet-4".into(), 100_000, 10_000, 0, 0, 0, 0, 1, "p".into()),
                Row(now - 1_000, "codex".into(), "gpt-5".into(), 50_000, 5_000, 0, 0, 0, 0, 1, "p".into()),
            ];
        }
        let (all_tok, _) = e.totals(now - 60_000, now + 60_000);
        let (only_claude, _) = e.totals_for(now - 60_000, now + 60_000, &["codex".into()]);
        assert_eq!(all_tok, 165_000);
        assert_eq!(only_claude, 110_000);
    }

    #[test]
    fn high_context_sessions_respects_custom_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        let now = now_ms();
        {
            let mut snap = e.snapshot.write().unwrap();
            snap.sessions = vec![json!({
                "app": "claude",
                "id": "s1",
                "title": "Test",
                "lastTs": now - 60_000,
                "context": 152_000u64,
                "contextWindow": 200_000u64
            })];
        }
        assert!(e.high_context_sessions(now).is_empty(), "76% ignored at default 82%");
        e.set_settings(&json!({ "contextAlertAt": 75 }));
        let hits = e.high_context_sessions(now);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].5, 76);
    }

    /// The price of the registry on this computer's real logs: a steady-state scan (nothing changed) with every
    /// tool vs only the first three (what 0.2.x scanned), plus the `tools` list sent with every state.
    /// `cargo test --release scan_cost_without_new_tools -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn scan_cost_without_new_tools() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new(dir.path().into(), include_str!("../pricing-defaults.json"), Some(vec![]));
        let all = collectors::sources();
        let old: Vec<_> = all.iter().filter(|s| ["antigravity", "claude", "codex"].contains(&s.0)).cloned().collect();
        let t0 = std::time::Instant::now();
        e.scan();
        println!("first full scan (parses everything): {} ms", t0.elapsed().as_millis());
        // Average of 10 scans, best of 7 rounds, the two variants taken in turn (the OS file cache and other
        // programs make single runs noisy).
        let time = |f: &dyn Fn()| {
            let n = 10;
            let t = std::time::Instant::now();
            for _ in 0..n {
                f();
            }
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        };
        let (mut only_old, mut every) = (f64::MAX, f64::MAX);
        for _ in 0..7 {
            only_old = only_old.min(time(&|| { e.scan_with(&old); }));
            every = every.min(time(&|| { e.scan_with(&all); }));
        }
        let json = time(&|| { std::hint::black_box(crate::tools::json()); });
        println!("steady scan, first three only: {only_old:.2} ms");
        println!("steady scan, all {} tools:      {every:.2} ms (+{:.2} ms)", all.len(), every - only_old);
        println!("tools::json() per state push:    {json:.3} ms (detected cached for a minute)");
        let mut new_lists = 0.0;
        for t in crate::tools::all() {
            let l = (0..7).map(|_| time(&|| { std::hint::black_box((t.files)()); })).fold(f64::MAX, f64::min);
            if !["antigravity", "claude", "codex"].contains(&t.id) {
                new_lists += l;
            }
            println!("  {:<12} detected={:<5} list {l:.3} ms", t.id, crate::tools::detected(t));
        }
        println!("listing the {} new tools: {new_lists:.2} ms", all.len() - 3);
        assert!(every - only_old <= 5.0, "new tools add {:.2} ms to a scan", every - only_old);
    }
}
