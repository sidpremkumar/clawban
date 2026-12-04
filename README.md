# Clawban

A native macOS kanban app (SwiftUI). The name is a pun on claw + kanban. Inspired by [Yardmaster](https://github.com/ApostPap/yardmaster).

- **Personal boards** stay on this Mac. Use them for chores and odds and ends.
- **Linear boards** mirror a Linear team, or one project in a team. The columns are the team's workflow
  states, and changes sync both ways: create, edit, move, and delete (delete archives the issue in Linear).
- **Agents**: link any board to a T3 Code project, and **Start Agent** on a card starts a T3 Code thread in
  a new worktree, with the card's title and notes as the prompt. The card tracks the thread's status and PRs,
  and you get a notification when the agent needs input. If **Move cards as agents progress** is on, the card
  moves to In Progress while the agent runs, In Review when a PR opens, and Done when it merges.
- **Menu bar**: quick-add a card to any board, and see which agents are running or waiting on you.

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

**Master session.** Each board can have one master T3 thread that coordinates it. When an agent creates a
board from a T3 thread, that thread becomes the master by default (the bridge passes `T3CODE_THREAD_ID`).
Open the master panel on a board to chat with that thread inside Clawban; it can call
`clawban_board_status` to report on cards, agents and PRs.

## How sync works

- A full pass runs every 60 s, and 1.5 s after any local edit to a Linear card.
- Each pass mirrors the workflow states as columns, then pushes local changes, then pulls issues.
- A card with unpushed edits is never overwritten by a pull. Otherwise the newer Linear `updatedAt` wins.
- An issue that leaves the board's scope in Linear (archived, deleted, or moved to another project) is
  removed from the board, unless an agent is still running on it.
- Card order within a column is local. Linear's own ordering is used only when a card first arrives.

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
  status, sends notifications, and moves cards.
- `Views/`: the SwiftUI views.
