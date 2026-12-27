//! "Is there a newer version?": reads the public list of releases of the app's GitHub repository (no account,
//! nothing about you is sent beyond a plain request), compares version numbers, and supports verified one-click
//! updates for both installer builds (NSIS, AppImage, macOS .app) and Windows portable ZIP builds.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// owner/name of the repository whose releases are checked.
pub const REPO: &str = "Invigio/noklo";
const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: usize = 128 * 1024 * 1024;

/// How the running binary is installed, which determines how a one-click update applies itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum InstallKind {
    PortableWindows,
    NsisWindows,
    AppImageLinux,
    MacApp,
    External,
}

impl InstallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallKind::PortableWindows => "portable-windows",
            InstallKind::NsisWindows => "nsis-windows",
            InstallKind::AppImageLinux => "appimage-linux",
            InstallKind::MacApp => "mac-app",
            InstallKind::External => "external",
        }
    }

    pub fn can_install(self) -> bool {
        !matches!(self, InstallKind::External)
    }
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".noklo-write-probe-{}", std::process::id()));
    let ok = fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
    if ok {
        let _ = fs::remove_file(&probe);
    }
    ok
}

pub fn detect_install_kind() -> InstallKind {
    if crate::demo::on() {
        return InstallKind::External;
    }
    let Ok(exe) = std::env::current_exe() else { return InstallKind::External };
    #[cfg(target_os = "windows")]
    {
        let Some(dir) = exe.parent() else { return InstallKind::External };
        let path_low = dir.to_string_lossy().to_lowercase();
        let in_programs = path_low.contains("\\program files\\") || path_low.contains("\\program files (x86)\\") || path_low.contains("\\appdata\\local\\programs\\");
        if dir.join("uninstall.exe").exists() || in_programs {
            return InstallKind::NsisWindows;
        }
        if dir_is_writable(dir) {
            return InstallKind::PortableWindows;
        }
        let _ = exe;
        InstallKind::External
    }
    #[cfg(target_os = "linux")]
    {
        let _ = exe;
        if std::env::var_os("APPIMAGE").map(PathBuf::from).is_some_and(|ai| ai.is_file() && ai.parent().is_some_and(dir_is_writable)) {
            return InstallKind::AppImageLinux;
        }
        InstallKind::External
    }
    #[cfg(target_os = "macos")]
    {
        // .../Parent/Noklo.app/Contents/MacOS/noklo
        let app_dir = exe.parent().and_then(Path::parent).and_then(Path::parent);
        if app_dir.is_some_and(|app| app.extension().and_then(|e| e.to_str()) == Some("app") && app.parent().is_some_and(dir_is_writable)) {
            return InstallKind::MacApp;
        }
        InstallKind::External
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = exe;
        InstallKind::External
    }
}

/// Removes stale `*.old` binaries left next to the executable after a Windows portable self-update.
pub fn cleanup_old_binaries() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    let mut names = vec![
        "Noklo.exe.old".to_string(),
        "noklo-cli.exe.old".to_string(),
        "Tallyo.exe.old".to_string(),
        "tallyo-cli.exe.old".to_string(),
    ];
    if let Some(n) = exe.file_name().and_then(|n| n.to_str()) {
        names.push(format!("{n}.old"));
    }
    for name in names {
        let p = dir.join(name);
        if p.is_file() {
            let _ = fs::remove_file(&p);
        }
    }
}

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
#[cfg(test)]
pub fn newest(releases: &Value) -> Option<(String, String)> {
    newest_release(releases).map(|r| {
        let tag = r.get("tag_name").and_then(Value::as_str).unwrap_or("").to_string();
        let html = r.get("html_url").and_then(Value::as_str).unwrap_or("").to_string();
        (tag, html)
    })
}

fn newest_release(releases: &Value) -> Option<&Value> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r.get("draft").and_then(Value::as_bool) != Some(true))
        .filter(|r| r.get("tag_name").and_then(Value::as_str).is_some_and(|t| parse(t).is_some()))
        .max_by(|a, b| compare(a["tag_name"].as_str().unwrap_or(""), b["tag_name"].as_str().unwrap_or("")))
}

fn download_prefix() -> String {
    format!("https://github.com/{REPO}/releases/download/")
}

fn safe_download_url(url: &str) -> Option<String> {
    let prefix = download_prefix();
    (url.starts_with(&prefix) && !url.chars().any(char::is_control)).then(|| url.to_string())
}

fn arch_label() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    }
}

fn os_label() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

struct MatchedAssets {
    asset_name: String,
    asset_url: String,
    sha256_url: String,
    sig_url: Option<String>,
}

fn resolve_assets(release: &Value, version: &str, kind: InstallKind) -> Option<MatchedAssets> {
    if !kind.can_install() {
        return None;
    }
    let assets = release.get("assets")?.as_array()?;
    let arch = arch_label();
    let v = version.trim_start_matches(['v', 'V']);
    let find = |pred: &dyn Fn(&str) -> bool| -> Option<(String, String)> {
        assets.iter().find_map(|a| {
            let name = a.get("name")?.as_str()?;
            let url = safe_download_url(a.get("browser_download_url")?.as_str()?)?;
            pred(name).then(|| (name.to_string(), url))
        })
    };
    let (asset_name, asset_url) = match kind {
        InstallKind::PortableWindows => {
            let direct = format!("Noklo-{v}-windows-{arch}.exe");
            let legacy = format!("Noklo-{v}-windows-{arch}-portable.zip");
            find(&|n| n.eq_ignore_ascii_case(&direct))
                .or_else(|| find(&|n| n.eq_ignore_ascii_case(&legacy)))?
        }
        InstallKind::NsisWindows => {
            let suf = format!("_{arch}-setup.exe");
            find(&|n| n.to_lowercase().ends_with(&suf))?
        }
        InstallKind::MacApp => {
            let direct = format!("Noklo-{v}-macos-{arch}.zip");
            let legacy = format!("Noklo-{v}-macos-{arch}-portable.zip");
            find(&|n| n.eq_ignore_ascii_case(&direct))
                .or_else(|| find(&|n| n.eq_ignore_ascii_case(&legacy)))?
        }
        InstallKind::AppImageLinux => {
            let direct = format!("Noklo-{v}-linux-{arch}.AppImage");
            let legacy = format!("Noklo-{v}-linux-{arch}-portable.AppImage");
            find(&|n| n.eq_ignore_ascii_case(&direct))
                .or_else(|| find(&|n| n.eq_ignore_ascii_case(&legacy)))?
        }
        InstallKind::External => return None,
    };
    let legacy_sums = format!("SHA256SUMS-{}-{arch}.txt", os_label());
    let (_, sha256_url) = find(&|n| n == "SHA256SUMS.txt").or_else(|| find(&|n| n == legacy_sums))?;
    let sig_name = format!("{asset_name}.sig");
    let sig_url = find(&|n| n == sig_name).map(|(_, u)| u);
    Some(MatchedAssets { asset_name, asset_url, sha256_url, sig_url })
}

/// Parses GNU (`<hash>  <file>`) and BSD/binary (`<hash> *<file>`) lines in `SHA256SUMS*.txt`.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    let want = filename.trim_start_matches("./");
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, rest)) = line.split_once(char::is_whitespace) else { continue };
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let name = rest.trim().trim_start_matches('*').trim_start_matches("./");
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        if name.eq_ignore_ascii_case(want) || base.eq_ignore_ascii_case(want) {
            return Some(hash);
        }
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Extracts one entry (by exact name or basename) from a ZIP archive using its Central Directory.
/// Supports compression method 0 (Store) and 8 (Deflate). Rejects traversal paths and oversized entries.
pub fn extract_zip_entry(zip_bytes: &[u8], wanted_filename: &str, max_out: usize) -> Result<Vec<u8>, String> {
    let rd_u16 = |off: usize| -> Result<u16, String> {
        let b = zip_bytes.get(off..off + 2).ok_or("zip truncated")?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    };
    let rd_u32 = |off: usize| -> Result<u32, String> {
        let b = zip_bytes.get(off..off + 4).ok_or("zip truncated")?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if zip_bytes.len() < 22 {
        return Err("zip too small".into());
    }
    let min_pos = zip_bytes.len().saturating_sub(22 + 65_535);
    let mut eocd = None;
    let mut i = zip_bytes.len() - 22;
    loop {
        if zip_bytes.get(i..i + 4) == Some(&[0x50, 0x4b, 0x05, 0x06]) {
            eocd = Some(i);
            break;
        }
        if i == min_pos {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or("zip central directory not found")?;
    let count = rd_u16(eocd + 10)? as usize;
    let cd_size = rd_u32(eocd + 12)? as usize;
    let cd_off = rd_u32(eocd + 16)? as usize;
    let cd_end = cd_off.checked_add(cd_size).filter(|&e| e <= zip_bytes.len()).ok_or("zip central directory out of bounds")?;
    let mut pos = cd_off;
    for _ in 0..count {
        if pos + 46 > cd_end || zip_bytes.get(pos..pos + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err("zip central directory entry corrupt".into());
        }
        let method = rd_u16(pos + 10)?;
        let comp_size = rd_u32(pos + 20)? as usize;
        let uncomp_size = rd_u32(pos + 24)? as usize;
        let name_len = rd_u16(pos + 28)? as usize;
        let extra_len = rd_u16(pos + 30)? as usize;
        let comment_len = rd_u16(pos + 32)? as usize;
        let local_off = rd_u32(pos + 42)? as usize;
        let name_bytes = zip_bytes.get(pos + 46..pos + 46 + name_len).ok_or("zip entry name truncated")?;
        let name = std::str::from_utf8(name_bytes).unwrap_or("");
        pos = pos + 46 + name_len + extra_len + comment_len;
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            continue;
        }
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        if !name.eq_ignore_ascii_case(wanted_filename) && !base.eq_ignore_ascii_case(wanted_filename) {
            continue;
        }
        if uncomp_size > max_out {
            return Err(format!("{wanted_filename} exceeds size limit"));
        }
        if zip_bytes.get(local_off..local_off + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            return Err("zip local header corrupt".into());
        }
        let l_name_len = rd_u16(local_off + 26)? as usize;
        let l_extra_len = rd_u16(local_off + 28)? as usize;
        let data_start = local_off.checked_add(30 + l_name_len + l_extra_len).ok_or("zip offset overflow")?;
        let data_end = data_start.checked_add(comp_size).filter(|&e| e <= zip_bytes.len()).ok_or("zip data truncated")?;
        let raw = &zip_bytes[data_start..data_end];
        return match method {
            0 => {
                if raw.len() > max_out {
                    return Err(format!("{wanted_filename} exceeds size limit"));
                }
                Ok(raw.to_vec())
            }
            8 => {
                let mut out = Vec::with_capacity(uncomp_size.min(max_out));
                flate2::read::DeflateDecoder::new(raw).take(max_out as u64 + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
                if out.len() > max_out {
                    return Err(format!("{wanted_filename} exceeds size limit"));
                }
                Ok(out)
            }
            other => Err(format!("unsupported zip compression method {other}")),
        };
    }
    Err(format!("{wanted_filename} not found in archive"))
}

fn download_bytes(agent: &ureq::Agent, url: &str, max_bytes: u64, on_pct: &dyn Fn(u8)) -> Result<Vec<u8>, String> {
    if safe_download_url(url).is_none() {
        return Err("Refusing untrusted download URL".into());
    }
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = resp.header("Content-Length").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    if total > max_bytes {
        return Err("Download exceeds size limit".into());
    }
    let mut reader = resp.into_reader().take(max_bytes + 1);
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    let mut last_pct = 255u8;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 > max_bytes {
            return Err("Download exceeds size limit".into());
        }
        if let Some(pct) = (out.len() as u64 * 100).checked_div(total).map(|p| p.min(100) as u8) {
            if pct != last_pct {
                last_pct = pct;
                on_pct(pct);
            }
        }
    }
    Ok(out)
}

fn verify_optional_signature(agent: &ureq::Agent, data: &[u8], sig_url: Option<&str>) -> Result<(), String> {
    let Some(pubkey_hex) = option_env!("NOKLO_UPDATER_PUBKEY").map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let pubkey = decode_hex(pubkey_hex).filter(|b| b.len() == 32).ok_or("Invalid built-in updater public key")?;
    let sig_url = sig_url.ok_or("Release is missing required signature file")?;
    let sig_bytes_raw = download_bytes(agent, sig_url, 8192, &|_| {})?;
    let sig_bytes = if sig_bytes_raw.len() == 64 {
        sig_bytes_raw
    } else {
        let txt = std::str::from_utf8(&sig_bytes_raw).map_err(|_| "Invalid signature encoding")?;
        decode_hex(txt).filter(|b| b.len() == 64).ok_or("Invalid Ed25519 signature length")?
    };
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &pubkey)
        .verify(data, &sig_bytes)
        .map_err(|_| "Ed25519 signature verification failed".to_string())
}

/// Asks GitHub and says whether a release newer than `current` exists, plus self-update metadata when supported.
pub fn check(current: &str) -> Value {
    let now = crate::prices::now_ms();
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let res = crate::prices::http().get(&url).set("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string()));
    let kind = detect_install_kind();
    match res {
        Ok(v) => match newest_release(&v) {
            Some(rel) => {
                let tag = rel.get("tag_name").and_then(Value::as_str).unwrap_or("");
                let html = rel.get("html_url").and_then(Value::as_str).unwrap_or("");
                let prefix = format!("https://github.com/{REPO}/");
                let safe_url = if html.starts_with(&prefix) { html.to_string() } else { String::new() };
                let latest = tag.trim_start_matches(['v', 'V']);
                let available = compare(tag, current) == Ordering::Greater;
                let assets = if available { resolve_assets(rel, latest, kind) } else { None };
                let can_install = available && assets.is_some();
                let mut out = json!({
                    "checkedAt": now,
                    "current": current,
                    "latest": latest,
                    "url": safe_url,
                    "available": available,
                    "canInstall": can_install,
                    "installKind": kind.as_str(),
                });
                if let Some(a) = assets {
                    out["assetName"] = json!(a.asset_name);
                    out["assetUrl"] = json!(a.asset_url);
                    out["sha256Url"] = json!(a.sha256_url);
                    if let Some(s) = a.sig_url {
                        out["sigUrl"] = json!(s);
                    }
                }
                out
            }
            None => json!({ "checkedAt": now, "current": current, "available": false, "canInstall": false, "installKind": kind.as_str() }),
        },
        Err(e) => json!({ "checkedAt": now, "current": current, "available": false, "canInstall": false, "installKind": kind.as_str(), "error": e }),
    }
}

/// Downloads, SHA-256 checks (and optionally Ed25519 verifies), installs the update, and launches the new binary.
/// Caller should exit cleanly on `Ok(())`.
pub fn download_and_install(update: &Value, on_progress: impl Fn(&str, u8)) -> Result<(), String> {
    if crate::demo::on() || std::env::var_os("TT_NO_NOTIFY").is_some() {
        return Err("Auto-update is disabled in demo or test mode.".into());
    }
    let kind = detect_install_kind();
    if !kind.can_install() {
        return Err("This installation must be updated manually.".into());
    }
    let asset_name = update.get("assetName").and_then(Value::as_str).ok_or("Missing asset name")?;
    let asset_url = update.get("assetUrl").and_then(Value::as_str).and_then(safe_download_url).ok_or("Missing or untrusted asset URL")?;
    let sha_url = update.get("sha256Url").and_then(Value::as_str).and_then(safe_download_url).ok_or("Missing or untrusted SHA256SUMS URL")?;
    let sig_url = update.get("sigUrl").and_then(Value::as_str).and_then(safe_download_url);

    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(180)).user_agent("noklo").build();
    on_progress("downloading", 0);
    let sums_raw = download_bytes(&agent, &sha_url, 1024 * 1024, &|_| {})?;
    let sums_txt = std::str::from_utf8(&sums_raw).map_err(|_| "Invalid SHA256SUMS encoding")?;
    let expected = parse_sha256sums(sums_txt, asset_name).ok_or_else(|| format!("No checksum found for {asset_name}"))?;

    let payload = download_bytes(&agent, &asset_url, MAX_DOWNLOAD_BYTES, &|pct| on_progress("downloading", pct))?;
    on_progress("verifying", 100);
    let actual = sha256_hex(&payload);
    if actual != expected {
        return Err("SHA-256 verification failed: download does not match release checksum.".into());
    }
    verify_optional_signature(&agent, &payload, sig_url.as_deref())?;

    on_progress("installing", 100);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let stage = crate::collectors::common::app_cache_dir().join("updates");
    crate::collectors::common::ensure_private_dir(&stage).map_err(|e| e.to_string())?;

    match kind {
        InstallKind::PortableWindows => install_portable_windows(&exe, &payload),
        InstallKind::NsisWindows => install_nsis_windows(&stage, asset_name, &payload),
        InstallKind::AppImageLinux => install_appimage_linux(&payload),
        InstallKind::MacApp => install_mac_app(&exe, &stage, &payload),
        InstallKind::External => Err("Unsupported install mode".into()),
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn install_portable_windows(exe: &Path, payload: &[u8]) -> Result<(), String> {
    let dir = exe.parent().ok_or("Missing executable folder")?;
    let (new_main, new_cli) = if payload.starts_with(b"MZ") {
        (payload.to_vec(), None)
    } else {
        let main = extract_zip_entry(payload, "Noklo.exe", MAX_EXTRACTED_BYTES)?;
        if !main.starts_with(b"MZ") {
            return Err("Extracted Noklo.exe is not a valid Windows executable.".into());
        }
        let cli = extract_zip_entry(payload, "noklo-cli.exe", MAX_EXTRACTED_BYTES).ok();
        if let Some(c) = &cli {
            if !c.starts_with(b"MZ") {
                return Err("Extracted noklo-cli.exe is not a valid Windows executable.".into());
            }
        }
        (main, cli)
    };
    let exe_name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("Noklo.exe");
    let main_new = dir.join(format!(".{exe_name}.new"));
    let main_old = dir.join(format!("{exe_name}.old"));
    let _ = fs::remove_file(&main_old);
    fs::write(&main_new, &new_main).map_err(|e| e.to_string())?;

    let cli_path = dir.join("noklo-cli.exe");
    let cli_new = dir.join(".noklo-cli.exe.new");
    let cli_old = dir.join("noklo-cli.exe.old");
    if let Some(cli) = &new_cli {
        let _ = fs::remove_file(&cli_old);
        if let Err(e) = fs::write(&cli_new, cli) {
            let _ = fs::remove_file(&main_new);
            return Err(e.to_string());
        }
    }

    // Swap main executable (Windows allows renaming a running .exe, just not overwriting it).
    fs::rename(exe, &main_old).map_err(|e| {
        let _ = fs::remove_file(&main_new);
        let _ = fs::remove_file(&cli_new);
        e.to_string()
    })?;
    if let Err(e) = fs::rename(&main_new, exe) {
        let _ = fs::rename(&main_old, exe);
        let _ = fs::remove_file(&main_new);
        let _ = fs::remove_file(&cli_new);
        return Err(e.to_string());
    }
    // Swap optional CLI companion; failures don't roll back the main exe unless rename leaves it missing.
    if new_cli.is_some() {
        let had_cli = cli_path.exists();
        if had_cli {
            let _ = fs::rename(&cli_path, &cli_old);
        }
        if fs::rename(&cli_new, &cli_path).is_err() && had_cli {
            let _ = fs::rename(&cli_old, &cli_path);
        }
        let _ = fs::remove_file(&cli_new);
    }
    std::process::Command::new(exe).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn install_nsis_windows(stage: &Path, asset_name: &str, bytes: &[u8]) -> Result<(), String> {
    if !bytes.starts_with(b"MZ") {
        return Err("Installer is not a valid Windows executable.".into());
    }
    let safe_name: String = asset_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    let installer = stage.join(safe_name);
    fs::write(&installer, bytes).map_err(|e| e.to_string())?;
    std::process::Command::new(&installer).arg("/S").spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn install_appimage_linux(bytes: &[u8]) -> Result<(), String> {
    if !bytes.starts_with(b"\x7fELF") {
        return Err("Downloaded AppImage is not a valid ELF binary.".into());
    }
    let ai = std::env::var_os("APPIMAGE").map(PathBuf::from).ok_or("APPIMAGE environment variable missing")?;
    let next = ai.with_file_name(format!(".{}.new", ai.file_name().and_then(|n| n.to_str()).unwrap_or("Noklo.AppImage")));
    fs::write(&next, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&next, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    fs::rename(&next, &ai).map_err(|e| {
        let _ = fs::remove_file(&next);
        e.to_string()
    })?;
    std::process::Command::new(&ai).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn install_mac_app(exe: &Path, stage: &Path, zip_bytes: &[u8]) -> Result<(), String> {
    let app_dir = exe.parent().and_then(Path::parent).and_then(Path::parent).ok_or("Not inside a .app bundle")?;
    let zip_path = stage.join("update-macos.zip");
    let unpack = stage.join("unpack-macos");
    let _ = fs::remove_dir_all(&unpack);
    fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
    fs::write(&zip_path, zip_bytes).map_err(|e| e.to_string())?;
    let st = std::process::Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip_path).arg(&unpack).status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("Failed to unpack macOS update archive.".into());
    }
    let new_app = unpack.join("Noklo.app");
    if !new_app.join("Contents/MacOS/noklo").is_file() {
        return Err("Update archive does not contain Noklo.app.".into());
    }
    let old_app = app_dir.with_file_name("Noklo.app.old");
    let _ = fs::remove_dir_all(&old_app);
    fs::rename(app_dir, &old_app).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&new_app, app_dir) {
        let _ = fs::rename(&old_app, app_dir);
        return Err(e.to_string());
    }
    let _ = fs::remove_dir_all(&old_app);
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&unpack);
    std::process::Command::new("/usr/bin/open").arg("-n").arg(app_dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_zip(name: &str, data: &[u8], deflate: bool) -> Vec<u8> {
        use std::io::Write;
        let comp = if deflate {
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(data).unwrap();
            enc.finish().unwrap()
        } else {
            data.to_vec()
        };
        let method: u16 = if deflate { 8 } else { 0 };
        let nb = name.as_bytes();
        let mut out = Vec::new();
        // local file header
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(&comp);
        let cd_off = out.len() as u32;
        // central directory header
        out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0u8; 12]);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(nb);
        let cd_size = out.len() as u32 - cd_off;
        // EOCD
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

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

    #[test]
    fn zip_extracts_stored_and_deflated_entries() {
        let payload = b"MZhello world hello world hello world";
        let stored = make_zip("Noklo.exe", payload, false);
        assert_eq!(extract_zip_entry(&stored, "Noklo.exe", 1024).unwrap(), payload);
        let deflated = make_zip("pk/noklo-cli.exe", payload, true);
        assert_eq!(extract_zip_entry(&deflated, "noklo-cli.exe", 1024).unwrap(), payload);
        assert!(extract_zip_entry(&deflated, "noklo-cli.exe", 4).is_err());
        let bad = make_zip("../evil.exe", payload, false);
        assert!(extract_zip_entry(&bad, "evil.exe", 1024).is_err());
    }

    #[test]
    fn sha256sums_parses_gnu_and_bsd_lines() {
        let h1 = "a".repeat(64);
        let h2 = "b".repeat(64);
        let txt = format!("{h1}  Noklo-0.3.1-windows-x64-portable.zip\n{h2} *Noklo_0.3.1_x64-setup.exe\nnot-a-hash file.zip\n");
        assert_eq!(parse_sha256sums(&txt, "Noklo-0.3.1-windows-x64-portable.zip").as_deref(), Some(h1.as_str()));
        assert_eq!(parse_sha256sums(&txt, "Noklo_0.3.1_x64-setup.exe").as_deref(), Some(h2.as_str()));
        assert_eq!(parse_sha256sums(&txt, "missing.zip"), None);
    }

    #[test]
    fn rejects_off_repo_download_urls() {
        assert!(safe_download_url("https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-windows-x64.exe").is_some());
        assert!(safe_download_url("https://evil.example/Noklo.zip").is_none());
        assert!(safe_download_url("https://github.com/other/repo/releases/download/v1/Noklo.zip").is_none());
    }

    #[test]
    fn resolve_assets_prefers_minimal_standalone_files_and_shared_checksums() {
        let arch = arch_label();
        let rel = json!({
            "assets": [
                { "name": format!("Noklo-0.5.0-windows-{arch}.exe"), "browser_download_url": format!("https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-windows-{arch}.exe") },
                { "name": format!("Noklo-0.5.0-macos-{arch}.zip"), "browser_download_url": format!("https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-macos-{arch}.zip") },
                { "name": format!("Noklo-0.5.0-linux-{arch}.AppImage"), "browser_download_url": format!("https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-linux-{arch}.AppImage") },
                { "name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/Invigio/noklo/releases/download/v0.5.0/SHA256SUMS.txt" }
            ]
        });
        let win = resolve_assets(&rel, "v0.5.0", InstallKind::PortableWindows).unwrap();
        assert_eq!(win.asset_name, format!("Noklo-0.5.0-windows-{arch}.exe"));
        assert!(win.sha256_url.ends_with("/SHA256SUMS.txt"));
        let mac = resolve_assets(&rel, "0.5.0", InstallKind::MacApp).unwrap();
        assert_eq!(mac.asset_name, format!("Noklo-0.5.0-macos-{arch}.zip"));
        let lin = resolve_assets(&rel, "0.5.0", InstallKind::AppImageLinux).unwrap();
        assert_eq!(lin.asset_name, format!("Noklo-0.5.0-linux-{arch}.AppImage"));
    }
}
