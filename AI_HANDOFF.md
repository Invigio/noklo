# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Tallyo v0.3.0 beta (branch `feat/more-tools`): 22 AI coding tools read locally, one-click self-updater (installers + Windows Portable ZIP), MacBook Pro Touch Bar Control Strip + Notch HUD + dual concentric tray rings + macOS menu bar text, extra account profiles (Claude/Codex), `git branch` tracking, in-memory Gemini OAuth refresh, alert `resets_at` jitter bucketing, `/compact` context warnings, 30-day "Where tokens leak" (`optimize.rs`) + cheaper-plan advisor, and `tallyo-cli check` / `mcp` agent guard. Core anti-goal preserved: Antigravity, Claude Code, and Codex totals unchanged.

## 2. Current Status & Progress
- All requested features and hardening fixes are implemented, verified, built (`Tallyo.exe` + `tallyo-cli.exe` in repo root, gitignored), and committed locally on `feat/more-tools` (**not pushed, not tagged, not merged**).
- `0.2.1 beta` (`db5c344`) remains on `main`.

## 3. Verified Architecture & Stack
Tauri 2.13 (Rust 1.89 MSRV) + zero-build vanilla HTML/CSS/JS frontend (`renderer/`), `window.tt` IPC bridge (`renderer/bridge.js`).
- **One-click updater (`src-tauri/src/updates.rs`)**: `detect_install_kind()` handles `PortableWindows` (ZIP Central Directory Store/Deflate extractor, `.exe` → `.exe.old` swap with rollback, keeps `Tallyo-data`), `NsisWindows` (`/S` silent installer), `AppImageLinux`, and `MacApp` (`ditto` + atomic `.app` swap). Verifies `SHA256SUMS-<OS>-<arch>.txt` via `sha2` + optional Ed25519 via `ring` (`option_env!("TALLYO_UPDATER_PUBKEY")`). `cleanup_old_binaries()` runs at startup.
- **macOS Touch Bar & HUD (`src-tauri/src/touchbar.rs`, `trayicon.rs`, `lib.rs`)**: Dynamic `DFRFoundation` Control Strip pill + modal `NSTouchBar` (`--features mas` disables private API). `trayicon::dual_ring()` draws inner `5h`/daily arc and outer weekly/monthly arc. Optional macOS menu bar title (`trayText`) and top-edge `notch` pill (`notchBar`, `window.__TT_NOTCH__`).
- **22 tools (`src-tauri/src/tools.rs`, `collectors/`)**: Added `cursor.rs` (`cursorDiskKV` `composerData:`/`bubbleId:`, never reads `cursorAuth/*`), `cowork.rs` (Claude Desktop `.claude/projects/**/*.jsonl`, skips `audit.jsonl`), `windsurf.rs` + `limits::windsurf()` (`windsurf.settings.cachedPlanInfo`, no cookies). `ToolProfile` adds extra Claude/Codex account dirs gated by `Shell.approved_profile_dirs`.
- **Analytics & Agent Guard (`optimize.rs`, `tallyo-cli.rs`, `engine.rs`)**: `optimize::analyze()` computes 30-day subscription vs PAYG cost basis + `highContext`, `heavyLoop`, `lowCache`, `cheaperPlan` findings. `Session.branch` captured in Claude/Codex logs. `Engine::high_context_sessions()` drives `/compact` alerts (`≥82%`). `tallyo-cli check` (exit `0`/`10`/`11`/`20`) and `tallyo-cli mcp` (stdio JSON-RPC 2.0: `get_quota_status`, `get_usage_summary`).
- **Gemini refresh & alert jitter (`limits.rs`, `lib.rs`)**: In-memory Gemini OAuth refresh via local `oauth2.js` discovery or env vars (zero hardcoded secrets, never writes to `oauth_creds.json`). `alert_period_bucket()` rounds `resets_at` to 5-minute windows.

## 4. Exact File Map
- **New modules**: `src-tauri/src/{touchbar,optimize}.rs`, `src-tauri/src/collectors/{cursor,cowork,windsurf}.rs`, `scripts/check-i18n.mjs`.
- **Key updated modules**: `src-tauri/src/{updates,trayicon,limits,engine,lib,demo,tools,i18n}.rs`, `src-tauri/src/bin/tallyo-cli.rs`, `src-tauri/src/collectors/{mod,claude,codex}.rs`.
- **Frontend**: `renderer/{bridge.js,index.html,style.css,app.js,i18n.js,i18n-more.js,i18n-europe.js,i18n-asia.js}`.
- **CI & Docs**: `.github/workflows/{ci,release}.yml`, `src-tauri/Cargo.{toml,lock}`, `README.md`, `CHANGELOG.md`, `docs/ideas.md`, `tests/stress/stress.mjs`.

## 5. Key Decisions & Tradeoffs
- Direct crates added to `Cargo.toml` (`sha2 0.11`, `flate2 1.1`, `ring 0.17`, macOS `objc2 0.6`, `libc 0.2`) were **already in `Cargo.lock`** — zero new Supply-Chain / OSV risk.
- `touchbar.rs` uses `objc2 0.6` (`AnyClass::get`, `ClassBuilder`, comma-separated `msg_send!`) + runtime `dlopen` of `DFRFoundation`; optional Cargo feature `mas` removes all private symbols.
- `release.yml` includes `*-setup.exe`, `*.msi`, and `*.dmg` checksums inside `SHA256SUMS-<OS>-<arch>.txt` before cleaning duplicates from `portable/`.
- All 26 new UI keys translated across all 20 languages; `notify.context` / `notify.contextBody` added across all 20 columns in `src-tauri/src/i18n.rs`.

## 6. Tools, MCPs, CLIs & Subagents Used
- `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `npm run build:exe`.
- `node scripts/check-i18n.mjs`, `node --check`, `oxlint renderer scripts tests`.
- `osv-scanner scan source -L src-tauri/Cargo.lock -L package-lock.json`, `actionlint`, `gitleaks git . --no-banner`.
- `.\tallyo-cli.exe` live smoke test (`--help`, `check --json`, `mcp`) and `node tests/stress/stress.mjs --exe Tallyo.exe --quick`.

## 7. Empirical Verification & Test Results
- `cargo test --locked`: **214 passed + 4 (`tallyo-cli`), 0 failed, 1 ignored** (`scan_cost_without_new_tools`).
- `cargo clippy --locked --all-targets -- -D warnings`: **0 errors, 0 warnings**.
- `node scripts/check-i18n.mjs`: **i18n OK (20 languages, 427 en keys)**.
- `node --check`: **11/11 JS/MJS files OK**; `oxlint`: **0 errors** (4 pre-existing style warnings).
- `osv-scanner`: **0 new / 0 fixable vulnerabilities** (same 4 upstream-unfixed: `chrono 0.4.46`, `zbus_names`, `zvariant`, `zvariant_derive`).
- `actionlint`: **exit 0**; `gitleaks`: **exit 0, 0 leaks** (75 commits scanned).
- `npm run build:exe`: **exit 0** (4m 41s; `Tallyo.exe` & `tallyo-cli.exe` updated in repo root).
- `tallyo-cli.exe` live smoke test: `--help` exit 0, `check --json` returned live `antigravity 5h: 40.6%` (`exit 0`), `mcp` returned valid JSON-RPC 2.0 `initialize` + `tools/list` (`exit 0`).
- `stress.mjs --exe Tallyo.exe --quick`: **33/34 passed, 0 JS errors, 0 state inconsistencies, 0 assertion failures** (`chart grouping + compare spam` `ackP95: 65.1 ms` vs 60 ms limit); `~/.claude/settings.json` SHA-256 unchanged (`6E1AA350ED9142B09025CA88EF7CDE79D28B3FD3B9A17D5C966539ED564ECE8F`).

## 8. Known Blockers & Remaining Items
- `touchbar.rs` compiles conditionally on macOS (`#[cfg(all(target_os = "macos", not(feature = "mas")))]`) — verify compilation & live Control Strip behavior on a MacBook Pro via macOS CI / friend's Mac.
- Optional future signing key (`TALLYO_UPDATER_PUBKEY`) to enable Ed25519 signature checks alongside `SHA256SUMS`.
- Beta readers (`cursor`, `cowork`, `windsurf`) verified against synthetic fixtures matching published schemas.

## 9. Security & Guardrail Notes
- **NO `Co-Authored-By`** or AI attribution lines in commit messages.
- **DO NOT push, tag, merge to `main`, or open a PR** without explicit owner OK.
- Never commit `*.exe` or `.demo-data/`.

## 10. Exact Next Action (< 2 min) & Acceptance Criteria
Review `git log -n 6 --oneline` and decide when to push `feat/more-tools` so macOS CI builds and validates `touchbar.rs` for your friend's MacBook Pro.
