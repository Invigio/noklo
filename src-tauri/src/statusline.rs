//! Claude Code limits from its status line.
//!
//! Claude Code hands the status-line command a JSON on stdin. For Pro, Max and Ultra subscribers it carries
//! `rate_limits.five_hour` and `rate_limits.seven_day`, each `{ used_percentage: 0–100, resets_at: epoch s }`, after
//! the first answer of a session (https://code.claude.com/docs/en/statusline). `tallyo --statusline` saves that to
//! `reading_file()` and prints a line (or runs the status line the user had before, so it keeps working). The limits
//! poll lays the reading over the OAuth numbers: fresh numbers without any sign-in, and limits that keep coming while
//! the sign-in is expired.
//!
//! Installing writes `statusLine` into `~/.claude/settings.json` (only on a click in Settings): a backup of the file
//! goes next to it, any status line already there is kept in `prev_file()` and run by ours, and removing puts it back.

use crate::limits::{ToolLimits, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// One status-line reading: when it was taken (ms) and (used %, resets at ms) per window.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub at: i64,
    pub five_hour: Option<(f64, i64)>,
    pub seven_day: Option<(f64, i64)>,
}

fn app_cache_dir() -> PathBuf {
    crate::collectors::common::app_cache_dir()
}
/// The last reading, written by `noklo --statusline`.
pub fn reading_file() -> PathBuf {
    app_cache_dir().join("claude-statusline.json")
}
/// The status line the user had before installing ours.
pub fn prev_file() -> PathBuf {
    app_cache_dir().join("claude-statusline-prev.json")
}
/// `~/.claude/settings.json` (or under `$CLAUDE_CONFIG_DIR`).
pub fn settings_file() -> PathBuf {
    std::env::var("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| crate::collectors::home().join(".claude")).join("settings.json")
}

/// The reading in Claude Code's stdin JSON, taken at `now`; None without rate limits.
pub fn parse_input(input: &Value, now: i64) -> Option<Reading> {
    from_limits(input.get("rate_limits")?, now)
}

fn from_limits(rl: &Value, at: i64) -> Option<Reading> {
    let win = |k: &str| {
        let w = rl.get(k)?;
        Some((w.get("used_percentage")?.as_f64()?, w.get("resets_at")?.as_i64()?.checked_mul(1000)?))
    };
    let r = Reading { at, five_hour: win("five_hour"), seven_day: win("seven_day") };
    (r.five_hour.is_some() || r.seven_day.is_some()).then_some(r)
}

/// The saved reading file (`{"at": ms, "rate_limits": {...}}`).
pub fn parse_saved(v: &Value) -> Option<Reading> {
    from_limits(v.get("rate_limits")?, v.get("at")?.as_i64()?)
}

/// Saves the reading in Claude Code's stdin JSON (written whole, then renamed, so the app never reads half a file).
pub fn record(input: &Value, now: i64) -> bool {
    let Some(rl) = input.get("rate_limits").filter(|_| parse_input(input, now).is_some()) else { return false };
    let file = reading_file();
    if let Some(dir) = file.parent() {
        let _ = crate::collectors::common::ensure_private_dir(dir);
    }
    let bytes = json!({ "at": now, "rate_limits": rl }).to_string();
    crate::collectors::common::write_private_atomic(&file, bytes.as_bytes()).is_ok()
}

pub fn read() -> Option<Reading> {
    let v: Value = serde_json::from_slice(&std::fs::read(reading_file()).ok()?).ok()?;
    parse_saved(&v)
}

/// Lays a reading over the limits from the OAuth endpoint. Windows already renewed are left out. When `base` is
/// not ok (sign-in expired, throttled, no sign-in) the reading alone makes it ok. When it is ok, the reading wins
/// only if newer than `base` (its `checked_at`, else a minute ago: a read that has just come back).
pub fn overlay(mut base: ToolLimits, r: &Reading, now: i64) -> ToolLimits {
    if now.saturating_sub(r.at) > 7 * 86_400_000 {
        return base;
    }
    let wins: Vec<Window> = [("5h", 5.0, r.five_hour), ("weekly", 168.0, r.seven_day)]
        .into_iter()
        .filter_map(|(kind, hours, w)| w.filter(|(_, at)| *at > now).map(|(pct, at)| Window { kind: kind.into(), hours: Some(hours), used_pct: (pct * 10.0).round() / 10.0, resets_at: Some(at), ..Default::default() }))
        .collect();
    if wins.is_empty() {
        return base;
    }
    if base.status != "ok" {
        return ToolLimits { status: "ok".into(), plan: base.plan, windows: Some(wins), extra: base.extra, checked_at: Some(r.at), last_ok_at: Some(r.at), ..Default::default() };
    }
    if r.at <= base.checked_at.unwrap_or(now - 60_000) {
        return base;
    }
    let ws = base.windows.get_or_insert_with(Vec::new);
    for w in wins {
        match ws.iter_mut().find(|x| x.kind == w.kind && x.scope.is_none()) {
            Some(x) => {
                x.used_pct = w.used_pct;
                x.resets_at = w.resets_at;
            }
            None => ws.push(w),
        }
    }
    base
}

/// The text our own status line shows: "5h 62% · 7d 40%", else the model name.
pub fn line(input: &Value) -> String {
    let rl = input.get("rate_limits");
    let pct = |k: &str| rl.and_then(|r| r.get(k)).and_then(|w| w.get("used_percentage")).and_then(Value::as_f64);
    let parts: Vec<String> = [("5h", pct("five_hour")), ("7d", pct("seven_day"))].into_iter().filter_map(|(n, p)| p.map(|p| format!("{n} {}%", p.round()))).collect();
    if parts.is_empty() {
        return input.pointer("/model/display_name").and_then(Value::as_str).unwrap_or("").to_string();
    }
    parts.join(" · ")
}

/// `statusLine` settings for this executable.
pub fn command_for(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    if !cfg!(windows) && raw.contains(['"', '$', '`', '\\']) {
        format!("'{}' --statusline", raw.replace('\'', "'\\''"))
    } else {
        format!("\"{}\" --statusline", raw.replace('\\', "/"))
    }
}

fn is_ours(sl: &Value) -> bool {
    sl.get("command").and_then(Value::as_str).is_some_and(|c| {
        let low = c.to_lowercase();
        low.contains("--statusline") && (low.contains("noklo") || low.contains("tallyo"))
    })
}

/// Claude settings with our status line in. Returns (new settings, the status line that was there before, if any
/// and not ours).
pub fn with_ours(settings: &Value, exe: &Path) -> (Value, Option<Value>) {
    let mut out = if settings.is_object() { settings.clone() } else { json!({}) };
    let cur = out.get("statusLine").cloned().filter(|v| !v.is_null());
    let prev = cur.clone().filter(|v| !is_ours(v));
    let mut ours = json!({ "type": "command", "command": command_for(exe) });
    if let Some(p) = cur.as_ref().and_then(|c| c.get("padding")) {
        ours["padding"] = p.clone();
    }
    out["statusLine"] = ours;
    (out, prev)
}

/// Claude settings without our status line: `prev` back in its place, or no status line. Untouched if ours isn't there.
pub fn without_ours(settings: &Value, prev: Option<&Value>) -> Value {
    let mut out = settings.clone();
    if !settings.get("statusLine").is_some_and(is_ours) {
        return out;
    }
    match (prev, out.as_object_mut()) {
        (Some(p), _) => out["statusLine"] = p.clone(),
        (None, Some(o)) => {
            o.shift_remove("statusLine");
        }
        _ => {}
    }
    out
}

/// What Settings shows: installed (ours is in), points elsewhere (ours from another copy of Tallyo), and whether a
/// reading has arrived.
pub fn status(settings: &Value, exe: &Path, reading: Option<&Reading>) -> Value {
    let sl = settings.get("statusLine").filter(|v| !v.is_null());
    let installed = sl.is_some_and(is_ours);
    let other_copy = installed && sl.and_then(|s| s.get("command")).and_then(Value::as_str) != Some(command_for(exe).as_str());
    let other = sl.filter(|s| !is_ours(s)).and_then(|s| s.get("command")).cloned().unwrap_or(Value::Null);
    json!({ "installed": installed, "otherCopy": other_copy, "other": other, "readingAt": reading.map(|r| r.at) })
}

fn read_json(p: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(p) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}

fn write_json(p: &Path, v: &Value) -> Result<(), String> {
    let data = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    crate::collectors::common::write_private_atomic(p, data.as_bytes()).map_err(|e| e.to_string())
}

/// Puts our status line into Claude Code's settings (a copy of the file goes to `settings.json.noklo-backup` first).
pub fn install(exe: &Path) -> Result<(), String> {
    let file = settings_file();
    install_to(&file, &prev_file(), exe)
}

fn install_to(file: &Path, pf: &Path, exe: &Path) -> Result<(), String> {
    let cur = read_json(file)?;
    if file.exists() && !cur.is_object() {
        return Err(format!("{} is not a JSON object", file.display()));
    }
    let backup = file.with_extension("json.noklo-backup");
    let legacy_backup = file.with_extension("json.tallyo-backup");
    if file.exists() && !legacy_backup.exists() && (!backup.exists() || !cur.get("statusLine").is_some_and(is_ours)) {
        std::fs::copy(file, &backup).map_err(|e| e.to_string())?;
    }
    let (next, prev) = with_ours(&cur, exe);
    if let Some(p) = prev {
        if let Some(d) = pf.parent() {
            let _ = crate::collectors::common::ensure_private_dir(d);
        }
        crate::collectors::common::write_private_atomic(pf, p.to_string().as_bytes()).map_err(|e| e.to_string())?;
    }
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write_json(file, &next)
}

/// Takes our status line out again and puts back the one that was there before.
pub fn remove() -> Result<(), String> {
    let file = settings_file();
    let cur = read_json(&file)?;
    let prev: Option<Value> = read_trusted_prev(&prev_file());
    let next = without_ours(&cur, prev.as_ref());
    if next != cur {
        write_json(&file, &next)?;
    }
    let _ = std::fs::remove_file(prev_file());
    let _ = std::fs::remove_file(reading_file());
    Ok(())
}

fn read_trusted_prev(pf: &Path) -> Option<Value> {
    let meta = std::fs::symlink_metadata(pf).ok()?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o022 != 0 {
            return None;
        }
    }
    serde_json::from_slice(&std::fs::read(pf).ok()?).ok()
}

pub fn current_status(exe: &Path) -> Value {
    let settings = read_json(&settings_file()).unwrap_or(Value::Null);
    status(&settings, exe, read().as_ref())
}

/// The command `tallyo --statusline` (Claude Code runs it after every answer): save the reading, then show the
/// user's own status line if there was one, else ours.
pub fn run_cli() {
    use std::io::{Read, Write};
    let mut buf = String::new();
    let _ = std::io::stdin().take(1_048_576).read_to_string(&mut buf);
    let input: Value = serde_json::from_str(&buf).unwrap_or(Value::Null);
    record(&input, crate::prices::now_ms());
    let prev: Option<String> = read_trusted_prev(&prev_file()).and_then(|v| v.get("command").and_then(Value::as_str).map(str::to_string));
    let out = prev.and_then(|cmd| run_prev(&cmd, &buf)).unwrap_or_else(|| line(&input));
    let mut o = std::io::stdout();
    let _ = o.write_all(out.as_bytes());
    let _ = o.flush();
}

/// Runs the user's previous status line with the same input, in the shell Claude Code would use (Git Bash on
/// Windows when there is one, else cmd). Uses a separate stdin writer thread and a 3 s timeout to avoid deadlocks.
fn run_prev(cmd: &str, input: &str) -> Option<String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let shells: Vec<(String, &str)> = if cfg!(windows) {
        let mut v = Vec::new();
        if let Ok(b) = std::env::var("CLAUDE_CODE_GIT_BASH_PATH") {
            v.push((b, "-c"));
        }
        v.push(("C:/Program Files/Git/bin/bash.exe".into(), "-c"));
        v.push(("bash".into(), "-c"));
        v.push(("cmd".into(), "/C"));
        v
    } else {
        vec![("sh".into(), "-c")]
    };
    for (sh, flag) in shells {
        let mut c = Command::new(&sh);
        c.args([flag, cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let Ok(mut child) = c.spawn() else { continue };
        let payload = input.as_bytes().to_vec();
        let writer = child.stdin.take().map(|mut si| {
            std::thread::spawn(move || {
                let _ = si.write_all(&payload);
            })
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        if let Some(w) = writer {
            let _ = w.join();
        }
        let Some(st) = status.filter(|s| s.success()) else { continue };
        let mut out = String::new();
        if let Some(so) = child.stdout.take() {
            let _ = so.take(65_536).read_to_string(&mut out);
        }
        let _ = st;
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000_000;

    fn input() -> Value {
        json!({"model": {"display_name": "Opus"}, "rate_limits": {
            "five_hour": {"used_percentage": 62.4, "resets_at": NOW / 1000 + 3600},
            "seven_day": {"used_percentage": 40, "resets_at": NOW / 1000 + 86_400}}})
    }

    #[test]
    fn reading_from_claude_input() {
        let r = parse_input(&input(), NOW).unwrap();
        assert_eq!(r, Reading { at: NOW, five_hour: Some((62.4, NOW + 3_600_000)), seven_day: Some((40.0, NOW + 86_400_000)) });
        assert!(parse_input(&json!({"model": {}}), NOW).is_none(), "no rate limits (API key, before the first answer)");
        let only5 = json!({"rate_limits": {"five_hour": {"used_percentage": 5, "resets_at": 1}}});
        assert_eq!(parse_input(&only5, NOW).unwrap().seven_day, None, "each window may be missing");
        // saved form
        let saved = json!({"at": NOW, "rate_limits": input()["rate_limits"]});
        assert_eq!(parse_saved(&saved), parse_input(&input(), NOW));
    }

    #[test]
    fn line_shows_both_windows() {
        assert_eq!(line(&input()), "5h 62% · 7d 40%");
        assert_eq!(line(&json!({"model": {"display_name": "Opus"}})), "Opus");
        assert_eq!(line(&json!({})), "");
    }

    fn ok_base(checked: i64) -> ToolLimits {
        let w5 = Window { kind: "5h".into(), hours: Some(5.0), used_pct: 10.0, resets_at: Some(NOW + 3_600_000), ..Default::default() };
        let opus = Window { kind: "weekly".into(), hours: Some(168.0), scope: Some("Opus".into()), used_pct: 3.0, resets_at: Some(NOW + 86_400_000), ..Default::default() };
        ToolLimits { status: "ok".into(), plan: Some("max".into()), windows: Some(vec![w5, opus]), checked_at: Some(checked), ..Default::default() }
    }

    #[test]
    fn newer_reading_updates_ok_limits() {
        let r = parse_input(&input(), NOW).unwrap();
        let out = overlay(ok_base(NOW - 60_000), &r, NOW);
        let ws = out.windows.unwrap();
        assert_eq!(ws.len(), 3, "5h updated, Opus kept, weekly added");
        assert_eq!(ws.iter().find(|w| w.kind == "5h").unwrap().used_pct, 62.4);
        assert!(ws.iter().any(|w| w.scope.as_deref() == Some("Opus") && w.used_pct == 3.0));
        assert!(ws.iter().any(|w| w.kind == "weekly" && w.scope.is_none() && w.used_pct == 40.0));
        // an older reading doesn't overwrite a newer read
        let old = Reading { at: NOW - 120_000, ..r };
        let out = overlay(ok_base(NOW - 60_000), &old, NOW);
        assert_eq!(out.windows.unwrap().iter().find(|w| w.kind == "5h").unwrap().used_pct, 10.0);
    }

    #[test]
    fn reading_stands_in_for_an_expired_sign_in() {
        let r = parse_input(&input(), NOW).unwrap();
        let base = ToolLimits { status: "expired".into(), plan: Some("max".into()), ..Default::default() };
        let out = overlay(base, &r, NOW);
        assert_eq!(out.status, "ok");
        assert_eq!(out.plan.as_deref(), Some("max"));
        assert_eq!(out.windows.unwrap().len(), 2);
        // renewed windows don't count: nothing left, the expired status stays
        let gone = Reading { at: NOW - 10 * 3_600_000, five_hour: Some((50.0, NOW - 1)), seven_day: None };
        let base = ToolLimits { status: "expired".into(), ..Default::default() };
        assert_eq!(overlay(base, &gone, NOW).status, "expired");
    }

    #[test]
    fn install_keeps_the_users_status_line_and_remove_puts_it_back() {
        let exe = Path::new("C:\\Apps\\Noklo.exe");
        let mine = json!({"type": "command", "command": "~/.claude/statusline.sh", "padding": 1});
        let settings = json!({"model": "opus", "statusLine": mine, "hooks": {}});
        let (with, prev) = with_ours(&settings, exe);
        assert_eq!(prev.as_ref(), Some(&mine));
        let expected_cmd = if cfg!(windows) { "\"C:/Apps/Noklo.exe\" --statusline" } else { "'C:\\Apps\\Noklo.exe' --statusline" };
        assert_eq!(with["statusLine"]["command"], expected_cmd);
        assert_eq!(with["statusLine"]["padding"], 1, "the user's padding is kept");
        assert_eq!(with["model"], "opus");
        let keys: Vec<&String> = with.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "statusLine", "hooks"], "key order kept");
        // installing again (another copy of Noklo or upgrading from Tallyo) doesn't take ours for the user's
        let (again, prev2) = with_ours(&with, Path::new("D:/Noklo.exe"));
        assert!(prev2.is_none());
        assert_eq!(again["statusLine"]["command"], "\"D:/Noklo.exe\" --statusline");
        let legacy = json!({"statusLine": {"type": "command", "command": "\"C:/Apps/Tallyo.exe\" --statusline"}});
        let (upgraded, prev_leg) = with_ours(&legacy, exe);
        assert!(prev_leg.is_none());
        assert_eq!(upgraded["statusLine"]["command"], "\"C:/Apps/Noklo.exe\" --statusline");
        // remove
        let back = without_ours(&again, prev.as_ref());
        assert_eq!(back, settings);
        let none = without_ours(&with_ours(&json!({"a": 1}), exe).0, None);
        assert_eq!(none, json!({"a": 1}));
        // not ours: untouched
        assert_eq!(without_ours(&settings, None), settings);
    }

    #[test]
    fn status_says_what_is_installed() {
        let exe = Path::new("C:/Apps/Noklo.exe");
        let (with, _) = with_ours(&json!({}), exe);
        assert_eq!(status(&with, exe, None), json!({"installed": true, "otherCopy": false, "other": null, "readingAt": null}));
        assert_eq!(status(&with, Path::new("D:/Noklo.exe"), None)["otherCopy"], true);
        let legacy = json!({"statusLine": {"type": "command", "command": "\"C:/Apps/Tallyo.exe\" --statusline"}});
        assert_eq!(status(&legacy, exe, None)["installed"], true);
        assert_eq!(status(&legacy, exe, None)["otherCopy"], true);
        let theirs = json!({"statusLine": {"type": "command", "command": "ccline"}});
        assert_eq!(status(&theirs, exe, None)["other"], "ccline");
        assert_eq!(status(&theirs, exe, None)["installed"], false);
    }

    #[test]
    fn overflow_resets_at_and_stale_reading_rejected() {
        let huge = json!({"rate_limits": {"five_hour": {"used_percentage": 10.0, "resets_at": i64::MAX}}});
        assert!(parse_input(&huge, NOW).is_none());
        let old = Reading { at: NOW - 8 * 86_400_000, five_hour: None, seven_day: Some((20.0, NOW + 3_600_000)) };
        let base = ToolLimits { status: "expired".into(), ..Default::default() };
        assert_eq!(overlay(base, &old, NOW).status, "expired");
        let fresh = Reading { at: NOW - 60_000, five_hour: None, seven_day: Some((20.0, NOW + 3_600_000)) };
        let out = overlay(ToolLimits { status: "expired".into(), ..Default::default() }, &fresh, NOW);
        assert_eq!((out.status.as_str(), out.checked_at, out.last_ok_at), ("ok", Some(fresh.at), Some(fresh.at)));
    }

    #[test]
    fn install_preserves_original_backup_and_rejects_non_object() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let pf = dir.path().join("prev.json");
        let orig = r#"{"statusLine":{"type":"command","command":"myline"}}"#;
        std::fs::write(&file, orig).unwrap();
        install_to(&file, &pf, Path::new("C:/Apps/Noklo.exe")).unwrap();
        let backup = dir.path().join("settings.json.noklo-backup");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), orig);
        // reinstalling from another copy must not overwrite the pre-Noklo backup
        install_to(&file, &pf, Path::new("D:/New/Noklo.exe")).unwrap();
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), orig);
        // non-object JSON is refused
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "[1, 2, 3]").unwrap();
        assert!(install_to(&bad, &pf, Path::new("C:/Apps/Noklo.exe")).is_err());
    }
}
