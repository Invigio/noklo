//! Noklo (formerly Tallyo / Token Tracker): native shell (Tauri 2). The engine runs in Rust; the UI (renderer/) talks to it through commands.

mod advisor;
mod collectors;
mod demo;
mod engine;
mod fx;
mod i18n;
mod limits;
mod optimize;
mod prices;
mod protobuf;
mod status;
mod statusline;
mod sync;
mod tools;
mod touchbar;
mod trayicon;
mod updates;

use engine::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_notification::NotificationExt as _;
use tauri_plugin_opener::OpenerExt as _;

/// No GPU process: a dashboard doesn't need it and it costs ~250 MB on Windows.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI --disable-gpu --disable-gpu-compositing";
const DEFAULT_RULES: &str = include_str!("../pricing-defaults.json");
const TRAY_MARK_PNG: &[u8] = include_bytes!("../icons/tray-mark.png");
const DATA_FILES: &[&str] = &[
    "settings.json",
    "window.json",
    "archive.json",
    "limits.json",
    "prices.json",
    "price-history.json",
    "fx.json",
    "status.json",
    "machine-id",
];

struct Shell {
    engine: Arc<Engine>,
    prefs: Mutex<Value>,
    prefs_file: PathBuf,
    custom_data_dir: bool,
    /// Last answer about a newer version (see updates.rs).
    update: Mutex<Value>,
    /// Sync folder approved by the user via the native picker (or loaded from settings on startup).
    approved_sync_dir: Mutex<Option<String>>,
    /// Profile folders approved via the native picker (or loaded from settings on startup).
    approved_profile_dirs: Mutex<std::collections::HashSet<String>>,
}

impl Shell {
    fn save_prefs(&self) {
        let _ = crate::collectors::common::write_private_atomic(&self.prefs_file, self.prefs.lock().unwrap().to_string().as_bytes());
    }
    fn lang(&self, app: &AppHandle) -> String {
        let s = self.engine.settings().language;
        if i18n::LANGS.contains(&s.as_str()) {
            return s;
        }
        let _ = app;
        system_lang().to_string()
    }
}

/// System UI language (one we have, else "en"), read once from the OS API (no child process, so no console window).
fn system_lang() -> &'static str {
    static LANG: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    LANG.get_or_init(|| {
        let loc = sys_locale::get_locale().unwrap_or_default().to_lowercase().replace('_', "-");
        if ["zh-tw", "zh-hk", "zh-mo", "zh-hant"].iter().any(|p| loc.starts_with(p)) {
            return "zh-TW";
        }
        let base = loc.split('-').next().unwrap_or("");
        i18n::LANGS.iter().find(|l| **l == base).copied().unwrap_or("en")
    })
}

fn default_data_dir_in(os_data: Option<PathBuf>) -> PathBuf {
    os_data.unwrap_or_else(|| PathBuf::from(".")).join("Noklo")
}

fn default_data_dir() -> PathBuf {
    default_data_dir_in(dirs::data_dir())
}

fn location_file_in(default_dir: &Path) -> PathBuf {
    default_dir.join("location.json")
}

fn data_dir_env() -> Option<String> {
    std::env::var("NOKLO_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("TT_DATA_DIR").ok().filter(|s| !s.trim().is_empty()))
}

fn resolve_data_dir_in(default_dir: &Path, env_dir: Option<&str>, demo: bool) -> (PathBuf, bool) {
    if let Some(d) = env_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return (PathBuf::from(d), false);
    }
    if demo {
        // its own folder: the demo never touches the real settings, cache or history
        return (default_dir.join("demo-data"), false);
    }
    if let Ok(raw) = std::fs::read_to_string(location_file_in(default_dir)) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            if let Some(custom) = v.get("dataDir").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                let p = PathBuf::from(custom);
                if p.is_absolute() && p != default_dir {
                    return (p, true);
                }
            }
        }
    }
    (default_dir.to_path_buf(), false)
}

/// Data folder: `NOKLO_DATA_DIR`/`TT_DATA_DIR`, else demo-data (`TT_DEMO=1`), else custom folder from
/// `%APPDATA%/Noklo/location.json`, else OS app-data `Noklo`.
fn data_dir() -> (PathBuf, bool) {
    resolve_data_dir_in(&default_data_dir(), data_dir_env().as_deref(), demo::on())
}

fn write_location_file(default_dir: &Path, data_dir: Option<&Path>, cleanup_from: Option<&Path>) -> Result<(), String> {
    let loc = location_file_in(default_dir);
    let custom_str = data_dir.filter(|p| *p != default_dir).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let cleanup_str = cleanup_from.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    if custom_str.is_empty() && cleanup_str.is_empty() {
        let _ = std::fs::remove_file(&loc);
        return Ok(());
    }
    collectors::common::ensure_private_dir(default_dir).map_err(|e| e.to_string())?;
    let mut obj = serde_json::Map::new();
    obj.insert("dataDir".into(), json!(custom_str));
    if !cleanup_str.is_empty() {
        obj.insert("cleanupFrom".into(), json!(cleanup_str));
    }
    collectors::common::write_private_atomic(&loc, Value::Object(obj).to_string().as_bytes()).map_err(|e| e.to_string())
}

fn dir_has_json(dir: &Path) -> bool {
    std::fs::read_dir(dir).ok().is_some_and(|rd| {
        rd.flatten().any(|e| {
            let p = e.path();
            p.is_file() && p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
    })
}

/// Completes a deferred folder-move cleanup recorded by `pick_data_dir` / `reset_data_dir`, never deleting `location.json`.
fn process_pending_move_cleanup(default_dir: &Path, target: &Path) {
    let loc = location_file_in(default_dir);
    let Ok(raw) = std::fs::read_to_string(&loc) else { return };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else { return };
    let Some(old_str) = v.get("cleanupFrom").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else { return };
    let old = PathBuf::from(old_str);
    if old != target && (target.join("settings.json").is_file() || dir_has_json(target)) {
        for name in DATA_FILES {
            let p = old.join(name);
            if p.is_file() {
                let _ = std::fs::remove_file(&p);
            }
        }
        if old != default_dir && old.is_dir() {
            let _ = std::fs::remove_dir(&old); // only succeeds when empty
        }
    }
    let keep_dir = v
        .get("dataDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p != default_dir);
    let _ = write_location_file(default_dir, keep_dir.as_deref(), None);
}

fn is_tmp_file(name: &str) -> bool {
    name.ends_with(".tallyo-tmp") || name.ends_with(".noklo-tmp")
}

fn copy_and_verify_file(src: &Path, dst: &Path) -> Result<(), String> {
    let src_len = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
    std::fs::copy(src, dst).map_err(|e| e.to_string())?;
    let dst_len = std::fs::metadata(dst).map_err(|e| e.to_string())?.len();
    if dst_len != src_len {
        let _ = std::fs::remove_file(dst);
        return Err(format!("Copy size mismatch for {} ({dst_len} != {src_len})", src.display()));
    }
    Ok(())
}

fn newest_file_mtime(dir: &Path) -> Option<std::time::SystemTime> {
    if let Ok(m) = std::fs::metadata(dir.join("settings.json")).and_then(|m| m.modified()) {
        return Some(m);
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            p.is_file().then(|| std::fs::metadata(&p).ok()?.modified().ok()).flatten()
        })
        .max()
}

fn dir_has_regular_file(dir: &Path) -> bool {
    std::fs::read_dir(dir).ok().is_some_and(|rd| rd.flatten().any(|e| e.path().is_file()))
}

/// Copies data files cleanly from `from` to `to` with exact byte-size verification (skips `location.json` and temp files).
fn move_data_files(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    if to.starts_with(from) {
        return Err("Target folder cannot be inside the current data folder.".into());
    }
    collectors::common::ensure_private_dir(to).map_err(|e| e.to_string())?;
    let Ok(rd) = std::fs::read_dir(from) else { return Ok(()) };
    for entry in rd.flatten() {
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else { continue };
        if name == "location.json" || is_tmp_file(name) {
            continue;
        }
        copy_and_verify_file(&src, &to.join(name))?;
    }
    Ok(())
}

/// Migrates the newest legacy Tallyo/TokenTracker data folder into `target` (only if `target/settings.json` is absent),
/// verifies every copied file byte-for-byte in size, migrates `claude-statusline*.json` cache files, and only then
/// removes the legacy folders and portable marker.
fn migrate_and_cleanup_legacy_in(
    target: &Path,
    legacy_data_dirs: &[PathBuf],
    legacy_parent_dirs: &[PathBuf],
    portable_marker: Option<&Path>,
    old_cache: Option<&Path>,
    new_cache: Option<&Path>,
) -> Result<(), String> {
    let candidates: Vec<&PathBuf> = legacy_data_dirs.iter().filter(|d| d.as_path() != target && d.is_dir() && dir_has_regular_file(d)).collect();
    if !target.join("settings.json").is_file() && !candidates.is_empty() {
        if let Some(best) = candidates.iter().max_by_key(|d| newest_file_mtime(d)) {
            collectors::common::ensure_private_dir(target).map_err(|e| e.to_string())?;
            let rd = std::fs::read_dir(best).map_err(|e| e.to_string())?;
            for entry in rd.flatten() {
                let src = entry.path();
                if !src.is_file() {
                    continue;
                }
                let Some(name) = src.file_name().and_then(|n| n.to_str()) else { continue };
                if name == "location.json" || is_tmp_file(name) {
                    continue;
                }
                copy_and_verify_file(&src, &target.join(name))?;
            }
        }
    }
    if let (Some(oc), Some(nc)) = (old_cache, new_cache) {
        if oc != nc && oc.is_dir() {
            let mut cache_ok = true;
            for name in ["claude-statusline.json", "claude-statusline-prev.json"] {
                let src = oc.join(name);
                let dst = nc.join(name);
                if src.is_file()
                    && !dst.is_file()
                    && (collectors::common::ensure_private_dir(nc).is_err() || copy_and_verify_file(&src, &dst).is_err())
                {
                    cache_ok = false;
                    break;
                }
            }
            if cache_ok {
                let _ = std::fs::remove_dir_all(oc);
            }
        }
    }
    for d in legacy_data_dirs {
        if d.as_path() != target && d.is_dir() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
    if let Some(marker) = portable_marker {
        if marker.is_file() {
            let _ = std::fs::remove_file(marker);
        }
    }
    for p in legacy_parent_dirs {
        if !target.starts_with(p) && p.is_dir() {
            let _ = std::fs::remove_dir_all(p);
        }
    }
    Ok(())
}

fn migrate_and_cleanup_legacy(target: &Path) {
    if data_dir_env().is_some() || demo::on() {
        return;
    }
    let mut legacy_data = Vec::new();
    let mut marker = None;
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        legacy_data.push(exe_dir.join("Tallyo-data"));
        legacy_data.push(exe_dir.join("TokenTracker-data"));
        let pm = exe_dir.join("portable");
        if pm.is_file() {
            marker = Some(pm);
        }
    }
    let mut legacy_parents = Vec::new();
    if let Some(os_data) = dirs::data_dir() {
        let tt_parent = os_data.join("io.github.tokentracker");
        legacy_data.push(tt_parent.join("data"));
        legacy_parents.push(tt_parent);
    }
    let old_cache = dirs::cache_dir().map(|c| c.join("tallyo"));
    let new_cache = Some(collectors::common::app_cache_dir());
    let _ = migrate_and_cleanup_legacy_in(target, &legacy_data, &legacy_parents, marker.as_deref(), old_cache.as_deref(), new_cache.as_deref());
}

fn tray_mark() -> Option<&'static tauri::image::Image<'static>> {
    static MARK: std::sync::OnceLock<Option<tauri::image::Image<'static>>> = std::sync::OnceLock::new();
    MARK.get_or_init(|| tauri::image::Image::from_bytes(TRAY_MARK_PNG).ok().map(|i| i.to_owned())).as_ref()
}

fn money(engine: &Engine, usd: f64) -> String {
    let s = engine.settings();
    let (v, c) = match engine.usd_rate() {
        Some(r) => (usd * r, s.currency),
        None => (usd, "USD".into()),
    };
    let n = format!("{v:.2}");
    match c.as_str() {
        "USD" => format!("${n}"),
        "EUR" => format!("{} €", n.replace('.', ",")),
        "GBP" => format!("£{n}"),
        "PLN" => format!("{} zł", n.replace('.', ",")),
        other => format!("{n} {other}"),
    }
}

fn local_day_ms(d: chrono::NaiveDate) -> i64 {
    use chrono::{Local, TimeZone};
    let naive = d.and_hms_opt(0, 0, 0).unwrap();
    Local.from_local_datetime(&naive).earliest().or_else(|| Local.from_local_datetime(&naive).latest()).unwrap_or_else(|| Local.from_utc_datetime(&naive)).timestamp_millis()
}
fn day_bounds_offset(days: i64) -> (i64, i64) {
    let d = chrono::Local::now().date_naive() + chrono::Duration::days(days);
    (local_day_ms(d), local_day_ms(d + chrono::Duration::days(1)))
}
fn month_bounds_ms() -> (i64, i64) {
    use chrono::{Datelike, Local, NaiveDate};
    let d = Local::now().date_naive();
    let start = NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap();
    let next = if d.month() == 12 { NaiveDate::from_ymd_opt(d.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1) }.unwrap();
    (local_day_ms(start), local_day_ms(next))
}

fn period_bounds(period: &str) -> (i64, i64) {
    match period {
        "week" => {
            use chrono::Datelike;
            let mon = -(chrono::Local::now().weekday().num_days_from_monday() as i64);
            (day_bounds_offset(mon).0, day_bounds_offset(mon + 7).0)
        }
        "month" => month_bounds_ms(),
        _ => day_bounds_offset(0),
    }
}

fn tool_short_tag(id: &str) -> &'static str {
    match id {
        "antigravity" => "AG",
        "claude" => "CC",
        "codex" => "CX",
        "gemini" => "GM",
        "qwen" => "QW",
        "opencode" => "OC",
        "pi" => "PI",
        "kimi" => "KM",
        "droid" => "FD",
        "copilot" => "CP",
        "grok" => "GK",
        "amp" => "AM",
        "cline" => "CL",
        "roo" => "RO",
        "kilo" => "KL",
        "goose" => "GS",
        "zed" => "ZD",
        "mux" => "MX",
        "kiro" => "KR",
        "cursor" => "CR",
        "cowork" => "CD",
        "windsurf" => "WS",
        _ => "AI",
    }
}

fn build_touchbar_content(
    s: &engine::Settings,
    lim_map: &std::collections::HashMap<String, limits::ToolLimits>,
    cost_str: &str,
    tok_str: &str,
    period_label: &str,
    ctx_warn: bool,
    now: i64,
) -> (String, Vec<String>) {
    let allowed: Vec<&'static tools::Tool> = tools::all()
        .iter()
        .filter(|t| engine::tool_visible(s, t.id) && !s.touch_bar_hidden_tools.iter().any(|h| h == t.id))
        .collect();
    let show_tool = s.touch_bar_items.iter().any(|x| x == "tool");
    let has = |k: &str| s.touch_bar_items.iter().any(|x| x == k);
    let fmt_pct = |p: f64| -> String {
        let v = if s.touch_bar_left { (100.0 - p).clamp(0.0, 100.0) } else { p };
        format!("{}%", v.round() as i64)
    };

    let mut short: Option<(f64, &str)> = None;
    let mut long: Option<(f64, &str, &str)> = None;
    let mut tb_items: Vec<String> = Vec::new();
    for t in &allowed {
        if s.limits_off.iter().any(|x| x == t.id) {
            continue;
        }
        let Some(l2) = lim_map.get(t.id) else { continue };
        let mut tool_worst: Option<f64> = None;
        for w in l2.windows.iter().flatten().filter(|w| !w.paused && w.resets_at.is_none_or(|r| r > now)) {
            tool_worst = Some(tool_worst.map_or(w.used_pct, |m| m.max(w.used_pct)));
            let is_long = w.kind == "weekly" || w.kind == "monthly" || w.hours.is_some_and(|h| h > 24.0);
            if is_long {
                if long.is_none_or(|(p, _, _)| w.used_pct > p) {
                    long = Some((w.used_pct, t.id, if w.kind == "monthly" { "30d" } else { "7d" }));
                }
            } else if short.is_none_or(|(p, _)| w.used_pct > p) {
                short = Some((w.used_pct, t.id));
            }
        }
        if let Some(wp) = tool_worst {
            tb_items.push(format!("{} {}", t.name, fmt_pct(wp)));
        }
    }

    let mut parts: Vec<String> = Vec::new();
    let mut tagged_any = false;
    for k in &s.touch_bar_items {
        match k.as_str() {
            "short" => {
                if let Some((p, tid)) = short {
                    let prefix = if show_tool { tagged_any = true; format!("{} ", tool_short_tag(tid)) } else { String::new() };
                    parts.push(format!("{prefix}{}", fmt_pct(p)));
                }
            }
            "long" => {
                if let Some((p, tid, lbl)) = long {
                    let prefix = if show_tool { tagged_any = true; format!("{} ", tool_short_tag(tid)) } else { String::new() };
                    parts.push(format!("{prefix}{lbl} {}", fmt_pct(p)));
                }
            }
            "cost" => {
                let prefix = if show_tool && !tagged_any && allowed.len() == 1 {
                    tagged_any = true;
                    format!("{} ", tool_short_tag(allowed[0].id))
                } else {
                    String::new()
                };
                parts.push(format!("{prefix}{cost_str}"));
            }
            "tokens" => {
                let prefix = if show_tool && !tagged_any && allowed.len() == 1 {
                    tagged_any = true;
                    format!("{} ", tool_short_tag(allowed[0].id))
                } else {
                    String::new()
                };
                parts.push(format!("{prefix}{tok_str}"));
            }
            "context" if ctx_warn => parts.push("⚠ /compact".into()),
            _ => {}
        }
    }
    let pill = if parts.is_empty() { cost_str.to_string() } else { parts.join(" · ") };

    if has("cost") || !has("tokens") {
        tb_items.push(format!("{period_label}: {cost_str}"));
    }
    if has("tokens") {
        tb_items.push(format!("{period_label}: {tok_str}"));
    }
    if has("context") && ctx_warn {
        tb_items.push("⚠ /compact".into());
    }
    tb_items.truncate(8);
    (pill, tb_items)
}

// ---------------------------------------------------------------- tray
fn build_menu(app: &AppHandle, shell: &Shell) -> tauri::Result<Menu<tauri::Wry>> {
    let l = shell.lang(app);
    let mini_open = app.get_webview_window("mini").is_some();
    let auto = app.autolaunch().is_enabled().unwrap_or(false);
    let show = MenuItem::with_id(app, "show", i18n::t(&l, "tray.show"), true, None::<&str>)?;
    let mini = CheckMenuItem::with_id(app, "mini", i18n::t(&l, "tray.mini"), true, mini_open, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(app, "autostart", i18n::t(&l, "tray.autostart"), true, auto, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", i18n::t(&l, "tray.quit"), true, None::<&str>)?;
    Menu::with_items(app, &[&show, &mini, &PredefinedMenuItem::separator(app)?, &autostart, &PredefinedMenuItem::separator(app)?, &quit])
}

fn refresh_tray_menu(app: &AppHandle) {
    let shell = app.state::<Shell>();
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app, &shell)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn update_tray(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    let l = shell.lang(app);
    let s = e.settings();
    let (from, to) = day_bounds_offset(0);
    let (tok, cost) = e.totals(from, to);
    let tok_s = if tok >= 1_000_000 { format!("{:.1}M", tok as f64 / 1e6) } else { format!("{}K", tok / 1000) };
    let mut lines = vec![format!("Noklo\n{}: {}, {} {}", i18n::t(&l, "tray.today"), money(e, cost), tok_s, i18n::t(&l, "tokens"))];
    // Tightest limit per visible tool in registry order, e.g. "Claude Code: 96% weekly limit"
    let now = prices::now_ms();
    let lim_map = e.limits.get();
    for t in tools::all() {
        if s.limits_off.iter().any(|x| x == t.id) || !engine::tool_visible(&s, t.id) {
            continue;
        }
        let Some(l2) = lim_map.get(t.id) else { continue };
        let mut ws: Vec<_> = l2.windows.clone().unwrap_or_default().into_iter().filter(|w| !w.paused && !w.resets_at.is_some_and(|r| r < now)).collect();
        ws.sort_by(|a, b| b.used_pct.total_cmp(&a.used_pct));
        if let Some(w) = ws.first() {
            lines.push(format!("{}: {}% {}", t.name, w.used_pct.round(), i18n::t(&l, &format!("kind.{}", w.kind))));
        }
    }
    let text: String = lines.join("\n").chars().take(127).collect(); // Windows caps tray tooltips at 127 chars
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(&text));
        // Compact title beside the icon (macOS menu bar; harmless no-op elsewhere).
        let visible_limits: Vec<(String, limits::ToolLimits)> = lim_map
            .iter()
            .filter(|(k, _)| engine::tool_visible(&s, k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let (short_p, long_p) = trayicon::tightest_pair(&visible_limits, &s.limits_off, now);
        #[cfg(target_os = "macos")]
        {
            let title = if s.tray_text {
                match (short_p, long_p) {
                    (Some(p), _) => format!("{}% · {}", p.round() as i64, money(e, cost)),
                    (None, Some(p)) => format!("{}% · {}", p.round() as i64, money(e, cost)),
                    (None, None) => money(e, cost),
                }
            } else {
                String::new()
            };
            let _ = tray.set_title(Some(title.as_str()));
        }
        // Dual concentric rings: inner = 5h/daily, outer = weekly/monthly. Only redrawn when rounded pair changes.
        type TrayRingKey = (bool, Option<i64>, Option<i64>);
        static LAST: Mutex<Option<TrayRingKey>> = Mutex::new(None);
        let key = (s.tray_ring, short_p.map(|p| p.round() as i64), long_p.map(|p| p.round() as i64));
        let mut last = LAST.lock().unwrap();
        if *last != Some(key) {
            *last = Some(key);
            if s.tray_ring && (short_p.is_some() || long_p.is_some()) {
                let mark = tray_mark().or_else(|| app.default_window_icon());
                if let Some(base) = mark {
                    let img = tauri::image::Image::new_owned(trayicon::dual_ring(base.rgba(), base.width(), base.height(), 32, short_p, long_p), 32, 32);
                    let _ = tray.set_icon(Some(img));
                }
            } else if let Some(base) = app.default_window_icon() {
                let _ = tray.set_icon(Some(base.clone().to_owned()));
            }
        }
        // MacBook Pro Touch Bar Control Strip update (no-op on Windows/Linux/--features mas).
        let (tb_from, tb_to) = period_bounds(&s.touch_bar_period);
        let (tb_tok, tb_cost) = e.totals_for(tb_from, tb_to, &s.touch_bar_hidden_tools);
        let tb_tok_s = if tb_tok >= 1_000_000 { format!("{:.1}M", tb_tok as f64 / 1e6) } else { format!("{}K", tb_tok / 1000) };
        let tb_period_label = match s.touch_bar_period.as_str() {
            "week" => "7d",
            "month" => "30d",
            _ => i18n::t(&l, "tray.today"),
        };
        let ctx_warn = e
            .high_context_sessions(now)
            .iter()
            .any(|(app_id, ..)| engine::tool_visible(&s, app_id) && !s.touch_bar_hidden_tools.iter().any(|h| h == app_id));
        let (pill, tb_items) = build_touchbar_content(&s, &lim_map, &money(e, tb_cost), &tb_tok_s, tb_period_label, ctx_warn, now);
        touchbar::update(app, s.touch_bar, pill, tb_items);
    }
    check_budgets(app, cost, from);
    check_spike(app, cost, from);
    check_context(app);
    // status.json for other programs and noklo-cli
    let mon = {
        use chrono::Datelike;
        -(chrono::Local::now().weekday().num_days_from_monday() as i64)
    };
    let (week, week_end) = (day_bounds_offset(mon).0, day_bounds_offset(mon + 7).0);
    let (m0, m1) = month_bounds_ms();
    e.write_status(&[("today", from, to), ("week", week, week_end), ("month", m0, m1)], now);
}

// ---------------------------------------------------------------- notifications
fn notify(app: &AppHandle, title: &str, body: &str) {
    if std::env::var("TT_NO_NOTIFY").is_ok() {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

fn check_budgets(app: &AppHandle, today_usd: f64, day_start: i64) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    let s = e.settings();
    if !s.alerts {
        return;
    }
    let l = shell.lang(app);
    let rate = e.usd_rate().unwrap_or(1.0);
    let (m0, m1) = month_bounds_ms();
    for (k, budget, period) in [("day", s.daily_budget, day_start), ("month", s.monthly_budget, m0)] {
        if budget <= 0.0 || shell.prefs.lock().unwrap()[format!("budget-{k}")].as_i64() == Some(period) {
            continue;
        }
        let usd = if k == "day" { today_usd } else { e.totals(m0, m1).1 };
        if usd * rate >= budget {
            shell.prefs.lock().unwrap()[format!("budget-{k}")] = json!(period);
            shell.save_prefs();
            notify(app, i18n::t(&l, &format!("notify.budget.{k}")), &format!("{} {} {} {}", i18n::t(&l, "notify.spent"), money(e, usd), i18n::t(&l, "notify.budget"), money(e, budget / rate)));
        }
    }
}

/// "Unusual day" notification: today costs 3x a usual day (mean of the last 14 days with usage). The usual day
/// is worked out once a day and kept in prefs; one notification a day at most.
fn check_spike(app: &AppHandle, today_usd: f64, day_start: i64) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    if !e.settings().spike_alerts || today_usd < 5.0 {
        return;
    }
    let base = shell.prefs.lock().unwrap()["spike"].clone();
    if base["told"].as_i64() == Some(day_start) {
        return;
    }
    let usual = if base["day"].as_i64() == Some(day_start) {
        base["usual"].as_f64()
    } else {
        let past: Vec<f64> = (1..=14)
            .map(|d| {
                let (a, b) = day_bounds_offset(-d);
                e.totals(a, b).1
            })
            .collect();
        let u = engine::usual_day(&past);
        shell.prefs.lock().unwrap()["spike"] = json!({ "day": day_start, "usual": u });
        shell.save_prefs();
        u
    };
    let Some(usual) = usual else { return };
    if !engine::is_spike(today_usd, usual) {
        return;
    }
    shell.prefs.lock().unwrap()["spike"]["told"] = json!(day_start);
    shell.save_prefs();
    let l = shell.lang(app);
    let x = format!("{:.0}", (today_usd / usual).floor());
    notify(app, &i18n::t(&l, "notify.spike").replace("{x}", &x), &i18n::t(&l, "notify.spikeBody").replace("{today}", &money(e, today_usd)).replace("{usual}", &money(e, usual)));
}

/// Buckets `resets_at` to the nearest 5 minutes so 1–5s jitter from provider APIs never re-fires alerts.
pub(crate) fn alert_period_bucket(resets_at: Option<i64>) -> String {
    resets_at.map(|r| ((r.saturating_add(150_000)) / 300_000).to_string()).unwrap_or_default()
}

fn check_context(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    if !e.settings().context_alerts {
        return;
    }
    let hot = e.high_context_sessions(prices::now_ms());
    if hot.is_empty() {
        return;
    }
    let l = shell.lang(app);
    let mut prefs = shell.prefs.lock().unwrap();
    if !prefs["contextSeen"].is_object() {
        prefs["contextSeen"] = json!({});
    }
    let now = prices::now_ms();
    let mut to_notify = Vec::new();
    for (tool, id, title, _ctx, _win, pct) in hot {
        let key = format!("{tool}|{id}");
        let last_seen = prefs["contextSeen"][&key].as_i64().unwrap_or(0);
        if now - last_seen < 30 * 60_000 {
            continue;
        }
        prefs["contextSeen"][&key] = json!(now);
        to_notify.push((tool, title, pct));
    }
    if let Some(m) = prefs["contextSeen"].as_object_mut() {
        if m.len() > 100 {
            let mut entries: Vec<(String, i64)> = m.iter().map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect();
            entries.sort_by_key(|(_, ts)| *ts);
            let drop_n = entries.len() - 100;
            for (k, _) in entries.into_iter().take(drop_n) {
                m.remove(&k);
            }
        }
    }
    drop(prefs);
    if !to_notify.is_empty() {
        shell.save_prefs();
        for (tool, title, pct) in to_notify {
            let t_name = tools::name(&tool);
            let name = if title.is_empty() { t_name.to_string() } else { title };
            notify(
                app,
                &i18n::t(&l, "notify.context").replace("{tool}", t_name).replace("{pct}", &pct.to_string()),
                &i18n::t(&l, "notify.contextBody").replace("{name}", &name),
            );
        }
    }
}

fn on_limits(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    let l = shell.lang(app);
    let (alerts, levels) = {
        let s = e.settings();
        (s.alerts, s.alert_at)
    };
    let mut prefs = shell.prefs.lock().unwrap();
    if !prefs["alertSeen"].is_object() {
        prefs["alertSeen"] = json!({});
    }
    for (tool, lim) in e.limits.get() {
        if lim.status != "ok" {
            continue;
        }
        for w in lim.windows.unwrap_or_default().iter().filter(|w| !w.paused) {
            let name = window_name(&l, w);
            let key = format!("{tool}|{}|{}", w.kind, w.scope.clone().unwrap_or_default());
            let prev = prefs["alertSeen"][&key].clone();
            let level = engine::alert_level(w.used_pct, &levels) as i64;
            let period = alert_period_bucket(w.resets_at);
            let tool_name = tools::name(&tool);
            if alerts {
                let prev_level = prev["level"].as_i64().unwrap_or(0);
                if level > 0 && (prev["period"].as_str() != Some(&period) || prev_level < level) {
                    let when = w.resets_at.and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%a %H:%M").to_string()).unwrap_or_default();
                    notify(app, &format!("{tool_name}: {name} {} {}%", i18n::t(&l, "notify.used"), w.used_pct.round()), &format!("{} {when}.", i18n::t(&l, "notify.renews")));
                }
            }
            prefs["alertSeen"][&key] = json!({ "level": level, "period": period });
        }
    }
    drop(prefs);
    shell.save_prefs();
    check_renewals(app);
    check_unused(app);
}

fn window_name(l: &str, w: &limits::Window) -> String {
    let kind = i18n::t(l, &format!("kind.{}", w.kind));
    match &w.scope {
        Some(s) => format!("{s}: {kind}"),
        None => kind.to_string(),
    }
}

/// "Limit renewed" notifications (opt-in). Runs after every limits read and every 20 s, so the
/// notification comes within seconds of the renewal time even before the next read confirms it.
fn check_renewals(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    if !e.settings().renew_alerts {
        return;
    }
    let l = shell.lang(app);
    let mut prefs = shell.prefs.lock().unwrap();
    let mut mem: limits::RenewMemory = serde_json::from_value(prefs["renewSeen"].clone()).unwrap_or_default();
    let before = mem.clone();
    let found = limits::renewals(&e.limits.get(), &mut mem, prices::now_ms());
    if mem == before {
        return;
    }
    prefs["renewSeen"] = serde_json::to_value(&mem).unwrap_or(Value::Null);
    drop(prefs);
    shell.save_prefs();
    for (tool, w) in found {
        let tool_name = tools::name(&tool);
        notify(app, &format!("{tool_name}: {} {}", window_name(&l, &w), i18n::t(&l, "notify.renewed")), i18n::t(&l, "notify.renewedBody"));
    }
}

/// Provider outages (opt-in): the status pages of the tools in use, every 5 minutes, in a thread of its own.
fn check_status(app: &AppHandle) {
    if demo::on() {
        return;
    }
    let shell = app.state::<Shell>();
    if !shell.engine.settings().status_alerts {
        return;
    }
    let l = shell.lang(app);
    for (id, name, tools_of, url, human) in status::PAGES {
        if !tools::all().iter().any(|t| tools_of.contains(&t.id) && tools::detected(t)) {
            continue;
        }
        let Some((ind, desc)) = status::fetch(url) else { continue };
        let desc: String = desc.chars().filter(|c| !c.is_control()).take(160).collect();
        let prev = shell.prefs.lock().unwrap()["statusSeen"][id].as_str().map(str::to_string);
        if prev.as_deref() == Some(ind.as_str()) {
            continue;
        }
        {
            let mut p = shell.prefs.lock().unwrap();
            if !p["statusSeen"].is_object() {
                p["statusSeen"] = json!({});
            }
            p["statusSeen"][id] = json!(ind);
        }
        shell.save_prefs();
        match status::change(prev.as_deref(), &ind) {
            Some(status::Change::Down) => notify(app, &i18n::t(&l, "notify.outage").replace("{name}", name).replace("{desc}", &desc), &i18n::t(&l, "notify.outageBody").replace("{url}", human)),
            Some(status::Change::Up) => notify(app, &i18n::t(&l, "notify.outageOver").replace("{name}", name), i18n::t(&l, "notify.outageOverBody")),
            None => {}
        }
    }
}
/// Weekly summary: once a week, from Monday 9:00 on, last week's cost and tokens against the week before.
fn check_weekly(app: &AppHandle) {
    use chrono::{Datelike, Timelike};
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    if !e.settings().weekly_summary {
        return;
    }
    let now = chrono::Local::now();
    let mon = -(now.weekday().num_days_from_monday() as i64);
    let ws = day_bounds_offset(mon).0;
    if (now.weekday() == chrono::Weekday::Mon && now.hour() < 9) || shell.prefs.lock().unwrap()["weeklyTold"].as_i64() == Some(ws) {
        return;
    }
    shell.prefs.lock().unwrap()["weeklyTold"] = json!(ws);
    shell.save_prefs();
    let (tok, cost) = e.totals(day_bounds_offset(mon - 7).0, ws);
    if cost < 0.01 {
        return;
    }
    let before = e.totals(day_bounds_offset(mon - 14).0, day_bounds_offset(mon - 7).0).1;
    let l = shell.lang(app);
    let tok_s = if tok >= 1_000_000 { format!("{:.1}M", tok as f64 / 1e6) } else { format!("{}K", tok / 1000) };
    let mut body = format!("{tok_s} {}", i18n::t(&l, "tokens"));
    if let Some(c) = engine::change_pct(cost, before) {
        body = format!("{body} · {c} {}", i18n::t(&l, "notify.weekVs"));
    }
    notify(app, &i18n::t(&l, "notify.week").replace("{money}", &money(e, cost)), &body);
}
/// "Use it before it renews" notifications (opt-in): a weekly or monthly limit renews within 6 h and
/// more than half is unused. Runs with the renewal check.
fn check_unused(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let e = &shell.engine;
    if !e.settings().use_it_alerts {
        return;
    }
    let l = shell.lang(app);
    let mut prefs = shell.prefs.lock().unwrap();
    let mut seen: std::collections::HashMap<String, i64> = serde_json::from_value(prefs["useItSeen"].clone()).unwrap_or_default();
    let before = seen.clone();
    let found = limits::unused_soon(&e.limits.get(), &mut seen, prices::now_ms());
    if seen == before {
        return;
    }
    prefs["useItSeen"] = serde_json::to_value(&seen).unwrap_or(Value::Null);
    drop(prefs);
    shell.save_prefs();
    for (tool, w) in found {
        let when = w.resets_at.and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%a %H:%M").to_string()).unwrap_or_default();
        let title = i18n::t(&l, "notify.left").replace("{name}", &window_name(&l, &w)).replace("{pct}", &format!("{}", (100.0 - w.used_pct).round()));
        notify(app, &format!("{}: {title}", tools::name(&tool)), &format!("{} {when}. {}", i18n::t(&l, "notify.renews"), i18n::t(&l, "notify.useIt")));
    }
}

// ---------------------------------------------------------------- windows
/// The main window is created on demand and destroyed when closed to the tray, so the
/// background footprint is only the Rust engine (WebView2/WebKit shut down with it).
fn show_main(app: &AppHandle) {
    if app.get_webview_window("main").is_none() {
        if let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == "main").cloned() {
            if let Ok(w) = tauri::WebviewWindowBuilder::from_config(app, &cfg).and_then(|b| b.build()) {
                let _ = w.set_theme(theme_of(app));
            }
        }
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Registers the mini-window shortcut from the settings (none when empty). Err when the system refuses it
/// (taken by another program, or not a valid combination).
fn apply_shortcut(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let sc = app.state::<Shell>().engine.settings().shortcut;
    if sc.is_empty() {
        return Ok(());
    }
    gs.register(sc.as_str()).map_err(|e| e.to_string())
}
fn set_mini(app: &AppHandle, open: bool) {
    let shell = app.state::<Shell>();
    shell.prefs.lock().unwrap()["miniOpen"] = json!(open);
    shell.save_prefs();
    if !open {
        if let Some(m) = app.get_webview_window("mini") {
            let _ = m.destroy();
        }
        show_main(app);
        refresh_tray_menu(app);
        return;
    }
    if app.get_webview_window("mini").is_none() {
        let (w, h) = (316.0, 292.0);
        let saved = shell.prefs.lock().unwrap()["miniBounds"].clone();
        let mut b = tauri::WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html".into()))
            .initialization_script("window.__TT_MINI__ = true;")
            .additional_browser_args(BROWSER_ARGS) // must match the main window (shared WebView2 environment)
            .title("Noklo")
            .inner_size(w, h)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible_on_all_workspaces(true);
        if let (Some(x), Some(y)) = (saved["x"].as_f64(), saved["y"].as_f64()) {
            b = b.position(x, y);
        } else if let Some(m) = app.get_webview_window("main").and_then(|m| m.primary_monitor().ok().flatten()) {
            let sf = m.scale_factor();
            let size = m.size().to_logical::<f64>(sf);
            let pos = m.position().to_logical::<f64>(sf);
            b = b.position(pos.x + size.width - w - 16.0, pos.y + 48.0);
        }
        if let Ok(win) = b.build() {
            let app2 = app.clone();
            win.on_window_event(move |ev| {
                if let WindowEvent::Moved(p) = ev {
                    if let Some(m) = app2.get_webview_window("mini") {
                        let sf = m.scale_factor().unwrap_or(1.0);
                        let l = p.to_logical::<f64>(sf);
                        let shell = app2.state::<Shell>();
                        shell.prefs.lock().unwrap()["miniBounds"] = json!({ "x": l.x, "y": l.y });
                    }
                }
            });
        }
    }
    if let Some(m) = app.get_webview_window("mini") {
        let _ = m.show();
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.destroy();
    }
    refresh_tray_menu(app);
}

fn set_notch(app: &AppHandle, open: bool) {
    if !open {
        if let Some(n) = app.get_webview_window("notch") {
            let _ = n.destroy();
        }
        return;
    }
    if app.get_webview_window("notch").is_some() {
        return;
    }
    let (w, h) = (272.0, 32.0);
    let mut b = tauri::WebviewWindowBuilder::new(app, "notch", WebviewUrl::App("index.html".into()))
        .initialization_script("window.__TT_NOTCH__ = true;")
        .additional_browser_args(BROWSER_ARGS)
        .title("Noklo Notch")
        .inner_size(w, h)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true);
    if let Some(m) = app.primary_monitor().ok().flatten() {
        let sf = m.scale_factor();
        let size = m.size().to_logical::<f64>(sf);
        let pos = m.position().to_logical::<f64>(sf);
        b = b.position(pos.x + (size.width - w) / 2.0, pos.y);
    }
    if let Ok(win) = b.build() {
        let _ = win.show();
    }
}

fn theme_of(app: &AppHandle) -> Option<tauri::Theme> {
    match app.state::<Shell>().engine.settings().theme.as_str() {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    }
}

fn apply_theme(app: &AppHandle) {
    let theme = theme_of(app);
    for w in app.webview_windows().values() {
        let _ = w.set_theme(theme);
    }
}

fn push(app: &AppHandle) {
    let _ = app.emit("tt:update", ());
}

// ---------------------------------------------------------------- commands (the UI's only way in)
// Commands marked async run on a worker thread. A plain (sync) command runs on the main thread and freezes
// the whole window (input, painting) until it returns, so anything that touches all rows or the disk is async.
#[tauri::command(async)]
fn get_state(shell: State<Shell>, since: Option<u64>) -> Value {
    let mut v = shell.engine.state_since(since);
    v["update"] = shell.update.lock().unwrap().clone();
    v
}
/// Asks GitHub now for a newer version.
#[tauri::command(async)]
fn check_update(app: AppHandle, shell: State<Shell>) -> Value {
    let v = updates::check(&app.package_info().version.to_string());
    *shell.update.lock().unwrap() = v.clone();
    v
}
/// Downloads, verifies (SHA-256 + optional Ed25519), installs the update (installer or portable), and restarts.
#[tauri::command(async)]
fn install_update(app: AppHandle, shell: State<Shell>) -> Result<(), String> {
    let upd = shell.update.lock().unwrap().clone();
    let app_ev = app.clone();
    updates::download_and_install(&upd, move |stage, pct| {
        let _ = app_ev.emit("tt:update-progress", json!({ "stage": stage, "pct": pct }));
    })?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
fn get_rules(shell: State<Shell>) -> Value {
    shell.engine.prices.rules()
}
#[tauri::command(async)]
fn set_rules(app: AppHandle, shell: State<Shell>, rules: Value) -> Result<Value, String> {
    shell.engine.prices.set_rules(&rules)?;
    push(&app);
    Ok(shell.engine.price_table().1)
}
/// Saves a settings patch and returns the full settings. Only what the change touches is redone, and the other
/// windows get the new settings in a small `tt:settings` event instead of reloading the whole state.
#[tauri::command(async)]
fn set_settings(app: AppHandle, shell: State<Shell>, patch: Value) -> Value {
    let before = shell.engine.settings();
    let mut sanitized = patch;
    if let Some(obj) = sanitized.as_object_mut() {
        if let Some(dir) = obj.get("syncDir").and_then(Value::as_str).map(|s| s.trim().to_string()) {
            let mut approved = shell.approved_sync_dir.lock().unwrap();
            if dir.is_empty() {
                *approved = None;
            } else if dir != before.sync_dir && approved.as_deref() != Some(dir.as_str()) {
                obj.remove("syncDir");
            }
        }
        if let Some(arr) = obj.get_mut("profiles").and_then(Value::as_array_mut) {
            let approved = shell.approved_profile_dirs.lock().unwrap();
            arr.retain(|p| {
                let Some(dir) = p.get("dir").and_then(Value::as_str).map(str::trim) else { return false };
                !dir.is_empty() && (approved.contains(dir) || before.profiles.iter().any(|bp| bp.dir == dir))
            });
        }
    }
    let s = shell.engine.set_settings(&sanitized);
    if s == before {
        return serde_json::to_value(s).unwrap_or(Value::Null);
    }
    if s.language != before.language {
        refresh_tray_menu(&app);
    }
    if s.theme != before.theme {
        apply_theme(&app);
    }
    if s.notch_bar != before.notch_bar {
        set_notch(&app, s.notch_bar);
    }
    if (&s.plans, &s.plan_currencies) != (&before.plans, &before.plan_currencies) {
        push(&app);
    }
    let v = serde_json::to_value(&s).unwrap_or(Value::Null);
    let _ = app.emit("tt:settings", v.clone());
    let tray_changed = (
        s.language.as_str(),
        s.currency.as_str(),
        s.daily_budget,
        s.monthly_budget,
        s.alerts,
        s.tray_ring,
        s.tray_text,
        s.touch_bar,
        s.context_alert_at,
    ) != (
        before.language.as_str(),
        before.currency.as_str(),
        before.daily_budget,
        before.monthly_budget,
        before.alerts,
        before.tray_ring,
        before.tray_text,
        before.touch_bar,
        before.context_alert_at,
    );
    let tb_changed = (s.touch_bar_items.as_slice(), s.touch_bar_left, s.touch_bar_period.as_str(), s.touch_bar_hidden_tools.as_slice())
        != (before.touch_bar_items.as_slice(), before.touch_bar_left, before.touch_bar_period.as_str(), before.touch_bar_hidden_tools.as_slice());
    if tray_changed || tb_changed
    {
        let a = app.clone();
        std::thread::spawn(move || update_tray(&a)); // totals over all rows: not on the caller's time
    }
    if (&s.sync_dir, &s.machine_name, &s.sync_hidden_machines, &s.profiles) != (&before.sync_dir, &before.machine_name, &before.sync_hidden_machines, &before.profiles) {
        let a = app.clone();
        std::thread::spawn(move || {
            a.state::<Shell>().engine.scan(); // reads the other computers and writes ours
            push(&a);
            update_tray(&a);
        });
    }
    if s.shortcut != before.shortcut && apply_shortcut(&app).is_err() {
        // the system refused it: keep the one that worked, and tell the UI (it sees the old value come back)
        let s = shell.engine.set_settings(&json!({ "shortcut": before.shortcut }));
        let _ = apply_shortcut(&app);
        let v = serde_json::to_value(&s).unwrap_or(Value::Null);
        let _ = app.emit("tt:settings", v.clone());
        return v;
    }
    if s.renew_alerts && !before.renew_alerts {
        // start from what is known now, so turning it on doesn't announce renewals from earlier today
        let shell = app.state::<Shell>();
        let mut mem = limits::RenewMemory::default();
        let _ = limits::renewals(&shell.engine.limits.get(), &mut mem, prices::now_ms());
        let mut prefs = shell.prefs.lock().unwrap();
        prefs["renewSeen"] = serde_json::to_value(&mem).unwrap_or(Value::Null);
        drop(prefs);
        shell.save_prefs();
    }
    v
}
#[tauri::command(async)]
fn refresh_limits(app: AppHandle, shell: State<Shell>) -> Value {
    if shell.engine.limits.poll(true, &shell.engine.settings().limits_off) {
        on_limits(&app);
        update_tray(&app);
    }
    shell.engine.limits.json()
}
#[tauri::command(async)]
fn get_price_history(shell: State<Shell>) -> Value {
    let (table, _) = shell.engine.price_table();
    let mut used = serde_json::Map::new();
    for m in table.keys() {
        used.insert(m.clone(), serde_json::to_value(shell.engine.prices.segments(m)).unwrap_or(Value::Null));
    }
    let mut v = shell.engine.prices.history_json();
    v["used"] = Value::Object(used);
    v
}
#[tauri::command(async)]
fn refresh_prices(shell: State<Shell>) -> Value {
    shell.engine.prices.refresh(true);
    shell.engine.record_prices();
    shell.engine.price_table().1
}
#[tauri::command(async)]
fn export_csv(app: AppHandle, shell: State<Shell>, from: i64, to: i64, name: String, machine: Option<String>) -> Option<String> {
    let l = shell.lang(&app);
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    let mut d = app.dialog().file().set_title(i18n::t(&l, "dialog.saveCsv")).set_file_name(&safe).add_filter("CSV", &["csv"]);
    if let Ok(dl) = app.path().download_dir() {
        d = d.set_directory(dl);
    }
    let path = d.blocking_save_file()?.into_path().ok()?;
    std::fs::write(&path, shell.engine.export_csv_for(from, to, machine.as_deref())).ok()?;
    Some(path.to_string_lossy().into())
}
/// Saves a CSV the UI wrote (the client report of one project) where the user picks. None when cancelled.
#[tauri::command(async)]
fn save_csv(app: AppHandle, shell: State<Shell>, name: String, text: String) -> Option<String> {
    let l = shell.lang(&app);
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    let mut d = app.dialog().file().set_title(i18n::t(&l, "dialog.saveCsv")).set_file_name(&safe).add_filter("CSV", &["csv"]);
    if let Ok(dl) = app.path().download_dir() {
        d = d.set_directory(dl);
    }
    let path = d.blocking_save_file()?.into_path().ok()?;
    std::fs::write(&path, text).ok()?;
    Some(path.to_string_lossy().into())
}
/// Saves the share card (PNG bytes drawn by the UI) where the user picks. Returns the path, None when cancelled.
#[tauri::command(async)]
fn save_png(app: AppHandle, shell: State<Shell>, name: String, bytes: Vec<u8>) -> Option<String> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let l = shell.lang(&app);
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    let mut d = app.dialog().file().set_title(i18n::t(&l, "dialog.savePng")).set_file_name(&safe).add_filter("PNG", &["png"]);
    if let Ok(dl) = app.path().download_dir() {
        d = d.set_directory(dl);
    }
    let path = d.blocking_save_file()?.into_path().ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().into())
}
/// Picks the shared folder for usage from other computers (Settings → Your data). None when cancelled.
#[tauri::command(async)]
fn pick_sync_dir(app: AppHandle, shell: State<Shell>) -> Option<String> {
    let l = shell.lang(&app);
    let mut d = app.dialog().file().set_title(i18n::t(&l, "dialog.syncDir"));
    if let Some(cur) = shell.engine.sync_dir() {
        d = d.set_directory(cur);
    }
    let path = d.blocking_pick_folder()?.into_path().ok()?;
    let s: String = path.to_string_lossy().into();
    *shell.approved_sync_dir.lock().unwrap() = Some(s.clone());
    Some(s)
}
/// Picks an extra account config folder for Claude Code or Codex (Settings → Layout → Tools).
#[tauri::command(async)]
fn pick_profile_dir(app: AppHandle, shell: State<Shell>) -> Option<String> {
    let l = shell.lang(&app);
    let path = app.dialog().file().set_title(i18n::t(&l, "dialog.syncDir")).blocking_pick_folder()?.into_path().ok()?;
    let s: String = path.to_string_lossy().into();
    shell.approved_profile_dirs.lock().unwrap().insert(s.clone());
    Some(s)
}
/// Drops the usage kept from deleted logs (Settings → Your data). Returns how many logs it was.
#[tauri::command(async)]
fn clear_archive(app: AppHandle, shell: State<Shell>) -> usize {
    let n = shell.engine.clear_archive();
    push(&app);
    n
}
/// Claude Code status line: whether ours is in Claude's settings, and when the last reading came.
#[tauri::command(async)]
fn statusline_status() -> Value {
    std::env::current_exe().map(|e| statusline::current_status(&e)).unwrap_or(Value::Null)
}
/// Puts our status line into Claude Code's settings (on a click in Settings only), or takes it out again.
#[tauri::command(async)]
fn statusline_set(on: bool) -> Result<Value, String> {
    if demo::on() {
        return Err("Not in demo mode: it would change Claude Code's real settings.".into());
    }
    if std::env::var_os("TT_NO_NOTIFY").is_some() && std::env::var_os("CLAUDE_CONFIG_DIR").is_none() {
        return Err("Refusing to modify real Claude Code settings during a test run.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if on {
        statusline::install(&exe)?;
    } else {
        statusline::remove()?;
    }
    Ok(statusline::current_status(&exe))
}
/// Opens a web page in the default browser (only https, e.g. the price source).
#[tauri::command]
fn open_url(app: AppHandle, url: String) {
    if url.starts_with("https://") && url.len() > 8 && !url.chars().any(char::is_control) && url[8..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}
/// Opens a terminal running the tool's own CLI to refresh its sign-in (the command comes from the registry).
#[tauri::command]
fn tool_login(id: String) -> bool {
    tools::get(&id).and_then(|t| t.login_cmd).is_some_and(limits::open_login_terminal)
}
/// Kept for the current UI; same as `tool_login("claude")`.
#[tauri::command]
fn claude_login() -> bool {
    tool_login("claude".into())
}
#[tauri::command]
fn open_data_dir(app: AppHandle, shell: State<Shell>) {
    let _ = app.opener().open_path(shell.engine.data_dir.to_string_lossy().to_string(), None::<&str>);
}
#[tauri::command(async)]
fn pick_data_dir(app: AppHandle, shell: State<Shell>) -> Result<Option<String>, String> {
    if demo::on() || std::env::var_os("TT_NO_NOTIFY").is_some() {
        return Err("Changing the data folder is disabled in demo/test mode.".into());
    }
    let l = shell.lang(&app);
    let picked = app
        .dialog()
        .file()
        .set_title(i18n::t(&l, "dialog.dataDir"))
        .set_directory(&shell.engine.data_dir)
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok());
    let Some(picked) = picked else { return Ok(None) };
    let default_dir = default_data_dir();
    if picked == shell.engine.data_dir {
        return Ok(None);
    }
    move_data_files(&shell.engine.data_dir, &picked)?;
    let custom = (picked != default_dir).then_some(picked.as_path());
    write_location_file(&default_dir, custom, Some(&shell.engine.data_dir))?;
    Ok(Some(picked.to_string_lossy().to_string()))
}
#[tauri::command(async)]
fn reset_data_dir(shell: State<Shell>) -> Result<Option<String>, String> {
    if demo::on() || std::env::var_os("TT_NO_NOTIFY").is_some() {
        return Err("Changing the data folder is disabled in demo/test mode.".into());
    }
    let default_dir = default_data_dir();
    if shell.engine.data_dir == default_dir {
        return Ok(None);
    }
    move_data_files(&shell.engine.data_dir, &default_dir)?;
    write_location_file(&default_dir, None, Some(&shell.engine.data_dir))?;
    Ok(Some(default_dir.to_string_lossy().to_string()))
}
#[tauri::command]
fn restart_app(app: AppHandle) {
    app.restart();
}
#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}
#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> bool {
    let a = app.autolaunch();
    let _ = if on { a.enable() } else { a.disable() };
    refresh_tray_menu(&app);
    a.is_enabled().unwrap_or(false)
}
// async: creating a window from a synchronous command deadlocks on Windows (WebView2 needs the main thread free)
#[tauri::command(async)]
fn mini(app: AppHandle, open: bool) {
    set_mini(&app, open);
}
#[tauri::command]
fn app_info(app: AppHandle, shell: State<Shell>) -> Value {
    json!({ "version": app.package_info().version.to_string(), "platform": std::env::consts::OS, "demo": demo::on(), "customDataDir": shell.custom_data_dir })
}
#[tauri::command]
fn resize_mini(app: AppHandle, height: f64) {
    let Some(m) = app.get_webview_window("mini") else { return };
    if !height.is_finite() {
        return;
    }
    let mon = m.current_monitor().ok().flatten().or_else(|| m.primary_monitor().ok().flatten());
    let max_h = mon
        .as_ref()
        .map(|mo| (mo.size().to_logical::<f64>(mo.scale_factor()).height - 96.0).clamp(240.0, 520.0))
        .unwrap_or(480.0);
    let h = height.ceil().clamp(148.0, max_h);
    let _ = m.set_size(tauri::LogicalSize::new(316.0, h));
    if let (Some(mo), Ok(pos)) = (mon, m.outer_position()) {
        let sf = mo.scale_factor();
        let lpos = pos.to_logical::<f64>(sf);
        let mpos = mo.position().to_logical::<f64>(sf);
        let msize = mo.size().to_logical::<f64>(sf);
        if lpos.y + h > mpos.y + msize.height - 16.0 {
            let ny = (mpos.y + msize.height - h - 16.0).max(mpos.y + 8.0);
            let _ = m.set_position(tauri::LogicalPosition::new(lpos.x, ny));
        }
    }
}
#[tauri::command]
fn resize_notch(app: AppHandle, width: f64) {
    let Some(n) = app.get_webview_window("notch") else { return };
    if !width.is_finite() {
        return;
    }
    let mon = n.current_monitor().ok().flatten().or_else(|| n.primary_monitor().ok().flatten());
    let max_w = mon
        .as_ref()
        .map(|mo| (mo.size().to_logical::<f64>(mo.scale_factor()).width - 32.0).clamp(200.0, 680.0))
        .unwrap_or(620.0);
    let w = width.ceil().clamp(96.0, max_w);
    let _ = n.set_size(tauri::LogicalSize::new(w, 32.0));
    if let Some(mo) = mon {
        let sf = mo.scale_factor();
        let mpos = mo.position().to_logical::<f64>(sf);
        let msize = mo.size().to_logical::<f64>(sf);
        let _ = n.set_position(tauri::LogicalPosition::new(mpos.x + (msize.width - w) / 2.0, mpos.y));
    }
}
#[tauri::command]
fn win_maximized(window: tauri::WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}
#[tauri::command]
fn win_action(window: tauri::WebviewWindow, action: String) {
    let _ = match action.as_str() {
        "minimize" => window.minimize(),
        "maximize" => if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() },
        "close" => window.close(),
        _ => Ok(()),
    };
}

// ---------------------------------------------------------------- background work
fn start_workers(app: AppHandle) {
    let engine = app.state::<Shell>().engine.clone();
    // Prices and exchange rates in parallel with the first scan; whichever finishes refreshes the UI.
    {
        let (e, a) = (engine.clone(), app.clone());
        std::thread::spawn(move || {
            if !demo::on() {
                e.prices.refresh(false);
            }
            e.scan();
            e.record_prices();
            push(&a);
            update_tray(&a);
        });
    }
    if !demo::on() {
        let (e, a) = (engine.clone(), app.clone());
        std::thread::spawn(move || {
            e.fx.refresh(false);
            push(&a);
        });
    }
    // A newer version on GitHub: shortly after start, then every 6 hours (only when allowed in Settings).
    if !demo::on() {
        let (e, a) = (engine.clone(), app.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            loop {
                if e.settings().update_check {
                    let v = updates::check(&a.package_info().version.to_string());
                    let shell = a.state::<Shell>();
                    let changed = *shell.update.lock().unwrap() != v;
                    *shell.update.lock().unwrap() = v;
                    if changed {
                        push(&a);
                    }
                }
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        });
    }
    // Real time: watch the tools' log folders and rescan ~1 s after they change.
    let dirty = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let watcher = Arc::new(Mutex::new(watch_logs(dirty.clone())));
    {
        let (e, a, d) = (engine.clone(), app.clone(), dirty.clone());
        let watcher_keep = watcher.clone();
        std::thread::spawn(move || {
            let _keep = watcher_keep; // the watcher lives as long as this thread
            loop {
                std::thread::sleep(Duration::from_millis(1200));
                if d.swap(false, std::sync::atomic::Ordering::SeqCst) && e.scan() {
                    push(&a);
                    update_tray(&a);
                }
            }
        });
    }
    std::thread::spawn(move || {
        let mut tick: u64 = 0;
        loop {
            let changed = engine.scan();
            if changed || tick == 0 {
                push(&app);
                update_tray(&app);
            }
            check_renewals(&app);
            check_unused(&app);
            check_weekly(&app);
            if tick % 15 == 1 {
                // provider status pages every ~5 min (opt-in)
                let a = app.clone();
                std::thread::spawn(move || check_status(&a));
            }
            if tick % 3 == 0 {
                // limits every ~60 s (each source also throttles itself)
                let (e, a) = (engine.clone(), app.clone());
                std::thread::spawn(move || {
                    if e.limits.poll(false, &e.settings().limits_off) {
                        on_limits(&a);
                        update_tray(&a);
                        push(&a);
                    }
                });
            }
            if tick % 180 == 179 && !demo::on() {
                engine.prices.refresh(false);
                engine.record_prices();
                engine.fx.refresh(false);
            }
            if tick % 15 == 14 {
                // every ~5 min: watch the folders of tools installed since startup
                if let Some(w) = watcher.lock().unwrap().as_mut() {
                    w.add_new();
                }
            }
            tick += 1;
            std::thread::sleep(Duration::from_secs(20));
        }
    });
}

/// Watches every log folder the registry lists. Missing folders (tool not installed) are skipped;
/// `add_new` picks up the ones that appeared since (a tool installed while Noklo runs).
struct LogWatcher {
    watcher: notify::RecommendedWatcher,
    watched: std::collections::HashSet<PathBuf>,
}

impl LogWatcher {
    fn add_new(&mut self) {
        use notify::{RecursiveMode, Watcher};
        for t in tools::all() {
            for (root, recursive) in (t.watch)() {
                if !self.watched.contains(&root) && root.is_dir() {
                    let mode = if recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
                    if self.watcher.watch(&root, mode).is_ok() {
                        self.watched.insert(root);
                    }
                }
            }
        }
    }
}

fn watch_logs(dirty: Arc<std::sync::atomic::AtomicBool>) -> Option<LogWatcher> {
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if ev.kind.is_modify() || ev.kind.is_create() {
                dirty.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    })
    .ok()?;
    let mut w = LogWatcher { watcher, watched: Default::default() };
    w.add_new();
    Some(w)
}

/// `--dump-state <file>`: scan, fetch prices, write the UI state as JSON and exit (used to compare engines).
fn dump_state(path: &str) {
    let dir = data_dir_env().map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("noklo-dump"));
    let e = Engine::new(dir, DEFAULT_RULES, demo::on().then(demo::limit_sources));
    if !demo::on() {
        e.prices.refresh(false);
        e.fx.refresh(false);
    }
    e.scan();
    e.record_prices();
    let _ = std::fs::write(path, e.state().to_string());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    updates::cleanup_old_binaries();
    let args: Vec<String> = std::env::args().collect();
    // Claude Code's status line (installed from Settings): read stdin, save the limits, print a line, exit.
    if args.iter().any(|a| a == "--statusline") {
        statusline::run_cli();
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--dump-state") {
        dump_state(args.get(i + 1).map(String::as_str).unwrap_or("state.json"));
        return;
    }
    let start_hidden = args.iter().any(|a| a == "--hidden");
    let mut builder = tauri::Builder::default();
    // A run with its own data folder (NOKLO_DATA_DIR/TT_DATA_DIR: stress tests, a second profile; or the demo) is its own instance
    // and doesn't hand over to the one already open. Give it its own WEBVIEW2_USER_DATA_FOLDER too.
    if data_dir_env().is_none() && !demo::on() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if app.get_webview_window("mini").is_some() {
                set_mini(app, false);
            } else {
                show_main(app);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _sc, ev| {
                    if ev.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        set_mini(app, app.get_webview_window("mini").is_none());
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_state, get_rules, set_rules, set_settings, refresh_limits, refresh_prices, get_price_history, open_url, claude_login, tool_login, check_update, install_update, clear_archive, pick_sync_dir, pick_profile_dir, statusline_status, statusline_set, export_csv, save_png, save_csv, open_data_dir, pick_data_dir, reset_data_dir, restart_app, get_autostart, set_autostart, mini, resize_mini, resize_notch, app_info, win_action, win_maximized])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let app = window.app_handle();
                if app.state::<Shell>().engine.settings().close_action == "quit" {
                    api.prevent_close();
                    app.exit(0);
                }
                // otherwise the window (and its web view) is destroyed; the engine keeps running in the tray
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let (dir, custom_data_dir) = data_dir();
            if data_dir_env().is_none() && !demo::on() {
                let def = default_data_dir();
                process_pending_move_cleanup(&def, &dir);
                migrate_and_cleanup_legacy(&dir);
            }
            let engine = Arc::new(Engine::new(dir.clone(), DEFAULT_RULES, demo::on().then(demo::limit_sources)));
            let prefs_file = dir.join("window.json");
            let prefs = std::fs::read_to_string(&prefs_file).ok().and_then(|s| serde_json::from_str(&s).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
            let init_sync = engine.settings().sync_dir;
            let init_profiles: std::collections::HashSet<String> = engine.settings().profiles.into_iter().map(|p| p.dir).collect();
            app.manage(Shell {
                engine,
                prefs: Mutex::new(prefs),
                prefs_file,
                custom_data_dir,
                update: Mutex::new(Value::Null),
                approved_sync_dir: Mutex::new((!init_sync.is_empty()).then_some(init_sync)),
                approved_profile_dirs: Mutex::new(init_profiles),
            });

            let _ = apply_shortcut(&handle);
            let shell = app.state::<Shell>();
            let menu = build_menu(&handle, &shell)?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip(if demo::on() { "Noklo (demo)" } else { "Noklo" })
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => {
                        if app.get_webview_window("mini").is_some() { set_mini(app, false) } else { show_main(app) }
                    }
                    "mini" => set_mini(app, app.get_webview_window("mini").is_none()),
                    "autostart" => {
                        let a = app.autolaunch();
                        let _ = if a.is_enabled().unwrap_or(false) { a.disable() } else { a.enable() };
                        refresh_tray_menu(app);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        let app = tray.app_handle();
                        match app.get_webview_window("mini") {
                            Some(m) => { let _ = m.show(); }
                            None => show_main(app),
                        }
                    }
                })
                .build(app)?;

            apply_theme(&handle);
            if shell.engine.settings().notch_bar {
                set_notch(&handle, true);
            }
            let mini_open = shell.prefs.lock().unwrap()["miniOpen"].as_bool() == Some(true);
            if !start_hidden {
                if mini_open { set_mini(&handle, true) } else { show_main(&handle) }
            }
            start_workers(handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Noklo")
        .run(|_app, event| {
            // Closing the last window must not quit: the app lives in the tray. app.exit(n) still quits.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod shortcut_tests {
    use std::str::FromStr;
    use tauri_plugin_global_shortcut::Shortcut;

    #[test]
    fn the_ui_spelling_of_a_shortcut_is_understood() {
        // the Settings field writes modifiers plus the key's code (KeyboardEvent.code)
        for s in ["Ctrl+Alt+KeyT", "Ctrl+Shift+Digit1", "Alt+F5", "Super+Shift+Space", "Ctrl+Alt+ArrowUp"] {
            assert!(Shortcut::from_str(s).is_ok(), "{s}");
        }
        assert!(Shortcut::from_str("Ctrl+Alt+NotAKey").is_err());
    }

    #[test]
    fn alert_period_buckets_jitter() {
        let base = 1_800_000_000_000i64;
        assert_eq!(super::alert_period_bucket(Some(base)), super::alert_period_bucket(Some(base + 2_000)));
        assert_eq!(super::alert_period_bucket(Some(base)), super::alert_period_bucket(Some(base - 2_000)));
        assert_ne!(super::alert_period_bucket(Some(base)), super::alert_period_bucket(Some(base + 6 * 60_000)));
        assert_eq!(super::alert_period_bucket(None), "");
    }

    #[test]
    fn touchbar_formatter_respects_source_period_left_and_items() {
        let now = 1_800_000_000_000i64;
        let s = super::engine::Settings {
            touch_bar_items: vec!["tool".into(), "short".into(), "cost".into(), "tokens".into(), "context".into()],
            touch_bar_left: true,
            touch_bar_hidden_tools: vec!["claude".into()],
            ..Default::default()
        };
        let mut lims = std::collections::HashMap::new();
        lims.insert(
            "claude".to_string(),
            super::limits::ToolLimits {
                status: "ok".into(),
                windows: Some(vec![super::limits::Window { kind: "5h".into(), used_pct: 95.0, resets_at: Some(now + 60_000), ..Default::default() }]),
                ..Default::default()
            },
        );
        lims.insert(
            "antigravity".to_string(),
            super::limits::ToolLimits {
                status: "ok".into(),
                windows: Some(vec![super::limits::Window { kind: "5h".into(), used_pct: 83.0, resets_at: Some(now + 60_000), ..Default::default() }]),
                ..Default::default()
            },
        );
        let (pill, items) = super::build_touchbar_content(&s, &lims, "$12.50", "4.2M", "7d", true, now);
        assert_eq!(pill, "AG 17% · $12.50 · 4.2M · ⚠ /compact");
        assert!(items.contains(&"Antigravity 17%".to_string()));
        assert!(!items.iter().any(|x| x.contains("Claude")));
        assert!(items.contains(&"7d: $12.50".to_string()));
        assert!(items.contains(&"7d: 4.2M".to_string()));
        assert!(items.contains(&"⚠ /compact".to_string()));
    }

    #[test]
    fn legacy_migration_copies_verifies_and_cleans_up() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("Noklo");
        let tallyo_data = root.path().join("Tallyo-data");
        let tt_data = root.path().join("TokenTracker-data");
        let tt_parent = root.path().join("io.github.tokentracker");
        let marker = root.path().join("portable");
        let old_cache = root.path().join("cache-tallyo");
        let new_cache = root.path().join("cache-Noklo");
        std::fs::create_dir_all(&tallyo_data).unwrap();
        std::fs::create_dir_all(&tt_data).unwrap();
        std::fs::create_dir_all(tt_parent.join("data")).unwrap();
        std::fs::create_dir_all(&old_cache).unwrap();
        std::fs::write(tallyo_data.join("settings.json"), r#"{"currency":"PLN"}"#).unwrap();
        std::fs::write(tallyo_data.join("archive.json"), r#"{"rows":[1,2,3]}"#).unwrap();
        std::fs::write(tallyo_data.join("leftover.tallyo-tmp"), "tmp").unwrap();
        std::fs::write(&marker, "").unwrap();
        std::fs::write(old_cache.join("claude-statusline.json"), r#"{"at":1}"#).unwrap();

        super::migrate_and_cleanup_legacy_in(
            &target,
            &[tallyo_data.clone(), tt_data.clone(), tt_parent.join("data")],
            std::slice::from_ref(&tt_parent),
            Some(&marker),
            Some(&old_cache),
            Some(&new_cache),
        )
        .unwrap();

        assert_eq!(std::fs::read_to_string(target.join("settings.json")).unwrap(), r#"{"currency":"PLN"}"#);
        assert_eq!(std::fs::read_to_string(target.join("archive.json")).unwrap(), r#"{"rows":[1,2,3]}"#);
        assert!(!target.join("leftover.tallyo-tmp").exists());
        assert_eq!(std::fs::read_to_string(new_cache.join("claude-statusline.json")).unwrap(), r#"{"at":1}"#);
        assert!(!tallyo_data.exists());
        assert!(!tt_data.exists());
        assert!(!tt_parent.exists());
        assert!(!marker.exists());
        assert!(!old_cache.exists());
    }

    #[test]
    fn legacy_migration_picks_newest_and_never_overwrites_existing_target() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("Noklo");
        let older = root.path().join("old");
        let newer = root.path().join("new");
        std::fs::create_dir_all(&older).unwrap();
        std::fs::create_dir_all(&newer).unwrap();
        std::fs::write(older.join("settings.json"), r#"{"currency":"USD"}"#).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(newer.join("settings.json"), r#"{"currency":"EUR"}"#).unwrap();

        super::migrate_and_cleanup_legacy_in(&target, &[older.clone(), newer.clone()], &[], None, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("settings.json")).unwrap(), r#"{"currency":"EUR"}"#);

        // Existing target settings.json must never be overwritten by a subsequent legacy folder.
        let late = root.path().join("late");
        std::fs::create_dir_all(&late).unwrap();
        std::fs::write(late.join("settings.json"), r#"{"currency":"JPY"}"#).unwrap();
        super::migrate_and_cleanup_legacy_in(&target, std::slice::from_ref(&late), &[], None, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("settings.json")).unwrap(), r#"{"currency":"EUR"}"#);
        assert!(!late.exists());
    }

    #[test]
    fn location_json_custom_dir_and_pending_cleanup_preserve_pointer_file() {
        let root = tempfile::tempdir().unwrap();
        let default_dir = root.path().join("Noklo");
        let custom_dir = root.path().join("CustomNoklo");
        std::fs::create_dir_all(&default_dir).unwrap();
        std::fs::write(default_dir.join("settings.json"), r#"{"currency":"PLN"}"#).unwrap();
        super::move_data_files(&default_dir, &custom_dir).unwrap();
        super::write_location_file(&default_dir, Some(&custom_dir), Some(&default_dir)).unwrap();

        let (resolved, is_custom) = super::resolve_data_dir_in(&default_dir, None, false);
        assert_eq!(resolved, custom_dir);
        assert!(is_custom);
        assert!(custom_dir.join("settings.json").is_file());

        // Cleanup removes old data files from default_dir but MUST preserve location.json.
        super::process_pending_move_cleanup(&default_dir, &custom_dir);
        assert!(!default_dir.join("settings.json").exists());
        assert!(default_dir.join("location.json").is_file());
        let ptr: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(default_dir.join("location.json")).unwrap()).unwrap();
        assert!(ptr.get("cleanupFrom").is_none());
        assert_eq!(ptr["dataDir"].as_str(), Some(custom_dir.to_string_lossy().as_ref()));

        // Env override and demo mode bypass location.json.
        let (env_res, env_custom) = super::resolve_data_dir_in(&default_dir, Some("C:/EnvDir"), false);
        assert_eq!(env_res, std::path::PathBuf::from("C:/EnvDir"));
        assert!(!env_custom);
        let (demo_res, demo_custom) = super::resolve_data_dir_in(&default_dir, None, true);
        assert_eq!(demo_res, default_dir.join("demo-data"));
        assert!(!demo_custom);
    }
}
