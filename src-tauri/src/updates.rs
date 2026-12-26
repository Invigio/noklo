//! "Is there a newer version?": reads the public list of releases of the app's GitHub repository (no account,
//! nothing about you is sent beyond a plain request) and compares version numbers.

use serde_json::{json, Value};
use std::cmp::Ordering;

/// owner/name of the repository whose releases are checked.
pub const REPO: &str = "Invigio/tallyo";

/// "v0.2.0-beta.1" -> (0, 2, 0, Some("beta.1")). None for anything that isn't a version.
fn parse(v: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (v, None),
    };
    let core = core.split('+').next()?;
    let mut it = core.split('.').map(|x| x.parse::<u64>());
    let (a, b, c) = (it.next()?.ok()?, it.next().unwrap_or(Ok(0)).ok()?, it.next().unwrap_or(Ok(0)).ok()?);
    Some((a, b, c, pre))
}

/// Semantic-version order: 0.2.0-beta < 0.2.0-beta.2 < 0.2.0 < 0.2.1.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (Some(x), Some(y)) = (parse(a), parse(b)) else { return Ordering::Equal };
    (x.0, x.1, x.2).cmp(&(y.0, y.1, y.2)).then_with(|| match (&x.3, &y.3) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(p), Some(q)) => {
            let (ps, qs): (Vec<&str>, Vec<&str>) = (p.split('.').collect(), q.split('.').collect());
            for (i, j) in ps.iter().zip(qs.iter()) {
                let o = match (i.parse::<u64>(), j.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => i.cmp(j),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
            ps.len().cmp(&qs.len())
        }
    })
}

/// The newest published release (betas included, drafts not) out of the GitHub API answer.
pub fn newest(releases: &Value) -> Option<(String, String)> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r.get("draft").and_then(Value::as_bool) != Some(true))
        .filter_map(|r| Some((r.get("tag_name")?.as_str()?.to_string(), r.get("html_url").and_then(Value::as_str).unwrap_or("").to_string())))
        .filter(|(tag, _)| parse(tag).is_some())
        .max_by(|a, b| compare(&a.0, &b.0))
}

/// Asks GitHub and says whether a release newer than `current` exists.
pub fn check(current: &str) -> Value {
    let now = crate::prices::now_ms();
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let res = crate::prices::http().get(&url).set("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string()));
    match res {
        Ok(v) => match newest(&v) {
            Some((tag, html)) => {
                let prefix = format!("https://github.com/{REPO}/");
                let safe_url = if html.starts_with(&prefix) { html } else { String::new() };
                json!({ "checkedAt": now, "current": current, "latest": tag.trim_start_matches('v'), "url": safe_url, "available": compare(&tag, current) == Ordering::Greater })
            }
            None => json!({ "checkedAt": now, "current": current, "available": false }),
        },
        Err(e) => json!({ "checkedAt": now, "current": current, "available": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_order() {
        assert_eq!(compare("v0.2.0", "0.1.0"), Ordering::Greater);
        assert_eq!(compare("0.2.0-beta", "0.2.0"), Ordering::Less);
        assert_eq!(compare("0.2.0-beta.2", "0.2.0-beta.10"), Ordering::Less);
        assert_eq!(compare("0.2.0-beta", "0.2.0-beta.1"), Ordering::Less);
        assert_eq!(compare("1.0", "0.9.9"), Ordering::Greater);
        assert_eq!(compare("v0.1.0", "0.1.0"), Ordering::Equal);
    }
    #[test]
    fn newest_skips_drafts_and_junk() {
        let v = json!([
            { "tag_name": "v0.3.0", "draft": true, "html_url": "d" },
            { "tag_name": "v0.2.0", "draft": false, "html_url": "a" },
            { "tag_name": "nightly", "draft": false, "html_url": "n" },
            { "tag_name": "v0.2.1-beta", "draft": false, "prerelease": true, "html_url": "b" },
            { "tag_name": "v0.1.0", "draft": false, "html_url": "c" }
        ]);
        assert_eq!(newest(&v), Some(("v0.2.1-beta".into(), "b".into())));
    }
}
