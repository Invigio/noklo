# More Tools (stage A: local only) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tallyo reads usage from ~15 more local AI coding agents (and plan limits for Gemini CLI and Copilot) through one tool registry, without changing a single number for Antigravity, Claude Code and Codex.

**Architecture:** A static registry (`src-tauri/src/tools.rs`) describes each tool: id, name, colours, beta flag, file lister, parser, watch roots, optional limits source and login command. Engine, limits, tray, notifications, watcher, settings defaults and the UI all read that list. Readers live one per file in `src-tauri/src/collectors/`, share helpers (read-only SQLite copy, cumulative → delta, VS Code storage roots), and return the existing `Parsed`, extended backward-compatibly for files that hold many projects and sessions.

**Tech Stack:** Rust (Tauri 2, serde, rusqlite bundled, notify), vanilla JS/CSS UI, `cargo test`, Node stress test.

**Spec:** `docs/superpowers/specs/2026-12-03-more-tools-design.md` (Polish). Read sections 3, 5, 6, 7 and 9a before starting.

## Global Constraints

- Tool ids `antigravity`, `claude`, `codex` never change; their rows, costs, sessions and limits stay identical (checked with `--dump-state`, Task 1 and Task 9).
- Read only. Never write, lock or log in to another tool's files. SQLite is read from a copy of `.db` + `-wal` + `-shm` in a Tallyo temp folder, without `immutable=1`.
- SQLite sources are re-parsed at most every 30 s.
- A tool that is not on disk costs only a few `stat` calls per scan; the scan with no new tool present is at most 5 ms slower than before.
- Old `cache-v4.json` must still load (no forced re-parse of the 3 old tools). If impossible, bump `CACHE_VERSION` and prove a full re-parse of the owner's data takes < 10 s.
- New tools: `beta: true`, a "beta" badge in the UI; counted everywhere (budgets, alerts, tray, notifications, CSV) like the old ones.
- No new secrets stored. Limits tokens are read from the tool's own login file only; never refreshed by Tallyo; sent only to their own provider. Per-tool "Fetch limits" switch, default on.
- Tool names are not translated. Every new UI string exists in all 20 languages (`renderer/i18n*.js`) with matching `{placeholders}`; `src-tauri/src/i18n.rs` gets new native strings in 20 columns in `LANGS` order.
- Formats come from tokscale (`junhoyeo/tokscale`, `crates/tokscale-core/src/sessions/*.rs`) and ccusage (`ryoppippi/ccusage`); both MIT. Learn the format, do not copy code. When they disagree, follow the newer one and say so in a comment at the top of the reader.
- A tool whose token fields cannot be established from those sources is dropped and listed in README as "planned". Never guess a format.
- Dedupe keys of new tools start with `<tool id>:` (the engine dedupes on one global set).
- Commit messages: no `Co-Authored-By` trailer (owner's rule).

## Review Focus

1. **A JSONL log mid-write** (last line cut off) → the reader skips the broken line and keeps the rest; it never returns `Err` for the whole file. Test: `<id>_partial_last_line` in every JSONL reader task.
2. **A session copied into another file** (forks in OpenCode, Pi; resumed sessions) → counted once. Test: `<id>_fork_counted_once` where the format has forks.
3. **Cumulative counters that go back to zero** (Droid settings rewritten, Grok session restarted) → negative delta becomes 0, never a huge `u64`. Test: `deltas_never_negative` in Task 3.
4. **Another tool holds its SQLite database open with a write in progress** → Tallyo reads the last committed state from its copy, or keeps previous data on error. Test: `sqlite_copy_reads_wal_while_writer_open` in Task 3.
5. **An existing user's `settings.json`** with the 3 old tools in custom order, one hidden → old order and visibility kept, new tools appended visible. Test: `old_settings_get_new_tools_appended` in Task 2.

---

### Task 1: Baseline and split `collectors.rs` into a module (no behaviour change)

**Files:**
- Create: `src-tauri/src/collectors/mod.rs` (types `Event`, `Session`, `Meta`, `Parsed`, `FileRef`, `ListFn`, `ParseFn`, helpers `home`, `walk`, `mtime_ms`, `sig`, `basename`, `parse_ts`, `u`, `percent_decode`, `AG_DIRS`, `sources()`)
- Create: `src-tauri/src/collectors/claude.rs`, `codex.rs`, `antigravity.rs` (moved code + their existing tests)
- Delete: `src-tauri/src/collectors.rs`

- [ ] **Step 1: Record the baseline.** Build the current release (`CARGO_TARGET_DIR=src-tauri/alt npx tauri build --no-bundle`), run `tallyo.exe --dump-state <scratch>/before.json` with `TT_DATA_DIR=<scratch>/dump`. Keep the file for Task 9.
- [ ] **Step 2: Move code** into the files above. Public paths used elsewhere (`collectors::home`, `collectors::AG_DIRS`, `collectors::sources`, the types) stay the same through `pub use` in `mod.rs`.
- [ ] **Step 3: Verify.** `cd src-tauri && cargo test` → all 24 tests pass. `cargo clippy` adds no warnings.
- [ ] **Step 4: Commit** `refactor: split collectors into one file per tool`. Also commit `docs/feature-audit.md`, the spec and this plan in a separate earlier commit `docs: feature audit and more-tools design`.

### Task 2: Tool registry

**Files:**
- Create: `src-tauri/src/tools.rs`
- Modify: `src-tauri/src/collectors/mod.rs` (`sources()` from registry), `src-tauri/src/limits.rs:514` (default sources from registry), `src-tauri/src/lib.rs:28` (`TOOL` replaced by `tools::name(id)`), `src-tauri/src/lib.rs:580` (`watch_logs` from registry), `src-tauri/src/engine.rs:123` and `merge_settings` (`engine.rs:541`), `engine.rs` `state()` adds `"tools"`.

**Interfaces:**
- Produces:
```rust
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub color: (&'static str, &'static str), // (light, dark) hex "#RRGGBB"
    pub beta: bool,
    pub files: collectors::ListFn,
    pub parse: collectors::ParseFn,
    pub watch: fn() -> Vec<(std::path::PathBuf, bool)>, // (root, recursive)
    pub limits: Option<(limits::SourceFn, i64)>,       // (source, poll interval ms)
    pub login_cmd: Option<&'static str>,               // run in a terminal to refresh sign-in
}
pub fn all() -> &'static [Tool];
pub fn get(id: &str) -> Option<&'static Tool>;
pub fn name(id: &str) -> &'static str;               // "" if unknown
pub fn detected(t: &Tool) -> bool;                   // any watch root exists
pub fn json() -> serde_json::Value;                  // [{id,name,color:[l,d],beta,detected,hasLimits,loginCmd}]
```
- First three entries, in this order, keep today's values: `antigravity` ("Antigravity", `#2E5BE6`/`#6B8FF5`, limits 60 000 ms), `claude` ("Claude Code", `#C7860E`/`#E2A43A`, limits 180 000 ms, login `claude`), `codex` ("Codex (ChatGPT)" in UI / "Codex" in tray — keep both: registry name "Codex", UI keeps its own label for codex only, `#0B8A73`/`#33B596`, limits 180 000 ms).
- `state()` JSON gains `"tools": tools::json()`.

- [ ] **Step 1: Write failing tests** in `tools.rs`: `ids_unique_and_lowercase`, `colors_are_hex_and_distinct` (all light colours distinct, all dark distinct), `first_three_are_the_old_tools` (ids and colours above), `sources_match_registry` (`collectors::sources()` ids == `all()` ids in order). In `engine.rs`: `old_settings_get_new_tools_appended` — input `{"tools":[{"id":"codex","visible":false},{"id":"claude","visible":true},{"id":"antigravity","visible":true}]}`; expect first three unchanged, then every other registry id with `visible: true`; and `unknown_tool_ids_dropped` (an id not in the registry disappears).
- [ ] **Step 2: Run** `cargo test tools:: engine::tests::old_settings` → fail (module missing).
- [ ] **Step 3: Implement** the registry and wire every listed call site to it. `merge_settings` appends missing registry tools and drops unknown ids after deserializing. `watch_logs` watches each `watch()` root that exists, and every 5 minutes (tick % 15 in the 20 s loop) adds roots that have appeared since (a tool installed while Tallyo runs).
- [ ] **Step 4: Run** `cargo test` → all pass.
- [ ] **Step 5: Commit** `feat: tool registry`.

### Task 3: Data model for multi-session files + shared reader helpers

**Files:**
- Modify: `src-tauri/src/collectors/mod.rs`, `src-tauri/src/engine.rs` (`CacheEntry`, `scan_with`, `aggregate`)
- Create: `src-tauri/src/collectors/common.rs`

**Interfaces:**
- `Event` gains a 10th field `#[serde(default)] pub String` = project override ("" = use `Meta.project`). Add `Event::new(ts, model, input, output, cache_read, cw5m, cw1h, reasoning, key) -> Event` and use it at every existing construction site.
- `Session` gains `#[serde(default)] pub id: Option<String>`. `Meta` gains `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub sessions: Vec<Session>`.
- `FileRef` gains `pub min_interval_ms: i64` (0 for files, 30 000 for SQLite). `CacheEntry` gains `#[serde(default)] parsed_at: i64`. `scan_with`: if the sig changed but `now - parsed_at < min_interval_ms`, skip and keep the old sig (so the next scan retries).
- `aggregate`: bucket project = `ev.9` if non-empty, else `meta.project`; sessions = `meta.session` plus each of `meta.sessions` (id = `Session.id` if set, else today's file-name id).
- `common.rs`:
```rust
pub fn sqlite_copy(db: &Path) -> Result<rusqlite::Connection, String>; // copies db, -wal, -shm to temp_dir()/tallyo-sqlite/<hash of path>/, opens read-only
pub fn deltas(totals: &[(i64, u64)]) -> Vec<(i64, u64)>;              // cumulative → per-step; a drop restarts from the new value, never negative
pub fn jsonl_lines(path: &Path) -> Result<Vec<serde_json::Value>, String>; // skips lines that fail to parse (partial last line), strips a BOM
pub fn vscode_storage_roots(ext_id: &str) -> Vec<PathBuf>;            // globalStorage/<ext_id> under Code, Code - Insiders, VSCodium, Cursor, Windsurf (Win %APPDATA%, mac ~/Library/Application Support, Linux ~/.config) + ~/.vscode-server/data/User/globalStorage
pub fn env_dir(var: &str, default: PathBuf) -> PathBuf;               // non-empty env var wins
pub fn data_home() -> PathBuf;                                        // $XDG_DATA_HOME or ~/.local/share (used on all OSes, as the tools do)
```

- [ ] **Step 1: Write failing tests:** `old_cache_entries_still_load` (a `CacheFile` JSON with 9-element event arrays and no `sessions`/`parsed_at` deserializes, `v == 4`), `event_project_overrides_meta` (two events, one with `ev.9 = "web"`, land in two rows), `many_sessions_from_one_file` (`meta.sessions` with 3 sessions → 3 session entries with their ids), `sqlite_throttled_to_30s` (sig changes twice within 30 s → parsed once), `deltas_never_negative` (`[(1,100),(2,250),(3,40),(4,90)]` → `[(1,100),(2,150),(3,40),(4,50)]`), `sqlite_copy_reads_wal_while_writer_open` (WAL-mode db in tempdir, second connection inserts a committed row and keeps a write transaction open; `sqlite_copy` sees the committed row), `jsonl_skips_partial_line`.
- [ ] **Step 2: Run** `cargo test` → new tests fail.
- [ ] **Step 3: Implement.** If serde rejects the defaulted 10th tuple field, pick another shape that keeps `old_cache_entries_still_load` green (e.g. `Meta.event_projects: Vec<(u32, String)>` index map); do not change the test.
- [ ] **Step 4: Run** `cargo test` → all pass.
- [ ] **Step 5: Commit** `feat: per-event projects, multi-session files, reader helpers`.

### Task 4–7: Readers (one task per group below, same steps)

Each reader is `src-tauri/src/collectors/<id>.rs` with `pub fn files() -> Vec<FileRef>`, `pub fn parse(&Path) -> Result<Parsed, String>`, `pub fn watch() -> Vec<(PathBuf, bool)>`, registered in `tools.rs` with `beta: true` and a colour from the new palette (spec §7: 18 distinct colours, contrast ≥ 3:1 against `--bg` in light and dark).

**Steps for every reader:**
- [ ] **Step 1: Read the sources** named in the table: the tokscale file `crates/tokscale-core/src/sessions/<file>.rs` (raw URL `https://raw.githubusercontent.com/junhoyeo/tokscale/main/...`) and the ccusage adapter for the same tool. Write the field map (paths per OS, env override, token fields, model, timestamp, session id, project, dedupe) as the reader's top comment, citing both sources. If token fields cannot be established: stop, add the tool to the README "planned" list in Task 9, skip the rest.
- [ ] **Step 2: Build fixtures** in `src-tauri/tests/fixtures/<id>/` by hand from the field map (SQLite fixtures are created by the test in a tempdir, not committed as binaries). Contain: 2 sessions, 2 models, cache read and write, reasoning where the format has it, one fork or repeated record where the format has them, a partial last line for JSONL.
- [ ] **Step 3: Write failing tests** `<id>_totals` (exact input/output/cache/reasoning sums of the fixture), `<id>_models_and_times` (model names as the pricing lookup expects them, timestamps in ms), `<id>_projects_and_sessions`, `<id>_fork_counted_once` (if forks), `<id>_partial_last_line` (if JSONL), `<id>_missing_dir_is_empty` (`files()` with no folder → empty, no panic).
- [ ] **Step 4: Run** `cargo test <id>_` → fail. **Step 5: Implement. Step 6: Run** → pass.
- [ ] **Step 7: Commit** `feat: <tool name> usage (beta)`.

| Task | id | Tool | tokscale file | Format notes (verify against sources) |
|---|---|---|---|---|
| 4 | `gemini` | Gemini CLI | `gemini.rs` | `$GEMINI_CLI_HOME` (tokscale) or `GEMINI_DATA_DIR` (ccusage), default `~/.gemini/tmp/*/chats/*.json` + `session-*.jsonl`. Input = `input + tool - cached` (clamp 0), cache read = `cached`, reasoning = `thoughts`. Project = `projectHash`; if `~/.gemini` holds a hash→path map use the folder name, else "". Must not touch `~/.gemini/antigravity*`. |
| 4 | `qwen` | Qwen Code | `qwen.rs` | `QWEN_DATA_DIR` or `~/.qwen`. Gemini CLI fork: reuse the Gemini parser through a shared function if the format matches. |
| 5 | `opencode` | OpenCode | `opencode.rs` | `OPENCODE_DATA_DIR` or `data_home()/opencode`: `opencode*.db` (tables `session_message`+`session`/`session_v2`, older `message`), legacy `storage/message/**/*.json`. Assistant rows only. Dedupe on embedded `id`; JSON ids already in SQLite skipped. Ignore the log's own `cost`. Project = `session.directory` / `path.root`. SQLite → `min_interval_ms = 30_000`. |
| 5 | `pi` | Pi / Oh My Pi | `pi.rs` | `PI_AGENT_DIR` or `~/.pi/agent/sessions/**.jsonl`, plus `~/.omp/agent/sessions/**`. First record `type:"session"` with `cwd`. `reasoning` is inside `output`. Dedupe on `responseId` when complete, else the composite key; across sessions. |
| 5 | `kimi` | Kimi CLI / Kimi Code | `kimi.rs` | `~/.kimi/sessions/**/wire.jsonl` (`StatusUpdate.token_usage`, model from `~/.kimi/config.json`) and `KIMI_CODE_HOME`/`~/.kimi-code/sessions/**/wire.jsonl` (`usage.record`, `usageScope == "turn"` only, strip `kimi-code/`). Dedupe by `message_id`, larger total wins. |
| 6 | `droid` | Factory Droid | `droid.rs` | `DROID_SESSIONS_DIR` or `~/.factory/sessions`: `<uuid>.settings.json` totals + `<uuid>.jsonl` transcript. List the settings file; parse both. Spread totals over assistant replies as tokscale does; no transcript → one event at file mtime. |
| 6 | `copilot` | GitHub Copilot CLI | `copilot.rs` | `COPILOT_HOME` or `~/.copilot`: `session-state/*/events.jsonl`, `otel/**/*.jsonl` (`COPILOT_OTEL_FILE_EXPORTER_PATH`). Read both sources' parsers; dedupe spans on full trace+span id. |
| 6 | `grok` | Grok CLI | `grok.rs` | `GROK_HOME` or `~/.grok/sessions/*/*/updates.jsonl`; cumulative `totalTokens` → `deltas()`, recorded as input (as tokscale does). |
| 6 | `amp` | Amp | `amp.rs` | `AMP_DATA_DIR` or `data_home()/amp` per ccusage. tokscale reads its own synced copy, so use ccusage only; drop if its native fields are unclear. |
| 7 | `cline` | Cline | `cline.rs` | `vscode_storage_roots("saoudrizwan.claude-dev")/tasks/*/` + `CLINE_DATA_DIR`/`~/.cline/data/sessions`. One shared parser `vscode_task::parse` for Cline, Roo and Kilo if formats match. |
| 7 | `roo` | Roo Code | `roocode.rs` | `vscode_storage_roots("rooveterinaryinc.roo-cline")/tasks/*/` |
| 7 | `kilo` | Kilo Code | `kilocode.rs`, `kilo.rs` | `vscode_storage_roots("kilocode.kilo-code")/tasks/*/` + `KILO_DATA_DIR`/`data_home()/kilo/kilo.db` (SQLite). |
| 7 | `goose` | Goose | `goose.rs` | `GOOSE_PATH_ROOT`, Win `%APPDATA%\Block\goose\data\sessions\sessions.db`, mac Application Support, Linux `data_home()/goose/sessions/sessions.db`. SQLite. |
| 7 | `kiro` | Kiro | `kiro.rs` | `~/.kiro/sessions/cli/*.json(l)`, `kiro-cli/data.sqlite3` (Linux `data_home()`, mac Application Support), IDE `globalStorage/kiro.kiroagent` under `%APPDATA%\Kiro` etc. |
| 7 | `zed` | Zed Agent | `zed.rs` | Win `%LOCALAPPDATA%\Zed\threads\threads.db`, mac `~/Library/Application Support/Zed/threads/threads.db`, Linux `data_home()/zed/threads/threads.db`. SQLite. |

Mux and Crush: same steps only if tokscale's `mux.rs` / `crush.rs` show where tokens live; otherwise "planned".

### Task 8: Limits for Gemini CLI and Copilot, generic sign-in button, per-tool limits switch

**Files:**
- Modify: `src-tauri/src/limits.rs` (new `pub fn gemini() -> ToolLimits`, `pub fn copilot() -> ToolLimits`; `open_claude_terminal` → `open_login_terminal(cmd: &str) -> bool`; credentials-changed fast path generalized to `login_file_changed_at(id) -> Option<i64>`), `src-tauri/src/tools.rs` (limits + `login_cmd: Some("gemini")`), `src-tauri/src/engine.rs` (`Settings.limits_off: Vec<String>`, default empty), `src-tauri/src/lib.rs` (`claude_login` → `tool_login(id: String)`, poll skips ids in `limits_off`).

- [ ] **Step 1: Read** CodexBar's Gemini and Copilot providers (`steipete/CodexBar`, `docs/providers.md` and the provider sources) for: credential file path and fields, endpoint(s), response fields → `Window { kind, used_pct, resets_at, scope }`. Gemini creds: `~/.gemini/oauth_creds.json`. Copilot: only if a token is readable from Copilot's own files (not the OS keychain, not a new device flow); otherwise Copilot gets no limits and README says why.
- [ ] **Step 2: Write failing tests** with recorded JSON responses (no network): `gemini_quota_windows` (response → windows with percentages and reset times), `gemini_expired_token_status` (401 → status `login`, `loginCmd` "gemini", no refresh request made), `copilot_quota_windows` (if Copilot is in), `limits_off_skips_poll` (`limits_off = ["gemini"]` → gemini source not called).
- [ ] **Step 3: Implement.** Gemini never calls Google's token refresh endpoint. Parsing is a separate pure function from the HTTP call so tests feed it JSON.
- [ ] **Step 4: Run** `cargo test` → pass. **Step 5: Commit** `feat: Gemini CLI and Copilot limits, per-tool limits switch`.

### Task 9: UI from the registry, translations, docs, release 0.3.0

**Files:**
- Modify: `renderer/app.js` (`APPS` at :6 built from `state.tools`, fallback to today's 3 when absent so `?mock=` screenshots work; colour lookup at :659 from `state.tools` colours for the current theme; `defaultPinned` at :891: old rules for the 3, otherwise pin only tools that have usage; generic sign-in button at :967 for any tool with status `login` and a `loginCmd`, calling `tt.toolLogin(id)`; Settings → Tools list at :1602: detected first, "not found on this computer" ones under a "Show all supported tools" toggle, beta badge, "Fetch limits" switch for tools with limits), `renderer/bridge.js` (`toolLogin: id => call('tool_login', { id })`, keep `claudeLogin` mapped to it; mock fallback), `renderer/style.css` (`--tool-<id>` set from JS on `:root`; keep `--ag/--cl/--cx`), `renderer/i18n*.js`, `src-tauri/src/i18n.rs`, `README.md`, `CHANGELOG.md`, `AI_HANDOFF.md`, `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (version `0.3.0`)
- Create: `.github/ISSUE_TEMPLATE/wrong-numbers.yml`

New UI keys (all 20 languages): `tools.beta` ("beta"), `tools.notFound` ("Not found on this computer"), `tools.showAll` ("Show all supported tools"), `tools.fetchLimits` ("Fetch limits"), `limits.loginRun` ("Sign-in expired. Run {cmd} to refresh it."), `tools.betaNote` ("Read from the format published by other open-source trackers, not yet checked against real data. Numbers look wrong? Open an issue.").

- [ ] **Step 1: Implement the UI changes** above.
- [ ] **Step 2: Translations.** Run the existing Node key check (every language has every key, same placeholders) → passes. `node --check` on all renderer files (as in `.github/workflows/ci.yml:23`) → OK.
- [ ] **Step 3: Regression.** Release build, `--dump-state` into `<scratch>/after.json` with the same `TT_DATA_DIR`; compare with `before.json`: rows, sessions and limits for `antigravity`, `claude`, `codex` identical (ignore `scannedAt`, `scanMs`, `tools`). Expected: no differences.
- [ ] **Step 4: Speed.** Time `e.scan()` on the owner's machine (no new tool installed) before/after with a `#[ignore]` test `scan_cost_without_new_tools`; difference ≤ 5 ms.
- [ ] **Step 5: Stress.** `npm test` all pass; `npm run test:stress` 34/34.
- [ ] **Step 6: Look at it.** Start the app; Overview, Limits and Settings look as before for the owner (3 tools); Settings → Tools → "Show all supported tools" lists the new ones with "beta" and "not found". Screenshot with `?mock=` state containing synthetic data for 6 tools for the README.
- [ ] **Step 7: Docs.** README: features line "18 tools", "Where the numbers come from" table with every tool, path and a "checked on: real data / published format" column, "planned" list (JetBrains AI, Cursor, Windsurf, dropped tools), credits to tokscale and ccusage, privacy note for Gemini/Copilot tokens. Issue template asks for tool, version, OS, and a log excerpt with message text removed (shows how). CHANGELOG `0.3.0 beta`. `AI_HANDOFF.md` updated (registry, readers, fixtures, decisions 9a).
- [ ] **Step 8: Commit** `feat: Tallyo 0.3.0 beta, 18 tools`.
