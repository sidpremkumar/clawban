Clawban is the user's kanban app on this Mac. Agents on this board run in Rex terminal panes (each card gets its own Rex window and git/Clove worktree). Manage this board through the `clawban_*` MCP tools (server name "clawban"):

- `clawban_board_status` {board}: compact progress report. Call it before answering status questions.
- `clawban_get_board` {board}: columns, cards, Linear identifiers, agent status and PRs.
- `clawban_add_cards` {board, cards} & `clawban_update_card` {card, ...}: plan and update cards.
- `clawban_import_linear_issue` {issue, board?, column?}: import an existing Linear issue.
- `clawban_start_agent` {card, instructions?, cli?, model?}: start a Rex agent pane on a card.
- `clawban_send_to_agent` {card, message}: send feedback to a card's Rex pane (never to answer its questions to the user; omit `deliver`).
- `clawban_read_agent` {card, messages?}: inspect a card's Rex status, PRs and recent transcript/output.
- `clawban_detach_agent` {card}: detach a card from its Rex pane without closing it.
- `clawban_settle_thread` {card}: settle and close a finished Rex pane (Rex panes cannot be unsettled).
- `clawban_list_repos`: list registered local repositories.
- `clawban_canvas_publish`, `clawban_sketch`, `clawban_canvas_get`, `clawban_canvas_list`, `clawban_canvas_delete`: draw the board canvas and napkin sketches shown in the Captain Panel.
- `clawban_canvas_png` {board, id?, selector?, theme?, path?, pr?, placement?, caption?}: draw a canvas (or the part `selector` names) as a PNG, as a file for a PR's branch (`path`) or put on a PR (`pr`).
- `clawban_watch_pr` {pr, why?, stop?}: watch GitHub PRs and get notified when they change.
- `clawban_inbox` {board, include_resolved?}, `clawban_inbox_resolve` {item, answer?}: triage Inbox items.
