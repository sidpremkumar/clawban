# Clawban Workshop (Blood Port) — Feature Tracker

Tracks Workshop stages S1–S12 on `feat/workshop` independently of `blood/docs/features.md` so the Blood port's Step 12 gate and line cap remain untouched.

- **State** is one of: `not begun`, `being built`, `in PR #n`, `merged`.
- **Budget** is tracked under row `W` in `blood/scripts/budget.txt` (product & tests isolated from the port's `MOST`; `scripts/workshop/fixtures/**` counted as tests; `third_party/**` excluded as vendored).
- **Shortcuts**: `⌘K` opens the Clawban bar, from anywhere: it finds every board, task, agent, mission, app, route and action that Workshop's palette did, and the rest of Clawban. `⇧⌘K` finds an agent on the boards; while Workshop is showing it opens the bar with its agents.

## Boot recipe

`process-compose.yaml` (or `.yml`) at the top of a repository says how to start it, the same for Workshop as for
[`process-compose up`](https://f1bonacc1.github.io/process-compose/). A web page and the API behind it:

```yaml
version: "0.5"
environment:
  - STEP_API_SERVER_PORT=${STEP_API_SERVER_PORT:-3001}
processes:
  install:
    command: pnpm install
  api-server:
    command: pnpm api
    environment: ["PORT=${STEP_API_SERVER_PORT:-3001}"]
    depends_on: { install: { condition: process_completed_successfully } }
    readiness_probe:
      http_get: { host: 127.0.0.1, path: /health, port: "${STEP_API_SERVER_PORT:-3001}" }
  web:
    command: API_URL=http://127.0.0.1:$$STEP_API_SERVER_PORT pnpm web
    environment: ["PORT=${STEP_WEB_PORT:-3000}"]
    depends_on: { api-server: { condition: process_healthy } }
    readiness_probe:
      http_get: { host: 127.0.0.1, path: /, port: "${STEP_WEB_PORT:-3000}" }
      period_seconds: 2
      failure_threshold: 60
```

- The process `web` is the page that opens. A native desktop app with windows of its own is named `app` with `availability: { exit_on_end: true }`
  (with no `readiness_probe`, or an `http_get` probe if it serves one): stopping the World quits it, and quitting it stops the World. A file with
  neither `web` nor a native `app` starts something else, such as a database: Workshop then looks for the legacy JSON recipe below.
- A process with an `http_get` probe is a server, any other one a command that has to exit 0. A command that no other process waits for is refused, as
  nothing says whether it ends.
- Workshop gives every server a port of its own, so `http_get.port` has to be `${STEP_<NAME>_PORT:-<default>}`. The default is for `process-compose up`.
- `${NAME}` is refused for any other name, and `$$NAME` is the shell's, as process-compose has it. A server has `initial_delay_seconds` plus
  `period_seconds` (10) times `failure_threshold` (3) to answer.
- What Workshop doesn't follow is refused by name: `replicas`, `restart: always`, `process_started`, `exec` probes, anchors and so on.
- Two things differ. Workshop never reads `.env` by itself, so write `is_dotenv_disabled: true` in a process that mustn't either. And the file's own
  `environment` wins over a process's `env_file` in Workshop, where process-compose has it the other way round.

### The legacy JSON recipe

`clawban-workshop.json` (or `.clawban/workshop.json`) is read as a backward-compatible fallback when there is no `process-compose.yaml` with a
process `web` or a native `app`. The same two servers:

```json
{
  "steps": [
    { "name": "install", "command": "/usr/bin/env", "args": ["pnpm", "install"], "kind": "command" },
    { "name": "api-server", "command": "/usr/bin/env", "args": ["pnpm", "api", "--port", "$PORT"], "kind": "server", "ready_path": "/health", "depends_on": ["install"] },
    { "name": "web", "command": "/usr/bin/env", "args": ["pnpm", "web", "--port", "$PORT"], "kind": "server", "primary": true, "depends_on": ["api-server"],
      "env": [{ "key": "API_URL", "value": "http://127.0.0.1:${STEP_API_SERVER_PORT}" }], "ready_timeout_secs": 120 }
  ]
}
```

- `kind`: a `command` is done when it exits 0. A `server` is done when `ready_path` answers 2xx or 3xx, and it stays up. Without a kind, a step is a
  server when it has a `ready_path` or is the last one, and that last one is also done when it has no `ready_path` and exits 0.
- Steps run one after another. The World is `Live` once every step is done, and any server that ends takes it down. A recipe of only commands ends
  as `Passed`; a Capsule refuses such a recipe, as it checks HTTP answers.
- An `app` is a program with windows of its own, such as a Mac app. It is started once it stayed up for two seconds, or once its
  `ready_path` answers on its `PORT` when it has one, and it stays up like a server. It has no page: a World of only commands and apps is
  `Live` without a front door, and its stage says that the app is open in its own window and lists the spans it sends Workshop's OTLP
  receiver. Stopping the World quits it, and quitting it stops the World; an app that ends with another status, or before it started, fails
  it. A Capsule refuses a recipe with an app. Clawban's own recipe, `.clawban/workshop.json` at the top of the repository, is one.
- `primary`: the server whose page opens. Without one, it is the last server.
- Every server gets a port of its own as `PORT`. `args` and `env` values may use `$PORT` and `${STEP_<NAME>_PORT}`; the latter are in every step's
  environment too.
- `ready_timeout_secs`: how long a server has to answer, 60 by default (15 in a Capsule run). It is asked on `127.0.0.1`, and on `::1` when nothing
  listens there.
- `command`: a path, or the bare name of a program. The `PATH` of a World has the system's and Homebrew's folders, and after them `~/.bun/bin`,
  `~/.cargo/bin`, `~/.blood/bin` and `~/.local/bin`, so `"command": "bun"` works.
- `env_file`: a file of `NAME=value` lines that a step also gets, such as `apps/web/.env`. It must be a file in the worktree of at most 64 KiB,
  with no link on the way to it. `env` wins over it, its `PORT` and `HOST` don't count, and a `$NAME` in it stays as it is. The approval names
  the file, and a value in it is never shown. A boot stops when the file is missing or has a line that isn't `NAME=value`.

Learn drafts these steps for a repository without a recipe: an install when there is no `node_modules`, and a server for each app of the
workspace that has a `dev` or `start` script. It takes the apps from `workspaces` in `package.json` or from `pnpm-workspace.yaml`, and the program
from the lockfile. A drafted step runs only after "Review & Boot" and the approval. Export saves Clean proven routes into Clawban's own data
folder (never creating `.clawban/` in a repository that doesn't already have one), or updates an existing `.clawban/workshop.json` in place while
preserving its boot steps.

## A World's address, PostHog and what the graph keeps

- A World's page opens at `http://localhost:<port>`, so an API on `localhost` sees the page as same-site. `127.0.0.1` still answers. Any other
  `Host`, a missing token or a foreign `Origin` gets a `403` on both names.
- Every step gets `POSTHOG_HOST` and `VITE_PUBLIC_POSTHOG_HOST`, set to a stand-in for PostHog on this Mac. They win over the recipe and
  its `env_file`. The stand-in keeps scrubbed event names only and sends nothing on. A World doesn't start without it. An app that reads its PostHog
  address from another variable isn't covered.
- The files a bundler serves (`/@fs/`, `/@id/`, `/@vite/`, `/node_modules/.vite/`, `*.map`, and source files such as `.tsx`) stay out of the
  traffic list and the World Graph.
- A route's word is kept in the graph only when Learn found it as part of a route. Anything else in a path becomes `:param`.

| Stage | Feature | State | Notes |
| --- | --- | --- | --- |
| S1 | Workshop seam (`W` budget, `facts.py`), 5-call `Surface` trait, `WKWebView` (`shell/native/stage.m`), L0 Live Stage + `⌥` Option X-Ray | merged | PR #695; `ShellPage` (`page.m`) and `pick.m` untouched; 3 URL trust tiers (`Owned`/`Preview`/`Foreign` default); Option X-Ray suppressed in editable inputs |
| S2 | Event-Order Time Strip, Browser Chaos & Split Personas (L0) | merged | PR #704; deterministic `HoldUntil`/`Delay`/`Drop`/`Duplicate` schedule, D5 `Foreign` write refusal, `Uncovered` resource tagging, browser chaos handles, and side-by-side isolated `WKWebsiteDataStore` personas |
| S3 | 4th Program `clawban-workshop`, `Own` CDHash Auth, FD Isolation & `outside.Worlds` (L1) | merged | PR #721; `Program.Workshop` scoped wire auth, `Own.workshop` hardened-runtime CDHash verification, mandatory `engine.begins_clean()` first call, `FD_CLOEXEC`/close-above-2 child isolation, scoped `outside.Worlds` in dev builds, `blood/worlds/`, supervised `clawban-workshop`, per-repo approval sheet, streaming cold-start + Cancel, crash recovery banner, and `scripts/workshop/check.sh` |
| S4 | Authenticated Reverse-Proxy Front Door & Card PR Take Over (L1) | merged | PR #726; loopback-only HTTP/1.1 + WS + SSE front-door proxy (`blood/worlds/proxy.blood` + `native/proxy.c`), per-World cryptographic token + `HttpOnly; SameSite=Strict` cookie bootstrap (`stage.m`), strict `Host`/`Origin` `403` CSRF/DNS-rebinding refusal, S2 event-order schedules with bounded queues, 0 leaked sockets on stop, Card "Take Over" action, and Owned World status header with 5/5 proxy coverage (0 `Uncovered` badges) |
| S5 | Pre-Write `Clean` Redactor & Vendored BloodDB v0.4.1 World Graph (L1) | merged | PR #728; Compile-time `blood/redact/` pre-write `Clean` allowlist redactor (SQL literal normalizer, per-Mac keyed-hash ID scrambler, secret/cookie/body stripper, `base.Fence` DOM helper); vendored MIT BloodDB v0.4.1 (`ee6efbc1`, zero `std.crypto`, format-2 facade); `blood/graph/` `Graph` trait over sorted JSON originals + BloodDB projection (`ERR_TORN_TAIL` recovery, explicit `rev:*` reverse edges, hashed <=256B IDs, explicit `--branch`, guarded merges, snapshots, vector provenance); wired into `clawban-workshop` as sole `.bdb` writer + Graph status panel |
| S6 | Probe-Verified Repo Learn Branches & Commit Snapshots (L1) | merged | PR #733; `blood/learn/` Pass 1 static read-only discovery (0 subprocesses) -> `redact.Clean` candidates on `learn/<id>` -> Pass 2/3 Clawban live route/persona probes through S4 front door -> guarded `--if-head --if-source` merge of `Proven` facts onto `main` + commit snapshots + historical time-travel + file-hash drift `Stale` tracking + Clean `.clawban/workshop.json` export |
| S7 | Isolated `stage_pick.m` Pin Mode & Clawban 3x Red-to-Green Capsule Runner (L1) | merged | PR #737; New `blood/shell/native/stage_pick.m` (0 edits to `pick.m`/`page.m`) with `⌘`-click + `⇧⌘P` Pin Mode pinning both buttons and `a[href]` links without navigating; `blood/capsules/` `Clean`-redacted `SpatialEvidenceBundle` + `base.Fence` Captain/Minion dispatch + SHA-256 `check_digest` (`outside.Hashes`) + Clawban 3x base-red -> 3x head-green runner (tamper refusal, crash-not-red, 2/3 `Inconclusive (Flaky)`), two-commit fixture (`base` vs `fix`), and 6-run verdict UI |
| S8 | Authenticated Local OTel Receiver & SQL-Redacted Local X-Ray (L1) | merged | PR #740; loopback-only authenticated OTLP/HTTP JSON receiver (`blood/worlds/otel.blood` + `native/proxy.c`), W3C `traceparent` capture/propagation, pre-ring SQL literal normalization (`0` sentinel bytes on disk/`.bdb`), compact `Clean` `observedIn`/`readsTable`/`handledBy` edges, and progressive `⌥` Option X-Ray with clean non-OTel fallback |
| S9 | Outbound Duplex MCP Client, Pre-Spawn Approval & Two-Way Learn (L2) | merged | PR #745; Bounded duplex `outside.Channels` (`FD_CLOEXEC`/close-above-2 in `blood/work/native/channels.c`), incremental HTTP streaming (`blood/web/stream.blood`, `redirects: 0`), `blood/mcpclient/` read-only harness discovery (0 pre-approval spawns), per-server approval sheet, SHA-256 `schema_digest` tool pinning (ignoring `readOnlyHint`), two-way observability Learn probe (`blood/learn/mcp_learn.blood`, real hit / fake empty + `Stale` drift void + `redact.Clean` 0-PII graph writes), and L2 X-Ray enrichment |
| S10 | Semantic Multiverse Across 2–3 Scaled Branch Worlds | merged | PR #750; `WKWebView.pageZoom` desktop viewport scaling (`stage.m`, no mobile collapse), prominent click-to-switch Master Driver border/badge, ranked semantic replay (`testId` > ARIA `role`/`name` > `appKey` > `selector`, never blind coordinates), shared D4 event-order schedule & barrier alignment (`blood/workshop/multiverse.blood`), per-World BloodDB observation branches (`multiverse/<run>/<world>` forked from pinned snapshot in `blood/graph/multiverse.blood`), `2 orders` vs `1 order` divergence highlight, safe missing-target pause banner, and 0-orphan teardown |
| S11 | Mission Capsule Proofs (L4), `workshop_tools()` & Opt-In Scoped Auth | merged | PR #754; Optional `capsule_id` / frozen SHA-256 `capsule_check_digest` / `capsule_verdict` on `data.Stage` & `data.Acceptance`; agent prose refused from flipping Capsule ACs; Clawban-only 3x base-red -> 3x head-green verdict recording pinned to `head_sha` with automatic `Stale` marking on SHA advance and human `Amendment`-gated check edits; separate `tables.workshop_tools()` (`Family.Workshop`, 6 tools) preserving `tables.tools()` 55-tool invariance; engine-enforced cross-board & default-off `workshop_agent_read` opt-in auth (`blood/engine/workshop_auth.blood`); durable `op_id` reconciliation (`workshop_run` <-> `clawban-workshop`); zero auto-merge paths |
| S12 | Non-Web `Http` Surface (Webhook Replay) & 4-Archetype Synthetic Gauntlet | merged | `blood/workshop/http_surface.blood` 5-call `Surface` trait implementation (`0` WebViews / `0` WebContent PIDs, S4 front-door routing, Owned-only duplicate webhook gating with D5 Foreign/Preview refusal, S2 schedules, JSON-path `⌥` X-Ray -> OTel span -> normalized SQL -> handler, `⌘`-pin JSON field -> HTTP Capsule 3x base red -> 3x fix green); HTTP inspector + 4-archetype gauntlet UI (`blood/screens/workshop/http_panel.blood`, browser-only chaos handles hidden on headless API/worker); 4 deterministic public-repo-safe fixtures in `blood/scripts/workshop/fixtures/workshop-gauntlet/` (`spa-demo`, `ssr-demo`, `api-demo`, `worker-demo`) with explicit Capability Gap reporting, 0 Pass-1 spawns, 0 PII sentinel bytes on disk/`.bdb`, and 0 orphan PIDs/sockets; Step W <= 14,000 product lines & 0 Rust changes |
