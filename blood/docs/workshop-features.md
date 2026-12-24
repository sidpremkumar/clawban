# Clawban Workshop (Blood Port) — Feature Tracker

Tracks Workshop stages S1–S12 on `feat/workshop` independently of `blood/docs/features.md` so the Blood port's Step 12 gate and `88,000`-line cap remain untouched.

- **State** is one of: `not begun`, `being built`, `in PR #n`, `merged`.
- **Budget** is tracked under row `W` in `blood/scripts/budget.txt` (product & tests isolated from port `MOST = 88,000`; `fixtures/**` counted as tests; `third_party/**` excluded as vendored).

| Stage | Feature | State | Notes |
| --- | --- | --- | --- |
| S1 | Workshop seam (`W` budget, `facts.py`), 5-call `Surface` trait, `WKWebView` (`shell/native/stage.m`), L0 Live Stage + `⌥` Option X-Ray | merged | PR #695; `ShellPage` (`page.m`) and `pick.m` untouched; 3 URL trust tiers (`Owned`/`Preview`/`Foreign` default); Option X-Ray suppressed in editable inputs |
| S2 | Event-Order Time Strip, Browser Chaos & Split Personas (L0) | being built | Deterministic `HoldUntil`/`Delay`/`Drop`/`Duplicate` schedule, D5 `Foreign` write refusal, `Uncovered` resource tagging, browser chaos handles, and side-by-side isolated `WKWebsiteDataStore` personas |
| S3 | `clawban-workshop` 4th program & IPC | not begun | Separate worker process |
| S4 | Split personas (isolated `WKWebsiteDataStore` views side by side) | not begun | Alice/Bob zero-leak isolation |
| S5 | BloodDB persistent trace storage & query | not begun | Local trace persistence |
| S6 | Write duplication & mutation replay (Owned/Preview tiers) | not begun | Disabled on `Foreign` tier |
| S7 | Agent-driven browser clicks & assertions over `Surface` | not begun | Disabled on `Foreign` tier |
| S8 | Visual diff & GPU pixel snapshots (`takeSnapshotWithConfiguration`) | not begun | Regression capture |
| S9 | Optional Chromium CDP backend behind `Surface` | not begun | Secondary backend for Blink parity / headless CI |
| S10 | MCP tools for Workshop inspection | not begun | Exposed via Clawban MCP |
| S11 | Board / Card / Mission linking for Workshop sessions | not begun | Session attachment |
| S12 | Workshop polish, perf & end-to-end QA | not begun | Release sign-off |
