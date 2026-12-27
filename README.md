<div align="center">

<img src="docs/noklo-icon.png" width="104" height="104" alt="Noklo">

# Noklo

**Every AI coding token, API-equivalent cost, and live plan limit — in one local native app.**

<p>
  <a href="https://github.com/Invigio/noklo/releases/latest"><img alt="Download Noklo 0.5 beta" src="https://img.shields.io/badge/release-v0.5.0%20beta-2BB38A?style=flat-square&labelColor=15181C"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-x64%20%2B%20ARM64-5B8DEF?style=flat-square&labelColor=15181C">
  <img alt="Stack" src="https://img.shields.io/badge/Rust%20%2B%20Tauri%202-native-E8A33D?style=flat-square&labelColor=15181C">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-94A3B8?style=flat-square&labelColor=15181C"></a>
</p>

<p>
  <a href="#download">Download</a> &nbsp;·&nbsp;
  <a href="#tour">Tour</a> &nbsp;·&nbsp;
  <a href="#22-supported-tools">22 Tools</a> &nbsp;·&nbsp;
  <a href="#hud-touch-bar--mini">HUD &amp; Touch Bar</a> &nbsp;·&nbsp;
  <a href="#cli--mcp-agent-guard">CLI &amp; MCP</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a>
</p>

<br>

<img src="docs/noklo-overview.png" width="100%" alt="Noklo overview dashboard showing live tokens, API-equivalent cost, 22 AI coding tools, and plan limits">

</div>

<br>

<table>
  <tr>
    <td width="33%" valign="top">
      <strong>Native &amp; Tiny</strong><br>
      Built with Rust and Tauri 2. Single standalone file, no installer, ~5&nbsp;MB download, instant startup.
    </td>
    <td width="33%" valign="top">
      <strong>100% Local &amp; Private</strong><br>
      Reads logs directly from disk. Zero telemetry, no account, no prompts uploaded anywhere.
    </td>
    <td width="33%" valign="top">
      <strong>Global by Default</strong><br>
      50 languages (including RTL), 149 live currencies, 160 offline SVG flags, per-plan currency matching.
    </td>
  </tr>
</table>

---

## Download

Pick the single standalone file for your OS from **[Releases](https://github.com/Invigio/noklo/releases/tag/v0.5.0)** — download and run, zero installer required.

| OS | Architecture | Direct Download |
|---|---|---|
| **Windows 10 / 11** | x64 | [`Noklo-0.5.0-windows-x64.exe`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-windows-x64.exe) |
| **Windows 10 / 11** | ARM64 | [`Noklo-0.5.0-windows-arm64.exe`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-windows-arm64.exe) |
| **macOS 11+** | Apple Silicon | [`Noklo-0.5.0-macos-arm64.zip`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-macos-arm64.zip) |
| **macOS 11+** | Intel | [`Noklo-0.5.0-macos-x64.zip`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-macos-x64.zip) |
| **Linux** | x64 | [`Noklo-0.5.0-linux-x64.AppImage`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-linux-x64.AppImage) |
| **Linux** | ARM64 | [`Noklo-0.5.0-linux-arm64.AppImage`](https://github.com/Invigio/noklo/releases/download/v0.5.0/Noklo-0.5.0-linux-arm64.AppImage) |

Verify integrity anytime with [`SHA256SUMS.txt`](https://github.com/Invigio/noklo/releases/download/v0.5.0/SHA256SUMS.txt).

<details>
<summary><strong>First launch, data folder &amp; one-click updates</strong></summary>

- **Windows SmartScreen:** *More info → Run anyway* (beta builds are not code-signed yet).
- **macOS:** unzip, right-click `Noklo.app` → *Open*, or run `xattr -dr com.apple.quarantine Noklo.app`.
- **Linux:** `chmod +x Noklo-0.5.0-linux-*.AppImage && ./Noklo-0.5.0-linux-*.AppImage`.
- **Data location:** stored cleanly in standard OS app data (`%APPDATA%\Noklo`, `~/Library/Application Support/Noklo`, or `~/.local/share/Noklo`) — never cluttering your executable folder. Change it anytime in **Settings → Your data → Change folder**.
- **Self-updater:** Noklo checks GitHub Releases periodically and offers one-click **Update & restart** with SHA-256 verification (plus optional Ed25519 signature checks).

</details>

---

## Tour

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/noklo-limits.png" width="100%" alt="Live plan limits, burn-down charts, 5-hour planner and renewal countdowns">
      <p align="center"><strong>Live Plan Limits &amp; Forecasts</strong><br>5-hour, daily, weekly &amp; monthly quotas, early run-out warnings, and 5-hour window planner.</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/noklo-hud.png" width="100%" alt="Customizable Alerts, Notch HUD, MacBook Touch Bar, and Mini window controls">
      <p align="center"><strong>Notch HUD, Touch Bar &amp; Mini</strong><br>Pick data sources, period, <code>% used</code> / <code>% left</code>, tool icons, and live inline previews.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/noklo-currency.png" width="100%" alt="50 languages and 149 currencies with offline SVG flags and continent filters">
      <p align="center"><strong>50 Languages &amp; 149 Currencies</strong><br>Offline SVG flags, continent grouping, live FX, and smart language-to-currency matching.</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/noklo-projects.png" width="100%" alt="Projects dashboard with cost breakdown, period tiles, and client CSV reports">
      <p align="center"><strong>Projects, Reports &amp; Token Leaks</strong><br>Drag-and-drop folders, per-project budgets, 30-day optimizer, and one-click CSV / PNG exports.</p>
    </td>
  </tr>
</table>

---

## 22 Supported Tools

Unused tools stay tucked away under **Settings → Tools** — you only see what you actually use.

| Tier | Tools | Live Plan Quotas |
|---|---|---|
| **Core** | Antigravity, Claude Code, Codex (ChatGPT) | 5h, weekly &amp; per-model limits, reset credits, extra Work/Personal account folders, Claude status line limits |
| **Beta readers** | Gemini CLI, GitHub Copilot CLI, Windsurf, Cursor, Claude Desktop (Cowork), Qwen Code, OpenCode, Pi / Oh My Pi, Kimi (CLI &amp; Code), Factory Droid, Grok CLI, Amp, Cline, Roo Code, Kilo Code, Goose, Zed Agent, Mux, Kiro CLI | Gemini CLI daily quota (in-memory OAuth refresh), Copilot monthly premium requests (plaintext config), Windsurf cached plan quotas |

> **Historical accuracy:** Every request is priced at the public API rate of the day it happened (LiteLLM, OpenRouter, and llm-prices.com), and deleted Claude Code logs are archived automatically so Year and All-time views never shrink.

---

## HUD, Touch Bar & Mini

- **MacBook Pro Touch Bar Control Strip:** always-visible quota &amp; spend pill across every app; tap to expand a modal bar (`--features mas` strips private API symbols).
- **Top-edge Notch HUD pill:** always-on-top mini bar with automatic sizing, tool icons, and configurable items (`5h`, `7d/30d`, `Cost`, `Tokens`, `/compact`).
- **Dual concentric tray rings:** inner arc tracks your tightest short (`5h`/daily) window; outer arc tracks your tightest weekly/monthly window, plus optional macOS menu bar text.
- **Floating Mini window &amp; hotkey:** customize visible metrics and tools right from Mini’s inline drawer (`⚙`), and toggle it from anywhere with a global shortcut.

---

## CLI & MCP Agent Guard

Let scripts, shell prompts, hooks, and AI agents read your live quotas before burning tokens:

```bash
noklo-cli today                         # today's tokens, cost & limits
noklo-cli check --tool claude --max 90  # exit 0 ok · 10 warn · 11 hit · 20 stale
```

```json
{
  "mcpServers": {
    "noklo": { "command": "noklo-cli", "args": ["mcp"] }
  }
}
```

Exposes `get_quota_status` and `get_usage_summary` over stdio JSON-RPC 2.0. One-click copy lives inside **Settings → Integrations**.

---

## Sync, Privacy & Demo

- **Multi-computer sync:** point **Settings → Your data → Shared folder** at OneDrive, Dropbox, Syncthing, or a network drive. Computers exchange hourly totals only — no prompts, paths, or credentials ever travel.
- **Smart alerts:** custom limit thresholds, unusual-day spike detection (3× normal spend), Monday summary, configurable `/compact` context warnings (`30–99%`), and opt-in provider outage alerts.
- **Try without tools:** launch with `TT_DEMO=1` to explore all 22 tools with synthetic data in an isolated folder.

## Build from Source

Requires [Rust](https://rustup.rs) 1.89+ and [Node.js](https://nodejs.org) 20+.

```bash
npm install
npm test             # Rust unit tests (230 passing)
npm run check:i18n   # Validate 50 languages & placeholders
npm run build:exe    # Standalone binary + noklo-cli in repo root
```

## Credits & License

Licensed under the **[MIT License](LICENSE)**. Format specifications informed by [tokscale](https://github.com/junhoyeo/tokscale), [ccusage](https://github.com/ryoppippi/ccusage), [CodexBar](https://github.com/steipete/CodexBar), and [vercel/ai](https://github.com/vercel/ai). Assets: [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT), [Simple Icons](https://simpleicons.org) (CC0), [flag-icons](https://github.com/lipis/flag-icons) (MIT), [Archivo](https://github.com/Omnibus-Type/Archivo) (OFL), and [llm-prices.com](https://www.llm-prices.com) (Apache-2.0).
