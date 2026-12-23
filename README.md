<p align="center">
  <img src="design/AppIcon-512.png" width="128" alt="Clawban app icon">
</p>

<h1 align="center">Clawban</h1>

A native macOS kanban app for running a fleet of coding agents. Claw + kanban. Inspired by [Yardmaster](https://github.com/ApostPap/yardmaster).

![A Clawban board linked to Linear and T3 Code, with agents running, waiting for input and opening PRs](docs/screenshots/board.jpg)

## See it in 50 seconds

<p align="center">
  <a href="https://github.com/sidpremkumar/clawban/blob/main/docs/getting-started.mp4"><img src="docs/getting-started.gif" width="560" alt="The Getting Started tour, looping: the claw carries a card, a board is a Linear project, the captain and the minion, a mission's four steps, then setup"></a>
  <br><sub>Click for the full video with controls</sub>
</p>

It plays right here, and it's the app's own first-run tour (Help → Getting Started), drawn frame by frame from the real view: the claw, a board, the captain, the minion, a mission, then the setup steps (Linear, agents, notifications, updates). `rust/scripts/render-tour-video.sh` re-renders it, so it stays in step with the app.

## How it works

<p align="center">
  <a href="https://github.com/sidpremkumar/clawban/blob/main/docs/how-it-works.mp4"><img src="docs/how-it-works.gif" width="640" alt="A 40-second walk through the captain, the minion and the agents on a board"></a>
  <br><sub>Click for the full video with controls</sub>
</p>

Every card can get an **agent**: a [T3 Code](https://t3.codes) thread in its own git worktree, prompted with the card's notes. Clawban watches the threads and PRs and moves the card for you.

Each board also has two long-lived T3 threads that coordinate it:

- **Captain**: the thread you chat with, in the board's captain panel (⌥⌘M). It organizes the board for you: the board has one captain, and each mission has its own mate.
- **Minion**: runs the board day to day. It gets every agent event, starts and steers agents, and keeps the canvas current.

<p align="center"><img src="docs/overview.png" width="900" alt="You talk to the captain. The captain gives direction to the minion. The minion runs one agent per card. Clawban sits underneath, with the board, MCP and a local API."></p>

Both threads drive Clawban through its MCP server (`clawban-mcp`, bundled in the app), so everything they do shows up on the board.

### The Inbox

The minion never talks to you. When it needs a decision, an action, or has something worth knowing, it files an **Inbox item** with a sketch, the options and its pick. The captain triages the Inbox, then you see what's left.

<p align="center"><img src="docs/inbox.png" width="900" alt="Agent event goes to the minion, which files an Inbox item. The captain settles, holds or leaves it open. You are notified about open items. Your answer goes back to the minion."></p>

- **Settled** by the captain: FYIs, and small reversible picks your standing instructions cover.
- **Held** ("with captain"): taken to you in chat, or parked. Out of the count and the notifications.
- **Open**: money, merges, production, anything irreversible, and every action only you can do. You get a notification if it's still open a few minutes later.

Pick the models in Settings → Models: a default, and one each for captains, minions and card agents. A board can override them in Board Settings. Left on Automatic, Clawban uses the T3 project's default model, then the one last used there.

When an agent asks you a question, the captain asks it in its chat as a picker and passes your answer on. Approvals and secrets you answer yourself with the card's Answer button. Neither the captain nor the minion ever answers for you.

### A card's life

<p align="center"><img src="docs/card-lifecycle.png" width="900" alt="To Do, then In Progress when an agent starts, In Review when a PR opens, Done when it merges and the thread is settled."></p>

Turn **Auto-move with agent** off on a card to keep it where you put it, for work with more steps after the first PR merges. Settling a thread files it away in T3; Clawban does it when a card reaches Done.

### From your phone

The captain's thread is a T3 thread, so you can open it on any device T3 reaches ([T3 Connect](https://github.com/pingdotgg/t3code/blob/main/docs/user/remote-access.md), LAN, Tailscale). Say "show me the board" and it posts a page with what needs you, every column, and links to agents and PRs. The page is a snapshot; ask again for a fresh one. This Mac has to be awake with T3 Code and Clawban running.

## The ideas, in depth

Everything below belongs to **one board**. Nothing crosses boards: each has its own mate, minion, missions, message board and Inbox.

```mermaid
flowchart LR
    you(["You"])
    captain["Board captain"]
    minion["Minion"]
    mm["Mates (one per mission)"]
    agents["Card agents"]
    you <-->|chat| captain
    captain -->|"direction (clawban_tell_minion)"| minion
    minion -->|"Inbox items (clawban_tell_mate)"| captain
    captain <-->|message board| mm
    minion -->|"starts, steers, watches"| agents
    mm -->|"runs its cards"| agents
    agents -->|"events: PRs, questions, done"| minion
    agents -.->|"a question for you"| captain
```

### A board

<img src="docs/tour/board.png" width="640" alt="A mini Clawban window: the sidebar lists boards, the first is highlighted, and a callout says each board is a Linear project">

A board is a Linear project, or a personal board that never leaves this Mac. A card is an issue. The board is also the unit that owns the rest: its captain, its minion, its missions, its message board, its Inbox and its canvas.

### The captain

<img src="docs/tour/captain.png" width="640" alt="The captain panel open on the right of the board, with a chat: 'Add dark mode', and the reply 'On it. Making 3 cards.'">

The captain is the one thread you talk to, behind the **Captain** button (⌥⌘M). The board has one captain, and each mission gets its own mate. The captain understands what you want, turns it into direction, and helps you decide what's in the Inbox.

- **It stays out of board noise.** With a minion, the captain doesn't get card events. It hears only when a card's agent asks you a question, and when an agent answers a message the captain sent it. For status it reads the board and the canvas, not the minion.
- **It hands work down.** Your requests, priorities and answers go to the minion with `clawban_tell_minion`. It drives agents itself only when you ask it to.
- **It asks with pickers.** Questions come with options and its pick, and your answer is passed on. Approvals and secrets are never answered for you.
- **It keeps replies short** and draws instead of writing walls of text (a canvas, a sketch).

### The minion

<img src="docs/tour/minion.png" width="640" alt="The Minion tab of the captain panel, listing agents it started on three cards and a line saying it is watching their PRs">

The minion runs the board day to day and never talks to you. It hears every change a card's agent goes through:

| It hears | Examples |
|---|---|
| The agent | needs input, was answered, finished, stopped, failed |
| The PR | opened, merged, checks green and ready for review, checks failing |
| You | you messaged the card's agent yourself, in T3 or in Clawban |

Each change is told **once**: the first time Clawban sees a card it only records where things stand, so state that existed before isn't news.

From there it plans and starts agents, steers them (`clawban_send_to_agent` refuses while an agent is waiting on you), watches PRs it promised to follow, vets plans with fresh eyes, runs the closing sweeps and keeps the canvas current. It doesn't ask what it can look up, and picks a sensible default for small, reversible choices. Routine progress goes on the canvas; only what you need to know, decide or do goes to the Inbox.

The captain and minion don't double up. When the captain is already on something with you, it tells the minion in a line, and before filing an item the minion checks the captain isn't already handling it.

### Missions

<img src="docs/tour/mission.png" width="640" alt="A mission tab named Dark mode with a 1/3 badge, listing its four steps: Plan, Approve, Build, Checks">

A mission is a goal too big for one chat: "add dark mode", "audit security". It is **a slice of its board**: a goal plus a set of the board's cards, and it's done when its cards are done and the closing checks pass. One captain thread has one context window, and a big job fills it, so each mission gets **its own mate** with only that mission in its context. The board's captain stays the overview.

1. **Plan.** You talk to the mission's mate. It asks one decision at a time (with background, an example and options) and records each answer in your words as **D1, D2, ...**. Anything it has to assume is tagged **agent default** and stays an open question until you decide it. No cards exist yet.
2. **Approve.** Five reviews run on the plan in parallel (product, architecture, design, developer experience, security) and merge into one verdict (PASS, NEEDS_WORK or BLOCKED) that names where they disagree. You approve it, and **only then are the cards created**, one per stage.
3. **Build.** One PR per card, and each agent proves the change in the running app before it opens the PR. By default the mission pauses after each stage; *run to the end* is the other autonomy setting. Merging and anything outward-facing is always your call.
4. **Checks.** A performance sweep and a bug sweep. They're checks, not PRs.

A finding that shows the plan was wrong sends the mission back to Plan and asks you the new decision. Blocking questions never run on a guessed default. The mission's working notes (goal, waiting on, decisions, what it tried, activity log) live on its own canvas, so the captain can resume from them. A mission's mate is settled 10 minutes after the mission ends, so a last question can still be answered.

With **Sync to Linear** on (off by default, per mission), a mission mirrors a Linear milestone and its cards' issues. The phase, plan, checks and notes never sync. Full design: [docs/missions.md](docs/missions.md).

### The message board

The captain and the mates talk through a message board per board. A mission's mate posts status, hand-offs and questions to the board's captain (`clawban_post_to_board`); the board's captain writes to a mission's mate (`clawban_tell_mission_mate`). The board's captain hears how missions are going from the board, not from every card event, so it stays an overview.

You can read the whole thread and message the captain or any mate yourself: it's the **Crew** chip beside the mission tabs, and the second page of the Inbox tab. Each board keeps the last 200 messages, up to 4,000 characters each.

### The Inbox

The minion's only way to reach you. Every item has a kind, a one-line summary, the card it's about, and usually options with the minion's pick, so one click answers it:

| Kind | Means | Notifies you |
|---|---|---|
| **Decision** | A choice between approaches, or a step that costs or can't be undone | Yes, once the captain has reviewed it |
| **Action** | Something only you can do | Yes, once the captain has reviewed it |
| **FYI** | Worth knowing, nothing to do | Never |

What happens to an item:

1. The minion files it. When the captain has been quiet for 15 seconds, it gets a **digest** of new items (at most one per board a minute), so it never lands mid-exchange.
2. The captain **triages**: it settles what your standing instructions cover, holds what it'll talk through with you ("with captain": out of your count and notifications), and leaves the rest open.
3. On a board with **a captain and a minion**, you get a notification for a decision or action only **after the captain has reviewed it**: it finished a clean run after getting the item, stayed quiet for 15 seconds, and left the item open. There is no timer that notifies you earlier. An item the captain hasn't reviewed (it's busy, its run failed, or T3 is down) never notifies; after 10 minutes it shows in the **obligations pill** instead (below). When the captain's run fails after it got an item, Clawban sends it that item again on its own, once; a second failure stays in the pill for you. A board with only a captain (no minion) runs no triage, so its items notify by the clock, 10 minutes after they were filed.
4. Your answer goes to the minion as `[User] Re: ...`, or `[Captain] Re: ...` when the captain settled it, and the minion acts on it.

**Nothing is dropped quietly.** The `[Clawban]` events Clawban sends a captain, minion or mission mate are batched per thread. A send that fails is tried again after 30 seconds, then 1, 2 and 4 minutes (never more than 5 minutes apart); after 5 failed sends the batch is kept as a dead letter, not thrown away. A send that wasn't tried because the thread couldn't take it (T3 is down or restarting, a Rex pane is busy or waits on you) costs no attempt: the batch waits a minute and goes again. A message that is sent again says so in its first line, since a send that timed out may have arrived. The **obligations pill** in the captain panel's and the Shipping Yard's header appears while a board's coordinators are owed something: events that never reached their thread, and inbox items the captain hasn't triaged after 10 minutes (or whose triage run failed). Click it for the list, **Retry outbox** and **Re-send inbox digest**. It only shows; it never notifies. Waiting and dead-lettered batches are saved to `~/Library/Application Support/Clawban/outbox.json` (readable by you only) after each change and read back at launch, so quitting or updating Clawban loses none; a batch that was mid-send when Clawban quit goes again, marked as sent again. Watched PRs (`clawban_watch_pr`) and mission build notes don't go through this outbox: they keep their own retry on the next poll.

**You're never asked twice.** Whenever your words reach any thread (a card's agent, a mission mate, the board's captain), Clawban passes along what's still open, so that thread can clear what you already answered. While that happens a notification waits for 10 minutes after you last spoke, and once an item is resolved anywhere, its notification is removed from Notification Center. A mission's questions show in its own thread first, and also in the Inbox with the mission named; answering in either place answers both.

### Where it lives in the code

Under `rust/`:

| Idea | Look in |
|---|---|
| What the captain, minion and mission mates are told | `crates/clawban-engine/src/crew/` (`texts/` has the words), `crates/clawban-domain/src/coordinator/updates.rs` (how running threads get new instructions) |
| What the minion hears, and when | `crates/clawban-engine/src/notify/` |
| Retrying failed sends, dead letters, the obligations pill | `crates/clawban-engine/src/outbox/`, `crates/clawban-domain/src/coordinator/obligations.rs` |
| Missions: phases, decisions, stages | `crates/clawban-domain/src/mission/`, `apps/mac/src/screens/missions/` |
| The message board | `apps/mac/src/screens/missions/crew.rs`, `crates/clawban-mcp/src/tools/messages.rs` |
| The Inbox: items, digests, notifications, holds | `crates/clawban-domain/src/inbox/`, `crates/clawban-engine/src/notify/inbox.rs`, `apps/mac/src/screens/inbox/` |
| The first-run tour and its video | `apps/mac/src/screens/tour/`, `scripts/render-tour-video.sh` |

## What's in the app

- **Personal boards** stay on this Mac.
- **Linear boards** mirror a team or project, both ways: create, edit, move, delete (archives in Linear). A full pass runs every 60 s and 1.5 s after a local edit. Cards with unpushed edits are never overwritten; otherwise the newer `updatedAt` wins. Card and column order stay local.
- **Suggested captains**: pinned to the bottom of the sidebar, lists active Linear projects you're a member or the lead of that have no board yet. Click one to make its board and start its captain; × hides it, and the header folds the list.
- **Completed boards** (right-click a board > Complete Board…) move to a Completed section at the bottom of the sidebar, folded until you open it. Reopening puts a board back where it was.
- **Edit on the board**: hover a card for its status menu and a pencil that edits the title in place (Return saves, Esc cancels). Column headers and the sidebar's boards have the same pencil for their names. Card edits sync to Linear; board names are Clawban's own, and a Linear board's column names come from Linear.
- **Local-only cards** on a Linear board (Create Linear ticket off) never sync.
- **New T3 Session** (⌘N): a chat-style composer. `/` lists the project's Claude skills. Switch to **Board** at the top to make a new board instead. **Import T3 Session** (⇧⌘T) adds a thread you started in T3 as a hands-off card.
- **Hands-off cards**: the captain and minion stay out of them. You get macOS notifications instead.
- **Pull requests**: every agent PR with review state, checks, merge queue and line counts. Optional auto-labels per board.
- **The Bridge** (top of the sidebar, ⇧⌘B): everything waiting on you from every open board in one list. What blocks work comes first (an agent's approval, question or secret, a mission's decision or Continue, the decisions and actions a minion raised), then finished and failed agents to review. Each is answered there with the same form its board shows, or opened where it lives; Back (⌘[) returns to the Bridge. Sort by priority or by board.
- **PR review boards**: a review inbox with a chat about the open PR ([docs/pr-review.md](docs/pr-review.md)). Type `@` (`@captain-of-<board>`) or ⌘-click a board in the sidebar to pull that board's captain, or a mission's mate, into the chat; the review agent asks them and waits for the answer.
- **Find** (⌘K) any agent by title, Linear id, board or PR. **Menu bar**: quick-add a card, see who's running or waiting.
- **Zoom** (⌘= and ⌘-), board icons, a canvas per board for status pages.

| Shortcut | |
|---|---|
| ⌘N / ⌥⌘N / ⇧⌘N | New T3 session or board / card / board |
| ⇧⌘I / ⇧⌘T | Import Linear issue / T3 session |
| ⌥⌘M | Captain panel |
| ⌘K | Find an agent |

## Screenshots

![The card panel open beside the board](docs/screenshots/card-panel.jpg)

<img src="docs/screenshots/pull-requests.jpg" width="523" alt="The board's pull request panel">

Screenshots use the demo board: `open -n Clawban.app --args --demo`.

## Setup

1. **Install**: Download the latest prebuilt `Clawban.app` from [GitHub Releases](https://github.com/sidpremkumar/clawban/releases) (recommended), or build from source with `./scripts/install.sh` (needs [rustup](https://rustup.rs) and Xcode's command line tools; falls back to ad-hoc signing if the release signing identity isn't installed).
2. **Linear**: Settings (⌘,) → **Sign in with Linear**. It signs in through Linear's MCP server (mcp.linear.app) in your browser, so there's no API key to create. Its tokens only work on the MCP server, so a signed-in Clawban talks to Linear through the server's tools. They have no archive tool, so deleting a card moves its issue to Canceled. States come without Linear's colors or exact order, so columns follow the state types (Triage → Backlog → Todo → started → Done → Canceled). A personal API key still works ("Use a personal API key instead") and uses the GraphQL API with none of those limits. Both are saved in `~/Library/Application Support/Clawban/secrets.json` (mode 0600), so they survive updates whatever they are signed with; a key saved in the Keychain by an older version is moved there on first use.
3. **T3 Code**: keep it running. Clawban uses its CLI (`~/.t3/bin/t3`) and reads its state database read-only. To settle threads, connect in Settings → T3 Code (a limited loopback session; the token lives in `~/Library/Application Support/Clawban/t3-token`).
4. **Rex Runtime (optional)**: run Claude Code, Codex, or Antigravity (`agy`) directly in [Rex](https://rex.app) terminal panes with optional [Clove](https://clove.fast) copy-on-write worktrees. Off by default with zero impact on T3 boards. Enable in **Settings → Rex Runtime** — see [docs/rex-runtime.md](docs/rex-runtime.md) for Remote Control, signed hooks, Codex `/hooks` trust, and troubleshooting.
5. **Hex (optional)**: local voice dictation and no-bot meeting transcription with [Hex](https://anoma.ly/hex/). Off by default with zero background probes. Enable in **Settings → Integrations → Hex** to add a microphone dictation button to Captain chat and New Session composers, show Hex status in the Integrations popover, and register `hex mcp` with Claude Code, Codex, and Antigravity.

Data lives in `~/Library/Application Support/Clawban/workspace.json`. The app updates itself: Settings → Updates.

**Coming from the earlier SwiftUI app**? It updates into this one. On its first start this app imports your boards, canvases and settings and says what came across. If the import is cut short, the next start does it again from the beginning.

## MCP

The bridge forwards each call to the running app over `127.0.0.1` (port and per-launch token in `mcp.json`, mode 0600) and starts the app if needed. Tools cover boards, cards, agents (`read`, `send`, `settle`, `detach`), the Inbox, canvases, PR labels and opening the app. `clawban_canvas_png` draws any canvas, or one part of it (`selector`), as a PNG that the captain, the minion and card agents can call: write it to a `path` in a worktree to commit it with a PR, or pass `pr` to put it in a PR comment or description (stored on the repo's `clawban-assets` branch, needs `gh`). Settings → MCP registers the bridge with Claude Code / T3 Code and (when Rex Runtime is enabled) safely updates `~/.codex/config.toml` and `~/.gemini/config/mcp_config.json` with `0600` atomic backups.

Tool results carry links that open the app: `clawban://board/<id>`, `clawban://board/<id>/mate`, `clawban://board/<id>/inbox` and `clawban://card/<id>`.

## Development

The Mac app is written in Rust with [Rune](https://github.com/anomalyco/rune). You need [rustup](https://rustup.rs) and Xcode's command line tools.

```sh
cd rust
cargo run -p clawban-mac -- --demo                                    # the demo boards; its Screens menu opens every state
cargo run -p clawban-mac                                              # an empty app with a data folder of its own
cargo run -p clawban-mac -- --demo --scene inbox --snap /tmp/inbox.png   # a picture, without a window
scripts/check.sh                                                      # what CI runs
```

A development build keeps its boards in `~/Library/Application Support/Clawban-RuneDev`, serves MCP on another port, and only acts on agents with `--live`, so it can run beside the Clawban you use.

Where things live:

- `crates/clawban-domain/`: the types and the rules, without files or network. `clawban-store/`: the files on disk.
- `crates/clawban-integrations/`: Linear, GitHub, T3 Code, Rex, Clove, Grafana and Hex. `clawban-engine/`: sync, starting and watching agents, the Inbox, notifications.
- `crates/clawban-mcp/`, `bins/clawban-mcp-bridge/`: the MCP tools and the stdio bridge.
- `crates/clawban-kit/`: shared components. `apps/mac/src/screens/`: one folder per screen. `apps/ios/`: Clawban for iPhone ([docs/ios.md](docs/ios.md)).

[rust/AGENTS.md](rust/AGENTS.md) has the rules the code follows. The earlier SwiftUI app is in the release tagged `v0.1.509`.

Merging to `main` publishes a beta once the checks pass (self-hosted runner on the build Mac); see [docs/releasing.md](docs/releasing.md).

The diagrams are in `docs/*.excalidraw`; open them on [excalidraw.com](https://excalidraw.com).

The video and the pictures in "The ideas, in depth" (`docs/getting-started.mp4`, `docs/tour/`) come from the app's own Getting Started tour. After changing the tour, run `rust/scripts/render-tour-video.sh` (needs `brew install ffmpeg`) and commit what it writes.
