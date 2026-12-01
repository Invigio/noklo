<p align="center"><img src="docs/icon.png" width="96" alt=""></p>

<h1 align="center">Token Tracker</h1>

<p align="center">
  <b>How many tokens you burn in Antigravity, Claude Code and Codex, what that would cost at API prices, and how much of each plan limit is left.</b>
</p>

<p align="center">
  <a href="https://github.com/Invigio/token-tracker/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Invigio/token-tracker?include_prereleases&label=download&color=2bb38a"></a>
  <img alt="Windows | macOS | Linux" src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-x64%20%2B%20ARM64-5b8def">
  <img alt="Rust + Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-e8a33d">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-lightgrey"></a>
</p>

<p align="center">Local and private · about 5 MB · English and Polish · <b>beta (0.1)</b></p>

<p align="center"><img src="docs/overview.png" alt="Overview: today's tokens and cost, plan limits for each tool, hourly chart" width="900"></p>

## Why

These tools bill you as a flat subscription, so it's hard to see what you actually use. Token Tracker reads the logs they already keep on your disk and answers three questions:

1. **How much did I use?** Tokens and calls per tool, model and project, for today, yesterday, this week, month, year or all time.
2. **What would it have cost?** Every request priced at public API rates (refreshed daily), in USD, EUR, PLN or GBP.
3. **How much plan is left?** 5-hour and weekly limits with a countdown to renewal, and a warning when your pace would run a limit out before it renews.

## Download

Get the latest build from **[Releases](https://github.com/Invigio/token-tracker/releases/latest)**. Each system has an installer and a portable build that needs no installation.

| System | Installer | Portable |
|---|---|---|
| **Windows** 10 / 11 | `…_x64-setup.exe` or `.msi` (ARM64: `…_arm64-setup.exe`) | `…-windows-x64-portable.zip`: unzip, run `Token Tracker.exe`. Data stays in `TokenTracker-data` next to it. |
| **macOS** 11+ | `…_aarch64.dmg` (Apple Silicon) or `…_x64.dmg` (Intel) | `…-macos-arm64-portable.zip` / `x64`: the `.app` |
| **Linux** | `.deb` (Debian, Ubuntu) or `.rpm` (Fedora, openSUSE) | `…-linux-x64-portable.AppImage`: `chmod +x`, then run |

**What you need on the computer:** nothing extra on Windows 10/11 and macOS. The app uses the system's web engine: WebView2 (built into Windows 11 and updated Windows 10) or WebKit (built into macOS). On Linux, WebKitGTK 4.1, which desktop distributions already have.

The builds are not code-signed yet, so the first launch shows a warning:

- **Windows SmartScreen:** *More info → Run anyway*.
- **macOS:** right-click the app → *Open*, or run `xattr -dr com.apple.quarantine "Token Tracker.app"`.

## Features

| | |
|---|---|
| **Plan limits, live** | Antigravity 5-hour and weekly quota per model group, Claude Code 5-hour, weekly and per-model limits, Codex limits and reset credits. Shortest window first, everywhere. |
| **Pace warning** | "At this pace it runs out tomorrow 17:21, before it renews." Weekly limits are averaged over the whole period and account for the time the 5-hour limit locks you out. |
| **Real prices, daily** | From the [LiteLLM](https://github.com/BerriAI/litellm) and [OpenRouter](https://openrouter.ai) price lists, including cache reads and writes. Override any price. Old usage keeps the price of its day. |
| **Projects** | Every request is tied to the folder it ran in. Each project gets its own dashboard. |
| **Sessions** | Active and recent sessions, with how full each context window is. |
| **Budgets and forecast** | Daily and monthly budgets with notifications, month-end forecast, cache savings, spend in the last hour. |
| **Mini window** | Small, always on top: cost or tokens, for today, the week or the month, plus your tightest limits. |
| **Your layout** | Drag to reorder tools and the side menu, pin the limits you want on Overview, light and dark themes. |
| **Export** | CSV of any period (hour × tool × model × project). |

<table>
  <tr>
    <td><img src="docs/limits.png" alt="Limits view"></td>
    <td><img src="docs/projects.png" alt="Projects view"></td>
  </tr>
  <tr>
    <td><img src="docs/settings.png" alt="Settings: drag to reorder"></td>
    <td align="center"><img src="docs/mini.png" alt="Mini window" width="300"></td>
  </tr>
</table>

## Where the numbers come from

Everything is read from files the tools already write on your computer. Nothing about your usage is uploaded.

| Tool | Usage (tokens) | Plan limits |
|---|---|---|
| **Claude Code** | `~/.claude/projects/**/*.jsonl` (duplicates from resumed sessions are counted once) | Anthropic's usage endpoint, with your Claude Code login |
| **Codex** | `~/.codex/sessions/**/*.jsonl(.zst)` | ChatGPT's usage endpoint, with your Codex login |
| **Antigravity** (app, IDE, CLI) | `~/.gemini/antigravity*/conversations/*.db` | Antigravity's local language server, while Antigravity is open |

The only other requests: price lists once a day, and exchange rates per 1 USD ([open.er-api.com](https://www.exchangerate-api.com), fallback: ECB via [Frankfurter](https://frankfurter.dev)) every 12 hours. Each login token goes **only** to its own provider and is never stored, logged or shown.

"Cost" means what the same requests would cost on the pay-as-you-go API. It is not your subscription bill.

## FAQ

**Claude limits say my sign-in expired.**
Claude Code refreshes its login when you use it. Run `claude` once and the limits come back within 3 minutes. Token Tracker never refreshes the token itself, so it can't break your login.

**Antigravity limits show an old state.**
Antigravity serves its quota only while the app is open. When it's closed, Token Tracker shows the last known numbers, and marks a limit as renewed once its renewal time has passed.

**What does the green dot mean?**
The app is watching the tools live. The text next to it says when your usage data last changed. Usage updates about a second after a tool writes its log, limits every 1–3 minutes.

**A model shows "est." next to its cost.**
No price list knows that model yet. Set its price under **Prices**; your value survives the daily update.

## Build from source

Rust engine, [Tauri 2](https://tauri.app) shell, plain HTML/CSS/JS UI. You need [Rust](https://rustup.rs), [Node](https://nodejs.org) (for the Tauri CLI) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
npm install
npm run dev      # run the app
npm test         # Rust tests
npm run build    # installers for this machine -> src-tauri/target/release/bundle
```

Pushing a `v*` tag builds Windows, macOS and Linux (x64 and ARM64, installers and portable) on GitHub Actions.

```
src-tauri/src/   Rust: collectors (one per tool), prices, exchange rates, limits, engine, tray, windows
renderer/        UI; bridge.js is the only door to the Rust side
```

## License

MIT. The Archivo font is © The Archivo Project Authors, SIL Open Font License (`renderer/fonts/OFL.txt`).

---

### 🇵🇱 Po polsku

**Token Tracker** pokazuje, ile tokenów zużywasz w Antigravity, Claude Code i Codex, ile kosztowałoby to w cenach API i ile zostało z limitów planów, z odliczaniem do odnowienia.

- Pobierz z **[Releases](https://github.com/Invigio/token-tracker/releases/latest)**: instalator albo wersja portable (bez instalacji) na Windows, macOS i Linux.
- Na Windows 10/11 i macOS nic nie trzeba doinstalowywać.
- Dane per narzędzie, model i projekt; okresy od dziś do całości; waluty USD, EUR, PLN, GBP (kursy od 1 USD).
- Ostrzega, jeśli w obecnym tempie limit skończy się przed odnowieniem.
- Wszystko czyta z plików na Twoim komputerze. Język zmienisz w **Ustawieniach**.
