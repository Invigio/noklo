# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Release 0.3.0 beta (branch `feat/more-tools`): 16 more AI coding tools on top of Antigravity, Claude Code and Codex, 19 in all, read from their local logs, plus Gemini CLI and Copilot limits. A user with only the first three must see the same app as before. Spec (Polish): `docs/superpowers/specs/2026-12-03-more-tools-design.md`.

## 2. Current Status & Progress
0.3.0 beta is committed on `feat/more-tools` (not pushed, not tagged, not merged). Next: owner review, merge to `main`, tag `v0.3.0`; the release workflow builds a draft release that the owner publishes by hand.
0.2.1 beta (2026-12-03) is the released version on `main`.

## 3. Verified Architecture & Stack
Tauri 2 (Rust engine in `src-tauri/src`), plain HTML/CSS/JS UI in `renderer/`. The UI reaches Rust only through `window.tt` (`renderer/bridge.js`).
- **Tool registry:** `src-tauri/src/tools.rs` `TOOLS` is the one list: id, name, colour (light, dark), beta, `files`/`parse` (collector), `watch` roots, optional limits source + poll interval, optional `login_cmd`. Read by `collectors::sources()`, `Limits::new`, settings defaults (`engine.rs`, missing tools appended on load), the file watcher (`lib.rs` `LogWatcher::add_new`, re-checked on the watcher tick for tools installed later), the tray and notifications.
- **State to the UI:** `Engine::state()` carries `tools` (`tools::json()`: id, name, color, beta, detected, hasLimits, loginCmd). `detected` = any watch root exists, cached for 60 s (it stats a few folders per tool, ~3 ms uncached).
- **UI from the registry:** `app.js` `syncTools()` fills `APPS` from `state.tools` (fallback: the first three, so `?mock=` works without it). The first three keep `--ag/--cl/--cx` and the label "Codex (ChatGPT)"; others get `--tool-<id>` on `:root` for the current theme (`setToolColors`). A tool shows only when it has usage or its limits answer (`isUsed`).
- **Readers:** `src-tauri/src/collectors/<tool>.rs`, one per tool, shared helpers in `collectors/mod.rs` and `common.rs` (`walk`, home paths, `sqlite_copy`, VS Code storage roots). `vscode_task.rs` is the shared Cline/Roo/Kilo task format. Each file's `//!` header is its field map with the tokscale / ccusage sources it follows. `sqlite_copy` returns a `SqliteCopy` guard: the copy lives in `<cache dir>/tallyo/sqlite/<pid>-<n>-<hash>/` (0700 on Unix) and is deleted when the guard drops; `sqlite_ref` sets the read interval (30 s + 1 s per 10 MB, max 5 min).
- **Parsed shape:** `Event` got an optional 10th field (project per event, `#[serde(default)]`) and `Meta` a `sessions` list, so `cache-v4.json` from 0.2 loads unchanged (no re-parse of the first three).
- **Limits:** `limits.rs` adds `gemini_from` (Code Assist `loadCodeAssist` + `retrieveUserQuota`, daily windows per model) and `copilot_from` (`api.github.com/copilot_internal/user`, monthly windows). New statuses: `unsupported` (Google shut Gemini CLI for personal/AI Pro/Ultra accounts; asked at most hourly). Setting `limitsOff: string[]` skips a tool and drops its saved numbers at the next poll.
- **Commands:** `tool_login(id)` opens a terminal with the registry's `login_cmd` (whitelisted characters); `claude_login` stays for old UIs. Heavy commands are `#[tauri::command(async)]`.
- Older notes still true: `get_state(since)` returns rows from the earliest changed hour; in-page `go()` routing; popups at body level; identifier `io.github.tokentracker`.

## 4. Exact File Map
- **Registry:** `src-tauri/src/tools.rs`. **Readers:** `src-tauri/src/collectors/*.rs`. **Fixtures:** `src-tauri/tests/fixtures/<id>/` (synthetic files built from the published formats; Goose and Zed build their SQLite in the tests).
- **UI:** `renderer/app.js` (`syncTools`, `limitMsg`, `showsLimits`, `renderToolList`, `defaultPinned`), `renderer/index.html` (`#toolsAll`, `#toolsLimNote`, `#toolsBetaNote`), `renderer/style.css` (end: beta badge, small switch, `.ord.nf`).
- **UI strings:** `renderer/i18n.js` (en, pl), `i18n-more.js` (de, es, fr, pt, zh, ja, ko), `i18n-europe.js` (ru, uk, it, nl, sv, tr), `i18n-asia.js` (id, vi, th, hi, zh-TW). `LANGS` in `app.js`. Native strings: `src-tauri/src/i18n.rs` (no new ones in 0.3).
- **Docs:** `README.md` ("Where the numbers come from" table per tool, beta notes, privacy of Gemini/Copilot tokens, credits), `CHANGELOG.md`, `.github/ISSUE_TEMPLATE/wrong-numbers.yml`, `docs/tools.png` (synthetic data).
- Unchanged: `updates.rs` (`REPO = "Invigio/tallyo"`), `prices.rs`, `fx.rs`.

## 5. Key Decisions & Tradeoffs
- **Spec 9a.1:** many sessions/projects per file via optional `Event` project + `Meta.sessions`, cache format unchanged.
- **Spec 9a.2:** JetBrains AI left out (limits only). README "Not supported yet": JetBrains AI, Cursor, Windsurf, Crush (cost only), Kiro IDE (no token counts).
- **Spec 9a.3:** SQLite stores are copied with `-wal`/`-shm` and read at most every 30 s (`FileRef.min_interval_ms`).
- **Spec 9a.4:** new tools count everywhere (budgets, alerts, tray, CSV); the "beta" badge is the only difference.
- **Spec 9a.5:** Gemini/Copilot tokens read automatically like Claude/Codex; per-tool "Fetch limits" switch in Settings → Layout → Tools. Gemini tokens are never refreshed by Tallyo (run `gemini`; ~1 h lifetime). Copilot limits only when Copilot CLI stores its token in plain text (`store_token_plaintext`), never a GitHub Enterprise token.
- **Overview:** non-first-three tools show only pinned limit windows (no sign-in warnings there); default pins for them only once they have usage rows.
- **Reasoning tokens** stay inside output everywhere (no double count). Logs' own cost fields (OpenCode, Pi, Mux) are ignored.
- **Colours:** every light colour ≥ 3:1 against the light surfaces except Claude's ochre, kept from 0.2.
- Older: no RTL languages; opt-in renewal notice; animations shorten under fast clicks; plural-safe strings put counts after a colon.

## 6. Tools, MCPs, CLIs & Subagents Used
- `cargo test` (`npm test`); speed: `cargo test --release --manifest-path src-tauri/Cargo.toml --lib scan_cost_without_new_tools -- --ignored --nocapture`.
- `CARGO_TARGET_DIR=src-tauri/alt npx tauri build --no-bundle` while the installed exe runs. Output: `src-tauri/src-tauri/alt/release/tallyo.exe`. `tallyo.exe --dump-state <file>` (with `TT_DATA_DIR`) writes the UI state for engine comparisons.
- Node 24 over WebView2 / headless Edge remote debugging (stress test, screenshots of `renderer/index.html?mock=<state.json>`).

## 7. Empirical Verification & Test Results
- `npm test`: 160 passed, 1 ignored (the speed test).
- `npm run test:stress`: 34/34 on the 0.3.0 build.
- Regression vs 0.2.1 (`--dump-state`, same `TT_DATA_DIR`): Antigravity/Claude/Codex rows and sessions identical except the hour(s) still being written by a live session.
- Speed (owner's machine, no new tool installed): steady scan +2.4 ms with all tools vs the first three only; listing the 16 new tools 2.2 ms.
- Translations: all 20 languages have the 13 new keys with matching `{placeholders}`; no new gaps versus 0.2.1 (some legacy en-only keys such as `tray.*` live in `i18n.rs` instead).

## 8. Known Blockers & Failed Approaches
- The beta readers are checked only against formats published by tokscale/ccusage, not real files. Expect issues via the "A tool counts wrong" form.
- Copilot scope names ("Premium requests", "Chat", "Completions") and Gemini model ids are not translated.
- The stress test is Windows-only and needs a release build. A run with `TT_DATA_DIR` is its own instance.

## 9. Security & Guardrail Notes
- Never commit `*.exe` (an old `Token Tracker-old.exe` sits in the repo root).
- README screenshots use synthetic data only.
- Each login token goes only to its own provider (Gemini: `cloudcode-pa.googleapis.com`; Copilot: `api.github.com`), never stored or logged. `login_cmd` comes from the registry, never from the UI.

## 10. Exact Next Action (< 2 min) & Acceptance Criteria
Owner: review `feat/more-tools` (start with Settings → Layout → Tools → "Show all supported tools"), then merge to `main` and push tag `v0.3.0`. Acceptance: the draft release's portable zip starts, shows "Tallyo 0.3.0", and with only Antigravity/Claude/Codex looks like 0.2.1 apart from the "Fetch limits" switches.
