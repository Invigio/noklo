# Changelog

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
