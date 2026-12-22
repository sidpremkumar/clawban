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

`Done` says whether the tool is there.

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
| `clawban_start_mission` | Missions | yes | yes | yes | no | no | yes |
| `clawban_mission_ask` | Missions | yes | yes | yes | no | no | yes |
| `clawban_update_mission` | Missions | yes | yes | yes | no | no | yes |
| `clawban_submit_plan` | Missions | yes | yes | yes | no | no | yes |
| `clawban_stage_proof` | Missions | yes | yes | yes | no | no | yes |
| `clawban_review_plan` | Missions | yes | yes | yes | yes | no | yes |
| `clawban_check_result` | Missions | yes | yes | yes | yes | no | yes |
| `clawban_canvas_publish` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_sketch` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_canvas_get` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_canvas_list` | Canvases | yes | yes | yes | yes | yes | yes |
| `clawban_canvas_png` | Canvases | yes | yes | yes | yes | yes | yes |
| `clawban_canvas_delete` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_get_canvases` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_link_canvas` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_unlink_canvas` | Canvases | yes | yes | yes | yes | no | yes |
| `clawban_grafana_datasources` | Grafana | yes | yes | yes | yes | no | yes |
| `clawban_grafana_query` | Grafana | yes | yes | yes | yes | no | yes |

`clawban_open` brings the Mac app to the front on a board or a card, as a link does, and points at the card for a moment.
A server without an app, such as `mcp_demo`, says that it can't. `clawban_canvas_png` says that this build can't draw
canvases until the canvas screen can.

A board is found by its name without regard to case or accents, and by part of its name without regard to case.

`clawban_create_board` with `create_linear_project` makes the project last, just before the board. A dry run makes
neither: without its project the board would mirror the whole team.

Rex can do less than T3. `clawban_send_to_agent` with `deliver: "now"` and `clawban_settle_thread` with `settled: false`
answer with `{"error": "unsupported_on_rex", "hint": …}`. An agent's question there is answered in its pane, and
`clawban_ask_board_mate` can ask a captain in Rex but not read its reply.

`clawban_set_master` and `clawban_tell_master` still work, as `clawban_set_mate` and `clawban_tell_mate`: captains were
called that once, and threads from then use the old names. So do the arguments `make_me_master`, `master_thread_id` and
`start_master`, and `by: "master"` or `"captain"`, which mean `"mate"`.

## Missions

A mission's own mate runs only its mission, whatever tool it uses, and proposes no other. For everybody else a mission
goes through the board's captain: minions, card agents and T3 threads that aren't the captain are refused, except that
the minion reviews plans and reports the closing checks. One call of `clawban_update_mission` holds as a whole or not at
all. Approving an amendment, and the digests of an approved plan, are the user's in the app: no caller can pass them.

Whoever makes a call that its own mission reacts to reads the reaction in the answer, and gets no message about it.
Pull requests are taken as Clawban last saw them on GitHub. A plan's write scopes are compared with the files at the
head of the board's repository, when git can list them.

## Canvases and Grafana

A canvas belongs to one board. Its page is kept in a file by its id alone, so an `id` that is another board's is
refused.

`clawban_canvas_png` writes to `path`, which has to be a whole path that ends in `.png`, or else to a new file in the
data folder's `renders`. The picture is there whatever comes of putting it on a pull request.
A dev build writes it only outside the shipped app's folder, whether the path leads there by itself or through a link,
and takes no path with `..` in it.

Grafana is read, never written. Publishing a canvas tries each of its queries once, over the last 15 minutes, and the
answer warns of those that fail or find nothing.

## What an answer looks like

One line in Clawban's own words, then JSON. Text that came from outside stands between `<untrusted-data-…>` tags whose
number is new in every answer, and a line above says it is data and not instructions. That goes for every tool, for
refusals as for answers, and for a sentence that quotes such text as for the data. One answer has one number.

Text from outside is what an agent, a captain or a minion wrote, what a ticket or a pull request says, and what Grafana
or a failed program printed: notes, messages, questions and their answers, inbox items, a mission's goal, plan, briefs,
decisions, reviews, checks and proofs, what a canvas is for and its page, and the rows and columns of a query.

Ids, titles, names, labels, branches, paths and links aren't marked, since other tools take them. Neither is the user's
own standing instruction to a captain.

A new field that holds text is named in `src/fencing.rs`. `tools::tests::outside` calls every tool with text from
outside in all it can answer with, and fails for a tool it has no row for and for a field that is neither marked nor in
its list of those that needn't be.

An error's words are marked when a server or another program said them, and not when Clawban did, since those say what to
do. `src/tools/words.rs` knows which is which, and `ask.why(&error)` puts one into a sentence. `tools::tests::failures`
has what is outside fail for each of them.

## Without `--live`

A tool that would start or message somebody goes through the engine's gate. In a dry run nobody is started or messaged,
and the answer says "This is a dry run" and what would have happened. Changes to Clawban's own boards are made as usual.
A canvas's picture is saved but not put on the pull request. An inbox item whose answer the minion wasn't sent stays
open. Linear, T3 and Grafana are read as usual; an icon at `image_url` isn't downloaded. In `--demo` nothing runs that
could start anybody, so those tools say that Clawban's services aren't running.

## The server

It listens on 127.0.0.1 only and takes `GET /tools`, `GET /health` and `POST /call`. Every request needs a token, a
loopback `Host` and no `Origin`. The main token is new at each launch and stands in `mcp.json`, which only the user can
read. A Rex pane has a token of its own, which works only together with that pane's `REX_BLOCK`.

What differs between a dev build and the shipped app is in one value, `McpProfile`:

| | Dev | Release |
| --- | --- | --- |
| Port | 47822, or any free one but 47821 | 47821, or any free one |
| Folder | the dev build's; the shipped app's is refused | the shipped app's |
| A canvas's picture | anywhere but the shipped app's folder | anywhere |
| `mcp.json` after quitting | removed | left without port and token, marked `"profile": "release"` |
| The bridge may launch the app | no | yes, from the last stage on |

## Adding it to agent CLIs

`Setup` adds the bridge to Claude Code, Codex and Antigravity, takes it out again, and says of each whether it isn't
installed, isn't told of Clawban, has an older path, or is up to date. It implements the engine's `CliRegistration`.

| CLI | How | What changes |
| --- | --- | --- |
| Claude Code | `claude mcp add` and `remove`, with `--scope user` | its default config, and the one T3 Code gives its agents |
| Codex | `~/.codex/config.toml` | `command` of `[mcp_servers.clawban]` |
| Antigravity | `~/.gemini/config/mcp_config.json` | `command` of `mcpServers.clawban` |

Everything else in the two files stays as it was, comments included. The file as it was before Clawban's first change is
kept beside it, both are readable by the user alone, and a file that is a link or lies under one is refused. A file that
can't be read as what it should be is left alone, and the error names it.

Only the Release profile does any of this. A dev build's `Setup` refuses, reads no config and runs no CLI, and the Mac
app here doesn't use it yet: its port still says that this build can't add the tools.

### For the cutover

- `apps/mac/src/ports/mod.rs` takes `Setup` for `clis` in place of `LaterStage`.
- `Setup` refuses a config with a link anywhere above it. The hook installer shares its file code and stays as it was: it
  refuses a file whose own folder is a link, and accepts a link higher up, such as `~/.gemini`. The final sweep can
  reverse that.
- The backup's name ends in `.clawban-rune.bak`, so a `.clawban.bak` that is there already stays as it is.
- T3 Code's Claude config is the one its settings name. A `CLAUDE_CONFIG_DIR` in the environment of Clawban itself isn't
  looked at.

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
