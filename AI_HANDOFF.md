# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Tallyo v0.3.0 beta (branch `feat/more-tools`): 22 AI coding tools read locally, **50 world languages** (incl. RTL `ar`, `fa`, `ur`, `he`), **149 ISO 4217 currencies** (top 50 + all language-zone currencies with language-aware ordering & searchable picker), per-plan currency selection, interactive 6-step spotlight tour + post-update What's New dialog, one-click self-updater (installers + Windows Portable ZIP), MacBook Pro Touch Bar Control Strip + Notch HUD + dual concentric tray rings + macOS menu bar text, extra account profiles (Claude/Codex), `git branch` tracking, in-memory Gemini OAuth refresh, alert `resets_at` jitter bucketing, `/compact` context warnings, 30-day "Where tokens leak" (`optimize.rs`) + cheaper-plan advisor, and `tallyo-cli check` / `mcp` agent guard. Core anti-goal preserved: Antigravity, Claude Code, and Codex totals unchanged.

## 2. Current Status & Progress
- All requested features, UI polish fixes, and 50-language / 149-currency expansions are implemented, verified, built (`Tallyo.exe` + `tallyo-cli.exe` in repo root, gitignored), and committed locally on `feat/more-tools` (**not pushed, not tagged, not merged**).
- `0.2.1 beta` (`db5c344`) remains on `main`.

## 3. Verified Architecture & Stack
Tauri 2.13 (Rust 1.89 MSRV) + zero-build vanilla HTML/CSS/JS frontend (`renderer/`), `window.tt` IPC bridge (`renderer/bridge.js`).
- **One-click updater (`src-tauri/src/updates.rs`)**: `detect_install_kind()` handles `PortableWindows` (ZIP Central Directory Store/Deflate extractor, `.exe` → `.exe.old` swap with rollback, keeps `Tallyo-data`), `NsisWindows` (`/S` silent installer), `AppImageLinux`, and `MacApp` (`ditto` + atomic `.app` swap). Verifies `SHA256SUMS-<OS>-<arch>.txt` via `sha2` + optional Ed25519 via `ring` (`option_env!("TALLYO_UPDATER_PUBKEY")`). `cleanup_old_binaries()` runs at startup.
- **macOS Touch Bar & HUD (`src-tauri/src/touchbar.rs`, `trayicon.rs`, `lib.rs`)**: Dynamic `DFRFoundation` Control Strip pill + modal `NSTouchBar` (`--features mas` disables private API). `trayicon::dual_ring()` draws inner `5h`/daily arc and outer weekly/monthly arc. Optional macOS menu bar title (`trayText`) and top-edge `notch` pill (`notchBar`, `window.__TT_NOTCH__`).
- **22 tools (`src-tauri/src/tools.rs`, `collectors/`)**: Added `cursor.rs` (`cursorDiskKV` `composerData:`/`bubbleId:`, never reads `cursorAuth/*`), `cowork.rs` (Claude Desktop `.claude/projects/**/*.jsonl`, skips `audit.jsonl`), `windsurf.rs` + `limits::windsurf()` (`windsurf.settings.cachedPlanInfo`, no cookies). `ToolProfile` adds extra Claude/Codex account dirs gated by `Shell.approved_profile_dirs`.
- **Analytics, Onboarding & Per-Plan Currency (`optimize.rs`, `engine.rs`, `tallyo-cli.rs`, `renderer/app.js`)**: `optimize::analyze()` computes 30-day subscription vs PAYG cost basis (converting per-plan `Settings.plan_currencies` via live FX) + `highContext`, `heavyLoop`, `lowCache`, `cheaperPlan` findings. Interactive 6-step spotlight tour + `<dialog closedby="any">` What's New dialog (`tourDone`, `seenVersion`, `freshInstall`, `testMode`, `[?]` button beside `Mini`). `Session.branch` captured in Claude/Codex logs. `Engine::high_context_sessions()` drives `/compact` alerts (`≥82%`). `tallyo-cli check` (exit `0`/`10`/`11`/`20`) and `tallyo-cli mcp` (stdio JSON-RPC 2.0: `get_quota_status`, `get_usage_summary`).
- **50 Languages & 149 Currencies (`src-tauri/src/{i18n,fx}.rs`, `renderer/i18n*.js`, `renderer/app.js`)**: `LANGS: [&str; 50]` across 10 JS packs (`i18n.js`, `i18n-more.js`, `i18n-europe.js`, `i18n-asia.js`, `i18n-mena.js`, `i18n-south-asia.js`, `i18n-south-asia2.js`, `i18n-se-asia.js`, `i18n-africa.js`, `i18n-europe2.js`), `EXTRA_PACKS` (34 native Rust keys × 30 new langs), `RTL_LANGS` (`ar`, `fa`, `ur`, `he`) with `dir="rtl"` and bidi-isolated currency figures (`direction: ltr; unicode-bidi: isolate`). `CURRENCIES: [&str; 149]` (top 50 + all language-zone currencies verified live on `open.er-api.com`), `LANG_CURRENCIES` floats current language's currencies below starred favorites, and `openPicker()` adds a contextual instant search input when `>15` items.
- **Gemini refresh & alert jitter (`limits.rs`, `lib.rs`)**: In-memory Gemini OAuth refresh via local `oauth2.js` discovery or env vars (zero hardcoded secrets, never writes to `oauth_creds.json`). `alert_period_bucket()` rounds `resets_at` to 5-minute windows.

## 4. Exact File Map
- **New modules**: `src-tauri/src/{touchbar,optimize}.rs`, `src-tauri/src/collectors/{cursor,cowork,windsurf}.rs`, `scripts/check-i18n.mjs`, `renderer/i18n-{mena,south-asia,south-asia2,se-asia,africa,europe2}.js`.
- **Key updated modules**: `src-tauri/src/{updates,trayicon,limits,engine,lib,demo,tools,fx,i18n}.rs`, `src-tauri/src/bin/tallyo-cli.rs`, `src-tauri/src/collectors/{mod,claude,codex}.rs`.
- **Frontend**: `renderer/{bridge.js,index.html,style.css,app.js,i18n.js,i18n-more.js,i18n-europe.js,i18n-asia.js}` + 6 regional packs + `renderer/logos/{cursor,windsurf}.svg`.
- **CI & Docs**: `.github/workflows/{ci,release}.yml`, `src-tauri/Cargo.{toml,lock}`, `README.md`, `CHANGELOG.md`, `docs/ideas.md`, `tests/stress/stress.mjs`.

## 5. Key Decisions & Tradeoffs
- Direct crates added to `Cargo.toml` (`sha2 0.11`, `flate2 1.1`, `ring 0.17`, macOS `objc2 0.6`, `libc 0.2`) were **already in `Cargo.lock`** — zero new Supply-Chain / OSV risk.
- `touchbar.rs` uses `objc2 0.6` (`AnyClass::get`, `ClassBuilder`, comma-separated `msg_send!`) + runtime `dlopen` of `DFRFoundation`; optional Cargo feature `mas` removes all private symbols.
- `release.yml` includes `*-setup.exe`, `*.msi`, and `*.dmg` checksums inside `SHA256SUMS-<OS>-<arch>.txt` before cleaning duplicates from `portable/`.
- All **469** UI keys translated across all **50** languages with exact `{placeholder}` parity; all **34** native keys translated across all **50** languages in `src-tauri/src/i18n.rs`.
- `openPicker()` takes an optional contextual `searchHint` (`set.language`, `set.currency`) instead of reusing `hist.search` ("Search models").

## 6. Tools, MCPs, CLIs & Subagents Used
- `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `npm run build:exe`.
- `node scripts/check-i18n.mjs`, `node --check`, `oxlint renderer/app.js`.
- `osv-scanner scan source -L src-tauri/Cargo.lock -L package-lock.json`, `actionlint`, `gitleaks git . --no-banner`.
- `verify-50.mjs` (CDP screenshots: `lang-picker-50.png`, `cur-picker-pt.png`, `overview-ar-rtl.png`) and `node tests/stress/stress.mjs --exe Tallyo.exe --quick`.
- 6 parallel-batched (max 2 concurrent) `i18n-translator` subagents for the 30 new languages.

## 7. Empirical Verification & Test Results
- `cargo test --locked`: **217 passed + 4 (`tallyo-cli`), 0 failed, 1 ignored** (`scan_cost_without_new_tools`).
- `cargo clippy --locked --all-targets -- -D warnings`: **0 errors, 0 warnings**.
- `node scripts/check-i18n.mjs`: **`i18n OK: 50 languages, 469 en keys`**.
- `node --check renderer/app.js`: **exit 0**; `oxlint renderer/app.js`: **0 errors, 3 pre-existing warnings**.
- `osv-scanner`: **0 new / 0 fixable vulnerabilities** (same 4 upstream-unfixed: `chrono 0.4.46`, `zbus_names`, `zvariant`, `zvariant_derive`).
- `actionlint`: **exit 0**; `gitleaks`: **exit 0, 0 leaks**.
- `npm run build:exe`: **exit 0** (4m 13s; `Tallyo.exe` & `tallyo-cli.exe` copied to repo root).
- `verify-50.mjs` (final binary): **exit 0** — 51 language rows (`auto` + 50 langs, placeholder `Język…`), `pt` currency order `["USD","EUR","PLN","GBP","BRL","AOA","MZN","CVE","STN","XOF","XAF","MOP","CHF","JPY"]` (placeholder `Moeda…`), `ar` RTL (`dir="rtl"`, intact bidi-isolated `US$ ١٥١,٦٣` and tool costs).
- `stress.mjs --exe Tallyo.exe --quick` (final binary): **34/34 scenarios passed**, **0 JS errors**, **0 inconsistencies** (`languages: every one, and back` 204 inputs `ack p95 54.9 / max 134.9 ms`; `currencies: list with favourites` 38 inputs `ack p95 66.6 / max 67 ms`).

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
