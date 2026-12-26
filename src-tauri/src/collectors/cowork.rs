//! Claude Desktop (Cowork / local agent mode):
//! `<Claude app data>/local-agent-mode-sessions/**/local_<id>/.claude/projects/**/*.jsonl`
//!
//! Explicitly skips `audit.jsonl`, `uploads/`, `outputs/`, and `.audit-key`.

use super::claude::parse_claude;
use super::*;
use std::collections::HashSet;

fn roots_from(env_override: Option<&str>, data_dir: Option<&Path>, data_local: Option<&Path>, config_dir: Option<&Path>, home: &Path) -> Vec<PathBuf> {
    if let Some(d) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
        return d.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    }
    let mut v = Vec::new();
    for base in [data_dir, data_local, config_dir].into_iter().flatten() {
        v.push(base.join("Claude").join("local-agent-mode-sessions"));
        v.push(base.join("Claude-3p").join("local-agent-mode-sessions"));
    }
    v.push(home.join("Library").join("Application Support").join("Claude").join("local-agent-mode-sessions"));
    v.push(home.join("Library").join("Application Support").join("Claude-3p").join("local-agent-mode-sessions"));
    v.push(home.join(".config").join("Claude").join("local-agent-mode-sessions"));
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

fn roots() -> Vec<PathBuf> {
    roots_from(
        std::env::var("CLAUDE_DESKTOP_DATA_DIR").ok().as_deref(),
        dirs::data_dir().as_deref(),
        dirs::data_local_dir().as_deref(),
        dirs::config_dir().as_deref(),
        &home(),
    )
}

fn is_cowork_transcript(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('\\', "/");
    s.ends_with(".jsonl") && s.contains("/.claude/projects/") && !s.ends_with("/audit.jsonl")
}

fn files_in(roots: &[PathBuf]) -> Vec<FileRef> {
    let mut acc = Vec::new();
    for r in roots {
        walk(r, &|n| n.ends_with(".jsonl") && n != "audit.jsonl", &mut acc);
    }
    acc.retain(|p| is_cowork_transcript(&p.clone()));
    acc.sort();
    acc.dedup();
    acc.into_iter().map(|f| FileRef { app: "cowork", sig: sig(std::slice::from_ref(&f)), file: f, min_interval_ms: 0 }).collect()
}

pub fn files() -> Vec<FileRef> {
    files_in(&roots())
}

pub fn watch() -> Vec<(PathBuf, bool)> {
    roots().into_iter().map(|r| (r, true)).collect()
}

/// Looks for `local_<uuid>.json` beside an ancestor `local_<uuid>` session directory to enrich title / cwd.
fn manifest_meta(file: &Path) -> (Option<String>, Option<String>) {
    for anc in file.ancestors() {
        let Some(name) = anc.file_name().and_then(|n| n.to_str()) else { continue };
        if name.starts_with("local_") && anc.is_dir() {
            let manifest = anc.with_file_name(format!("{name}.json"));
            if let Ok(bytes) = fs::read(manifest) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    let title = v.get("title").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                    let project = v.get("cwd").and_then(Value::as_str).and_then(basename);
                    return (title, project);
                }
            }
            break;
        }
    }
    (None, None)
}

pub fn parse(file: &Path) -> Result<Parsed, String> {
    let mut parsed = parse_claude(file)?;
    // Namespace dedupe keys under cowork: so a transcript never collides with CLI keys.
    for e in &mut parsed.events {
        e.8 = format!("cowork:{}", e.8);
    }
    let (m_title, m_proj) = manifest_meta(file);
    if parsed.meta.project.is_none() {
        parsed.meta.project = m_proj.clone();
    }
    if let Some(s) = parsed.meta.session.as_mut() {
        if s.title.is_none() {
            s.title = m_title;
        }
        if s.project.is_none() {
            s.project = m_proj;
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cowork_reads_embedded_transcript_and_skips_audit() {
        let dir = tempfile::tempdir().unwrap();
        let sess_dir = dir.path().join("org").join("user").join("local_abc");
        let proj_dir = sess_dir.join(".claude").join("projects").join("-proj");
        fs::create_dir_all(&proj_dir).unwrap();
        fs::write(sess_dir.with_file_name("local_abc.json"), r#"{"title":"Desktop review","cwd":"/work/repo"}"#).unwrap();
        fs::write(sess_dir.join("audit.jsonl"), r#"{"type":"assistant","message":{"id":"x","model":"claude-opus-5-5","usage":{"input_tokens":999,"output_tokens":999}}}"#).unwrap();
        let tr = proj_dir.join("cli1.jsonl");
        fs::write(
            &tr,
            serde_json::json!({"type":"assistant","timestamp":"2026-12-01T10:00:00Z","requestId":"r1","message":{"id":"m1","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":200}}}).to_string(),
        )
        .unwrap();

        let listed = files_in(&[dir.path().to_path_buf()]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].app, "cowork");
        let p = parse(&listed[0].file).unwrap();
        assert_eq!(p.events.len(), 1);
        assert!(p.events[0].8.starts_with("cowork:"));
        assert_eq!(p.meta.project.as_deref(), Some("repo"));
        assert_eq!(p.meta.session.unwrap().title.as_deref(), Some("Desktop review"));
    }
}
