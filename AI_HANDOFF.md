# AI Handoff: Tallyo (formerly Token Tracker)

## 1. Task Goal & Scope
Release 0.3.0 beta (branch `feat/more-tools`): 16 more AI coding tools on top of Antigravity, Claude Code and Codex, 19 in all, read from their local logs, plus Gemini CLI and Copilot limits. A user with only the first three must see the same app as before. Spec (Polish): `docs/superpowers/specs/2026-12-03-more-tools-design.md`.

## 2. Current Status & Progress
0.3.0 beta is committed on `feat/more-tools` (39 commits, not pushed, not tagged, not merged). Final whole-branch review: ready to merge. The owner has not yet chosen: merge locally, push + pull request, or keep the branch.
All ideas (audit + parked follow-ups), with status, are in `docs/ideas.md`. 2026-12-07, committed locally on `feat/more-tools` (owner: keep it local, no push yet): history archive, configurable alert levels, Claude limits from the status line (`statusline.rs`), plan prices + plan value + switch advice (`advisor.rs`), tray limit ring (`trayicon.rs`) + burn-down chart, `status.json` + `tallyo-cli` (`src/bin/tallyo-cli.rs`), no empty SQLite copies folder. Owner (2026-12-08): no release yet; everything stays in 0.3.0 (unreleased), CHANGELOG has one 0.3.0 section. Also done: multi-machine data (`sync.rs`). `tallyo-cli` is in the release downloads (release.yml). Open: cheaper-plan advice, charts split per machine.
2026-12-08 (owner: no release yet, stay on 0.3.0): "use it before it renews" reminder (`limits::unused_soon`, setting `useItAlerts`, off by default), unusual-day warning (`engine::usual_day`/`is_spike`, `spikeAlerts`, on by default), Overview "Last 12 months" (`renderYear`), share card PNG (`drawCard` + `save_png`), `tallyo-cli` in release.yml, Factory/Mux logos removed (no usable licence). Later the same day: 5-hour planner (`plan5h`, Limits), client report CSV (`projectReport` + `save_csv`), forecast range (`forecastBand`), weekly summary (`check_weekly`, `weeklySummary`). Then: cache hint per project (`hero.cacheLow`), session analysis (`Session.tools` from the Claude/Codex readers, session `usage` per model from `aggregate`, counted once per message; Sessions → Most expensive), global mini-window shortcut (`tauri-plugin-global-shortcut`, setting `shortcut`, refused ones roll back). Then: provider outage warning (`status.rs`, `check_status`, setting `statusAlerts`, off by default; only major/critical, only tools in use), notes on days (setting `notes`, cleaned by `engine::clean_notes`: real day, 140 chars, max 500; `renderNotes` + dots in `renderChart`). Then: quieter look (no stripes/side bars/capital labels/"·"), demo mode (`demo.rs`: `TT_DEMO=1`, `npm run demo`; one made-up session per tool and file name, limits for the five tools with limits, data in app data/demo-data, own instance, Claude status line install refused) and `splitItems` (top 5 + "Other tools" when more than six tools). Tests 197 + 2 pass; stress 33/34, the failed one ("limits pins spam") had no limit cards because the Claude sign-in had expired and Antigravity was not running.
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
- `npm run build:exe`: release build without installers, copied to `Tallyo.exe` in the repo root (the one current build; `scripts/copy-build.mjs`). Run the root copy, so the build in `src-tauri/target` is never locked; close it before the next build so the copy can be replaced. `tallyo.exe --dump-state <file>` (with `TT_DATA_DIR`) writes the UI state for engine comparisons.
- Node 24 over WebView2 / headless Edge remote debugging (stress test, screenshots of `renderer/index.html?mock=<state.json>`).

## 7. Empirical Verification & Test Results
- `npm test`: 186 passed + 2 (tallyo-cli), 1 ignored (the speed test).
- `npm run test:stress`: 33/34 on the final build; the failed scenario ("projects: folders + own period", one 1.8 s spike right after the build) passed 3/3 on re-run.
- Regression vs 0.2.1 (`--dump-state`, same `TT_DATA_DIR`): Antigravity/Claude/Codex rows and sessions identical except the hour(s) still being written by a live session.
- Speed (owner's machine, no new tool installed): steady scan +3.45 ms with all tools (budget 5 ms) vs the first three only; listing the 16 new tools 2.2 ms.
- Translations: all 20 languages have the 13 new keys with matching `{placeholders}`; no new gaps versus 0.2.1 (some legacy en-only keys such as `tray.*` live in `i18n.rs` instead).

## 8. Known Blockers & Failed Approaches
- **History archive (fixed 2026-12-07):** a log gone from disk is kept in `cache-v4.json` as `CacheEntry.gone` (serde default, cache version unchanged): events stay, meta is cut to the project (no sessions, no Codex limits). Live entries aggregate before archived ones, so a message in both is booked under the live copy. A file that comes back is re-parsed. Setting `keepHistory` (default on; off = old behaviour, archive dropped at the next scan); `clear_archive` command + Settings → Your data ("Clear archive" needs a second click within 4 s). State: `archive.files`; `files` counts only logs on disk. Tests: `deleted_log_keeps_its_usage`, `archive_off_drops_deleted_logs`, `clear_archive_drops_only_deleted_logs`.
- Parked from 0.3.0: merged-session call counts may over-count (Copilot OTEL, OpenCode migration); portable build leaves an empty `%LOCALAPPDATA%\tallyo\sqlite`; locked SQLite copies are swept only at next launch; Gemini token never refreshed; Copilot limits only with a plain-text token; Kiro reasoning always 0.
- Smaller limits accepted in review and open questions (Copilot internal API terms, Antigravity writing into `~/.gemini/tmp`, translation quality): `docs/ideas.md` section 9.
- Build tip: no more `CARGO_TARGET_DIR=src-tauri/alt`; use `npm run build:exe` and run the root `Tallyo.exe`. Old builds and the old portable `TokenTracker-data/` in the root were deleted on 2026-12-07 (real data is in `%APPDATA%\io.github.tokentracker\data`).
- The beta readers are checked only against formats published by tokscale/ccusage, not real files. Expect issues via the "A tool counts wrong" form.
- Copilot scope names ("Premium requests", "Chat", "Completions") and Gemini model ids are not translated.
- The stress test is Windows-only and needs a release build. A run with `TT_DATA_DIR` is its own instance.

- **Status line (2026-12-07):** `tallyo --statusline` (handled before the single-instance plugin) reads Claude Code's stdin JSON, saves `rate_limits` to `<cache dir>/tallyo/claude-statusline.json`, prints "5h 62% · 7d 40%" or runs the user's previous status line (kept in `claude-statusline-prev.json`; Git Bash, else cmd on Windows). `limits::claude()` = OAuth + `statusline::overlay`; `Limits::poll` also lays a new reading over the state without a request. Install/remove only from Settings (`statusline_set`), backup `settings.json.tallyo-backup`; `serde_json` has `preserve_order` so the user's key order stays. `rate_limits` is documented at https://code.claude.com/docs/en/statusline (Pro/Max/Ultra, after the first answer).
- **Other computers (2026-12-07):** settings `syncDir`, `machineName` (default: host name), `machineId` (16 hex, made once, a patch can't change it). With an existing `syncDir`, `Engine::publish` writes this computer's rows to `<syncDir>/tallyo-<id>.json` (tmp + rename; when missing, or at most once a minute after a change; at once after a rename or a new folder) and `sync::Remotes` reads the other files (by size + mtime, broken files skipped, own file never read), `sync::merge` sums them into the snapshot rows. Sessions, files and limits stay local. State: `machines` [{id, name, this, updatedAt ms, tokens}]. Command `pick_sync_dir` (folder dialog); changing the folder or name rescans in a thread. Tests: `machines_share_usage_through_a_folder`, `a_new_name_is_written_at_once`, `machine_id_cannot_be_changed_by_a_patch`, plus `sync.rs` tests.
- **GUI exe and terminals:** `Tallyo.exe` is a Windows-subsystem program: pipes work (status line), a console doesn't. That is why `tallyo-cli` is a separate console binary (`default-run = "tallyo"` in Cargo.toml).

## 9. Security & Guardrail Notes
- Owner rule: no `Co-Authored-By` / Claude attribution lines in commit messages.
- Do not push, tag, merge or open a PR without the owner's explicit OK.
- Never commit `*.exe` (`Tallyo.exe` in the root is git-ignored).
- README screenshots use synthetic data only.
- Each login token goes only to its own provider (Gemini: `cloudcode-pa.googleapis.com`; Copilot: `api.github.com`), never stored or logged. `login_cmd` comes from the registry, never from the UI.

## 10. Exact Next Action (< 2 min) & Acceptance Criteria
Owner: choose how to integrate `feat/more-tools` (merge / pull request / keep). Then: review it (start with Settings → Layout → Tools → "Show all supported tools"), then merge to `main` and push tag `v0.3.0`. Acceptance: the draft release's portable zip starts, shows "Tallyo 0.3.0", and with only Antigravity/Claude/Codex looks like 0.2.1 apart from the "Fetch limits" switches.
The history archive is done; next from `docs/ideas.md`: Claude limits from the statusline (section 2).
