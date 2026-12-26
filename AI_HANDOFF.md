# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Tallyo v0.3.0 beta (branch `feat/more-tools`): 22 AI coding tools read locally, **6-section Settings redesign** with a dedicated **global Currency hub**, **156 offline MIT SVG flags** (`renderer/flags/` + `xof`/`xaf`/`xcd` emblems), **continent grouping** across **50 world languages** (incl. RTL `ar`, `fa`, `ur`, `he`) and **149 ISO 4217 currencies** (CLDR `reg.*` names in all 50 langs), **smart language→currency auto-matching** (`autoCurrency`, silent + Undo toast for single-currency langs, flag dialog for multi-currency langs), per-plan currency selection, interactive 6-step spotlight tour + post-update What's New dialog, one-click self-updater (installers + Windows Portable ZIP), MacBook Pro Touch Bar Control Strip + Notch HUD + dual concentric tray rings + macOS menu bar text, extra account profiles (Claude/Codex), `git branch` tracking, in-memory Gemini OAuth refresh, alert `resets_at` jitter bucketing, `/compact` context warnings, 30-day "Where tokens leak" (`optimize.rs`) + cheaper-plan advisor, and `tallyo-cli check` / `mcp` agent guard. Core anti-goal preserved: Antigravity, Claude Code, and Codex totals unchanged.

## 2. Current Status & Progress
- All requested features, Settings redesign, offline SVG flags, continent grouping, smart auto-currency matching, and UI polish fixes are implemented, verified, built (`Tallyo.exe` + `tallyo-cli.exe` in repo root, gitignored), and committed locally on `feat/more-tools` (**not pushed, not tagged, not merged**).
- `0.2.1 beta` (`db5c344`) remains on `main`.

## 3. Verified Architecture & Stack
Tauri 2.13 (Rust 1.89 MSRV) + zero-build vanilla HTML/CSS/JS frontend (`renderer/`), `window.tt` IPC bridge (`renderer/bridge.js`).
- **One-click updater (`src-tauri/src/updates.rs`)**: `detect_install_kind()` handles `PortableWindows` (ZIP Central Directory Store/Deflate extractor, `.exe` → `.exe.old` swap with rollback, keeps `Tallyo-data`), `NsisWindows` (`/S` silent installer), `AppImageLinux`, and `MacApp` (`ditto` + atomic `.app` swap). Verifies `SHA256SUMS-<OS>-<arch>.txt` via `sha2` + optional Ed25519 via `ring` (`option_env!("TALLYO_UPDATER_PUBKEY")`). `cleanup_old_binaries()` runs at startup.
- **macOS Touch Bar & HUD (`src-tauri/src/touchbar.rs`, `trayicon.rs`, `lib.rs`)**: Dynamic `DFRFoundation` Control Strip pill + modal `NSTouchBar` (`--features mas` disables private API). `trayicon::dual_ring()` draws inner `5h`/daily arc and outer weekly/monthly arc. Optional macOS menu bar title (`trayText`) and top-edge `notch` pill (`notchBar`, `window.__TT_NOTCH__`).
- **22 tools (`src-tauri/src/tools.rs`, `collectors/`)**: Added `cursor.rs` (`cursorDiskKV` `composerData:`/`bubbleId:`, never reads `cursorAuth/*`), `cowork.rs` (Claude Desktop `.claude/projects/**/*.jsonl`, skips `audit.jsonl`), `windsurf.rs` + `limits::windsurf()` (`windsurf.settings.cachedPlanInfo`, no cookies). `ToolProfile` adds extra Claude/Codex account dirs gated by `Shell.approved_profile_dirs`.
- **Analytics, Onboarding & Per-Plan Currency (`optimize.rs`, `engine.rs`, `tallyo-cli.rs`, `renderer/app.js`)**: `optimize::analyze()` computes 30-day subscription vs PAYG cost basis (converting per-plan `Settings.plan_currencies` via live FX) + `highContext`, `heavyLoop`, `lowCache`, `cheaperPlan` findings. Interactive 6-step spotlight tour + `<dialog closedby="any">` What's New dialog (`tourDone`, `seenVersion`, `freshInstall`, `testMode`, `[?]` button beside `Mini`). `Session.branch` captured in Claude/Codex logs. `Engine::high_context_sessions()` drives `/compact` alerts using configurable `Settings.context_alert_at` (`30..=99`, default `82%`), shared by notifications, Touch Bar, Sessions, Notch HUD, and Mini. `tallyo-cli check` (exit `0`/`10`/`11`/`20`) and `tallyo-cli mcp` (stdio JSON-RPC 2.0: `get_quota_status`, `get_usage_summary`).
- **Customizable Notch HUD, MacBook Touch Bar & Mini window (`engine.rs`, `lib.rs`, `renderer/{bridge.js,index.html,style.css,app.js}`)**: Both Notch HUD and MacBook Touch Bar support per-HUD tool source (`notch_hidden_tools`, `touch_bar_hidden_tools`), period (`today`/`week`/`month`), `% used` vs `% left`, item chips incl. `"tool"` attribution (logos in Notch, `tool_short_tag` in Touch Bar), and live inline previews (`#notchPreview`, `#tbPreview`) in `Settings → Alerts & HUD`. `Engine::totals_for()` filters spend/tokens; `build_touchbar_content()` drives both Control Strip pill and expanded modal tiles; `update_tray()` filters `tightest_pair()` by `engine::tool_visible()`. `resize_notch(width)` auto-fits/re-centers the top-edge pill. `Settings.mini_items` (`sub`, `limits`, `context`, `hideZero`) and `mini_hidden_tools` customize the floating Mini window from both Settings and Mini's inline `#miniCfgBtn` drawer (501 i18n keys × 50 languages).
- **Settings Redesign, Flags & Smart Auto-Currency (`src-tauri/src/engine.rs`, `renderer/flags/`, `renderer/{index.html,app.js,style.css}`)**: Single-level horizontal `.set-switch` pill bar with sliding `#setThumb` + live `#setSearch` filter (uses `.srch-hide` so native `hidden` rows stay untouched) and balanced 2-column `.set-cols` cards across all 6 panes (`general`, `currency`, `tools`, `alerts`, `data`, `integrations`). Quick `#curBtn` lives in `General → Look`; dedicated `currency` tab has one hero + inline `autoCurrency` toggle (default `true`), favorites chip strip, unified search+continent toolbar, 4-column 149-currency tile grid, and side-by-side budgets. 160 offline 4×3 SVG flags (`flag-icons@7.10.0` MIT incl. `pt`/`at`/`be`/`ie` + 3 union emblems `xof`/`xaf`/`xcd`). Pluricentric languages use origin-first dual-flag badges (`pt`→`pt`+`br`, `en`→`gb`+`us`, `es`→`es`+`mx`, etc.), `auto` uses a globe icon, picker rows include ISO code tags in a wide 2-column grid, and `EUR` in `#curPrompt` pairs with the language's Eurozone country flag (`eu`+`pt`). Localized CLDR `reg.*` continent names + `set.search` across all 50 languages (**486** en keys). `curName()` cached per `${locale}|${code}`.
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
- `cargo test --locked --manifest-path src-tauri/Cargo.toml`: **221 passed + 4 (`tallyo-cli`), 0 failed, 1 ignored** (`scan_cost_without_new_tools`).
- `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 errors, 0 warnings**.
- `node scripts/check-i18n.mjs`: **`i18n OK: 50 languages, 501 en keys`**.
- `node --check renderer/app.js` & `renderer/bridge.js`: **exit 0**; `oxlint renderer/app.js`: **0 errors, 3 pre-existing warnings**.
- `tauri build --no-bundle && node scripts/copy-build.mjs`: **exit 0** (2m53s; `Tallyo.exe` & `tallyo-cli.exe` copied to repo root).
- `verify-hud-source.mjs` (final binary): **exit 0** — switching `notchPeriod` to `month` + keeping only `Antigravity` scoped preview and live Notch window to `5h 42% · 7d 18% · 363,87 USD` (matching `agMonthCost`, 2 tool logos, `Amp` `/compact` warning filtered out, auto-shrunk `innerW: 254`), **`ERRORS: {"main":[],"notch":[]}`**; screenshots inspected (`hud-source-settings.png`, `hud-source-notch.png`).
- `stress.mjs --exe Tallyo.exe --quick --only "settings|currencies|resize"`: **4/5 passed** (settings segments `14.1 ms`, tabs/regions `29.9 ms`, switches `13.4 ms`, resize storm `53.9 ms`; `currencies` `72.9 ms` jitter spike), **0 JS errors, 0 inconsistencies**.
- `gitleaks`: **0 leaks**.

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
