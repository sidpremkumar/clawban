<p align="center">
  <img src="Sources/Clawban/Assets.xcassets/AppIcon.appiconset/icon_256x256@2x.png" width="128" alt="Clawban app icon">
</p>

<h1 align="center">Clawban</h1>

A native macOS kanban app (SwiftUI). The name is a pun on claw + kanban. Inspired by [Yardmaster](https://github.com/ApostPap/yardmaster).

![A Clawban board linked to Linear and T3 Code, with agents running, waiting for input and opening PRs](docs/screenshots/board.jpg)

- **Personal boards** stay on this Mac. Use them for chores and odds and ends.
- **Linear boards** mirror a Linear team, or one project in a team. The columns are the team's workflow
  states, and changes sync both ways: create, edit, move, and delete (delete archives the issue in Linear).
- **Agents**: link any board to a T3 Code project, and **Start Agent** on a card starts a T3 Code thread in
  a new worktree, with the card's title and notes as the prompt. The card tracks the thread's status and PRs,
  and you get a notification when the agent needs input. If **Move cards as agents progress** is on, the card
  moves to In Progress while the agent runs, In Review when a PR opens, and Done when it merges.
  Turn **Auto-move with agent** off on one card (its right-click menu or panel) to keep it where you put it; a pin
  shows on the card. Dragging a card with an agent out of Done (or Canceled) turns it off for that card, so a
  long-lived session with merged PRs isn't pulled back to Done every time you talk to it.
  `clawban_update_card` takes `auto_move`, and card info reports it.
- **Column order**: a card entering a column (Move to, auto-move, MCP or a Linear pull) goes to the top, so the
  latest arrival is first. Drag and drop puts it where you drop it; new cards are added at the bottom.
  An agent that finished without a PR (idle, not settled, card not in Done) shows **Your turn** in amber and counts
  in **Needs you**; it clears when you reply, a PR opens, the card moves to Done, or you settle the thread.
- **New T3 Session** (⌘N, the toolbar bolt, or a column's + menu): a chat-style composer for a new T3 Code
  thread on the selected board. Pick the project like in T3, type `/` for the project's Claude skills and
  commands (user, project and enabled-plugin skills, plus `commands/*.md`, read from T3's Claude config dir),
  paste images, then Return to start (Shift+Return for a new line). A prompt that starts with `/name` goes as
  typed, so Claude Code runs the skill. The session gets a card whose title follows the thread. On a Linear
  board, **Create Linear ticket** decides whether the card becomes a Linear issue; the board remembers your last
  choice (on by default), shared with Import T3 Session.
- **Import T3 Session** (⇧⌘T, or a column's + menu): pick a thread you started in T3 Code (every project,
  newest first, searchable) and add it as a hands-off card that tracks its status, PRs and title. It lands in
  the column its state fits (running or needs input → In Progress, open PR → In Review, all merged → Done, else
  To Do). The thread isn't renamed or messaged. Master threads and sub-threads aren't offered; a thread already
  on a card is marked and picking it selects that card. On a Linear board the card becomes an issue on sync,
  unless you untick **Create Linear ticket** (same remembered per-board choice as New T3 Session).
- **Local-only cards** on a Linear board (a session made with Create Linear ticket off) show a **Local** chip
  ("Not synced to Linear") and never sync: no issue is created, edits and moves stay local, deleting never
  touches Linear, and pulls never remove them. **Create Linear Ticket** (card panel or context menu) turns one
  into a synced card; the next sync creates its issue. There is no way back.
- **Thread titles**: threads Clawban starts are titled `[🦞 <board name>] …` so they stand out in T3. A card's
  agent uses the card's title. A New T3 Session asks T3 to generate a title (when Clawban is connected to T3,
  see below) and renames the thread once with the mark when it arrives; without a connection it uses the
  prompt's first line. Card titles never include the mark. Master threads aren't renamed.
- **Shortcuts**: ⌘N New T3 Session, ⌥⌘N New Card, ⇧⌘N New Board, ⇧⌘I Import Linear Issue, ⇧⌘T Import T3 Session, ⌥⌘M master panel,
  ⌘K find an agent (by title, Linear id, board, PR number or PR URL; ↩ opens it in T3 Code, ⌘↩ shows the card).
- **Menu bar**: quick-add a card to any board, and see which agents are running or waiting on you.

## Screenshots

**Card panel**: status, priority, master hands-off, notes, and the card's agent with all of its PRs.

![The card panel open beside the board](docs/screenshots/card-panel.jpg)

**Every PR on the board**, grouped by card, with review state, checks and line counts. Settle files a card's T3 thread away.

<img src="docs/screenshots/pull-requests.jpg" width="523" alt="The board's pull request panel">

The screenshots use the demo board (`open Clawban.app --args -demo`), which has sample data only.

## Setup

1. Install: `./scripts/install.sh` (needs Xcode and `brew install xcodegen`). This puts the app in `~/Applications`.
2. Linear: in Settings (⌘,), paste a personal API key from Linear → Settings → Security & access.
   The key is stored in your Keychain.
3. T3 Code: keep the T3 Code app running. Clawban uses its CLI (`~/.t3/bin/t3`) and reads the project
   list from T3's state database (read-only).

## Use from T3 (MCP)

Plan work by talking to an agent in T3 Code. Clawban ships a small MCP server, `clawban-mcp`, inside the app
(`Clawban.app/Contents/MacOS/clawban-mcp`). It speaks MCP over stdio and forwards each call to the running
app through a local API on `127.0.0.1` (port and a per-launch token in
`~/Library/Application Support/Clawban/mcp.json`, mode 0600). If Clawban isn't running, the bridge starts it.

With it, an agent can list boards, create a personal or Linear board (linking an existing Linear project or
creating one), add planned cards, edit and move cards, start T3 agents on cards, report board status, set the
board's master thread, open the app on a board or card, and delete a personal board (it must repeat the name).
`clawban_import_linear_issue` adds an existing Linear issue as a card, and `clawban_import_t3_thread` {thread,
board?, column?, create_linear_issue?} adds a T3 thread the user started (id or thread link) as a hands-off card,
as Import T3 Session does; it refuses master threads and threads already on a card. On a Linear board
`create_linear_issue` defaults to the board's remembered choice; false makes the card local-only. Card info
reports `local_only: true` for such cards.

It can also manage the agents working on cards: `clawban_read_agent` returns an agent's status, branch, PRs and
last messages (default 10, at most 50, each cut to about 2,000 characters), `clawban_send_to_agent` sends it a
message, `clawban_settle_thread` settles (or unsettles) its thread, and `clawban_detach_agent` stops tracking it
(the T3 CLI can't stop or interrupt a thread, so there is no stop tool).

Settling threads: a card's right-click menu, its panel and the PR panel have Settle / Unsettle, which marks the
thread done in T3 Code the same way T3's own Settle does. The CLI can't do this, so Clawban talks to the T3 server
on loopback over its WebSocket API, using a T3 session limited to reading and operating threads. Connect it in
Settings → T3 Code (Clawban runs `t3 auth session issue` and keeps the token in
`~/Library/Application Support/Clawban/t3-token`, mode 600). Disconnect forgets the token; revoke the session in
T3 or with `t3 auth session revoke`. Settled cards show a "settled" chip.
When a card lands in a Done column (auto-move, drag, MCP or a Linear pull), Clawban settles its thread once its
agent has stopped, including cards already in Done; never the board's master thread, and moving a card back out
doesn't unsettle it. Turn it off per board in Board Settings → Agents ("Settle T3 threads when cards move to Done").

Board icons: `clawban_set_board_icon` takes a board (`board` or `board_id`) and exactly one of `emoji`,
`image_url` (https), `image_path` (absolute local path) or `clear: true`. `clawban_create_board` also accepts
`icon_emoji` or `icon_image_url`. Images can be PNG, JPEG, GIF (animated in the sidebar) or WebP, up to 5 MB;
Slack emoji sites such as slackmojis.com give direct image URLs. Images are saved in an `icons` folder next to
`store.json` as `<board-id>-<random>.<ext>`, and the old file is deleted when the icon changes or the board is
deleted. In the app, Board Settings has the same choice: an SF Symbol, an emoji, or an image (a file or an
https URL), with a live preview.

Setup, either way:

- `./scripts/install.sh` registers the installed bridge with Claude Code, both for T3 Code's Claude config
  (the `homePath` of T3's `claudeAgent` provider, used as `CLAUDE_CONFIG_DIR`) and for your default Claude config.
- Or Settings (⌘,) → MCP → **Add to T3 Code / Claude Code**, which runs the same `claude mcp add --scope user
  clawban -- <bridge>` commands and shows their output. The section also has snippets for Codex
  (`~/.codex/config.toml`) and for any client that takes an `mcpServers` JSON entry.

Tool results include links that open the app:

- `clawban://board/<board-id>`: select a board
- `clawban://board/<board-id>/master`: select a board and open its master chat
- `clawban://card/<card-id>`: select a card and show its details

<p align="center">
  <img src="docs/master.png" alt="How the master works: you chat with the board's master T3 thread, which drives Clawban through MCP; Clawban starts a T3 thread per card, watches them, and reports back to the master" width="900">
</p>
<p align="center"><sub>Edit it: open <code>docs/master.excalidraw</code> on <a href="https://excalidraw.com">excalidraw.com</a>.</sub></p>

**Master session.** Each board can have one master T3 thread that coordinates it. When an agent creates a
board from a T3 thread, that thread becomes the master by default (the bridge passes `T3CODE_THREAD_ID`).
Open the master panel on a board to chat with that thread inside Clawban; it can call
`clawban_board_status` to report on cards, agents and PRs, and `clawban_read_agent`,
`clawban_send_to_agent` and `clawban_detach_agent` to manage the agents on its cards.

The master panel shows the thread live: assistant text, collapsed "Thinking…" sections, and a compact row for each
command, file edit and tool call that expands to show its output, plus the run state (working, waiting for your
input, failed). T3's CLI returns only message text and has no watch mode, so Clawban reads T3's turn items from
`~/.t3/userdata/statev2.sqlite` read-only: about every 0.4 s while a run is active and every 3 s when idle. If
that table can't be read, the panel falls back to `t3 thread show`.

Return sends, Shift+Return adds a line. Paste (⌘V), drag in or attach images: T3's CLI can't send images, so
Clawban saves them to `~/Library/Application Support/Clawban/attachments/` and puts their paths in the message
for the agent to open (marked "sent as file path"). T3 has no CLI command to stop a run, so there's no Stop button.

**Hands-off cards.** Turn on "Master hands-off" in a card's panel or right-click menu (a "You" chip shows on the
card) and the master stays out of it: `clawban_update_card`, `clawban_start_agent`, `clawban_send_to_agent`,
`clawban_detach_agent` and `clawban_read_agent` refuse on that card, `clawban_get_board` / `clawban_board_status`
mark it `hands_off` without agent details, and the master gets no `[Clawban]` messages about it. Instead you get a
macOS notification (needs input, PR opened or merged, finished, failed); clicking it opens the card. Only the
app can set or clear the flag, never MCP.

Clawban also tells the master when a card's agent needs input, opens a PR, has a PR merged, finishes, or
fails or is interrupted, by sending a short message to the master thread, for example:

```
[Clawban] PLA-1548 "Explore incorporating Mythos…": agent needs your input — "<start of its last message>". Card: clawban://card/<id>. Reply with clawban_send_to_agent, read more with clawban_read_agent.
```

Changes within about 5 seconds are batched into one message, and each change is sent once. The first poll
after launch only records where agents are, so nothing that happened while Clawban was closed is reported.
Agents whose thread is the master itself are skipped. Turn it off per board in Board Settings → Master thread.

**Approval and merge queue.** Open PRs on a card show compact chips next to "PR #N open": Approved, Changes requested, In merge queue (with position, e.g. #2) and Auto-merge. The PR rows show them too. They come from the PR poll: one read-only `gh api graphql` query fetches up to 20 PRs at once (state, title, review decision, check rollup, diff size, merge queue, auto-merge). Each PR is refetched every 60 s while something is moving (merge queue, checks running, a recent change, or the card's agent working), every 3 min otherwise, 5 min for drafts and 30 min once closed; merged PRs stop once their agent is done. Opening a PR list or bringing the app to the front refreshes at once. If fewer than 200 GitHub API points are left in the hour (or GitHub reports a rate limit), PR updates pause until the limit resets, with a note in the PR panel.

**Opening PRs.** Settings → Pull requests → "Open pull requests in" sends Review/Open to the browser (default), Donzo Code (`donzo-code://pr/<owner>/<repo>/<n>`), or a custom URL template; right-click a PR for "Open on GitHub".

**PR labels.** Set "Labels for agent PRs" in Board Settings (or `clawban_set_pr_labels` / `pr_labels` on
`clawban_create_board`) and Clawban adds those GitHub labels, e.g. `security-audit, ai-generated`, to each open or
draft PR an agent opens for the board's cards, with `gh pr edit --add-label`. Each PR is labelled once (so a label
you remove by hand stays removed). Labels must already exist in the repo: a missing one is shown in Board Settings
and not retried, while other failures are retried every 10 minutes. Nothing happens without a signed-in `gh`, in
demo mode or in tests. "Label existing PRs" labels every PR already open on the board. A New T3 Session (and any card, in its panel) can add its own PR labels on top of the board's; its PRs get both. Board Settings lists the
repo's labels (`gh label list`, run in the board's T3 project folder with your local `gh` sign-in) so you pick them
from a searchable list; without `gh` or a repo, or if listing fails, you type them comma-separated instead.

## How sync works

- A full pass runs every 60 s, and 1.5 s after any local edit to a Linear card.
- Each pass mirrors the workflow states as columns (names, colors, roles), then pushes local changes, then pulls issues.
- A card with unpushed edits is never overwritten by a pull. Otherwise the newer Linear `updatedAt` wins.
- An issue that leaves the board's scope in Linear (archived, deleted, or moved to another project) is
  removed from the board, unless an agent is still running on it.
- Local-only cards are skipped entirely: never created, updated or archived in Linear, never removed by a pull.
- Card order within a column is local. Linear's own ordering is used only when a card first arrives.
- Column order is local too: reorder columns from a column header's context menu (Move Left / Move Right) or
  by dragging them in Board Settings. Sync keeps your order and never pushes it to Linear. A workflow state
  that is new to the board goes right after the column of the state before it in Linear's order.

Data is stored in `~/Library/Application Support/Clawban/store.json` (copied from the old `Clawverview` folder on first launch, if there is one).

## Development

```sh
xcodegen generate
xcodebuild -project Clawban.xcodeproj -scheme Clawban test
```

For UI work, demo mode opens a staged board that shows every card state: running, waiting for you, PR open,
merged and failed. It uses a throwaway store and doesn't contact Linear or T3:

```sh
open -n build/DerivedData/Build/Products/Debug/Clawban.app --args -demo
```

## Code layout

- `Models/`: the data model and `AppStore`, which saves every change and marks Linear cards dirty.
- `Services/LinearClient.swift`: the GraphQL client. `LinearSync.swift`: the two-way sync engine.
- `Services/MCPTools.swift`: the MCP tools (`ToolRouter`). `LocalAPIServer.swift`: the local API the bridge
  calls. `DeepLinks.swift`: `clawban://` links. `MCPSetup.swift`: registers the bridge with Claude Code.
- `Sources/ClawbanMCP/main.swift`: the `clawban-mcp` stdio bridge.
- `Services/T3Client.swift`: the `t3` CLI wrapper. `AgentMonitor.swift`: starts threads, polls their
  status, sends notifications (to macOS and to the board's master thread), and moves cards.
  `MasterNotifications.swift`: decides which agent changes the master hears about.
- `Services/MasterTranscript.swift`: parses T3 turn items into the master chat transcript and reads them
  incrementally. `MasterAttachments.swift`: composer images. `Views/MasterPanel.swift`, `MasterComposer.swift`,
  `MasterTranscriptViews.swift`: the master chat.
- `Services/PullRequests.swift`: batched `gh api graphql` details for agent PRs, their poll schedule and rate-limit pause. `PRLabels.swift`: adds the board's GitHub
  labels to new agent PRs. `GitHubLabels.swift`: lists a repo's labels for the Board Settings picker
  (`Views/PRLabelPicker.swift`).
- `Services/BoardIcons.swift`: board icon images (validation, https downloads, files in `icons/`).
- `Views/`: the SwiftUI views.
