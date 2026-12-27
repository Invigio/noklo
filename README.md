<p align="center"><img src="docs/icon.png" width="96" alt="Noklo"></p>

<h1 align="center">Noklo</h1>

<p align="center">
  <b>Track token usage, API-equivalent cost and live plan limits across 22 AI coding tools — local, private, and instant.</b>
</p>

<p align="center">
  <a href="https://github.com/Invigio/noklo/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Invigio/noklo?include_prereleases&label=download&color=2bb38a"></a>
  <img alt="Windows | macOS | Linux" src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-x64%20%2B%20ARM64-5b8def">
  <img alt="Rust + Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-e8a33d">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-lightgrey"></a>
</p>

<p align="center">Zero-installer · 22 AI tools · 50 languages · 149 currencies · <b>0.5 beta</b></p>

<p align="center"><img src="docs/overview.png" alt="Noklo overview: live tokens, API-equivalent cost, plan limits and charts" width="920"></p>

## Why Noklo

AI coding subscriptions hide what you actually burn. Noklo reads the local logs your tools already write on disk and answers three questions in real time:

1. **How much did I use?** Tokens, calls, cache savings and git branches per tool, model and project — from today to all time or any custom range.
2. **What would it cost at API prices?** Every call priced at the public API rate of that day, displayed in any of 149 currencies.
3. **How much plan limit is left?** Live 5-hour, daily, weekly and monthly quotas with renewal countdowns, burn-down charts and early run-out warnings.

## Download

Grab the single standalone file for your system from **[Releases](https://github.com/Invigio/noklo/releases/latest)** — no installer required.

| OS | Architecture | File |
|---|---|---|
| **Windows 10 / 11** | x64 | `Noklo-0.5.0-windows-x64.exe` |
| **Windows 10 / 11** | ARM64 | `Noklo-0.5.0-windows-arm64.exe` |
| **macOS 11+** | Apple Silicon | `Noklo-0.5.0-macos-arm64.zip` |
| **macOS 11+** | Intel | `Noklo-0.5.0-macos-x64.zip` |
| **Linux** | x64 | `Noklo-0.5.0-linux-x64.AppImage` |
| **Linux** | ARM64 | `Noklo-0.5.0-linux-arm64.AppImage` |

Checksums for every file live in `SHA256SUMS.txt`.

**First launch (unsigned beta builds):**
- **Windows SmartScreen:** *More info → Run anyway*.
- **macOS:** unzip, right-click `Noklo.app` → *Open*, or run `xattr -dr com.apple.quarantine Noklo.app`.
- **Linux:** `chmod +x Noklo-0.5.0-linux-*.AppImage && ./Noklo-0.5.0-linux-*.AppImage`.

**Where your data lives:** standard OS app data (`%APPDATA%\Noklo` on Windows, `~/Library/Application Support/Noklo` on macOS, `~/.local/share/Noklo` on Linux). No extra folder is created next to the executable. You can move it anytime under **Settings → Data → Change folder**.

**Self-updates:** Noklo checks GitHub Releases periodically and offers one-click **Update & restart** with SHA-256 verification (and optional Ed25519 signature checks).

## Features

| | |
|---|---|
| **22 AI coding tools** | Antigravity, Claude Code, Codex, Gemini CLI, Qwen Code, OpenCode, Pi (and Oh My Pi), Kimi (CLI & Code), Factory Droid, GitHub Copilot CLI, Grok CLI, Amp, Cline, Roo Code, Kilo Code, Goose, Zed Agent, Mux, Kiro CLI, Cursor, Claude Desktop (Cowork) and Windsurf. Unused tools stay tucked away under **Settings → Tools**. |
| **Live plan limits** | 5-hour, daily, weekly and monthly quotas with renewal countdowns, pace forecasts, burn-down charts, 5-hour window planner, switch advice ("use X instead"), and extra Work/Personal account folders for Claude Code & Codex. |
| **Touch Bar, Notch & Mini HUD** | MacBook Pro Touch Bar Control Strip pill + modal bar, top-edge **Notch HUD** pill with auto-resize, dual concentric tray rings (`5h` inner, `7d` outer), macOS menu bar text, and customizable floating **Mini** window with a global shortcut. Pick data sources, period, `% used` / `% left`, and tool icons per HUD. |
| **50 languages & 149 currencies** | Complete UI and native tray/notification translations across 50 languages (including RTL `ar`, `fa`, `ur`, `he`), 160 offline SVG flags, continent grouping, smart language-to-currency auto-matching, and per-plan currencies. |
| **Optimize & `/compact` alerts** | 30-day **Where tokens leak** report (subscription vs API split, high-context sessions, heavy tool loops, low cache hit, cheaper-plan advisor) plus customizable context-window warning threshold (`30–99%`). |
| **Projects, sessions & reports** | Drag-and-drop project folders, custom date ranges, period-over-period comparisons, 12-month heatmap, day notes, session tool/subagent/git-branch breakdowns, CSV exports, client reports, and 1200×630 PNG share cards. |
| **Multi-computer sync** | Point **Settings → Data → Shared folder** at OneDrive, Dropbox, Syncthing or a network drive. Each computer writes its own hourly totals and merges the rest conflict-free. |
| **CLI & MCP Agent Guard** | `noklo-cli today\|week\|month\|limits`, `noklo-cli check` exit codes (`0` ok / `10` warn / `11` hit / `20` stale) for hooks, and `noklo-cli mcp` stdio server so AI agents can check your live quotas before running. |
| **Privacy first** | Everything is read locally from disk. No telemetry, no account, no message text stored or synced. Only model price lists, FX rates, and opted-in quota/status endpoints are fetched. |

## Quick Tips

- **Claude Code status line:** Enable **Settings → Integrations → Add to Claude Code** so Claude hands Noklo live 5-hour and weekly limits after every reply — even if the OAuth sign-in expires. Your existing status line keeps working and a backup of `~/.claude/settings.json` is preserved.
- **Deleted log retention:** Claude Code prunes logs after 30 days. Noklo keeps their aggregated usage (toggleable under **Settings → Data**) so Year and All-time views never shrink.
- **Interactive Tour & What's New:** Click `?` next to **Mini** anytime to replay the 6-step spotlight tour or browse highlights of the current release.
- **Demo mode:** Run `TT_DEMO=1 ./Noklo.exe` to preview all 22 tools with synthetic data in an isolated folder without touching your real stats.

## Build from Source

Requires [Rust](https://rustup.rs) (1.89+) and [Node.js](https://nodejs.org) (20+).

```bash
npm install
npm run dev          # run in dev mode
npm test             # Rust unit tests
npm run check:i18n   # validate 50 languages & placeholders
npm run build:exe    # build standalone Noklo binary + noklo-cli into repo root
```

```
src-tauri/src/   Rust engine, 22 collectors, limits, FX, sync, updater, Touch Bar, tray & commands
renderer/        Zero-build HTML/CSS/JS UI, offline SVG flags, maker logos & 50 language packs
tests/stress/    WebView2 CDP responsiveness & chaos stress test suite
```

## Credits & License

- **MIT License** — see [LICENSE](LICENSE).
- Beta log formats follow open specifications documented by [tokscale](https://github.com/junhoyeo/tokscale) and [ccusage](https://github.com/ryoppippi/ccusage).
- Quota endpoints documented by [CodexBar](https://github.com/steipete/CodexBar) and [vercel/ai](https://github.com/vercel/ai).
- Icons and assets: [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT), [Simple Icons](https://simpleicons.org) (CC0), [flag-icons](https://github.com/lipis/flag-icons) (MIT), [Archivo](https://github.com/Omnibus-Type/Archivo) (OFL), historical pricing from [llm-prices.com](https://www.llm-prices.com) (Apache-2.0).

---

### 🇵🇱 Po polsku

**Noklo** pokazuje na żywo, ile tokenów zużywasz w 22 narzędziach AI do programowania (Antigravity, Claude Code, Codex, Gemini CLI, Copilot CLI, OpenCode, Cursor, Windsurf i 14 innych), ile kosztowałoby to w cenach API i ile zostało z limitów planów — z odliczaniem do odnowienia.

- Pobierz **jeden plik bez instalatora** z **[Releases](https://github.com/Invigio/noklo/releases/latest)** (Windows x64/ARM64, macOS Apple Silicon/Intel, Linux x64/ARM64).
- Dane trzymane są lokalnie w systemowym folderze (`%APPDATA%\Noklo`), z możliwością przeniesienia w **Ustawienia → Twoje dane → Zmień folder**.
- 50 języków (w tym RTL), 149 walut, flagi offline, Touch Bar (MacBook Pro), Notch HUD, podwójny pierścień limitów w zasobniku, konfigurowalne okno Mini, analiza „Gdzie uciekają tokeny” i auto-aktualizacja 1 kliknięciem.
- Zero telemetrii, bez konta, bez wysyłania treści promptów.
