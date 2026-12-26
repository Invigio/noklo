//! Claude Code: ~/.claude/projects/**/*.jsonl

use super::*;

fn claude_roots() -> Vec<PathBuf> {
    let mut roots = vec![home().join(".claude").join("projects")];
    if let Ok(d) = std::env::var("CLAUDE_CONFIG_DIR") {
        let d = d.trim();
        if !d.is_empty() {
            roots.push(PathBuf::from(d).join("projects"));
        }
    }
    for (_, dir) in extra_profiles("claude") {
        let p = dir.join("projects");
        if !roots.contains(&p) {
            roots.push(p);
        }
    }
    roots
}

pub fn watch_claude() -> Vec<(PathBuf, bool)> {
    claude_roots().into_iter().map(|r| (r, true)).collect()
}

pub fn claude_files() -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in claude_roots() {
        walk(&r, &|n| n.ends_with(".jsonl"), &mut acc);
    }
    acc.into_iter().map(|f| FileRef { app: "claude", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn parse_claude(file: &Path) -> Result<Parsed, String> {
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut events = Vec::new();
    let (mut cwd, mut title, mut branch): (Option<String>, Option<String>, Option<String>) = (None, None, None);
    let mut tools: std::collections::BTreeMap<String, u32> = Default::default();
    let mut tool_ids: std::collections::HashSet<String> = Default::default();
    for line in text.lines() {
        let want_cwd = cwd.is_none() && line.contains("\"cwd\"");
        let want_branch = line.contains("\"gitBranch\"");
        let is_title = line.starts_with("{\"type\":\"ai-title\"") || line.starts_with("{\"type\":\"summary\"");
        let has_usage = line.contains("\"usage\"");
        if !(want_cwd || want_branch || is_title || has_usage) {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        if want_cwd {
            cwd = o.get("cwd").and_then(Value::as_str).map(str::to_string);
        }
        if want_branch {
            if let Some(b) = o.get("gitBranch").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "HEAD") {
                branch = Some(b.to_string());
            }
        }
        if is_title {
            for k in ["aiTitle", "title", "summary"] {
                if let Some(t) = o.get(k).and_then(Value::as_str) {
                    title = Some(t.to_string());
                    break;
                }
            }
        }
        if !has_usage || o.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(m) = o.get("message") else { continue };
        // tool calls: one content block per call; a message can be written over several lines, so count each id once
        for b in m.get("content").and_then(Value::as_array).into_iter().flatten() {
            if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                let id = b.get("id").and_then(Value::as_str).unwrap_or("");
                if id.is_empty() || tool_ids.insert(id.to_string()) {
                    *tools.entry(b.get("name").and_then(Value::as_str).unwrap_or("?").to_string()).or_default() += 1;
                }
            }
        }
        let Some(us) = m.get("usage") else { continue };
        let model = m.get("model").and_then(Value::as_str).unwrap_or("unknown");
        if model == "<synthetic>" {
            continue;
        }
        let cc = us.get("cache_creation");
        let (cw5, cw1h) = match cc {
            Some(c) if c.get("ephemeral_5m_input_tokens").is_some() || c.get("ephemeral_1h_input_tokens").is_some() => {
                (u(c, "ephemeral_5m_input_tokens"), u(c, "ephemeral_1h_input_tokens"))
            }
            _ => (u(us, "cache_creation_input_tokens"), 0),
        };
        let reasoning = us.get("output_tokens_details").map(|d| u(d, "thinking_tokens")).unwrap_or(0);
        let id = m.get("id").or_else(|| o.get("uuid")).and_then(Value::as_str).unwrap_or("");
        let req = o.get("requestId").and_then(Value::as_str).unwrap_or("");
        events.push(Event::new(
            parse_ts(o.get("timestamp")),
            model.to_string(),
            u(us, "input_tokens"),
            u(us, "output_tokens"),
            u(us, "cache_read_input_tokens"),
            cw5,
            cw1h,
            reasoning,
            format!("c:{id}:{req}"),
        ));
    }
    let project = cwd.as_deref().and_then(basename);
    let path_s = file.to_string_lossy();
    let is_sub = path_s.contains("/subagents/") || path_s.contains("\\subagents\\");
    let session = events.last().filter(|_| !is_sub).map(|l| {
        static SMALL_CTX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let small = SMALL_CTX.get_or_init(|| regex::Regex::new(r"haiku-4|sonnet-4-[0-5]|opus-4-[0-5]|claude-3").unwrap()).is_match(&l.1);
        Session {
            id: None,
            project: project.clone(),
            title: title.clone(),
            last_ts: l.0,
            model: l.1.clone(),
            context: l.2 + l.4 + l.5 + l.6,
            context_window: Some(if small { 200_000 } else { 1_000_000 }),
            calls: events.len(),
            tools: tools.clone(),
            usage: Default::default(),
            branch: branch.clone(),
        }
    });
    Ok(Parsed { events, meta: Meta { project, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_usage_project_and_synthetic() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("s.jsonl");
        let line = |id: &str, model: &str, usage: Value| serde_json::json!({"type":"assistant","timestamp":"2026-11-30T10:00:00Z","requestId":format!("r{id}"),"cwd":"C:\\code\\my-app","message":{"id":id,"model":model,"usage":usage}}).to_string();
        let text = [
            serde_json::json!({"type":"user","cwd":"C:\\code\\my-app"}).to_string(),
            line("m1", "claude-opus-5-5", serde_json::json!({"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":1000,"cache_creation":{"ephemeral_5m_input_tokens":5,"ephemeral_1h_input_tokens":50},"output_tokens_details":{"thinking_tokens":7}})),
            line("m2", "<synthetic>", serde_json::json!({"input_tokens":1,"output_tokens":1})),
            "not json".into(),
        ]
        .join("\n");
        fs::write(&f, text).unwrap();
        let p = parse_claude(&f).unwrap();
        assert_eq!(p.events.len(), 1);
        let e = &p.events[0];
        assert_eq!(e.0, chrono::DateTime::parse_from_rfc3339("2026-11-30T10:00:00Z").unwrap().timestamp_millis());
        assert_eq!((e.1.as_str(), e.2, e.3, e.4, e.5, e.6, e.7), ("claude-opus-5-5", 10, 20, 1000, 5, 50, 7));
        assert_eq!(e.8, "c:m1:rm1");
        assert_eq!(p.meta.project.as_deref(), Some("my-app"));
        assert_eq!(p.meta.session.unwrap().context_window, Some(1_000_000));
    }

    #[test]
    fn claude_counts_tool_calls_once() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("s.jsonl");
        let line = |content: Value| serde_json::json!({"type":"assistant","timestamp":"2026-11-30T10:00:00Z","requestId":"r1","message":{"id":"m1","model":"claude-opus-5-5","content":content,"usage":{"input_tokens":1,"output_tokens":1}}}).to_string();
        let text = [
            line(serde_json::json!([{"type":"text","text":"hi"}])),
            line(serde_json::json!([{"type":"tool_use","id":"t1","name":"Edit"},{"type":"tool_use","id":"t2","name":"Bash"}])),
            line(serde_json::json!([{"type":"tool_use","id":"t1","name":"Edit"},{"type":"tool_use","id":"t3","name":"Task"}])),
        ]
        .join("\n");
        fs::write(&f, text).unwrap();
        let t = parse_claude(&f).unwrap().meta.session.unwrap().tools;
        assert_eq!(t.into_iter().collect::<Vec<_>>(), vec![("Bash".into(), 1), ("Edit".into(), 1), ("Task".into(), 1)]);
    }
}
