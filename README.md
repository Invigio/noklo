<p align="center"><img src="docs/icon.png" width="96" alt=""></p>

<h1 align="center">Noklo</h1>

<p align="center">
  <b>How many tokens you burn in Claude Code, Codex, Antigravity and 19 more AI coding tools, what that would cost at API prices, and how much of each plan limit is left.</b>
</p>

<p align="center">
  <a href="https://github.com/Invigio/noklo/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Invigio/noklo?include_prereleases&label=download&color=2bb38a"></a>
  <img alt="Windows | macOS | Linux" src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-x64%20%2B%20ARM64-5b8def">
  <img alt="Rust + Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-e8a33d">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-lightgrey"></a>
</p>

<p align="center">Local and private · about 6 MB · 22 tools · 50 languages · 149 currencies · <b>beta (0.3)</b></p>

<p align="center"><img src="docs/overview.png" alt="Overview: today's tokens and cost, plan limits for each tool, chart" width="900"></p>

> **Noklo was called Tallyo (and Token Tracker)** until 0.3. Your settings and history migrate automatically to your OS data folder (`%APPDATA%\Noklo` on Windows) and legacy folders are cleaned up safely after verification.

## Why

These tools bill you as a flat subscription, so it's hard to see what you actually use. Noklo reads the logs they already keep on your disk and answers three questions:

1. **How much did I use?** Tokens and calls per tool, model and project, for today, yesterday, this week, month, year, all time or any range you pick.
2. **What would it have cost?** Every request priced at the public API rate of the day it happened, in the currency you choose.
3. **How much plan is left?** 5-hour, weekly and other limits with a countdown to renewal, and a warning when your pace would run a limit out before it renews ("4 h before it renews").

## Download

Get the latest build from **[Releases](https://github.com/Invigio/noklo/releases)**. Each system has an installer and a standalone build that needs no installation.

| System | Installer | Standalone |
|---|---|---|
| **Windows** 10 / 11 | `Noklo_…_x64-setup.exe` or `.msi` (ARM64: `…_arm64-setup.exe`) | `Noklo-…-windows-x64-portable.zip`: unzip, run `Noklo.exe`. Data lives cleanly in `%APPDATA%\Noklo` (or any custom folder picked in Settings → Data). |
| **macOS** 11+ | `Noklo_…_aarch64.dmg` (Apple Silicon) or `…_x64.dmg` (Intel) | `Noklo-…-macos-arm64-portable.zip` / `x64`: the `.app` |
| **Linux** | `.deb` (Debian, Ubuntu) or `.rpm` (Fedora, openSUSE) | `Noklo-…-linux-x64-portable.AppImage`: `chmod +x`, then run |

**What you need on the computer:** nothing extra on Windows 10/11 and macOS. The app uses the system's web engine: WebView2 (built into Windows 11 and updated Windows 10) or WebKit (built into macOS). On Linux, WebKitGTK 4.1, which desktop distributions already have.

The builds are not code-signed yet, so the first launch shows a warning:

- **Windows SmartScreen:** *More info → Run anyway*.
- **macOS:** right-click the app → *Open*, or run `xattr -dr com.apple.quarantine "Noklo.app"`.

Noklo checks GitHub every few hours for a newer version. On Windows (NSIS & standalone ZIP), macOS (`.app`), and Linux (AppImage), clicking **Update & restart** downloads the release asset, verifies its SHA-256 checksum (and Ed25519 signature when configured), swaps the binary safely (keeping your data in `%APPDATA%\Noklo` or your chosen custom folder), and relaunches.

## Features

| | |
|---|---|
| **22 tools** | Claude Code, Codex, Antigravity, and in beta Gemini CLI, Qwen Code, OpenCode, Pi, Kimi, Factory Droid, GitHub Copilot CLI, Grok CLI, Amp, Cline, Roo Code, Kilo Code, Goose, Zed Agent, Mux, Kiro CLI, Cursor, Claude Desktop (Cowork) and Windsurf (cached plan limits). Only the tools you use show up; the rest wait under Settings → Layout → "Show all supported tools". |
| **Plan limits, live** | Antigravity 5-hour and weekly quota per model group, Claude Code 5-hour, weekly and per-model limits, Codex limits and reset credits, Gemini CLI daily quota per model (with in-memory OAuth refresh), Copilot monthly premium requests, Windsurf cached plan limits. Extra account folders for Claude Code and Codex. |
| **macOS Touch Bar & HUD** | Live quota pill in the MacBook Pro Touch Bar Control Strip across all apps (`--features mas` disables private API), dual concentric tray rings (`5h` inner, `7d` outer), optional macOS menu bar text, and an optional top-edge Notch HUD pill. |
| **Optimize & Agent guard** | 30-day "Where tokens leak" insights (high-context sessions, heavy loops, low cache hit, cheaper-plan advisor, plan vs API split), live `/compact` context warnings, `git branch` breakdown on Sessions, `noklo-cli check` hook exit codes, and `noklo-cli mcp` stdio server. |
| **Pace warning** | "At this pace it runs out tomorrow 20:05, 4 h before it renews." Weekly limits are averaged over the whole period. |
| **Renewal notification** | Optional: a system notification as soon as a limit you have used starts over. |
| **Any period, any range** | Today to all time, or your own range picked in a calendar. Bars per hour, day, week, month or year. |
| **Compare** | The period before drawn as outlines behind the bars: "Now 632 M · before 343 M +84 %". |
| **Prices of the day** | Daily from the [LiteLLM](https://github.com/BerriAI/litellm) and [OpenRouter](https://openrouter.ai) price lists, including cache reads and writes. Old usage uses the list price of its day ([llm-prices.com](https://www.llm-prices.com)), even from before you installed the app. A price history shows when each model changed price. Override any price. |
| **Projects and folders** | Every request is tied to the folder it ran in, and each project gets its own dashboard. Drag one project onto another to merge them into a folder; similar names are suggested as folders. |
| **Sessions** | Active and recent sessions, with how full each context window is. |
| **Budgets and forecast** | Daily and monthly budgets with notifications, period forecast, cache savings, spend in the last hour. |
| **50 languages (incl. RTL)** | Top 50 world languages (Ethnologue 2026), including Arabic, Persian, Urdu, and Hebrew with RTL layout, searchable picker, and native tray/notification packs. Follows your system language, else English. |
| **149 currencies** | Top 50 global currencies plus every official currency across all 50 language zones (e.g. Lusophone BRL, EUR, AOA, MZN, CVE, STN, XOF, XAF, MOP). Current language's currencies float right below your starred favourites. |
| **Mini window** | Small, always on top: cost or tokens, for today, the week or the month, plus your tightest limits. |
| **Your layout** | Drag to reorder tools and the side menu, light and dark themes. |
| **Export** | CSV of any period (hour × tool × model × project). |

<table>
  <tr>
    <td><img src="docs/limits.png" alt="Limits view"></td>
    <td><img src="docs/projects.png" alt="Projects view with folders"></td>
  </tr>
  <tr>
    <td><img src="docs/settings.png" alt="Settings"></td>
    <td align="center"><img src="docs/mini.png" alt="Mini window" width="300"></td>
  </tr>
</table>

## Where the numbers come from

Everything is read from files the tools already write on your computer. Nothing about your usage is uploaded. `~` is your home folder; on Windows `%APPDATA%` is `AppData\Roaming` and `%LOCALAPPDATA%` is `AppData\Local`.

<p align="center"><img src="docs/tools.png" alt="Overview with six tools (synthetic data)" width="900"></p>

| Tool | Usage (tokens) read from | Plan limits | Checked on |
|---|---|---|---|
| **Claude Code** | `~/.claude/projects/**/*.jsonl` (duplicates from resumed sessions are counted once) | Anthropic's usage endpoint, with your Claude Code login | real data |
| **Codex** | `~/.codex/sessions/**/*.jsonl(.zst)` | ChatGPT's usage endpoint, with your Codex login | real data |
| **Antigravity** (app, IDE, CLI) | `~/.gemini/antigravity*/conversations/*.db` | Antigravity's local language server, while Antigravity is open | real data |
| **Gemini CLI** <sup>beta</sup> | `~/.gemini/tmp/*/chats/*.json(l)` (`$GEMINI_CLI_HOME`) | Google Code Assist quota, with the Gemini CLI login (see below) | published format |
| **Qwen Code** <sup>beta</sup> | `~/.qwen/projects/*/chats/**/*.jsonl` | | published format |
| **OpenCode** <sup>beta</sup> | `~/.local/share/opencode/opencode*.db` and the older `storage/message/**/*.json` | | published format |
| **Pi** and Oh My Pi <sup>beta</sup> | `~/.pi/agent/sessions/**/*.jsonl`, `~/.omp/agent/sessions/**/*.jsonl` | | published format |
| **Kimi** (Kimi CLI and Kimi Code) <sup>beta</sup> | `~/.kimi/sessions/**/wire.jsonl`, `~/.kimi-code/sessions/**/wire.jsonl` | | published format |
| **Factory Droid** <sup>beta</sup> | `~/.factory/sessions/**/*.settings.json` | | published format |
| **GitHub Copilot CLI** <sup>beta</sup> | `~/.copilot/session-state/*/events.jsonl`, `~/.copilot/otel/**/*.jsonl` | GitHub's Copilot quota, with the Copilot CLI login (see below) | published format |
| **Grok CLI** <sup>beta</sup> | `~/.grok/sessions/**/updates.jsonl` | | published format |
| **Amp** <sup>beta</sup> | `~/.local/share/amp/threads/*.json` | | published format |
| **Cline** <sup>beta</sup> | VS Code `globalStorage/saoudrizwan.claude-dev/tasks/*/ui_messages.json` (also Insiders, VSCodium, Cursor, Windsurf), `~/.cline` | | published format |
| **Roo Code** <sup>beta</sup> | VS Code `globalStorage/rooveterinaryinc.roo-cline/tasks/*/ui_messages.json` | | published format |
| **Kilo Code** <sup>beta</sup> | VS Code `globalStorage/kilocode.kilo-code/tasks/*/ui_messages.json`, Kilo CLI `~/.local/share/kilo/kilo.db` | | published format |
| **Goose** <sup>beta</sup> | `sessions.db`: Windows `%APPDATA%\Block\goose\data\sessions`, macOS `~/Library/Application Support/goose/sessions`, Linux `~/.local/share/goose/sessions` | | published format |
| **Zed Agent** <sup>beta</sup> | `threads.db`: Windows `%LOCALAPPDATA%\Zed\threads`, macOS `~/Library/Application Support/Zed/threads`, Linux `~/.local/share/zed/threads` | | published format |
| **Mux** <sup>beta</sup> | `~/.mux/sessions/*/session-usage.json` | | published format |
| **Kiro CLI** <sup>beta</sup> | `~/.kiro/sessions/cli/*.json`, `kiro-cli/data.sqlite3` in `~/.local/share` or `%LOCALAPPDATA%` | | published format |
| **Cursor** <sup>beta</sup> | `Cursor/User/globalStorage/state.vscdb` (`cursorDiskKV` `composerData:` / `bubbleId:`, never reads `cursorAuth/*`) | | published format |
| **Claude Desktop** <sup>beta</sup> | `Claude(-3p)/local-agent-mode-sessions/**/.claude/projects/**/*.jsonl` (Cowork; skips `audit.jsonl`) | | published format |
| **Windsurf** <sup>beta</sup> | encrypted at rest (no guessed tokens) | `Windsurf/User/globalStorage/state.vscdb` (`windsurf.settings.cachedPlanInfo`, no cookies) | published format |

Most of these tools also accept an environment variable for their data folder (`$QWEN_DATA_DIR`, `$OPENCODE_DATA_DIR`, `$COPILOT_HOME`, `$GROK_HOME` and so on); Noklo honours the same ones.

**Beta tools.** "Published format" means the reader follows the file formats that the open-source trackers [tokscale](https://github.com/junhoyeo/tokscale) and [ccusage](https://github.com/ryoppippi/ccusage) document and test against, but nobody has checked it on real files from that tool yet. They carry a "beta" badge in Settings. If the numbers look wrong, please [open an issue](https://github.com/Invigio/noklo/issues/new?template=wrong-numbers.yml) with a short excerpt of the log, with the message text removed (the form shows how). Things to know:

- SQLite stores (OpenCode, Kilo CLI, Goose, Zed, Kiro CLI) are copied together with their `-wal` file into Noklo's own cache folder and read at most every 30 seconds (a little longer for big stores: 1 s more per 10 MB), never opened for writing. The copy is deleted as soon as it has been read.
- Copilot CLI with its OpenTelemetry export turned on writes most calls twice (session log and OTEL file). They are matched by the service request id; a call that carries that id in one file but not in the other may be counted twice.
- Zed counts only threads run on Zed's hosted models (zed.dev) or a ChatGPT subscription; threads on your own API keys are not counted.
- Mux and Zed keep lifetime totals rather than per-request numbers, so a workspace's usage lands on its last request (Mux) or a thread's on its start (Zed).
- Kiro CLI turns without real token counts are skipped. The Kiro IDE is not read (its logs have no token counts).
- Projects come from the working folder when the log has one. Amp and Droid logs don't, nor do older Gemini CLI logs (they name the project by a hash), so that usage goes under "no project".

**Not supported yet:** JetBrains AI Assistant (limits only, planned), Crush (logs cost only, no tokens), the Kiro IDE (no token counts; Kiro CLI is supported), Windsurf encrypted chat transcripts (limits are read from local `state.vscdb`).

The only other requests:

- price lists and the price history once a day;
- exchange rates per 1 USD every 12 hours ([open.er-api.com](https://www.exchangerate-api.com), fallback: ECB via [Frankfurter](https://frankfurter.dev));
- the GitHub releases list every few hours, if the update check is on;
- plan limits, for the tools that have them (switch any tool's limits off in Settings → Layout → Tools).
- the public status pages of Claude, OpenAI and GitHub every 5 minutes, only for the tools you use, and only if "Warn about provider outages" is on (off by default).

Each login token goes **only** to its own provider and is never stored, logged or shown:

- **Gemini CLI:** the access token in `~/.gemini/oauth_creds.json` goes to Google's Code Assist API (`cloudcode-pa.googleapis.com`) only. Noklo refreshes it in memory only when needed (never writing `oauth_creds.json`). Google no longer serves Gemini CLI quotas for personal, AI Pro and Ultra accounts; for those the card says so and asks once an hour at most.
- **Copilot CLI:** the token goes to `api.github.com` only, and only a github.com one (never a GitHub Enterprise token). Noklo can read it only when Copilot CLI keeps its sign-in in plain text in `~/.copilot/config.json` (`store_token_plaintext`). By default Copilot CLI keeps it in the system keychain, and then Copilot shows usage without limits.

"Cost" means what the same requests would cost on the pay-as-you-go API. It is not your subscription bill. Logs that report their own cost (OpenCode, Pi, Mux) are ignored on that point, so every tool is priced the same way.

## FAQ

**Claude limits say my sign-in expired.**
Claude Code refreshes its login when you use it. Run `claude` once and the limits come back within 3 minutes. Noklo never refreshes the token itself, so it can't break your login. Or add Noklo's status line (Settings → Claude Code status line): Claude Code then hands Noklo its limits after every answer, no sign-in needed (Pro, Max and Ultra). It writes `statusLine` into `~/.claude/settings.json`, keeps a backup next to it, still shows a status line you already had, and "Remove" undoes it.

**Can other programs read the numbers?**
Yes: the app rewrites `status.json` in its data folder (Settings → Your data → Open folder) whenever usage or limits change. In a terminal, `noklo-cli` prints it: `noklo-cli today`, `noklo-cli limits --json`.

**I use more than one computer.**
Settings → Other computers → "Choose folder", on each computer, with a folder they all share (OneDrive, Dropbox, Syncthing, a network drive). Each Noklo writes its hourly totals there as `noklo-<id>.json` (also reads legacy `tallyo-<id>.json`) and adds the others'. Limits stay per computer: they come from that computer's sign-in.

**Antigravity limits show an old state.**
Antigravity serves its quota only while the app is open. When it's closed, Noklo shows the last known numbers, and marks a limit as renewed once its renewal time has passed.

**What does the green dot mean?**
The app is watching the tools live. The text next to it says when your usage data last changed. Usage updates about a second after a tool writes its log, limits every 1–3 minutes.

**A model shows "est." next to its cost.**
No price list knows that model yet. Set its price under **Prices**; your value survives the daily update.

**Why did old costs change after updating to 0.2?**
Usage from before a price change is now priced at the list price of that day, not today's.

**A tool I use doesn't show up.**
Tools appear once they have usage on this computer. Settings → Layout → Tools lists the ones found here; "Show all supported tools" lists the rest, marked "Not found on this computer". If yours is there but never fills, it may keep its logs somewhere else: please open an issue.

**My language is missing.**
Translations live in `renderer/i18n*.js`, one block per language. Missing keys fall back to English, so a partial translation already works. Pull requests welcome.

## Build from source

Rust engine, [Tauri 2](https://tauri.app) shell, plain HTML/CSS/JS UI. You need [Rust](https://rustup.rs), [Node](https://nodejs.org) (for the Tauri CLI) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
npm install
npm run dev      # run the app
npm test         # Rust tests
npm run test:stress        # Windows: drives the built app with real input as fast as it takes it (needs a release build)
npm run test:stress:heavy  # the same with ~50,000 synthetic usage rows
npm run build    # installers for this machine -> src-tauri/target/release/bundle
npm run build:exe  # just the app, copied to Noklo.exe (Noklo on macOS/Linux) in the repo root
npm run demo     # that build with all 19 tools on made-up data (TT_DEMO=1; own data folder, asks no provider)
```

Pushing a `v*` tag builds Windows, macOS and Linux (x64 and ARM64, installers and portable) on GitHub Actions as a draft release.

```
src-tauri/src/   Rust: collectors (one per tool), prices and price history, exchange rates, limits, update check, engine, tray, windows
renderer/        UI; bridge.js is the only door to the Rust side; i18n*.js are the translations
tests/stress/    the input stress test and its synthetic data generator
```

## Credits

The readers for the beta tools follow the formats worked out by [tokscale](https://github.com/junhoyeo/tokscale) (MIT) and [ccusage](https://github.com/ryoppippi/ccusage) (MIT); each reader names the files it follows. The Gemini and Copilot quota endpoints are documented by [CodexBar](https://github.com/steipete/CodexBar) (MIT), and Copilot's account selection follows [vercel/ai](https://github.com/vercel/ai). Model and tool logos come from [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT), Zed's from [Simple Icons](https://simpleicons.org) (CC0); the marks belong to their owners (see `renderer/logos/NOTICE.md`). Thank you.

## License

MIT. The Archivo font is © The Archivo Project Authors, SIL Open Font License (`renderer/fonts/OFL.txt`). Historical prices: [llm-prices.com](https://www.llm-prices.com) by Simon Willison (Apache-2.0).

---

### 🇵🇱 Po polsku

**Noklo** (wcześniej Tallyo / Token Tracker) pokazuje, ile tokenów zużywasz w Claude Code, Codex, Antigravity i 19 innych narzędziach AI do programowania (Gemini CLI, Copilot CLI, OpenCode, Cline, Roo Code, Kilo Code, Goose, Zed i inne, w becie), ile kosztowałoby to w cenach API i ile zostało z limitów planów, z odliczaniem do odnowienia.

- Pobierz z **[Releases](https://github.com/Invigio/noklo/releases)**: instalator albo samodzielna wersja bez instalacji (Windows, macOS, Linux). Dane trafiają do `%APPDATA%\Noklo` (albo dowolnego folderu wybranego w Ustawieniach → Twoje dane), a stare foldery `Tallyo-data`/`TokenTracker-data` migrują się i sprzątają automatycznie.
- Na Windows 10/11 i macOS nic nie trzeba doinstalowywać.
- Dane per narzędzie, model i projekt. Okresy od dziś do całości albo własny zakres z kalendarza. Porównanie z poprzednim okresem.
- Projekty można łączyć w foldery: przeciągnij jeden na drugi.
- Stare zużycie liczone po cenie z tamtego dnia (historia cen).
- 50 języków (w tym RTL: `ar`, `fa`, `ur`, `he`), 149 walut (top 50 + waluty obszarów wszystkich 50 języków) z wyszukiwarką i ulubionymi.
- Ostrzega, jeśli w obecnym tempie limit skończy się przed odnowieniem, i ile wcześniej. Na życzenie powiadamia, gdy limit się odnowi.
- Widać tylko narzędzia, których używasz; resztę pokazuje Ustawienia → Układ → „Pokaż wszystkie obsługiwane narzędzia”.
- Narzędzia z odznaką „beta” są czytane według formatów opisanych przez tokscale i ccusage, jeszcze niesprawdzonych na prawdziwych danych. Liczby wyglądają źle? Zgłoś problem.
- Wszystko czyta z plików na Twoim komputerze. Język zmienisz w **Ustawieniach**.
