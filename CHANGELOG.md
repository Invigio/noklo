# Changelog

## 0.3.0 beta (unreleased)

Sixteen more AI coding tools in beta, history that no longer shrinks, Claude limits without the sign-in, and more. A new tool shows up only once it has usage on your computer.

### New
- **Rebrand to Noklo & clean OS AppData storage.** Renamed app, binaries, identifier (`io.github.noklo`), CLI (`noklo-cli`), sync prefix (`noklo-`, still reads legacy `tallyo-*.json`), statusline recognition, Touch Bar identifiers, and updater repo (`Invigio/noklo`) with the new geometric owl icon and transparent tray mark. Removed auto-created portable `*-data` folders next to the executable: Noklo now stores data in standard OS AppData (`%APPDATA%\Noklo` / `~/Library/Application Support/Noklo` / `~/.local/share/Noklo`), safely migrates & verifies legacy `Tallyo-data` / `TokenTracker-data` / `io.github.tokentracker` / cache files before deleting the old folders on first run, and adds **Change folder** / **Reset to default** in `Settings → Your data` backed by `%APPDATA%\Noklo\location.json` (shared by `Noklo` and `noklo-cli`; 504 i18n keys × 50 languages, 35 native Rust keys × 50 languages).
- **Per-HUD data source, period, tool attribution & live previews (Notch HUD & MacBook Touch Bar).** Choose which tools feed **Notch HUD** (`notchHiddenTools`) and **MacBook Touch Bar** (`touchBarHiddenTools`) and which period (`Today` / `Week` / `Month`) powers spend/tokens (`notchPeriod`, `touchBarPeriod`). Selecting one tool scopes both limits and spend/tokens/context alerts exclusively to that tool. Added a `Tool icon` chip showing each limit's owning tool logo (Notch) or short tag like `AG` / `CC` / `CX` (Touch Bar Control Strip), `% used` / `% left` + item toggles for Touch Bar, live inline preview pills in `Settings → Alerts & HUD`, calm off-state dimming, and fixed `trayicon::tightest_pair()` to skip globally hidden tools (`501` i18n keys × `50` languages).
- **Customizable context alert threshold, Notch HUD pill & Mini window.** Choose a custom context-window warning threshold (`30–99%`, default `82%`) in `Settings → Alerts & HUD` (wired to notifications, Touch Bar `⚠`, Sessions `/compact` badge, Notch HUD, Mini, and dynamic `{pct}%` descriptions across all 50 languages, 498 i18n keys total). Toggle which items appear on the Notch HUD pill (`5h`, `7d/30d`, `Cost`, `Tokens`, `/compact`) and switch between `% used` and `% left`, with automatic horizontal resize and re-centering (`resize_notch`). Customize the floating Mini window (hide `0` tools in period, toggle limit bars, second metric, `/compact` warning, and per-tool visibility) both in `Settings → Alerts & HUD` and from a compact inline drawer (`⚙`) in Mini’s header.
- **Docked zero-move Spotlight Tour & Settings shortcut polish.** Replaced the jumping floating tour card with a stationary bottom-end dock (persistent DOM controls, `Wstecz` kept disabled on step 1 so `Dalej` / `Gotowe` stays pinned at `Δx = 0 px, Δy = 0 px` across all 6 steps), added clickable progress pills and numbered spotlight badges (auto-flipping below top-edge targets), fixed the `.hero` bottom padding overhang slicing `Limity planów`, disabled `.view.enter` animation during the tour for accurate frame-0 measurements, and kept the Settings mini-window shortcut input + `Off` button on one horizontal row.
- **Single-level Settings bar, search, origin-first dual flags & 2-column pickers.** Replaced the nested Settings sidebar with a horizontal segmented tab bar (`General`, `Currency`, `Tools`, `Alerts & HUD`, `Data`, `Integrations`) featuring a sliding active pill and live `set.search` filtering (486 i18n keys × 50 languages). Balanced all sections into 2-column widescreen cards, removed duplicate currency controls from the **Currency** hub (moving the quick selector to `General → Look`), and showed the top-bar currency switcher on every view except `Prices`. Switched pluricentric languages to origin-first dual-flag badges (`Português` → `pt`+`br`, `English` → `gb`+`us`, `Español` → `es`+`mx`, `Français` → `fr`+`ca`, `Deutsch` → `de`+`ch`, `EUR` in the Portuguese currency prompt → `eu`+`pt`), replaced `System` flag with a globe icon, added ISO code tags to distinguish regional languages, and upgraded searchable pickers to a spacious 2-column grid.
- **6-section Settings redesign, dedicated global Currency Hub, offline SVG flags & smart auto-currency matching.** Rebuilt Settings into 6 clean sections (`General`, `Currency`, `Tools`, `Alerts & HUD`, `Data`, `Integrations`) with a sticky left rail (scrollable pill bar on narrow screens). Added 156 offline MIT 4×3 SVG flags (`flag-icons` + 3 geometric union emblems for `XOF`/`XAF`/`XCD`) so flags render crisply on Windows, macOS, and Linux. Grouped all 50 languages and 149 currencies by continent (using localized CLDR `reg.*` names across all 50 languages, 485 keys total) in both pickers and in the new dedicated **Currency** tab (active flag hero, favorites strip, instant search, continent filter chips, scrollable tile grid). Added `autoCurrency` (on by default): single-currency languages switch automatically with an **Undo** toast, while multi-currency languages (`en`, `pt`, `es`, `fr`, `de`, `ar`, etc.) open a non-blocking flag dialog to pick your global currency or keep the current one.
- **50 world languages (with RTL support) & 149 currencies.** Expanded UI and native tray/notifications from 20 to 50 languages (adding `ar`, `fa`, `ur`, `he` with RTL layout, plus `bn`, `ur`, `mr`, `te`, `ta`, `pa`, `gu`, `kn`, `ml`, `ne`, `uz`, `az`, `fil`, `ms`, `jv`, `my`, `yue`, `sw`, `ha`, `yo`, `am`, `kk`, `ro`, `el`, `cs`, `hu`, `da`). Expanded currencies from 24 to 149 (top 50 global currencies + every official currency across all 50 language zones, all served live by `open.er-api.com`), with instant search inside the Language/Currency picker and language-aware currency ordering.
- **Interactive Spotlight Tour & post-update What's New dialog.** New installs get a 6-step interactive tour; upgrades show a 6-card "What's new in Tallyo 0.3" dialog with 1-click jump links (replay anytime via `?` next to `Mini`).
- **Per-plan currency selector.** Each subscription plan in Settings → Money → Plan prices now has its own currency (`PLN`, `USD`, `EUR`, etc.) converted to USD for ROI multiples and the 30-day optimizer.
- **One-click self-updater (installer & Portable).** On Windows (NSIS and Portable ZIP), macOS (`.app`), and Linux (AppImage), clicking **Update & restart** downloads from GitHub Releases, verifies SHA-256 against `SHA256SUMS-*.txt` (plus optional Ed25519 signature), replaces the running binaries safely (keeping `Tallyo-data` intact on Portable), and relaunches. Stale `*.old` binaries are cleaned up on startup.
- **MacBook Pro Touch Bar Control Strip.** Shows a live quota + today's spend pill across all apps on Touch Bar Macs (expandable modal bar on tap; dynamic `DFRFoundation` load, disabled with `--features mas` for Mac App Store builds).
- **Dual concentric tray rings, menu bar text & Notch HUD pill.** Inner ring tracks the tightest short (`5h`/daily) window, outer ring tracks the tightest long (weekly/monthly) window. Optional compact text beside the macOS menu bar icon and an optional top-edge always-on-top Notch HUD pill.
- **22 tools (added Cursor, Claude Desktop Cowork, and Windsurf).** Cursor reads non-zero `tokenCount` bubbles from `cursorDiskKV` in `state.vscdb` (never touching `cursorAuth/*`). Claude Desktop reads Cowork `.claude/projects/**/*.jsonl` transcripts (skipping `audit.jsonl`). Windsurf reads cached plan quotas from `ItemTable` `windsurf.settings.cachedPlanInfo` without browser cookies.
- **Extra account folders (Claude Code & Codex).** Add Work / Personal config directories in Settings → Layout → Tools (gated by native folder picker); usage and plan limits are polled for each profile.
- **Git branch tracking & `/compact` context warnings.** Sessions show the active `git branch` badge, top branches summary, and a `/compact` warning + optional notification when an active session crosses 82% of its context window.
- **"Where tokens leak" (Optimize) & cheaper-plan advisor.** Overview surfaces 30-day subscription-covered vs API/PAYG spend and top savings insights (high-context sessions, heavy tool loops, low cache hit projects, and cheaper-plan recommendations).
- **Agent guard (`tallyo-cli check` & `tallyo-cli mcp`).** Exit-code hook command (`0` ok, `10` warn, `11` limit hit, `20` missing/stale) and stdio JSON-RPC 2.0 MCP server exposing `get_quota_status` and `get_usage_summary`, plus a "Copy MCP config" card in Settings.
- **In-memory Gemini OAuth refresh & alert jitter fix.** Discovers Gemini CLI's local `oauth2.js` (or env overrides) to refresh expired tokens strictly in memory without touching `oauth_creds.json`, and buckets `resets_at` to 5-minute windows so 1–5 s API jitter never re-fires limit notifications.
- **19 tools (previous 0.3.0 entries).** Besides Claude Code, Codex and Antigravity, Tallyo now reads Gemini CLI, Qwen Code, OpenCode, Pi (and Oh My Pi), Kimi (Kimi CLI and Kimi Code), Factory Droid, GitHub Copilot CLI, Grok CLI, Amp, Cline, Roo Code, Kilo Code (VS Code and Kilo CLI), Goose, Zed Agent, Mux and Kiro CLI. They count everywhere the first three do: totals, projects, sessions, budgets, notifications, tray, CSV.
- **Beta badge.** The new readers follow the file formats published by the open-source trackers [tokscale](https://github.com/junhoyeo/tokscale) and [ccusage](https://github.com/ryoppippi/ccusage), and have not been checked on real files yet. Settings shows a "beta" badge next to them. Numbers look wrong? There is a new issue form, "A tool counts wrong", that shows how to cut a log excerpt without your messages.
- **Gemini CLI and Copilot limits.** Gemini CLI's daily quota per model (from the Gemini CLI sign-in) and Copilot's monthly premium requests (only when Copilot CLI keeps its sign-in in plain text, not in the system keychain). The README says which file is read and where each token goes. Google no longer serves Gemini CLI quotas for personal, AI Pro and Ultra accounts; the card says so instead of an error.
- **"Fetch limits" switch** per tool in Settings → Layout → Tools. Off: Tallyo stops asking that service and drops the limits it saved at the next check.
- **"Refresh sign-in" for any tool that renews its sign-in when started** (Claude Code, Gemini CLI): the button opens a terminal with the tool's own command.
- **Settings → Layout → Tools** lists the tools found on this computer first; "Show all supported tools" unfolds the rest, marked "Not found on this computer".
- **Claude limits from Claude Code's status line.** Settings → Claude Code status line → "Add to Claude Code". After each answer Claude Code hands its 5-hour and weekly limits to the status line (Pro, Max and Ultra); Tallyo saves them, so the limits keep coming even when the sign-in has expired, and show within seconds. Your own status line keeps showing (Tallyo runs it), a backup of `~/.claude/settings.json` is kept, and "Remove" puts everything back.
- **Plan value.** Settings → Money → Plan prices: what each plan costs you a month. Overview (month) and Limits then say how many times that price this month's usage would cost at API prices.
- **Switch advice.** When one tool's limit is at 85% or more and another's is under 50%, Overview says so, with the renewal time.
- **Limit ring on the tray icon** for your tightest limit: green, amber from 80%, red from 95% (Settings → Behaviour).
- **Burn-down chart** under each limit in Limits: use over the period so far, with an even-pace line.
- **"Use it before it renews" reminder** (Settings → Behaviour, off by default): a notification when a weekly or monthly limit renews within 6 hours and more than half of it is unused.
- **Unusual-day warning** (Settings → Behaviour, on by default): a notification when today costs 3× your usual day and at least $5, for example when an agent is stuck in a loop.
- **Last 12 months** on Overview: one square a day by cost, with days of use, the longest streak and the busiest day.
- **Share card.** Settings → Your data → "Save image": a PNG of the chosen period with tokens, cost at API prices, the tool split and the top models. No project names or paths.
- **5-hour window planner** (Limits, Claude Code and Codex): from the hour you usually start on weekdays, when to send one short message so the window renews mid-morning and your day gets a second fresh one.
- **Client report** per project (Projects → "Client report (CSV)"): a line per day of the chosen period with hours of agent activity, calls, tokens and cost, and a total.
- **Forecast as a range.** Week and month say "between $X and $Y", from your quiet and busy days of the last 4 weeks (a single figure until there are 7 days with usage).
- **Weekly summary** (Settings → Behaviour, on by default): on Monday morning, last week's cost and tokens against the week before.
- **Session analysis** (Sessions): "Most expensive" sorts sessions by their cost at API prices; each Claude Code and Codex session shows its most used tools (Edit, Bash, Read...; MCP tools together) and how many subagents it started, and the list starts with which tools these sessions call most. Older logs show their tools once they change.
- **Cache hint per project.** When a project reads at least 15 points less from cache than the rest of your work, its view says so and names the usual causes.
- **Shortcut for the mini window** (Settings → Behaviour, off until you set one): opens or closes the mini window from any app, e.g. Ctrl + Alt + T. A shortcut another program already has is refused and the old one kept.
- **Demo mode** (`npm run demo`, or `TT_DEMO=1`): every supported tool with made-up usage, sessions and plan limits, to try the app without the tools. It uses its own data folder, reads no logs, asks no provider and can run next to the real Tallyo.
- **Many tools on Overview**: with more than six tools the share block shows the five biggest of the period and one "Other tools (N)", so the page no longer grows a long column.
- **Quieter look**: no coloured stripes on the limit cards and sessions, no bars beside the selected project or row, no labels in capitals, commas instead of "·". On the Limits page the plan and "checked at" sit on their own line, so the header no longer squeezes the tool name.
- **Notes on days**: under the chart in Overview and in a project, "+ Note" pins a short note to a day ("switched to Opus", "new client"). A dot on the chart marks the day and the note shows in its tooltip. Notes added in a project stay with that project; Overview shows all of them.
- **Provider outage warning** (Settings → Behaviour, off by default): a notification when Claude, OpenAI or GitHub report a major outage on their public status page, and when it is over. Only the pages of tools you use, every 5 minutes.
- **Your own notification levels** instead of the fixed 80% and 95% (Settings → Behaviour, up to 4).
- **Usage from your other computers.** Settings → Other computers → "Choose folder": pick a folder your computers share (OneDrive, Dropbox, Syncthing, a network drive). Each Tallyo writes its own hourly totals there (`tallyo-<id>.json`: model, project folder name and token counts per hour, no prompts or paths; at most once a minute) and adds the others' to every view, budget and notification. The card lists each computer with its tokens and last update; give this one a name there. Nothing goes over the internet except through the sync tool you already use.
- **Logos instead of colour squares.** Model names (model and price tables, Sessions) show their maker's logo: Claude, Gemini, OpenAI, Grok, Qwen, Kimi, DeepSeek, GLM, Mistral and more. Tool names (cost split, limit cards, mini window, Settings → Tools) show their maker's logo too: Claude Code → Claude, Codex → OpenAI, Antigravity and Gemini CLI → Gemini; tools not tied to one maker show their own. Logos from [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT), Zed's from Simple Icons (CC0); Factory Droid and Mux keep their colour square.
- **`status.json` and `tallyo-cli`.** The app rewrites `status.json` in its data folder whenever the numbers change (today, week, month, limits), for status bars and scripts. `tallyo-cli [today|week|month|limits] [--json]` prints it in a terminal (in the portable downloads next to Tallyo, and as its own download).

### Fixed
- **History no longer shrinks when a tool deletes its logs.** Claude Code removes logs older than 30 days, and Tallyo used to forget their usage, so "Year" and "All" got smaller over time. Now the usage of a deleted log is kept (sessions from it are no longer listed). Settings → Your data has a switch for this (on by default) and "Clear archive". Usage already lost before this version can't be brought back.
- No empty `tallyo\sqlite` folder is left in the cache folder after reading a SQLite store.

### Changed
- Each tool has its own colour, readable in the light and dark theme. Antigravity, Claude Code and Codex keep theirs.
- Your usage numbers for Antigravity, Claude Code and Codex are unchanged (checked against 0.2.1 on the same logs).

### Not supported yet
JetBrains AI Assistant (limits only, planned), Cursor and Windsurf (no local usage logs), Crush (logs cost only, no tokens), the Kiro IDE (no token counts; Kiro CLI is supported).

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
