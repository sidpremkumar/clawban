# Clawban Workshop (Blood Port) — Feature Tracker

Tracks Workshop stages S1–S12 on `feat/workshop` independently of `blood/docs/features.md` so the Blood port's Step 12 gate and `88,000`-line cap remain untouched.

- **State** is one of: `not begun`, `being built`, `in PR #n`, `merged`.
- **Budget** is tracked under row `W` in `blood/scripts/budget.txt` (product & tests isolated from port `MOST = 88,000`; `fixtures/**` counted as tests; `third_party/**` excluded as vendored).

| Stage | Feature | State | Notes |
| --- | --- | --- | --- |
| S1 | Workshop seam (`W` budget, `facts.py`), 5-call `Surface` trait, `WKWebView` (`shell/native/stage.m`), L0 Live Stage + `⌥` Option X-Ray | merged | PR #695; `ShellPage` (`page.m`) and `pick.m` untouched; 3 URL trust tiers (`Owned`/`Preview`/`Foreign` default); Option X-Ray suppressed in editable inputs |
| S2 | Event-Order Time Strip, Browser Chaos & Split Personas (L0) | merged | PR #704; deterministic `HoldUntil`/`Delay`/`Drop`/`Duplicate` schedule, D5 `Foreign` write refusal, `Uncovered` resource tagging, browser chaos handles, and side-by-side isolated `WKWebsiteDataStore` personas |
| S3 | 4th Program `clawban-workshop`, `Own` CDHash Auth, FD Isolation & `outside.Worlds` (L1) | merged | PR #721; `Program.Workshop` scoped wire auth, `Own.workshop` hardened-runtime CDHash verification, mandatory `engine.begins_clean()` first call, `FD_CLOEXEC`/close-above-2 child isolation, scoped `outside.Worlds` in dev builds, `blood/worlds/`, supervised `clawban-workshop`, per-repo approval sheet, streaming cold-start + Cancel, crash recovery banner, and `scripts/workshop/check.sh` |
| S4 | Authenticated Reverse-Proxy Front Door & Card PR Take Over (L1) | merged | PR #726; loopback-only HTTP/1.1 + WS + SSE front-door proxy (`blood/worlds/proxy.blood` + `native/proxy.c`), per-World cryptographic token + `HttpOnly; SameSite=Strict` cookie bootstrap (`stage.m`), strict `Host`/`Origin` `403` CSRF/DNS-rebinding refusal, S2 event-order schedules with bounded queues, 0 leaked sockets on stop, Card "Take Over" action, and Owned World status header with 5/5 proxy coverage (0 `Uncovered` badges) |
| S5 | Pre-Write `Clean` Redactor & Vendored BloodDB v0.4.1 World Graph (L1) | merged | PR #728; Compile-time `blood/redact/` pre-write `Clean` allowlist redactor (SQL literal normalizer, per-Mac keyed-hash ID scrambler, secret/cookie/body stripper, `base.Fence` DOM helper); vendored MIT BloodDB v0.4.1 (`ee6efbc1`, zero `std.crypto`, format-2 facade); `blood/graph/` `Graph` trait over sorted JSON originals + BloodDB projection (`ERR_TORN_TAIL` recovery, explicit `rev:*` reverse edges, hashed <=256B IDs, explicit `--branch`, guarded merges, snapshots, vector provenance); wired into `clawban-workshop` as sole `.bdb` writer + Graph status panel |
| S6 | Probe-Verified Repo Learn Branches & Commit Snapshots (L1) | being built | `blood/learn/` Pass 1 static read-only discovery (0 subprocesses) -> `redact.Clean` candidates on `learn/<id>` -> Pass 2/3 Clawban live route/persona probes through S4 front door (rejecting `/api/does-not-exist` as `Failed`) -> guarded `--if-head --if-source` merge of `Proven` facts onto `main` + ~4.5 KiB commit snapshots + historical time-travel + file-hash drift `Stale` tracking + Clean `.clawban/workshop.json` export + Learn Diff & Time-Travel drawer |
| S7 | Agent-driven browser clicks & assertions over `Surface` | not begun | Disabled on `Foreign` tier |
| S8 | Visual diff & GPU pixel snapshots (`takeSnapshotWithConfiguration`) | not begun | Regression capture |
| S9 | Optional Chromium CDP backend behind `Surface` | not begun | Secondary backend for Blink parity / headless CI |
| S10 | MCP tools for Workshop inspection | not begun | Exposed via Clawban MCP |
| S11 | Board / Card / Mission linking for Workshop sessions | not begun | Session attachment |
| S12 | Workshop polish, perf & end-to-end QA | not begun | Release sign-off |
