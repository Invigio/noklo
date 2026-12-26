//! Mux (coder/mux): `~/.mux/sessions/<workspace id>/session-usage.json`, running totals per model.
//!
//! Field map (source: tokscale `sessions/mux.rs` + `clients.rs`; ccusage has no Mux adapter):
//! - Folder: `~/.mux/sessions` (no environment override in the source). One `session-usage.json` per workspace.
//! - `byModel` maps `"<provider>:<model>"` (or a bare model) to buckets `{tokens, cost_usd}`: `input` (uncached input), `cached` (cache read),
//!   `cacheCreate` (cache write), `output`, `reasoning`. Mux keeps `output` without the reasoning tokens, so reasoning is additive: output =
//!   output + reasoning here, `reasoning` stays for display. `cost_usd` is ignored. A model with all buckets at zero is skipped.
//! - These are lifetime totals, with a single time: `lastRequest.timestamp` (ms), else the file's mtime. So all of a workspace's usage is
//!   dated at its last request (tokscale does the same); the daily split of a long-lived workspace is therefore coarse.
//! - Model = the key after the first `:` (`anthropic:claude-opus-4-5` becomes `claude-opus-4-5`). Session id = workspace folder name;
//!   no project. Dedupe key `mux:<workspace>:<model key>`: the totals replace themselves on every re-parse.

use super::*;

fn root() -> PathBuf {
    home().join(".mux").join("sessions")
}

fn files_in(root: &Path) -> Vec<FileRef> {
    let mut acc = Vec::new();
    walk(root, &|n| n == "session-usage.json", &mut acc);
    acc.sort();
    acc.into_iter().map(|f| FileRef { app: "mux", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&root())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    vec![(root(), true)]
}

fn tokens(m: &Value, bucket: &str) -> u64 {
    m.get(bucket).and_then(|b| b.get("tokens")).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let ws = file.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "unknown".into());
    let ts = v
        .pointer("/lastRequest/timestamp")
        .and_then(Value::as_i64)
        .filter(|t| *t > 0)
        .or_else(|| fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64))
        .unwrap_or(0);
    let mut events = Vec::new();
    if let Some(models) = v.get("byModel").and_then(Value::as_object) {
        let mut keys: Vec<&String> = models.keys().collect();
        keys.sort();
        for key in keys {
            let m = &models[key];
            let (input, cached, cw, out, reasoning) = (tokens(m, "input"), tokens(m, "cached"), tokens(m, "cacheCreate"), tokens(m, "output"), tokens(m, "reasoning"));
            if input + cached + cw + out + reasoning == 0 {
                continue;
            }
            let model = key.split_once(':').map_or(key.as_str(), |(_, m)| m).trim();
            if model.is_empty() {
                continue;
            }
            events.push(Event::new(ts, model, input, out.saturating_add(reasoning), cached, cw, 0, reasoning, format!("mux:{ws}:{key}")));
        }
    }
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(ws), project: None, title: None, last_ts: l.0, model: events.iter().max_by_key(|e| e.3).map(|e| e.1.clone()).unwrap_or_default(), context: 0, context_window: None, calls: events.len(), usage: Default::default(), branch: None });
    Ok(Parsed { events, meta: Meta { project: None, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    const B1: i64 = 1_764_500_400_000;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mux").join("sessions")
    }
    fn parsed(ws: &str) -> Parsed {
        parse(&root().join(ws).join("session-usage.json")).unwrap()
    }

    #[test]
    fn mux_totals() {
        let a = parsed("ws-a");
        assert_eq!(a.events.len(), 2, "the all-zero model is skipped");
        let s = a.events.iter().fold((0, 0, 0, 0, 0), |x, e| (x.0 + e.2, x.1 + e.3, x.2 + e.4, x.3 + e.5, x.4 + e.7));
        // opus: output 300 + reasoning 40; gpt-5: 150
        assert_eq!(s, (150, 340 + 150, 5000, 200, 40));
        let b = parsed("ws-b");
        assert_eq!(b.events.iter().fold((0, 0, 0), |x, e| (x.0 + e.2, x.1 + e.3, x.2 + e.4)), (27, 13, 3));
        assert!(parsed("ws-empty").events.is_empty());
    }

    #[test]
    fn mux_models_and_times() {
        let a = parsed("ws-a");
        assert_eq!(a.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(B1, "claude-opus-4-5"), (B1, "gpt-5")]);
        let b = parsed("ws-b");
        assert_eq!(b.events.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(B1 + 3_600_000, "claude-opus-4-5"), (B1 + 3_600_000, "gemini-2.5-pro")]);
    }

    #[test]
    fn mux_projects_and_sessions() {
        let a = parsed("ws-a");
        assert_eq!(a.meta.project, None);
        let s = a.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.calls, s.last_ts, s.model.as_str()), (Some("ws-a"), 2, B1, "claude-opus-4-5"));
        assert!(parsed("ws-empty").meta.session.is_none());
    }

    #[test]
    fn mux_totals_replace_themselves() {
        // the same workspace parsed twice gives the same keys, so the engine counts it once
        assert_eq!(parsed("ws-a").events, parsed("ws-a").events);
        let a = parsed("ws-a");
        assert_eq!(a.events[0].8, "mux:ws-a:anthropic:claude-opus-4-5");
        let b = parsed("ws-b");
        assert_ne!(a.events[0].8, b.events[0].8, "two workspaces that used the same model stay distinct");
    }

    #[test]
    fn mux_missing_dir_is_empty() {
        assert!(files_in(&root().join("nope")).is_empty());
        assert_eq!(files_in(&root()).len(), 3);
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("w").join("session-usage.json");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, "{ \"version\": 1, \"byMo").unwrap();
        assert!(parse(&f).is_err(), "half-written: the engine keeps the previous result");
    }
}
