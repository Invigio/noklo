//! Factory Droid: <root>/<session>.settings.json (cumulative token totals, rewritten in place) + <root>/<session>.jsonl (transcript).
//!
//! Field map (sources: tokscale `crates/tokscale-core/src/sessions/droid.rs`, ccusage `rust/adapters/droid/src/{paths,parser,loader}.rs`):
//! - Roots: `$DROID_SESSIONS_DIR` (ccusage; one or a comma-separated list) else `~/.factory/sessions`. Every `*.settings.json` below a
//!   root is a session (recursive, as ccusage); its sibling `<id>.jsonl` is the transcript. Only the settings file is listed.
//! - Totals: `tokenUsage {inputTokens, outputTokens, cacheCreationTokens, cacheReadTokens, thinkingTokens}`. They are cumulative and
//!   rewritten in place, so each parse yields the whole session. `thinkingTokens` comes on top of `outputTokens` (tokscale, ccusage): output = outputTokens +
//!   thinkingTokens (billed as output) and reasoning = thinkingTokens, an informational subset. No tokens at all = no event.
//! - The transcript records no counts, only when each assistant reply happened. As tokscale does, the totals are spread over the
//!   assistant replies: input, cache read and cache write by the conversation standing before the reply (bytes since the last
//!   `compaction_state`), output and reasoning by the reply's own bytes; the last reply takes the rounding so the parts sum exactly
//!   to the totals. When any reply names `message.modelId` only those replies count (tool echoes are assistant rows without one).
//!   Past 1024 replies neighbours of one model are folded together (tokscale also coalesces; its window search is not copied).
//! - No usable transcript (missing, no dated reply): one event for the whole session at the settings file's mtime, never earlier than
//!   `providerLockTimestamp` (tokscale; ccusage uses the lock time alone, which leaves a long-running session looking idle).
//! - Model: the reply's own `message.modelId`, else `settings.model`. A router label (`auto`, `agent_review`) is replaced by
//!   `effectiveFactoryRouterModel.modelId`, else the `Model:` reminder in the transcript, else kept. Names are normalised as tokscale
//!   does: `custom:` and `[..]` parts removed, lower-cased, spaces and dots to `-`. No model at all: `<providerLock>-unknown`.
//! - Session id = the file name without `.settings.json`; no project is recorded anywhere (both sources leave it empty).
//! - Dedupe keys are `droid:<session>:<reply index>` (`droid:<session>:total` without a transcript): they depend on the session and
//!   the reply's position only, so a growing session keeps its earlier keys and is never counted twice. The file mtime is not in a key.

use super::*;

fn roots_from(dir: Option<&str>, home: &Path) -> Vec<PathBuf> {
    match dir.filter(|s| !s.trim().is_empty()) {
        Some(d) => d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect(),
        None => vec![home.join(".factory").join("sessions")],
    }
}

fn roots() -> Vec<PathBuf> {
    roots_from(std::env::var("DROID_SESSIONS_DIR").ok().as_deref(), &home())
}

fn transcript_of(settings: &Path) -> Option<PathBuf> {
    let name = settings.file_name()?.to_str()?.strip_suffix(".settings.json")?;
    Some(settings.with_file_name(format!("{name}.jsonl")))
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        walk(r, &|n| n.ends_with(".settings.json"), &mut acc);
    }
    acc.sort();
    acc.dedup();
    acc.into_iter()
        .map(|f| {
            let mut watched = vec![f.clone()];
            watched.extend(transcript_of(&f));
            FileRef { app: "droid", sig: sig(&watched), file: f, min_interval_ms: 0 }
        })
        .collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r, true)).collect()
}

const MAX_TURNS: usize = 1024;
const ROUTING_LABELS: [&str; 2] = ["auto", "agent_review"];

/// "custom:Claude-Opus-4.5-[Anthropic]-0" -> "claude-opus-4-5-0".
fn normalize(model: &str) -> String {
    let m = model.strip_prefix("custom:").unwrap_or(model);
    let mut out = String::new();
    let mut depth = 0u32;
    for c in m.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(if c == '.' || c.is_whitespace() { '-' } else { c.to_ascii_lowercase() }),
            _ => {}
        }
    }
    let mut r = String::new();
    for c in out.trim_end_matches('-').chars() {
        if !(c == '-' && r.ends_with('-')) {
            r.push(c);
        }
    }
    r.trim_start_matches('-').to_string()
}

fn is_routing(normalized: &str) -> bool {
    ROUTING_LABELS.contains(&normalized)
}

fn concrete(raw: &str) -> Option<String> {
    let n = normalize(raw);
    (!n.is_empty() && !is_routing(&n)).then_some(n)
}

fn count(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0).max(0) as u64
}

fn mtime(file: &Path) -> i64 {
    fs::metadata(file).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// RFC 3339 text, or epoch seconds / milliseconds.
fn time_of(v: &Value) -> i64 {
    match v {
        Value::String(_) => parse_ts(Some(v)),
        Value::Number(n) => n.as_f64().map(|f| if f < 1e11 { (f * 1000.0) as i64 } else { f as i64 }).unwrap_or(0),
        _ => 0,
    }
}

/// `Model: Claude Opus 4.5 [Anthropic]` system reminder, first 500 lines of the transcript.
fn model_from_transcript(file: &Path) -> Option<String> {
    let bytes = fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines().take(500) {
        if let Some(pos) = line.find("Model:") {
            let name: String = line[pos + 6..].chars().take_while(|c| !matches!(c, '[' | '\\' | '"')).collect();
            if !name.trim().is_empty() {
                return Some(name.trim().to_string());
            }
        }
    }
    None
}

fn session_model(settings: &Value, transcript: &Path) -> String {
    let own = settings.get("model").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    match own {
        Some(raw) if concrete(raw).is_some() => normalize(raw),
        _ => settings
            .pointer("/effectiveFactoryRouterModel/modelId")
            .and_then(Value::as_str)
            .and_then(concrete)
            .or_else(|| model_from_transcript(transcript).as_deref().and_then(concrete))
            .or_else(|| own.map(normalize).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| {
                let p = settings.get("providerLock").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("unknown");
                match p.to_lowercase().as_str() {
                    "anthropic" => "claude-unknown".to_string(),
                    "openai" => "gpt-unknown".to_string(),
                    "google" => "gemini-unknown".to_string(),
                    "xai" => "grok-unknown".to_string(),
                    other => format!("{other}-unknown"),
                }
            }),
    }
}

struct Turn {
    ts: i64,
    /// What the call had to read (context standing before it) and what it wrote (its own bytes).
    read_w: u128,
    write_w: u128,
    replies: usize,
    model: Option<String>,
}

fn turns_of(transcript: &Path) -> Vec<Turn> {
    let Ok(bytes) = fs::read(transcript) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut turns = Vec::new();
    let mut context: u128 = 0;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let size = line.len() as u128;
        let Ok(rec) = serde_json::from_str::<Value>(line) else {
            if line.starts_with('{') && line.ends_with('}') {
                context += size; // a malformed but complete line still sat in the conversation
            }
            continue; // (a cut-off last line is not part of it yet)
        };
        if rec.get("type").and_then(Value::as_str) == Some("compaction_state") {
            context = size;
            continue;
        }
        let read = context;
        context += size;
        let msg = rec.get("message");
        if rec.get("type").and_then(Value::as_str) != Some("message") || msg.and_then(|m| m.get("role")).and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let ts = rec.get("timestamp").map(time_of).unwrap_or(0);
        if ts <= 0 {
            continue;
        }
        let model = msg.and_then(|m| m.get("modelId")).and_then(Value::as_str).and_then(concrete);
        turns.push(Turn { ts, read_w: read.max(1), write_w: size.max(1), replies: 1, model });
    }
    // Real model calls carry a modelId; the other assistant rows are tool echoes that must not take a share.
    if turns.iter().any(|t| t.model.is_some()) {
        turns.retain(|t| t.model.is_some());
    }
    coalesce(turns)
}

/// At most about `MAX_TURNS` records: neighbouring replies of one model are folded; weights and reply counts are summed.
fn coalesce(turns: Vec<Turn>) -> Vec<Turn> {
    if turns.len() <= MAX_TURNS {
        return turns;
    }
    let chunk = turns.len().div_ceil(MAX_TURNS);
    let mut out: Vec<Turn> = Vec::new();
    let mut run = 0usize;
    for t in turns {
        let joins = out.last().is_some_and(|l| l.model == t.model && run < chunk);
        if joins {
            let l = out.last_mut().unwrap();
            l.ts = l.ts.max(t.ts);
            l.read_w += t.read_w;
            l.write_w += t.write_w;
            l.replies += t.replies;
            run += 1;
        } else {
            out.push(t);
            run = 1;
        }
    }
    out
}

/// `total` split by `weights`; each part is the difference of two running shares, so the parts sum to `total` exactly.
fn apportion(total: u64, weights: &[u128]) -> Vec<u64> {
    let all: u128 = weights.iter().sum();
    if all == 0 {
        return vec![0; weights.len()];
    }
    let (mut seen, mut given) = (0u128, 0u64);
    weights
        .iter()
        .map(|w| {
            seen += w;
            let upto = (total as u128 * seen / all) as u64;
            let part = upto - given;
            given = upto;
            part
        })
        .collect()
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let s: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    let sid = file.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".settings.json")).filter(|n| !n.is_empty()).unwrap_or("unknown").to_string();
    let empty = Parsed::default();
    let Some(u) = s.get("tokenUsage").filter(|u| u.is_object()) else { return Ok(empty) };
    let (input, output, cw, cr, think) = (count(u, "inputTokens"), count(u, "outputTokens"), count(u, "cacheCreationTokens"), count(u, "cacheReadTokens"), count(u, "thinkingTokens"));
    if input + output + cw + cr + think == 0 {
        return Ok(empty);
    }
    let transcript = transcript_of(file).unwrap_or_else(|| file.to_path_buf());
    let model = session_model(&s, &transcript);
    let turns = turns_of(&transcript);
    let events: Vec<Event> = if turns.is_empty() {
        let lock = s.get("providerLockTimestamp").map(time_of).filter(|t| *t > 0);
        let ts = match (mtime(file), lock) {
            (m, Some(l)) if m > 0 => m.max(l),
            (m, None) if m > 0 => m,
            (_, Some(l)) => l,
            _ => chrono::Utc::now().timestamp_millis(),
        };
        vec![Event::new(ts, model.clone(), input, output + think, cr, cw, 0, think, format!("droid:{sid}:total"))]
    } else {
        let reads: Vec<u128> = turns.iter().map(|t| t.read_w).collect();
        let writes: Vec<u128> = turns.iter().map(|t| t.write_w).collect();
        let (i, cr, cw) = (apportion(input, &reads), apportion(cr, &reads), apportion(cw, &reads));
        let (o, r) = (apportion(output, &writes), apportion(think, &writes)); // output below = o + r: thinking is billed as output
        turns
            .iter()
            .enumerate()
            .map(|(n, t)| Event::new(t.ts, t.model.clone().unwrap_or_else(|| model.clone()), i[n], o[n] + r[n], cr[n], cw[n], 0, r[n], format!("droid:{sid}:{n}")))
            .collect()
    };
    let calls = if turns.is_empty() { 1 } else { turns.iter().map(|t| t.replies).sum() };
    let session = events.iter().max_by_key(|e| e.0).map(|l| Session { tools: Default::default(), id: Some(sid), project: None, title: None, last_ts: l.0, model: l.1.clone(), context: 0, context_window: None, calls, usage: Default::default(), branch: None });
    Ok(Parsed { events, meta: Meta { project: None, session, codex_limits: None, sessions: Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("droid")
    }
    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn parsed(name: &str) -> Parsed {
        let f = files_in(&[root()]).into_iter().find(|f| f.file.ends_with(name)).unwrap_or_else(|| panic!("{name} not listed"));
        parse(&f.file).unwrap()
    }
    fn sum(p: &Parsed, f: fn(&Event) -> u64) -> u64 {
        p.events.iter().map(f).sum()
    }

    #[test]
    fn droid_totals() {
        // the transcript only spreads the settings totals over replies: nothing is lost or added
        let p = parsed("s1.settings.json");
        assert_eq!(p.events.len(), 3);
        assert_eq!((sum(&p, |e| e.2), sum(&p, |e| e.3), sum(&p, |e| e.4), sum(&p, |e| e.5), sum(&p, |e| e.6), sum(&p, |e| e.7)), (1000, 460, 3000, 200, 0, 60));
        let q = parsed("s2.settings.json");
        assert_eq!(q.events.len(), 1);
        assert_eq!((q.events[0].2, q.events[0].3, q.events[0].4, q.events[0].5, q.events[0].7), (50, 15, 100, 0, 5));
        assert!(parsed("s4.settings.json").events.is_empty(), "no tokens, no event");
    }

    #[test]
    fn droid_models_and_times() {
        let p = parsed("s1.settings.json");
        let m: Vec<&str> = p.events.iter().map(|e| e.1.as_str()).collect();
        assert_eq!(m, ["claude-opus-4-5-0", "claude-opus-4-5-0", "gpt-5"]);
        let t: Vec<i64> = p.events.iter().map(|e| e.0).collect();
        assert_eq!(t, [ms("2026-11-30T10:00:05Z"), ms("2026-11-30T10:01:30Z"), ms("2026-11-30T10:05:00Z")], "the cut-off 10:06 line is ignored");
        assert_eq!(parsed("s2.settings.json").events[0].1, "gemini-2-5-pro");
        assert_eq!(parsed("s3.settings.json").events[0].1, "glm-4-6", "router label replaced by the model it routed to");
    }

    #[test]
    fn droid_projects_and_sessions() {
        let p = parsed("s1.settings.json");
        let s = p.meta.session.unwrap();
        assert_eq!((s.id.as_deref(), s.model.as_str(), s.calls, s.last_ts), (Some("s1"), "gpt-5", 3, ms("2026-11-30T10:05:00Z")));
        assert_eq!(p.meta.project, None);
        assert_eq!(parsed("s2.settings.json").meta.session.unwrap().id.as_deref(), Some("s2"));
    }

    #[test]
    fn droid_keys_are_stable_while_a_session_grows() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["s1.settings.json", "s1.jsonl"] {
            std::fs::copy(root().join(n), dir.path().join(n)).unwrap();
        }
        let f = dir.path().join("s1.settings.json");
        let before = parse(&f).unwrap();
        // the session grows: one more reply and bigger totals, written in place
        let mut t = std::fs::read_to_string(dir.path().join("s1.jsonl")).unwrap();
        t.push_str("{\"type\":\"message\",\"timestamp\":\"2026-11-30T11:00:00.000Z\",\"message\":{\"role\":\"assistant\",\"modelId\":\"gpt-5\",\"content\":[]}}\n");
        std::fs::write(dir.path().join("s1.jsonl"), t).unwrap();
        let s = std::fs::read_to_string(&f).unwrap().replace("\"inputTokens\": 1000", "\"inputTokens\": 1600");
        std::fs::write(&f, s).unwrap();
        let after = parse(&f).unwrap();
        let keys = |p: &Parsed| p.events.iter().map(|e| e.8.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&before), ["droid:s1:0", "droid:s1:1", "droid:s1:2"]);
        assert_eq!(keys(&after)[..3], keys(&before)[..], "earlier replies keep their keys, so nothing is counted twice");
        assert_eq!(after.events.len(), 4);
        assert_eq!(sum(&after, |e| e.2), 1600);
    }

    #[test]
    fn droid_no_transcript_key_does_not_depend_on_mtime() {
        let p = parsed("s2.settings.json");
        assert_eq!(p.events[0].8, "droid:s2:total");
        assert!(p.events[0].0 > 0);
    }

    #[test]
    fn droid_partial_last_line() {
        assert_eq!(parsed("s1.settings.json").events.len(), 3);
    }

    #[test]
    fn droid_missing_dir_is_empty() {
        assert!(files_in(&[root().join("nope")]).is_empty());
        assert!(files_in(&[]).is_empty());
        let l = files_in(&[root()]);
        assert_eq!(l.len(), 4, "only *.settings.json are listed");
        assert!(l.iter().all(|f| f.file.to_string_lossy().ends_with(".settings.json") && f.sig.contains(':')));
    }

    #[test]
    fn droid_env_roots() {
        let h = Path::new("/h");
        assert_eq!(roots_from(None, h), vec![h.join(".factory").join("sessions")]);
        assert_eq!(roots_from(Some("/a, /b"), h), vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }

    #[test]
    fn droid_apportion_is_exact() {
        assert_eq!(apportion(1000, &[1, 2, 3]).iter().sum::<u64>(), 1000);
        assert_eq!(apportion(5, &[]), Vec::<u64>::new());
    }
}
