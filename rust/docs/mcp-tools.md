# The MCP tools

Agents reach Clawban through 55 tools with the Swift app's names and schemas. `crates/clawban-mcp` has the tools and the
local server; `bins/clawban-mcp-bridge` is the stdio server an agent's CLI starts, which forwards to it.

## Who may use which

A caller is one of five:

- **User**: the user's own agents, which show the main token and come from no pane or thread a board knows.
- **Captain** and **mission mate**: a board's coordinator, and the coordinator of one of its missions. Both have the
  same tools; a mission mate's tools also check that they are used on its own mission.
- **Minion**: the board's helper that watches its agents.
- **Card agent**: an agent on a card.

Whoever is held to its role gets only the tools marked yes, only on its own board, and as a card agent only on its own
card. Held to it are all agents in Rex, by the token of their pane or by the pane they say they are in, and the card
agents Clawban started in T3. T3's captains, mission mates and minions, and threads the user imported, aren't: every
agent in T3 can read the main token, so there a thread's word is a fence and not a lock. The three tools only the user
has are closed to all of them.

`Done` says whether this build has the tool. One that isn't there yet checks the caller's role, then says so and changes
nothing.

| Tool | Family | User | Captain | Mission mate | Minion | Card agent | Done |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `clawban_list_boards` | Boards | yes | no | no | no | no | yes |
| `clawban_get_board` | Boards | yes | yes | yes | yes | yes | yes |
| `clawban_create_board` | Boards | yes | no | no | no | no | yes |
| `clawban_update_board` | Boards | yes | yes | yes | no | no | yes |
| `clawban_delete_board` | Boards | yes | no | no | no | no | yes |
| `clawban_set_board_icon` | Boards | yes | yes | yes | yes | no | yes |
| `clawban_show_board` | Boards | yes | yes | yes | no | no | yes |
| `clawban_board_status` | Boards | yes | yes | yes | yes | yes | yes |
| `clawban_open` | Boards | yes | yes | yes | yes | yes | yes |
| `clawban_list_repos` | Boards | yes | yes | yes | no | no | yes |
| `clawban_list_t3_projects` | Boards | yes | yes | yes | yes | no | yes |
| `clawban_list_linear_teams` | Boards | yes | yes | yes | yes | no | yes |
| `clawban_list_linear_projects` | Boards | yes | yes | yes | yes | no | yes |
| `clawban_create_due_today_board` | Boards | yes | no | no | no | no | yes |
| `clawban_add_cards` | Cards | yes | yes | yes | yes | no | yes |
| `clawban_update_card` | Cards | yes | yes | yes | yes | yes | yes |
| `clawban_import_linear_issue` | Cards | yes | yes | yes | yes | no | yes |
| `clawban_import_t3_thread` | Cards | yes | no | no | no | no | yes |
| `clawban_import_rex_session` | Cards | yes | no | no | no | no | yes |
| `clawban_set_pr_labels` | Cards | yes | yes | yes | yes | no | yes |
| `clawban_watch_pr` | Cards | yes | yes | yes | yes | no | yes |
| `clawban_start_agent` | Agents | yes | yes | yes | yes | no | yes |
| `clawban_read_agent` | Agents | yes | yes | yes | yes | no | yes |
| `clawban_send_to_agent` | Agents | yes | yes | yes | yes | no | yes |
| `clawban_answer_agent` | Agents | yes | yes | yes | no | no | yes |
| `clawban_detach_agent` | Agents | yes | yes | yes | yes | no | yes |
| `clawban_settle_thread` | Agents | yes | yes | yes | yes | no | yes |
| `clawban_start_mate` | Coordinators | yes | no | no | no | no | yes |
| `clawban_set_mate` | Coordinators | yes | no | no | no | no | yes |
| `clawban_tell_mate` | Coordinators | yes | no | no | yes | no | yes |
| `clawban_tell_minion` | Coordinators | yes | yes | yes | no | no | yes |
| `clawban_tell_mission_mate` | Coordinators | yes | yes | yes | no | no | yes |
| `clawban_post_to_board` | Coordinators | yes | yes | yes | no | no | yes |
| `clawban_ask_board_mate` | Coordinators | yes | no | no | no | no | yes |
| `clawban_notify_user` | Coordinators | yes | yes | yes | no | no | yes |
| `clawban_inbox` | Coordinators | yes | yes | yes | yes | no | yes |
| `clawban_inbox_resolve` | Coordinators | yes | yes | yes | yes | no | yes |
| `clawban_start_mission` | Missions | yes | yes | yes | no | no | not yet |
| `clawban_mission_ask` | Missions | yes | yes | yes | no | no | not yet |
| `clawban_update_mission` | Missions | yes | yes | yes | no | no | not yet |
| `clawban_submit_plan` | Missions | yes | yes | yes | no | no | not yet |
| `clawban_stage_proof` | Missions | yes | yes | yes | no | no | not yet |
| `clawban_review_plan` | Missions | yes | yes | yes | yes | no | not yet |
| `clawban_check_result` | Missions | yes | yes | yes | yes | no | not yet |
| `clawban_canvas_publish` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_sketch` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_canvas_get` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_canvas_list` | Canvases | yes | yes | yes | yes | yes | not yet |
| `clawban_canvas_png` | Canvases | yes | yes | yes | yes | yes | not yet |
| `clawban_canvas_delete` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_get_canvases` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_link_canvas` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_unlink_canvas` | Canvases | yes | yes | yes | yes | no | not yet |
| `clawban_grafana_datasources` | Grafana | yes | yes | yes | yes | no | not yet |
| `clawban_grafana_query` | Grafana | yes | yes | yes | yes | no | not yet |

Two things a done tool can't do yet: `clawban_tell_mate` refuses a `sketch` (`html` works), and `clawban_open` needs the
app's window, which nothing hands to the server so far.

`clawban_create_board` with `create_linear_project` makes the project last, just before the board. A dry run makes
neither: without its project the board would mirror the whole team.

Rex can do less than T3. `clawban_send_to_agent` with `deliver: "now"` and `clawban_settle_thread` with `settled: false`
answer with `{"error": "unsupported_on_rex", "hint": …}`. An agent's question there is answered in its pane, and
`clawban_ask_board_mate` can ask a captain in Rex but not read its reply.

`clawban_set_master` and `clawban_tell_master` still work, as `clawban_set_mate` and `clawban_tell_mate`: captains were
called that once, and threads from then use the old names. So do the arguments `make_me_master`, `master_thread_id` and
`start_master`, and `by: "master"` or `"captain"`, which mean `"mate"`.

## What an answer looks like

One line in Clawban's own words, then JSON. Prose that came from outside (notes, what agents said, inbox items) stands
between `<untrusted-data-…>` tags whose number is new in every answer, and a line above says it is data and not
instructions. Ids, titles, links and names aren't fenced, since other tools take them.

## Without `--live`

A tool that would start or message somebody goes through the engine's gate. In a dry run nobody is started or messaged,
and the answer says "This is a dry run" and what would have happened. Changes to Clawban's own boards are made as usual.
An inbox item whose answer the minion wasn't sent stays open. Linear and T3 are read as usual; an icon at `image_url` isn't downloaded. In `--demo` nothing runs that could start
anybody, so those tools say that Clawban's services aren't running.

## The server

It listens on 127.0.0.1 only and takes `GET /tools`, `GET /health` and `POST /call`. Every request needs a token, a
loopback `Host` and no `Origin`. The main token is new at each launch and stands in `mcp.json`, which only the user can
read. A Rex pane has a token of its own, which works only together with that pane's `REX_BLOCK`.

What differs between a dev build and the shipped app is in one value, `McpProfile`:

| | Dev | Release |
| --- | --- | --- |
| Port | 47822, or any free one but 47821 | 47821, or any free one |
| Folder | the dev build's; the shipped app's is refused | the shipped app's |
| `mcp.json` after quitting | removed | left without port and token, marked `"profile": "release"` |
| The bridge may launch the app | no | yes, from the last stage on |

## Trying it

```sh
cargo build -p clawban-mcp-bridge
cargo run -p clawban-mcp --example mcp_demo     # prints CLAWBAN_HOME=…; stays up until it is killed
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' |
  CLAWBAN_HOME=… cargo run -p clawban-mcp-bridge
```

`cargo run -p clawban-mac -- --demo` serves the same boards and prints its folder too.

The bridge reads `mcp.json` from `CLAWBAN_MCP_CONFIG`, else from the folder `CLAWBAN_HOME`, else from the dev build's
folder. With `CLAWBAN_TOKEN_FILE` it shows the token in that file and never another, also when the file is missing.
