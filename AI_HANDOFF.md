# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Tallyo v0.3.0 beta (branch `feat/more-tools`): 16 additional AI coding tools on top of Antigravity, Claude Code and Codex (19 total) read from local logs, Gemini CLI and Copilot limits, plus a full pre-release security, correctness, performance, and CI/CD hardening pass. Core anti-goal preserved: Antigravity, Claude Code, and Codex totals remain unchanged. Spec (Polish): `docs/superpowers/specs/2026-12-03-more-tools-design.md`.

## 2. Current Status & Progress
- Pre-release remediation & hardening pass is complete and committed locally on `feat/more-tools` (3 commits on top of `3a91926`; **not pushed, not tagged, not merged**).
- `0.2.1 beta` (`db5c344`) remains the released version on `main`.
- Root `Tallyo.exe` and `tallyo-cli.exe` were rebuilt via `npm run build:exe` (gitignored, not committed).

## 3. Verified Architecture & Stack
Tauri 2.13 (Rust engine in `src-tauri/src`, MSRV **1.89**) + zero-build vanilla HTML/CSS/JS frontend in `renderer/` communicating only through `window.tt` (`renderer/bridge.js`).
- **Key dependency updates**: `rusqlite 0.44.0` (`libsqlite3-sys 0.41.0`), `serde_json 1.0.157`, `chrono 0.4.46`.
- **Tool registry**: `src-tauri/src/tools.rs` (`TOOLS`) drives collectors, limits, watcher roots (`collectors::watch_claude` / `collectors::watch_codex`), tray, settings defaults, and UI `state.tools`.
- **SQLite & file safety**: All SQLite readers (including Antigravity) read through `collectors/common.rs` `sqlite_copy()` with `PRAGMA trusted_schema = OFF; PRAGMA query_only = 1;`. Persistent writes use `common::write_private_atomic()` and `common::ensure_private_dir()` under `common::tallyo_cache_dir()`. `codex.rs` caps log/zstd reads at 128 MiB (`decode_zst_capped`).
- **Hardened subsystems**: `statusline.rs` (7-day staleness guard, `checked_mul`, symlink/perm check, backup preservation, POSIX quoting, 1 MiB stdin cap, Git Bash + 3 s timeout), `sync.rs` (32 MiB/500k row caps, version/id validation, conflict-copy deduplication, saturating arithmetic), `engine.rs` (`CacheFileRef` zero-clone save, `tool_visible` filtering in `totals`, CSV formula neutralization, `clear_archive` sync flag), `lib.rs` (picker-gated `Shell.approved_sync_dir`, DST-safe `local_day_ms`/`day_bounds_offset`, offline `demo` guard, full 8-byte PNG header check, strict `open_url` validation, `msSmartScreenProtection` removed).
- **CI & tooling**: `scripts/check-i18n.mjs` verifies 20 language packs and placeholders; `.github/workflows/ci.yml` and `release.yml` use SHA-pinned actions, least-privilege permissions, `--locked` Cargo commands, Clippy `-D warnings`, JS/i18n checks, and per-OS `SHA256SUMS-*.txt`.

## 4. Exact File Map
- **Core Rust**: `src-tauri/src/{lib,engine,tools,limits,statusline,sync,advisor,demo,status,prices,fx,updates,trayicon,i18n,protobuf}.rs`, `src-tauri/src/bin/tallyo-cli.rs`.
- **Collectors**: `src-tauri/src/collectors/{mod,common,amp,antigravity,claude,cline,codex,copilot,droid,gemini,goose,grok,kilo,kilocode,kimi,kiro,mux,opencode,pi,qwen,roocode,vscode_task,zed}.rs`.
- **Frontend**: `renderer/{index.html,style.css,app.js,bridge.js,i18n.js,i18n-more.js,i18n-europe.js,i18n-asia.js}`.
- **Scripts & tests**: `scripts/{demo,copy-build,check-i18n}.mjs`, `tests/stress/{stress,gen-heavy-logs}.mjs`.
- **Config & CI**: `package.json`, `src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json}`, `.github/workflows/{ci,release}.yml`, `.github/ISSUE_TEMPLATE/wrong-numbers.yml`.

## 5. Key Decisions & Tradeoffs
- **MSRV 1.80 -> 1.89**: Approved to upgrade `rusqlite 0.44` / `libsqlite3-sys 0.41`, clearing `RUSTSEC-2026-0459` (CVSS 6.8).
- **`syncDir` approval**: `set_settings` ignores unapproved `syncDir` patches unless chosen through `pick_sync_dir` (or loaded from disk at startup / cleared to `""`).
- **Demo isolation**: `scripts/demo.mjs` always isolates data in `.demo-data/`; `lib.rs` skips network calls (prices, FX, updates, status pages) in demo mode; `statusline_set` refuses writes in demo mode and when `TT_NO_NOTIFY` is set without `CLAUDE_CONFIG_DIR`.
- **CSV & XSS safety**: Both `engine.rs` (`export_csv`) and `renderer/app.js` (`projectReport`) neutralize leading `=`, `+`, `-`, `@`, `\t`, `\r` cells; `esc()` also escapes `'`.
- **Multi-session cost**: `Session.usage` populated in OpenCode, Goose, Zed, Kiro, and Copilot OTEL parsers so "Most expensive sessions" prices them accurately; empty `usage` is stripped from serialized JSON.

## 6. Tools, MCPs, CLIs & Subagents Used
- Rust: `cargo test --locked --manifest-path src-tauri/Cargo.toml`, `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, `npm run build:exe`.
- JS / i18n: `node scripts/check-i18n.mjs`, `node --check`, `oxlint renderer scripts tests`.
- Security / CI: `osv-scanner scan source -L src-tauri/Cargo.lock -L package-lock.json`, `actionlint`, `zizmor`, `gitleaks git . --no-banner`.
- E2E / stress: `node tests/stress/stress.mjs --exe Tallyo.exe --quick` (Windows WebView2).
- Audit subagents (read-only, earlier session): `arch-reviewer`, `sec-auditor`.

## 7. Empirical Verification & Test Results
- `cargo test --locked`: **204 passed + 2 (`tallyo-cli`), 0 failed, 1 ignored** (`scan_cost_without_new_tools`).
- `cargo clippy --locked --all-targets -- -D warnings`: **0 errors, 0 warnings**.
- `node scripts/check-i18n.mjs`: **OK (20 languages, 393 en keys)**.
- `node --check`: **11/11 JS/MJS files OK**; `oxlint`: **0 errors** (4 pre-existing style warnings).
- `osv-scanner`: `libsqlite3-sys` (`RUSTSEC-2026-0459`) and `serde_json` (`RUSTSEC-2026-0649/0650/0659`) **cleared**; 4 unfixed upstream advisories remain (`chrono 0.4.46`, `zbus_names`, `zvariant`, `zvariant_derive`, `0 vulnerabilities can be fixed`).
- `actionlint`: **exit 0**; `zizmor`: reduced from 34 findings (11 high) to 1 low-confidence high (`setup-node@v4` omits `package-manager-cache`, not supported on v4) + 1 info.
- `gitleaks git . --no-banner`: **0 leaks** (72 commits scanned).
- `npm run build:exe`: **exit 0** (`Tallyo.exe` and `tallyo-cli.exe` copied to repo root).
- `node tests/stress/stress.mjs --exe Tallyo.exe --quick`: **34/34 scenarios ran with 0 JS errors, 0 state inconsistencies, 0 assertion failures**; `~/.claude/settings.json` SHA-256 unchanged (`6E1AA350ED9142B09025CA88EF7CDE79D28B3FD3B9A17D5C966539ED564ECE8F`). 16/34 met the 60 ms latency budget while `cs2` (4.37 GB RAM, heavy CPU) was running on host.

## 8. Known Blockers & Remaining Items
- Re-run `node tests/stress/stress.mjs --exe Tallyo.exe --quick` on an idle host (without `cs2` running) to confirm 34/34 latency passes.
- Upstream unfixed OSV advisories (`chrono 0.4.46`, `zbus_names`, `zvariant`, `zvariant_derive`) — monitor future releases.
- Optional cleanup: 4 pre-existing `oxlint` warnings (`app.js`, `stress.mjs`) and 19 dead legacy keys in `i18n.js` (`export.btn`, `group.move`, `limit.exhausted`, etc.).
- Unchanged known limits: beta collectors verified against published tokscale/ccusage formats rather than real installs; Gemini tokens are not auto-refreshed; Copilot limits require plain-text token storage.

## 9. Security & Guardrail Notes
- Owner rule: **NO `Co-Authored-By`** or AI attribution lines in commit messages.
- **DO NOT push, tag, merge to `main`, or open a PR** without the owner's explicit approval.
- Never commit `*.exe` or `.demo-data/` (both gitignored).
- Credentials are never logged or sent outside their own provider endpoints (`cloudcode-pa.googleapis.com`, `api.github.com`).

## 10. Exact Next Action (< 2 min) & Acceptance Criteria
Review `git log -n 5 --oneline` and `git diff --stat 3a91926..HEAD`; optionally close `cs2` and re-run `node tests/stress/stress.mjs --exe Tallyo.exe --quick` for clean 34/34 latency numbers. Once satisfied, explicitly approve pushing `feat/more-tools`, merging to `main`, or tagging `v0.3.0`.
