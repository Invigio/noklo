# Changelog

## 0.5.1 beta (2026-12-27)

Responsive layout polish and hybrid multi-computer filtering & attribution across **50 languages**.

### Multi-Computer Filtering & Attribution
- **Global computer switcher.** When 2+ synced computers share a folder, a top-bar switcher lets you view **All (N)** or focus on a single machine across **Overview** and **Projects** (with clear local-only notices on **Limits** and **Sessions**).
- **Per-computer breakdown & chart grouping.** Added a proportional breakdown bar with clickable machine filter chips in **Overview** and **Projects**, a **Tools / Computers** toggle on charts, and machine color dots on project rows.
- **Settings controls & CSV export.** Added per-machine color dots, **View only** shortcuts, and include/exclude toggles (`syncHiddenMachines`) under **Settings → Data → Other computers**. CSV export now adds a `machine` column and filters to the selected machine when active while keeping `noklo-*.json` v1 files 100% backwards-compatible.
- **Full localization.** Added 10 new multi-computer & chart keys across all 50 languages (`514` UI keys).

### Responsive UI & Layout Fixes
- **Zero top-bar collisions (`760–1920 px`).** Replaced the rigid top-bar grid with a container-responsive flex/grid layout that cleanly wraps period tabs onto a second row on narrow windows, hides verbose update text below `1180 px` (keeping the status dot), and prevents overlapping currency/period buttons.
- **Models table & single-column order.** Tightened `Models` cell spacing so all 8 columns including **Cost** fit cleanly at `≥ 1360 px` with full tooltips for truncated names, and placed **Models** above *All periods* / *When you work* in single-column mode.
- **No horizontal blowouts.** Fixed `minmax(0, 1fr)` grid tracks in **Projects** and **Overview**, added wrapping to **Sessions** filter chips, made **Price history** and project period tiles container-responsive, and added keyboard-focusable scroll regions (`role="region" tabindex="0"`).
- **Narrow sidebar & Settings tabs.** Kept **Mini**, **?**, and **Update** banners accessible as compact icon buttons at `≤ 1000 px`, and updated the Settings tab indicator thumb for 2D `translate(x, y)` positioning when tabs wrap.

## 0.5.0 beta (2026-12-27)

Massive release consolidating everything built since `0.2.1 beta` — **22 AI coding tools**, **50 languages**, **149 currencies**, **MacBook Touch Bar / Notch HUD / dual-ring tray**, **clean OS AppData storage**, **minimal zero-installer downloads**, and **Noklo's new geometric owl identity**.

### Brand, Storage & Minimal Downloads
- **New identity: Noklo.** Updated app icon, vector mark, transparent tray owl mark, CLI (`noklo-cli`), sync prefix (`noklo-`), Touch Bar identifiers, and repository (`Invigio/noklo`).
- **Zero-installer standalone releases.** Each release now publishes only the **6 standalone files** (Windows x64/ARM64 `.exe`, macOS Apple Silicon/Intel `.zip`, Linux x64/ARM64 `.AppImage`) plus a single `SHA256SUMS.txt` — no redundant installer bloat.
- **Clean OS AppData storage & folder picker.** Data now lives in `%APPDATA%\Noklo` (Windows), `~/Library/Application Support/Noklo` (macOS), or `~/.local/share/Noklo` (Linux) with no extra folder created next to the executable. Existing legacy folders migrate automatically with byte-size verification before cleanup. Switch or restore the data folder anytime in **Settings → Data** (`location.json` shared with `noklo-cli`).
- **One-click self-updater.** Clicking **Update & restart** downloads the standalone release file directly from GitHub, verifies SHA-256 against `SHA256SUMS.txt` (plus optional Ed25519 signature via `NOKLO_UPDATER_PUBKEY`), swaps the running binary safely with rollback, and relaunches.

### 22 AI Coding Tools & Live Plan Limits
- **19 new tool readers (beta):** Gemini CLI, Qwen Code, OpenCode, Pi (and Oh My Pi), Kimi (CLI & Code), Factory Droid, GitHub Copilot CLI, Grok CLI, Amp, Cline, Roo Code, Kilo Code (VS Code & CLI), Goose, Zed Agent, Mux, Kiro CLI, Cursor (`cursorDiskKV` bubbles, never reads auth keys), Claude Desktop Cowork, and Windsurf (cached plan quotas, no cookies).
- **Gemini CLI & Copilot CLI quotas.** Daily per-model Gemini CLI quotas (with in-memory OAuth refresh, never mutating `oauth_creds.json`) and GitHub Copilot monthly premium requests (plaintext config only, never touches system keychain).
- **Extra account folders (Claude Code & Codex).** Add Work / Personal config folders under **Settings → Tools** (gated by native folder picker) to combine usage and poll limits per profile.
- **Claude Code status line limits.** Optional one-click integration writes `statusLine` into `~/.claude/settings.json` (preserving your existing status line and backup) so 5-hour and weekly limits keep updating even when OAuth sign-in expires.
- **Per-tool Fetch Limits switch & refresh sign-in.** Toggle limit polling individually per tool, and refresh expired logins directly via terminal for supported CLIs. Unused tools stay folded under *Show all supported tools*.
- **Deleted log retention.** Claude Code removes logs older than 30 days; Noklo archives their aggregated usage so Year and All-time totals never shrink (toggle & clear under **Settings → Data**).

### HUD, Touch Bar, Tray & Mini Customization
- **MacBook Pro Touch Bar Control Strip.** Live quota & spend pill across all apps with an expandable modal bar on tap (dynamic `DFRFoundation` load; disabled with `--features mas`).
- **Notch HUD pill.** Optional always-on-top pill at the top center of the screen with automatic horizontal sizing and re-centering.
- **Dual concentric tray rings & macOS menu bar text.** Inner ring tracks the tightest short (`5h`/daily) window, outer ring tracks the tightest long (weekly/monthly) window, with optional compact spend/limit text beside the macOS icon.
- **Per-HUD data source, period, tool attribution & live previews.** Independently pick which tools and period (`Today` / `Week` / `Month`) feed **Notch HUD** and **Touch Bar**, toggle `% used` vs `% left`, show tool icons / short tags (`AG`, `CC`, `CX`…), and preview changes live inside **Settings → Alerts & HUD**.
- **Customizable Mini window & global shortcut.** Hide zero-usage tools, toggle limit bars / second metric / `/compact` warning, and customize per-tool visibility from either Settings or Mini’s inline drawer (`⚙`). Open/close Mini anywhere with a global hotkey.

### 50 Languages, 149 Currencies & Redesigned Settings
- **50 world languages (with RTL support).** Added 30 languages including RTL (`ar`, `fa`, `ur`, `he`) with native UI strings and native Rust tray/notification packs (`504` UI keys + `35` native keys × `50` languages).
- **149 ISO 4217 currencies & per-plan currency.** Top 50 global currencies plus every official currency across all 50 language zones (live FX via `open.er-api.com`), searchable pickers, favorites, and individual currency selection per subscription plan.
- **160 offline SVG flags & continent grouping.** Crisp 4×3 MIT flags with origin-first dual badges for pluricentric languages (`pt`, `en`, `es`, `fr`, `de`, etc.), globe icon for System, and CLDR continent filters.
- **Smart auto-currency matching (`autoCurrency`).** Single-currency languages switch automatically with an **Undo** toast; multi-currency languages open a non-blocking flag dialog to choose your preferred global currency.
- **Single-level Settings bar & live search.** Replaced the nested Settings rail with a horizontal pill bar (`General`, `Currency`, `Tools`, `Alerts & HUD`, `Data`, `Integrations`), sliding active thumb, instant settings search, and balanced 2-column widescreen cards.
- **Docked interactive Spotlight Tour & What's New dialog.** Zero-jump bottom-end 6-step tour (replayable anytime via `?` next to **Mini**) plus a 6-card What's New dialog on upgrades.

### Analytics, Alerts, Sync & Agent Guard
- **30-day "Where tokens leak" optimizer & ROI.** Subscription vs API/PAYG cost basis, high-context session detection, heavy tool loops, low cache hit alerts, cheaper-plan advisor, plan value multiples, and switch advice ("use X instead").
- **Configurable `/compact` context threshold.** Adjustable warning threshold (`30–99%`, default `82%`) wired into notifications, Touch Bar `⚠`, Notch HUD, Mini, and Sessions.
- **Deeper session, project & timeline views.** Git branch badges, tool call counts, subagent counts, "Most expensive" session sort, low-cache project hints, burn-down chart per limit, 5-hour window planner, 12-month cost heatmap, forecast ranges, day notes on charts, client CSV reports, and 1200×630 PNG share cards.
- **Smart alerts with jitter protection.** Custom limit warning thresholds (up to 4), "use it before it renews" reminder, unusual-day spike warning (3× usual cost), Monday weekly summary, opt-in provider outage warnings (Claude, OpenAI, GitHub), and 5-minute `resets_at` jitter bucketing.
- **Multi-computer shared-folder sync.** Conflict-free hourly sync across OneDrive, Dropbox, Syncthing or network drives (`noklo-<id>.json`; backward-compatible with legacy `tallyo-*.json`).
- **Agent guard (`noklo-cli check` & `noklo-cli mcp`).** Exit-code hook guard (`0` ok, `10` warn, `11` hit, `20` stale) and stdio JSON-RPC 2.0 MCP server (`get_quota_status`, `get_usage_summary`) with one-click MCP config copy in Settings.
- **Demo mode & hardening.** Isolated `TT_DEMO=1` demo mode with all 22 tools, private short-lived SQLite copies (zero leftover empty cache folders), zstd bomb limits, CSV formula escaping, CSP hardening, and pinned CI workflows (`229` Rust unit tests passing, zero clippy warnings).

### Changed
- Quieter visual design without coloured side stripes, redundant caps, or cramped limit headers; Overview displays the top 5 tools plus *Other tools (N)* when many tools are active.
- Maker logos shown next to models and tools (Lobe Icons MIT / Simple Icons CC0).
- Antigravity, Claude Code and Codex usage totals remain unchanged against `0.2.1`.

## 0.2.1 beta (2026-12-03)

A small fix release: better wording, animations that keep up with fast clicking, and a quicker way back when the Claude Code sign-in expires.

### New
- **"Refresh sign-in" button for Claude.** When the Claude Code sign-in has expired, the Claude limits card has a button that opens a terminal with `claude`. Starting Claude Code renews the sign-in. Tallyo notices the renewed sign-in by itself and shows the limits again within about a minute, with no more clicks.

### Fixed
- **Animations no longer vanish when you click fast.** Before, clicking more often than every 0.4 s turned animations off completely. Now they get shorter so they keep up with your clicks, and they are skipped only for very fast clicking (under 0.15 s apart).
- **Grammar of counts.** Texts like "2 resetów limitu" (Polish) or "1 limit resets" (English) were wrong for some numbers. The number now comes after a colon ("Limit resets available: 2, the next one expires in 9 d"), so it reads correctly in every language. The Polish folder bar was fixed the same way.

## 0.2.0 beta (2026-12-03)

The second beta: faster than ever under heavy clicking, project folders, your own date ranges and comparisons, historical prices, 20 languages and 24 currencies.

**Token Tracker is now Tallyo**, with a new icon: a limit ring around tally bars. The repository moved to [github.com/Invigio/tallyo](https://github.com/Invigio/tallyo) (old links redirect). Your settings, folders and history carry over (the app keeps its internal id). The portable build's data folder is now `Tallyo-data`; an existing `TokenTracker-data` next to the app is still used.

### New
- **Project folders.** Drag a project onto another to make a folder, onto a folder to add it, or onto the bar above the search box to take it out. The new folder is named after what the projects have in common and its name is open for typing right away. Every change can be undone. Projects whose names start the same are suggested as folders, the most expensive first. Rename a folder with a double click, or from its header. Prefer not to drag? The "…" menu next to a project does the same, also from the keyboard.
- **Your own date range.** "Range" next to the periods opens a calendar: click the first and the last day, or use a quick pick (last 7, 30 or 90 days, this or last month, this year). Projects have a "Range" tile too.
- **Compare with the period before.** The chart draws the previous day, week, month, year or range as outlines behind the bars, and says how much more or less it is so far ("Now 632 M · before 343 M +84 %").
- **Chart grouping.** Bars per hour, day, week, month or year, whatever makes sense for the period.
- **Your own calendar.** The range picker is a calendar drawn by the app instead of the system date field: the range follows the pointer while you pick the end, future days can't be picked, and it opens above the button when there is no room below.
- **Historical prices.** Old usage is costed at the list price of the day it happened, also from before the app was installed ([llm-prices.com](https://www.llm-prices.com) by Simon Willison). Prices → Price history shows when each of your models changed price, and announced future changes, or every model with a search.
- **20 languages,** the set most apps and games ship: English, 简体中文, 繁體中文, Español, हिन्दी, Português, Русский, 日本語, Deutsch, Français, 한국어, Italiano, Türkçe, Bahasa Indonesia, Tiếng Việt, Polski, Українська, Nederlands, ไทย, Svenska. Pick one from a list that shows each language in its own name. "System" follows your system language (Chinese in Taiwan or Hong Kong gets Traditional), or English when it isn't one of these. Plurals follow each language's own rules. The tray menu and notifications are translated too. Right-to-left languages such as Arabic are not in yet.
- **24 currencies,** among them CHF, JPY, CNY, KRW, BRL, CAD, AUD, INR, SEK, CZK. The currency at the top is now a list: star your favourites (★) and they come first. The same list is in Settings → Money.
- **Update check.** The app asks GitHub every few hours whether a newer version is out (betas included) and shows a note in the side menu with a link to the download page. Settings → Updates has a "Check now" button, and the check can be turned off there. Nothing about you is sent.
- **Limit renewed notification.** An optional system notification as soon as a limit you have used starts over (Settings → Behaviour). It comes within about 20 seconds of the renewal time, once per renewal, and not for renewals that happened while the computer was off.
- **"How much earlier" in the pace warning:** "At this pace it runs out tomorrow 20:05, 4 h before it renews."

### Changed
- **Projects:** the list always shows all time. A project's period is picked with the tiles under its numbers and doesn't change the rest of the tab.
- The period tiles sit right under a project's numbers, and nothing above them changes height when you switch, so a click always lands where you aim.
- The mini window shows the most used limit right now, not one that has already renewed.
- Settings changed in one window show in the other (main and mini) at once.
- The llm-prices.com link in Price history opens in your browser.
- Settings: language and main currency are lists; the old "renewed after 95 %" notice is replaced by the new optional one.

### Faster and steadier
- Saving settings and reading the data no longer block the window, so it reacts at once, even with years of history.
  - Settings show the new value immediately and are saved behind it; fast clicks are merged and the last one always wins.
  - Background updates send only the rows that changed instead of the whole history, and wait for a pause in clicking.
  - Totals for every period are worked out in one pass and kept until the data changes.
  - Number and money formatters are reused instead of being built hundreds of times per redraw; the tray totals are worked out off the main thread.
- Fixed: very fast clicks on the menu were lost. A click with a small mouse move started dragging the link (🚫 cursor) or selecting text. The menu, periods and rows now react when the button goes down.
- Fixed: after very fast clicking the side menu stopped reacting for seconds (the browser throttled the many address changes).
- Fixed: switching periods moved the rows under the pointer.
- Fixed: hiding a tool could break the Overview chart; two updates arriving together could leave older data on screen.

### For developers
- `npm run test:stress` (and `:heavy` with 50,000 synthetic rows) drives the real app through the DevTools protocol with mouse and keyboard as fast as it accepts input, and fails on lag, errors, layout shifts under the pointer or a screen out of sync with the settings. 34 scenarios.
- A run with its own `TT_DATA_DIR` is a separate instance, so the test runs next to an open copy of the app.
- 24 Rust tests, among them: only changed rows are resent, old usage uses the historical price, renewal notifications fire once, 8 threads saving settings at once lose nothing, project folders are cleaned, version comparison for the update check.
- CI also checks every translation file and the stress test scripts.

## 0.1.0 beta (2026-12-01)

First public beta. Native shell with a Rust engine (Tauri 2).

Changes since the internal build:
- Limits are listed the same way in every tool: 5-hour first, then weekly (Antigravity was reversed).
- The currency switch shows only where amounts are converted (Overview, Projects).
- Exchange rates are taken per 1 USD (open.er-api.com, fallback ECB via Frankfurter) instead of through PLN.
- Tools and the side menu are reordered by dragging (keyboard: arrow keys on the grip).
- The mini window lets you pick cost or tokens, and today, week or month.
- The live indicator says how long ago the data last changed.
- Weekly and monthly pace warnings use the average over the whole period and add the time the 5-hour limit is used up, so one busy day no longer predicts the week runs out tomorrow.

### Everything in this release
 Native shell with a Rust engine (Tauri 2).

- **Light:**
  - starts in about 0.2 s
  - about 115 MB of RAM with the window open, 12 MB in the tray
  - 3–5 MB download
- **Every system:** Windows, macOS and Linux, each for x64 and ARM64, each as an installer and as a portable build.
- **Usage and cost** for Antigravity (app, IDE, CLI), Claude Code and Codex.
  - Broken down per tool, model and project.
  - Periods: today, yesterday, week, month, year and all time.
- **Plan limits with countdowns:**
  - Antigravity: 5-hour and weekly quota per model group.
  - Claude Code: 5-hour, weekly and per-model limits.
  - Codex: limits and reset credits.
  - A burn-rate forecast tells you when a limit runs out if that happens before it renews.
- **Prices downloaded daily** from LiteLLM and OpenRouter, and you can override any of them.
- **Currencies:** USD, EUR, PLN and GBP, converted straight from USD.
- **Projects** with their own dashboard, **sessions** with how full each context window is, **budgets**, period forecast, spend over the last hour, cache savings.
- **More:** work-rhythm heatmap, mini always-on-top window, CSV export, notifications, tray tooltip with the tightest limits.
- **Interface:** English and Polish, light and dark themes, smooth animations. You choose whether × goes to the tray or quits.
- **Usage priced at the rate of its day:** price changes are recorded with their date.
- **Real-time updates:** the app watches the tools' log folders.
- **Personal layout:** order and visibility of tools and of the side menu. Unused tools are hidden automatically.
- **Limits:** ring gauges, renewal time, and a pace warning. Each limit can be pinned to Overview (by default Overview shows Antigravity's Gemini quota, Claude Code 5 h + weekly, and Codex).
- **Codex limit resets:** what each one resets, when it was granted and when it expires.
- **CSV export** has its own period picker.
- Everything runs locally. No network port is opened.
