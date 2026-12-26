//! Codex (ChatGPT): ~/.codex/sessions and archived_sessions

use super::*;

fn codex_home() -> PathBuf {
    std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".codex"))
}

fn codex_roots() -> Vec<PathBuf> {
    let mut roots = vec![codex_home()];
    for (_, dir) in extra_profiles("codex") {
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    roots
}

pub fn watch_codex() -> Vec<(PathBuf, bool)> {
    codex_roots().into_iter().flat_map(|h| [(h.join("sessions"), true), (h.join("archived_sessions"), true)]).collect()
}

pub fn codex_files() -> Vec<FileRef> {
    let mut acc = Vec::new();
    for h in codex_roots() {
        for d in ["sessions", "archived_sessions"] {
            walk(&h.join(d), &|n| n.ends_with(".jsonl") || n.ends_with(".jsonl.zst"), &mut acc);
        }
    }
    acc.into_iter().map(|f| FileRef { app: "codex", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

const MAX_CODEX_BYTES: u64 = 128 * 1024 * 1024;

fn decode_zst_capped(raw: &[u8], max_bytes: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    zstd::Decoder::new(raw).map_err(|e| e.to_string())?.take(max_bytes + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > max_bytes {
        return Err("codex log too large".into());
    }
    Ok(out)
}

pub fn parse_codex(file: &Path) -> Result<Parsed, String> {
    if fs::metadata(file).map_err(|e| e.to_string())?.len() > MAX_CODEX_BYTES {
        return Err("codex log too large".into());
    }
    let raw = fs::read(file).map_err(|e| e.to_string())?;
    let buf = if file.to_string_lossy().ends_with(".zst") { decode_zst_capped(&raw, MAX_CODEX_BYTES)? } else { raw };
    let text = String::from_utf8_lossy(&buf);
    let mut model = "gpt-unknown".to_string();
    let (mut limits, mut cwd, mut ctx_win, mut last_ctx): (Option<Value>, Option<String>, Option<u64>, u64) = (None, None, None, 0);
    let mut branch: Option<String> = None;
    let mut records: Vec<(i64, String, Value, Option<String>)> = Vec::new();
    let mut counts: Vec<(i64, String, Value, Option<u64>)> = Vec::new();
    let mut tools: std::collections::BTreeMap<String, u32> = Default::default();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        let p = o.get("payload").cloned().unwrap_or(Value::Null);
        let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
        let pm = p.get("model").and_then(Value::as_str);
        match ty {
            "turn_context" => {
                if let Some(m) = pm {
                    model = m.to_string();
                }
                if let Some(c) = p.get("cwd").and_then(Value::as_str) {
                    cwd = Some(c.to_string());
                }
                if let Some(b) = p.pointer("/git/branch").or_else(|| p.get("git_branch")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "HEAD") {
                    branch = Some(b.to_string());
                }
            }
            "session_meta" => {
                if let Some(m) = pm {
                    model = m.to_string();
                }
                if let Some(b) = p.pointer("/git/branch").or_else(|| p.get("git_branch")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "HEAD") {
                    branch = Some(b.to_string());
                }
            }
            "response_item" => {
                // tool calls: function_call (shell, MCP tools...), custom_tool_call (apply_patch), local_shell_call
                let name = match p.get("type").and_then(Value::as_str) {
                    Some("function_call") | Some("custom_tool_call") => p.get("name").and_then(Value::as_str).unwrap_or("?"),
                    Some("local_shell_call") => "shell",
                    _ => "",
                };
                if !name.is_empty() {
                    *tools.entry(name.to_string()).or_default() += 1;
                }
            }
            "token_usage_record" => {
                if let Some(us) = p.get("usage") {
                    let id = p.get("response_id").and_then(Value::as_str).map(str::to_string);
                    records.push((parse_ts(o.get("timestamp")), model.clone(), us.clone(), id));
                }
            }
            "event_msg" if p.get("type").and_then(Value::as_str) == Some("token_count") => {
                if let Some(info) = p.get("info").filter(|i| i.get("last_token_usage").is_some()) {
                    let last = info["last_token_usage"].clone();
                    let total = info.get("total_token_usage").and_then(|t| t.get("total_tokens")).and_then(Value::as_u64);
                    counts.push((parse_ts(o.get("timestamp")), model.clone(), last.clone(), total));
                    if let Some(w) = info.get("model_context_window").and_then(Value::as_u64) {
                        ctx_win = Some(w);
                    }
                    if let Some(i) = last.get("input_tokens").and_then(Value::as_u64) {
                        last_ctx = i;
                    }
                }
                if let Some(rl) = p.get("rate_limits").and_then(Value::as_object) {
                    let mut m = rl.clone();
                    m.insert("ts".into(), Value::from(parse_ts(o.get("timestamp"))));
                    limits = Some(Value::Object(m));
                }
            }
            _ => {}
        }
    }
    let fname = file.to_string_lossy().to_string();
    let mk = |ts: i64, m: &str, us: &Value, key: String| {
        let cached = u(us, "cached_input_tokens");
        Event::new(ts, m.to_string(), u(us, "input_tokens").saturating_sub(cached), u(us, "output_tokens"), cached, u(us, "cache_write_input_tokens"), 0, u(us, "reasoning_output_tokens"), key)
    };
    let mut events = Vec::new();
    if !records.is_empty() {
        for (i, (ts, m, us, id)) in records.iter().enumerate() {
            events.push(mk(*ts, m, us, format!("x:{}", id.clone().unwrap_or_else(|| format!("{fname}#{i}")))));
        }
    } else {
        // Older logs: token_count repeats when nothing changed; keep only when the running total moves.
        let mut last_total: Option<Option<u64>> = None;
        for (i, (ts, m, us, tot)) in counts.iter().enumerate() {
            if last_total == Some(*tot) {
                continue;
            }
            last_total = Some(*tot);
            events.push(mk(*ts, m, us, format!("x:{fname}#{i}")));
        }
    }
    let project = cwd.as_deref().and_then(basename);
    let session = events.last().map(|l| Session { id: None, project: project.clone(), title: None, last_ts: l.0, model: l.1.clone(), context: last_ctx, context_window: ctx_win, calls: events.len(), tools: tools.clone(), usage: Default::default(), branch });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: limits, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_compressed_and_cached_split() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("rollout.jsonl.zst");
        let rows = [
            serde_json::json!({"type":"turn_context","timestamp":"2026-11-30T10:00:00Z","payload":{"model":"gpt-6-astra","cwd":"/home/u/proj"}}),
            serde_json::json!({"type":"token_usage_record","timestamp":"2026-11-30T10:00:05Z","payload":{"response_id":"resp_1","usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":10}}}),
            serde_json::json!({"type":"event_msg","timestamp":"2026-11-30T10:00:06Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000},"model_context_window":258400},"rate_limits":{"plan_type":"plus"}}}),
        ];
        let text = rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        fs::write(&f, zstd::encode_all(text.as_bytes(), 3).unwrap()).unwrap();
        let p = parse_codex(&f).unwrap();
        assert_eq!(p.events.len(), 1);
        let e = &p.events[0];
        assert_eq!((e.1.as_str(), e.2, e.3, e.4, e.5, e.6, e.7), ("gpt-6-astra", 200, 50, 800, 0, 0, 10));
        assert_eq!(e.8, "x:resp_1");
        assert_eq!(p.meta.project.as_deref(), Some("proj"));
        assert_eq!(p.meta.session.unwrap().context_window, Some(258400));
    }

    #[test]
    fn codex_old_logs_skip_repeats() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("old.jsonl");
        let tc = |total: u64, input: u64| serde_json::json!({"type":"event_msg","timestamp":"2026-11-30T10:00:00Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":input,"output_tokens":1},"total_token_usage":{"total_tokens":total}}}}).to_string();
        fs::write(&f, [tc(100, 99), tc(100, 99), tc(250, 149)].join("\n")).unwrap();
        assert_eq!(parse_codex(&f).unwrap().events.len(), 2);
    }

    #[test]
    fn codex_refuses_oversized_zst_bomb() {
        let compressed = zstd::encode_all(vec![0u8; 256 * 1024].as_slice(), 3).unwrap();
        assert!(decode_zst_capped(&compressed, 64 * 1024).is_err());
    }
}
