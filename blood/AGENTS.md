# Clawban in Blood: notes for agents

The Mac app, in Blood, with small Apple-native code beside it. It was written anew from an older app, for lower memory and CPU.
That one is in git's history, and so are the trials that answered "can Blood do X". Read what they found in [docs/go-no-go.md](docs/go-no-go.md) before you solve something again.

## Commands

```sh
blood/scripts/check.sh                                       # what every change has to pass, as far as it needs it; names what it left out
blood/scripts/check.sh --all                                 # with all of them
blood/scripts/check.sh --release                             # what the release job runs: check, lint, the build, publishing, pack and recover
blood/scripts/check.sh --slow                                # what slow.yml runs after a release: the other slow steps alone, two at a time
blood/scripts/store/check.sh                                 # after a change to store, files, json or data's records: boards as the older app left them, and 40 kills
blood/scripts/engine/check.sh                                # check.sh runs it after a change to what the engine is built from: kills the engine 100 times while it saves, and all of the next line, a minute
blood/scripts/engine/trial/check.py                          # after a change to how the engine's program begins or ends: the same order with nothing outside, and a first start on an older folder killed before each change. A minute
blood/scripts/mcp/check.sh                                   # check.sh runs it after a change to that or to mcp: engine, server and bridge as programs, 10 seconds
blood/link/check.sh                                          # after a change to link, or to how the engine keeps clawban-gate: engine, gate, relay and a phone's stand-in as programs, a minute
blood/scripts/pack/check.sh                                  # after a change to pack: apps that are wrong in one way each, 20 seconds
blood/scripts/drive/voice.sh                                 # after a change to shell/native/voice.m: how fast it answers, and a hold of each key with a made-up microphone, 25 seconds
blood/scripts/recover/check.sh                               # after a change to recover: its guard beside an app that has a bug, crashes or is ended by force
blood/pack/pack.sh build/pack/Clawban.app                    # packs the last commit as an app of its own id, without a certificate, and looks it over
blood/scripts/drive/play.sh PACKAGE CASE OUT                 # plays scripts/drive/cases/PACKAGE/CASE.txt into the app
blood/scripts/drive/play.sh mac window /tmp/blood-window     # the app's window without an engine
blood/scripts/drive/play.sh probe events /tmp/blood-probe    # the harness itself: after a change to it
```

Blood is exactly 0.0.30, unpatched. `blood guide list` has its manual, `blood show SYM` any symbol's source.

**At every Blood update**, also play `drive/play.sh windows dialog`, `windows boxes`, `mac menus`, `mac write` and `mac recover`.
Run `scripts/store/check.sh` too: it opens `samples/blood-0.0.20.bdb`, a file that an older Blood wrote.
`shell/native/` knows three things about Blood's views that Blood doesn't promise: it hands clicks, the wheel and keys to any view
beside its own, and keeps them only where a dialog covers all of that view (`slots.m`, for native views in dialogs); the one that takes keys is of
the class `UiMetalView` (`composer.m`, for a box to write in that gives up the keyboard); and all their classes start with `Ui`
(`app.m`, for right clicks, and `slots.m`, for what a theme has under everything: the view under them is transparent where nothing is painted). These cases fail when that changes; `check.sh` can't tell. `kit/scroll/view.blood` knows a fourth: what a row
answered to the wheel stands in the `ui.View` after it is drawn, so the list can take what its rows let by. The tests of `kit` tell.

**GitHub's CI runs this check on every pull request that changes `blood/` or what its tests read, but don't leave it to CI: one Mac takes
all of them, a few at a time.** Before you hand a PR over, merge the current `main` into your branch, run `blood/scripts/check.sh` on the result, and say in
the PR text that you did.

**A PR that changes product code builds the programs that use it, once on its head**, and names them in its text. A build refuses some
things that `blood check` and the tests let through, such as two forks in one loop. In `blood/`, always with a store in the checkout, since Blood's own place for one is in `~/.cache`, where nothing clears it away:

```sh
blood --db build/db/build build mac.main -o build/app                 # the app
blood --db build/db/build build engine.main.main -o build/engine      # the engine
blood --db build/db/build build mcp.server.main -o build/server       # also mcp.bridge.main and rex.hook.main, each when what it uses changed
blood --db build/db/build build ios.host --emit staticlib --target ios-sim-arm64 -o build/libphone.a    # the iPhone app, after a change to ios, kit or its screens
```

## Packages

`scripts/check.sh` reads this table. A package that isn't in it, or a dependency that isn't, fails.

| Package | May depend on | Native code | What it is |
| --- | --- | --- | --- |
| `base` | nothing | no | Dates, ids, the marks round text from outside, and what `rex` and its hook both have to say of a pane. Plain values |
| `build_id` | nothing | no | The name of this build (`build_id.BUILD`), stamped by `pack/pack.sh` so only entrypoints rebuild |
| `files` | nothing | no | Small private files, each replaced whole or not at all: `files.Folder` |
| `kit` | `base`, `diff`, `hands`, `motion`, `syntax`, `ui`, `ui.doc`, `ui.tokens` | no | The parts screens are made of, and `kit/theme`. `hands` only for its tests |
| `shell` | `base`, `files`, `kit`, `ui`, `ui.app`, `ui.authority`, `ui.doc`, `ui.tokens` | yes | The main loop and all Objective-C (card 2b makes it). `voice.blood` and `native/voice.m`: hold a key and speak, only ever on this Mac. `VoiceAsk.Rules` says which key. Tests play `Voice`; `scripts/drive/voice.sh` runs the native part |
| `mac` | `base`, `board`, `build_id`, `capsules`, `chat`, `data`, `engine`, `files`, `hands`, `json`, `keys`, `kit`, `outside`, `recover`, `redact`, `samples`, `screens.board_settings`, `screens.board`, `screens.bridge`, `screens.canvases`, `screens.captain`, `screens.card`, `screens.command`, `screens.graph`, `screens.home`, `screens.imports`, `screens.inbox`, `screens.linear`, `screens.memory`, `screens.missions`, `screens.page`, `screens.papercuts`, `screens.pick`, `screens.pulls`, `screens.review`, `screens.search`, `screens.sent`, `screens.session`, `screens.settings`, `screens.talk`, `screens.theme`, `screens.tour`, `screens.work`, `screens.workshop`, `screens.yard`, `shell`, `sidebar`, `store`, `tables`, `ui.app`, `ui.doc`, `ui.tokens`, `ui`, `update`, `workshop` | no | The Mac app's entry. `hands`, `samples` and `ui.doc` only for its tests |
| `recover` | `base`, `files`, `store` | yes | The Mac app after a fault: the guard, the report, what was typed |
| `recover.beside` | `files`, `recover` | yes | `clawban-guard`, a program of its own in `recover/beside`: the app starts it beside itself, and it opens the app again after a fault |
| `board` | `color`, `hands`, `kit`, `motion`, `shell`, `ui` | no | The board screen: plain values in, plain messages out. `color` and `hands` only for its tests |
| `chat` | `base`, `hands`, `kit`, `ui`, `ui.doc` | no | The chat screen: a conversation as plain values, its rows, selecting over messages, and the box. `take_skills` gives the open one what a `/` lists. `hands` and `ui.doc` only for its tests |
| `screens.canvases` | `base`, `data`, `hands`, `json`, `kit`, `screens.page`, `shell`, `ui` | no | A board's canvases, in `screens/canvases`: tabs, menus and sheets. `Screen.show`, `draw`, `draw_over`, `menu`; it only asks, in `outs`. `hands` only for its tests |
| `screens.imports` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `ui` | no | The sheet that brings an issue, a thread, a pane or a day's tickets onto a board, in `screens/imports`. What it reads and sends waits in `outs`; `take`, `went`, `draw`, `on`, `measured`. `hands` only for its tests |
| `screens.inbox` | `base`, `data`, `hands`, `json`, `kit`, `screens.page`, `screens.sent`, `ui`, `ui.doc` | no | A board's inbox from the pages `Inbox`, `Board`, `Card` and `Missions`: the tab with the agents that wait, the minion's items and the settled ones, or with the message board to read and write to, and the tray over the captain's chat. `Inbox.show`, `reads`, `take`, `take_missions`, `went`, `draw`, `draw_tray`, `draw_over`, `leave`, `unsent`, `bring_back`. `hands` and `ui.doc` only for its tests |
| `screens.linear` | `base`, `data`, `hands`, `json`, `kit`, `screens.sent`, `ui`, `ui.doc` | no | My Linear (Assigned) sidebar view, in `screens/linear`: open Linear issues assigned to the user outside synced boards, grouped by state or priority with search, recent comments, inline comment reply, and 1-click Dive in. `Screen.take`, `look`, `land`, `on`, `went`, `measured`, `draw`. `hands` and `ui.doc` only for its tests |
| `screens.session` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.sent`, `ui` | no | New Session, in `screens/session`: what an agent is to do, where and with what, and one `QuickTask` that makes its card and starts it. `Session.new` with a new card's id, `show`, `knows`, `looks_for`, `others`, `heard`, `picked`, `went`, `in_rex`, `leave`, `unsent`, `bring_back`, `draw`, `draw_over`; it only asks, in `outs`. `hands` only for its tests |
| `screens.missions` | `base`, `data`, `hands`, `json`, `kit`, `samples`, `ui` | no | The missions over a board's chat, in `screens/missions`: tabs, proposal, the plan to approve, the build with its Continue and amendments, the closing checks. What can be pressed is `MissionRow.next`. `Screen.show`, `answered`, `draw`, `draw_over`; what only the window can do is a `Wish`. `hands` and `samples` only for its tests |
| `screens.search` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.pulls`, `screens.sent`, `ui` | no | Find an agent, a card, a board or a thread by its words, in `screens/search`, from the pages `Search` and `SearchThreads`. `Search.reads` says which pages it needs, `take`, `take_threads`, `draw`, `on`, `measured`; where the user goes waits in `outs`. `hands` only for its tests |
| `screens.settings` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.theme`, `tables`, `ui`, `ui.doc` | no | Settings, in `screens/settings`: its rows come from `tables`. `Screen.show`, `answered`, `told`, `themes`, `reads`, `show_models`, `draw`, `draw_over`; what only the app can do is a `Wish`. `hands` and `ui.doc` only for its tests |
| `screens.board_settings` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.theme`, `ui`, `ui.doc` | no | A board's settings, from the page `Board`, in `screens/board_settings`: one `Together` at Save, with only what the user changed. `Screen.show`, `answered`, `chose`, `heard`, `know`, `chose_folder`, `added`, `crew`, `leave`, `unsent`, `bring_back`, `draw`, `draw_over`, `foot`, and `colour_choice` for a column's color. Labels for agents' pull requests: `Out.Label` answers to `labelling`, and `Event.PullsLabelled` to `labelled`. Its worktrees are a sheet of their own, from `Source.Worktrees`: `Sweep.new`, `heard`, `answered`, `on`, `measured`, `set_bars` and `draw_sweep`; only what the user ticked goes into `BoardCommand.Sweep`. `hands` and `ui.doc` only for its tests |
| `sidebar` | `base`, `data`, `hands`, `json`, `kit`, `shell`, `ui` | no | The sidebar, from the page `Boards`: messages in, commands and wishes out. `Sidebar.show`, `draw`, `draw_over`, `menu`. `hands` only for its tests |
| `json` | `base` | no | Records that keep the keys they don't know. Start at `docs/interfaces.md` for this and the next three |
| `data` | `base`, `json` | no | The files' records, commands, events, pages and the engine's interface |
| `outside` | `base`, `data`, `json` | no | What the engine needs from the system and the services, as interfaces with fakes. Apple's SHA-256 is here for real. `voice.blood` has the closed list of the user's own voice programs |
| `monitor` | `base`, `data`, `json`, `missions`, `outside`, `rules` | no | Looks at agents and pull requests when their time has come, and tells the engine. One wait, no timers. `monitor.Passes` says when a board is synced with Linear, `monitor.sync_missions` brings its missions and their milestones together, and `monitor.read_linear` reads the rest. `missions` and `rules` only for its tests |
| `crew` | `base`, `data`, `json`, `outside`, `prompts` | no | Starts, replaces and restarts captains, minions and mission mates, and says how an agent on a card starts |
| `prompts` | `tables` | no | The sections that the captain's and a mission mate's prompts share, and the tools a prompt may name |
| `mcp.tools` | `base`, `data`, `json`, `tables` | no | What each of the MCP tools does with its arguments, in `mcp/tools`: it asks the engine and says what came of it |
| `missions` | `base`, `data`, `github`, `json`, `outside`, `prompts` | no | The rules for missions, from the proposal to the closing checks: `data.MissionRules`. `github` only for its tests |
| `rules` | `base`, `data`, `json`, `prompts` | no | What a command does to boards, cards, the inbox and canvases, what their pages say, and what a captain and a minion are told when they start: `rules.Rules` |
| `mcp` | `base`, `data`, `engine`, `files`, `json`, `outside`, `skills`, `tables` | yes | The MCP server: who calls, which tools they may use, and what in an answer is marked as somebody else's words |
| `mcp.bridge` | `build_id`, `data`, `files`, `json`, `outside`, `store` | yes | `clawban-mcp`, a program of its own in `mcp/bridge`: agents' command lines start it, and it passes their calls on to the MCP server |
| `mcp.server` | `base`, `build_id`, `data`, `engine`, `files`, `http`, `log`, `mcp`, `mcp.tools`, `otel`, `otel.http`, `outside`, `store`, `tls` | yes | `clawban-mcp-server`, `mcp` as a program of its own in `mcp/server`: the engine starts it beside itself and keeps it running |
| `engine` | `base`, `blood_cluster_core`, `crew`, `data`, `files`, `json`, `keys`, `linear`, `log`, `missions`, `outside`, `redact`, `rex`, `rules`, `skills`, `store`, `tables`, `themes`, `workflows` | yes | The one owner of the boards: commands in turn, saves, events, and `engine.sock`. Its spans, in `spans.blood`, go through `std.Log`. `linear`, `log`, `missions` and `rules` only for its tests |
| `engine.main` | `base`, `blood_cluster_core`, `build_id`, `crew`, `data`, `engine`, `engine.order`, `files`, `github`, `http`, `json`, `keys`, `linear`, `log`, `mcp`, `missions`, `monitor`, `otel`, `otel.http`, `outside`, `redact`, `rex`, `rules`, `store`, `t3`, `themes`, `tls`, `usage`, `web`, `work`, `workflows` | yes | `clawban-engine`, the program in the bundle. `main.blood` puts the live parts together; its start and end order lives in `engine.order`. A development build still reads `$HOME/.t3` and the like, so it refuses the user's own `HOME` and is only started with a throwaway one |
| `engine.order` | `base`, `build_id`, `crew`, `data`, `engine`, `files`, `json`, `keys`, `monitor`, `outside`, `rex`, `rules`, `store` | no | How `clawban-engine` begins, runs and ends, shared by `engine.main` and `engine.trial` |
| `linear` | `base`, `data`, `json`, `outside` | no | Linear: the plan of a sync, `linear.Sync`, which fills in `data.SyncRules`, and `linear.Live`, which fills in `outside.Linear` |
| `update` | nothing | yes | Updates by Sparkle, with our own look at each before it goes in, and the rules of when one does |
| `web` | `outside` | yes | `outside.Web` and `outside.Sockets` through Apple's networking |
| `rex` | `base`, `data`, `files`, `json`, `keys`, `outside` | no | Rex: its panes, events and the state files its hook writes. Its words and JSON stay in here |
| `rex.hook` | `base`, `files`, `json`, `store` | no | `clawban-rex-hook`, a program of its own in `rex/hook`: agents in Rex start it at each of their events, and it writes how they are doing |
| `t3` | `base`, `data`, `json`, `keys`, `outside`, `redact` | yes | T3 Code: its database, only ever read, its server and its `t3` command. Its JSON and SQL stay in here |
| `skills` | `base`, `data`, `json`, `outside` | no | The skills and slash commands that agents' command lines know, for T3 Code and Rex: `skills.skills`. The engine asks it |
| `screens.board` | `base`, `board`, `data`, `hands`, `json`, `kit`, `screens.theme`, `shell`, `ui`, `ui.doc` | no | `Screen` is the whole screen: the page comes in through `show`, what the user did waits in `outs`, and `went` hears how a command ended. The page `Board` as `board` draws it: `columns`, `fill_next`, `tools`, each from the page and a `Site`, which is what the window adds. `NewCard`, `board_for` and `column_for` are a new card, for the board and the menu bar. `hands` and `ui.doc` only for its tests |
| `screens.bridge` | `base`, `data`, `hands`, `json`, `kit`, `screens.page`, `screens.pick`, `screens.pulls`, `screens.sent`, `ui`, `ui.doc` | no | The Bridge from the page `Bridge`: the list, and beside it what is picked, with the forms that answer an agent and a mission. `Bridge.reads` says which pages it needs, `take`, `look`, `draw`, `went`. `hands` and `ui.doc` only for its tests |
| `screens.captain` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.sent`, `shell`, `ui` | no | The captain's panel from the page `Board`: its bar, its tabs and its width, who sits in the board's seats, and a board without a captain. `Panel.show`, `draw`, which gives the place under the bar to other screens, and `went`. `hands` only for its tests |
| `screens.card` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.pulls`, `screens.sent`, `ui`, `ui.doc` | no | A card's page from the pages `Card` and `Board`: its agent with the main button, or what one can start with, its pull requests, title, facts, due date, notes (as they read, or in their box), photos and menu. `Screen.show`, `close`, `save`, `went`, `draw`, `draw_over`; for a start `knows` takes the page `Settings`, `heard` the answers to `Out.Ask`, and `picked` a folder. `add_photos` takes the files picked for a card's photos, and `photos_folder` is where their files are. What only the window can do is a `Wish`. `Sheets`, with `open` and `draw_sheet`, are the sheets for a card's labels, for its thread and for a ticket in Linear, also for a card that isn't on show. `hands` and `ui.doc` only for its tests |
| `screens.pick` | `base`, `data`, `hands`, `kit`, `ui` | no | What to pick from, as rows for whoever draws them, and what a picked row stands for. `skill_offers`: skills for a `/`. T3's models, and how hard one thinks: `models`, `model_of`, `thinking`, `think`, `kept`. Where agents work, a project, a repository or a folder: `projects`, `repos`, `places`, `spot_of`, `added_repo`. What can be said before an agent starts, and the start it makes: `Choices`, `Offer`, `Place.in_t3`, `Place.in_rex`. The order of a list of pull requests, its filters and its search: `listed`, `filters`, `summary`, `found`. `Labels` are a repository's labels, ticked in a list or typed, for `draw_labels`. `Rows` is a list the arrows go through. `Finder` is a field with one under it. `on` says what is left to do, and `keys`, `ask`, `results`, `line`, `tick` and `trouble` draw them. `hands` only for its tests |
| `screens.page` | `base`, `data`, `hands`, `json`, `kit`, `ui` | no | One web page an agent made, for every screen that shows one: when it loads, its board, its links and quotes, its questions to Grafana. `Holder.wants`, `came`, `on_board`, `dress`, `web`, `web_html`, `heard`, `answered`, `draw`; it knows no screen. `Cards` has those that stand in something longer, each cut to a height until the user wants all of it: `shows`, `missing`, `came`, `draw_card`; it only asks, in `outs`. `hands` only for its tests |
| `screens.pulls` | `base`, `data`, `kit`, `ui` | no | What is said of a pull request wherever one is shown: `title_of`, `state_of`, `checks_of`, `review_of`, `queue_of`, `size_of`, all of it in `about`, and `draw_labels`. It reads and opens nothing |
| `screens.review` | `base`, `data`, `hands`, `json`, `kit`, `screens.pick`, `screens.pulls`, `screens.sent`, `ui`, `ui.doc` | no | Pull requests, in `screens/review`: `List`, all of them from the page `AllPulls`, and `PullScreen`, one of them from its page `Pull`, with what the user does on GitHub in `acts.blood`, `merge.blood`, `people.blood`, `own.blood` and `labels.blood`: `went`, `dress`, `close`, `has_draft`, `unsent`. `Beside`, the chat next to it, whose first message is in `words.blood`. `Queue`, what a review board has to look at, with its searches in `board_form.blood`: `show`, `take`, `on_show`, `viewed`, `marks`, `draw_queue`, `draw_queue_over`. `reads`, `take`, `refused`, `draw_list`, `draw_pull`, `prepare`; what is opened or copied waits in `outs`. Only `web` makes an address one that is opened. `hands` and `ui.doc` only for its tests |
| `screens.sent` | `base`, `data`, `kit`, `ui`, `ui.doc` | no | What a screen sent about each of its rows (busy until the engine has answered and a page came), the refusal beside a row, and the words typed there, which go once they were sent. A question answered where it stands is an `Ask`, with `look` for its form and `hears` for what comes back. No secret is kept: `Sent.asks`, `went`, `news`, `keep`, `unsent`. `Place` is where the Bridge, the inbox and the search send the user. `ui.doc` only for its tests |
| `screens.talk` | `base`, `chat`, `data`, `kit` | no | A thread's page as the entries of a `chat.Screen`: `show` for the newest page, `items_of` for an older one |
| `screens.theme` | `base`, `data`, `kit` | no | Which theme the app is drawn in, from the settings and what `themes` read, and which ones the menu bar and Settings offer: `chosen`, `offers`, `following`. Also the colour of each kind of column: `role_colour` |
| `screens.tour` | `base`, `data`, `hands`, `kit`, `screens.settings`, `ui` | no | Getting Started, four beats that the user plays, the last with the controls of a `screens.settings.Screen`, and Diagnostics, from the text of the log. `Tour.measured` moves what moves, and `Tour.hear` gets what the voice hears; `draw`, `draw_diagnostics`; both only ask, in `outs`. `hands` only for its tests |
| `screens.yard` | `base`, `data`, `hands`, `json`, `kit`, `ui` | no | The Shipping Yard's list, in `screens/yard`: what is next on a board, its chats, missions and agents, from the pages `Board`, `Missions` and `Bridge`. `Yard.show`, `pick`, `look`, `on`, `draw`; which chat was asked for waits in `outs`. `steps` is what the toolbar counts. `hands` only for its tests |
| `screens.workshop` | `base`, `data`, `hands`, `json`, `kit`, `ui`, `workshop` | no | Clawban Workshop (L0–L1), in `screens/workshop`: empty state, URL bar, trust-tier badge, Split personas, Time Strip, `⇧` Shift / Inspect X-Ray HUD, boot-command approval sheet, streaming cold-start + Cancel, and in-stage failure, missing-recipe and `clawban-workshop` crash recovery views. `hands` only for its tests |
| `screens.graph` | `base`, `data`, `hands`, `json`, `kit`, `screens.pulls`, `screens.sent`, `ui` | no | Agent Topology Graph, in `screens/graph`: live multi-board orchestration hierarchy (Captain -> Minion & Mission Mates -> Worker Card Agents -> T3 Threads) with pure layered layout, vector edge curves, lineage highlight, project/active filters, and an Unlinked T3 Agents rail for linking live threads to a board or card. `Graph.reads`, `take`, `misses`, `went`, `on`, `measured`, `draw`, `draw_over`; it only asks, in `outs`. `hands` only for its tests |
| `screens.home` | `base`, `data`, `hands`, `json`, `kit`, `samples`, `screens.page`, `screens.sent`, `ui`, `ui.doc` | no | Home, where the app opens, in `screens/home`: what needs the user and what still goes on, from the pages `NeedsYou`, `Inbox`, `Workshop`, `Missions`, and `Canvas`. `reads`, `take`, `went`, `draw`, `on`; what only the window can do is an `Out`. `samples` and `ui.doc` only for its tests |
| `screens.work` | `base`, `data`, `hands`, `json`, `kit`, `samples`, `screens.board`, `screens.card`, `screens.page`, `screens.pulls`, `screens.sent`, `ui`, `ui.doc` | no | Work, in `screens/work`: every project's tasks and missions as a list in four states, from the pages `Board`, `Missions` and `NeedsYou`, or a project's own columns, which are a `screens.board.Screen`; and the page of one of them, with its talk on the left and Result, Plan and Changes on the right. `state_map.blood` alone says which state anything is in. `Work.reads`, `take`, `went`, `draw`, `draw_over`; it only asks, in `outs`. `hands`, `samples` and `ui.doc` only for its tests |
| `screens.command` | `base`, `data`, `hands`, `json`, `kit`, `samples`, `screens.sent`, `ui`, `ui.doc` | no | The Clawban bar (⌘K), in `screens/command`: goes to a `FlowPlace`, answers with sources from what the engine gave, or shows a draft of what the user wants done. `Bar.take` and `look` give it what it looks in, `on` hears, and what is to happen waits in `outs`: only a confirmed draft, or a `.VoiceProposed` one that the engine refuses. What was heard comes as plain `Voice` words from `mac/flow_voice.blood`, and only `In.Allow`, a press, lets a program hear. `hands`, `json`, `samples` and `ui.doc` only for its tests |
| `screens.memory` | `hands`, `kit`, `ui`, `ui.doc` | no | What a project remembers, in `screens/memory`: a stub with `draw` until its screen comes `hands` and `ui.doc` only for its tests |
| `screens.papercuts` | `base`, `data`, `hands`, `kit`, `ui`, `ui.doc` | no | Paper Cuts two-pane triage desk, in `screens/papercuts`, from the page `PaperCuts`. `hands` and `ui.doc` only for its tests |
| `workshop` | `base`, `json` | no | Clawban Workshop core: 5-call `Surface` trait, `TrustTier` (`Owned`, `Preview`, `Foreign` default), `Web` controller, and bounded 16 MiB per-world request ring |
| `worlds` | `base`, `data`, `files`, `json`, `keys`, `otel`, `outside`, `redact` | yes | Workshop world lifecycle state machine, loopback port allocation, dependency-ordered boot, process-identity + HTTP readiness probe, per-repo boot approval, FD-isolated 0-orphan teardown, authenticated reverse-proxy front door on `localhost` and `127.0.0.1` (`traceparent`), authenticated local OTLP/HTTP receiver with SQL scrubbing, and the PostHog stand-in that every step's `POSTHOG_HOST` and `VITE_PUBLIC_POSTHOG_HOST` name. `otel` only for its tests |
| `blood_cluster_core` | `outside` | no | Vendored stripped MIT unary `MessageStorage` contract and `MemoryMessageStorage` from `blood-cluster` (`45c995c583173b005fa36b573422cdba75f35926`, `caps: []`, injected SHA-256 via `outside.Hashes`, explicit `now_ms: i64`, zero `std.crypto`/`pg`/`http`/`otel`/`tls`/`PubSubHub`) |
| `workflows` | `base`, `blood_cluster_core`, `data`, `json`, `outside` | no | Pure durable workflow step contracts, deterministic idempotency keys, retry scheduling, and authority/epoch fencing (`caps: []`). `json` only for its tests |
| `blooddb` | nothing | no | Vendored MIT BloodDB v0.4.1 (`third_party/blooddb`, zero `std.crypto`, format-2 facade). Allowed dependency ONLY for `graph` and `store` |
| `redact` | `base`, `files`, `keys`, `outside` | no | Pre-write `Clean` allowlist redactor constructed solely by `redact.clean_*`, routes of which only the words that Learn read from the code stay, SQL literal normalizer, per-Mac keyed-hash ID scrambler, secret/cookie/body stripper, and `base.Fence` DOM helper. `files` only for its tests |
| `graph` | `base`, `blooddb`, `data`, `files`, `json`, `keys`, `outside`, `redact` | no | Workshop World Graph (`Graph` trait accepting ONLY `redact.Clean` on writes, deterministic fake, plain JSON originals log, and BloodDB rebuildable projection with `ERR_TORN_TAIL` recovery and explicit `rev:*` reverse edges), and what is remembered for each board, in a store of its own per board. Only `clawban-workshop` opens either |
| `learn` | `base`, `data`, `files`, `graph`, `json`, `keys`, `mcpclient`, `outside`, `redact`, `worlds` | no | Probe-verified Repo Learn (S6) and L2 two-way MCP observability probes (S9): Pass 1 read-only discovery (0 subprocesses) -> `learn/<id>` branch -> Pass 2/3 live probes -> guarded merge + snapshots + Clean route export (in Clawban's data folder, or in-place for legacy `.clawban/workshop.json`) + two-way MCP trace probes. `files` and `worlds` only for its tests |
| `mcpclient` | `base`, `data`, `json`, `keys`, `outside`, `redact` | no | Outbound duplex stdio (`outside.Channels`) + Streamable HTTP (`outside.Web`, `redirects: 0`) MCP client (S9): read-only harness config discovery (0 spawns), explicit per-server approval gate, SHA-256 `schema_digest` tool pinning (ignoring untrusted `readOnlyHint`), and declarative canonical ops (`trace.by_id`, `logs.by_trace`, `errors.by_route`, `friction.by_route`, `replay.link`) |
| `capsules` | `base`, `data`, `keys`, `outside`, `redact`, `workshop` | no | Boot recipes (`process-compose.yaml` read by `yaml.blood` + `compose.blood`, else the JSON recipe), Spatial Evidence Bundles (`Clean` + `base.Fence`) and Clawban 3x base-red to 3x head-green Capsule runner with SHA-256 `check_digest` via `outside.Hashes` |
| `workshop.main` | `base`, `build_id`, `capsules`, `data`, `engine`, `files`, `graph`, `keys`, `learn`, `mcpclient`, `outside`, `redact`, `store`, `web`, `work`, `worlds`, `workshop` | yes | `clawban-workshop`, the 4th crash-isolated program in `workshop/main`: calls `engine.begins_clean()` first, authenticates via `Own.workshop` CDHash, owns the sole `.bdb` World Graph writer, and runs `worlds.Manager`, `learn`, `capsules`, and outbound `mcpclient` beside `clawban-engine` |
| `usage` | `base`, `data`, `json`, `outside` | no | What is left of the AI providers' quotas: T3 Code, or else `codexbar` or `ai-usage-cli`. `usage.round` asks them in turn, and the engine keeps the last answer. No key, token or text of theirs leaves it but names, plans, percentages and times |
| `themes` | `base`, `data`, `json`, `outside` | no | The theme that is picked in T3 Code, read from its files and followed: `themes.Follower` |
| `tables` | nothing | no | The settings and the MCP tools, a row each |
| `keys` | `base`, `data`, `files`, `outside` | no | Keys and tokens in `secrets.json`, and taking them out of whatever is logged |
| `github` | `base`, `data`, `json`, `outside` | no | `outside.GitHub` for real, through the `gh` command, and `outside.Grafana` over its API |
| `work` | `base`, `data`, `files`, `json`, `outside` | yes | `outside.Programs`, `outside.Others` and `outside.Repos` for real: programs on this Mac, the files of other programs, and git, Clove and worktrees. `voice.blood` runs the user's own voice programs for the engine: its own arguments, never a shell, and only the copy whose path and SHA-256 the user allowed |
| `store` | `base`, `blood_cluster_core`, `blooddb`, `data`, `files`, `json`, `keys`, `outside`, `redact` | no | The data folder: which one, who has it, and `clawban.bdb` (`app_db.blood`), which has the boards, settings, canvases, Catch Up and opaque redacted `wf:` workflow rows (`workflow_db.blood`), read with every doubt refused. `import.blood` takes over the JSON files of before it, once. Which files stay files, and why: `docs/interfaces.md`, "The files and who may change them" |
| `engine.rounds` | `base`, `blood_cluster_core`, `build_id`, `data`, `engine`, `files`, `json`, `keys`, `outside`, `redact`, `store` | yes | Test only: an app that kills its engine again and again, for `scripts/engine/check.sh`, and one that says single things to it, for the check of `engine.trial` |
| `engine.trial` | `base`, `blood_cluster_core`, `build_id`, `data`, `engine`, `engine.order`, `files`, `json`, `keys`, `linear`, `missions`, `monitor`, `outside`, `redact`, `rex`, `rules`, `store`, `workflows` | yes | Test only: `clawban-engine`'s own order with nothing outside, for `scripts/engine/trial/check.py`. Never in the bundle |
| `recover.trial` | `base`, `files`, `recover` | yes | Test only: an app without a window that has faults, for `scripts/recover/check.sh`. It never gets into the bundle |
| `landing.trial` | `base`, `data`, `outside`, `work` | yes | Test only: real `outside.Repos` landing primitives as a program, for `scripts/landing/check.sh`. Never in the bundle |
| `store.rounds` | `base`, `data`, `files`, `json`, `outside`, `store` | no | Test only: `store` as a program, for `scripts/store/check.sh` |
| `hands` | `ui` | no | Test only: works a screen as someone does with a pointer, a keyboard or a screen reader. `settle`, `says`, `spoken`, `find`, `rect`, `click`, `press`, `timers`, `focuses`. A screen has it in `test_deps`, and its tests write none of that again |
| `parts` | `hands`, `kit`, `ui` | no | Test only: `scripts/parts`, every part of the kit in one window. `windows parts` opens it, and its tests walk through it. `hands` only for its tests |
| `samples` | `base`, `chat`, `data`, `json`, `kit` | no | Test only: `scripts/samples`, made-up conversations, missions and three hours away from Home, for the tests of the screens and for `scenes`. A screen has it in `test_deps` |
| `scenes` | `base`, `board`, `chat`, `data`, `hands`, `json`, `kit`, `samples`, `screens.board`, `screens.board_settings`, `screens.bridge`, `screens.canvases`, `screens.captain`, `screens.command`, `screens.home`, `screens.linear`, `screens.memory`, `screens.missions`, `screens.page`, `screens.review`, `screens.settings`, `screens.theme`, `screens.work`, `shell`, `sidebar`, `ui` | no | Test only: `scripts/scenes`, one screen at a time on made-up data, or `both` with the sidebar: `scenes [SCENE]`, and what `scripts/measure` measures of Blood. `hands` only for its tests |
| `tables.make` | `tables` | no | Test only: `scripts/tables`, which writes what is made from the tables. Its test fails when that is behind |
| `probe` | `ui`, `ui.app` | no | Test only: the window `scripts/drive/cases/probe` checks the harness with |
| `update.trial` | `update` | yes | Test only: `update` in an app without a window |
| `webtest` | `outside`, `web` | yes | Test only: `scripts/web`, a server on this Mac and the tests of `web` against it |
| `windows` | `kit`, `parts`, `shell`, `ui`, `ui.tokens` | no | Test only: two windows on our own loop, for `scripts/drive/cases/windows` |
| `ios` | `base`, `chat`, `data`, `files`, `hands`, `json`, `kit`, `screens.bridge`, `screens.inbox`, `screens.missions`, `screens.page`, `screens.sent`, `screens.talk`, `screens.yard`, `ui` | yes | The iPhone app, on made-up boards until it has a Mac. `ios.host` has the C functions its UIKit view in `ios/app` calls. `hands` only for its tests. `ios/app/build.sh` builds the app for the simulator, `build.sh test` also runs `PhoneTests.swift` in one of its own |
| `signtrial` | nothing | yes | Test only: `scripts/pack/signtrial`, part of a dry run of a release: whether an app loads a Sparkle that the same certificate signed |

- `link` is no Blood package but a Swift one: the way between the iPhone and the Mac, `clawban-gate` and the relay. Of Blood's packages none uses it.
- A new package goes in this table and in `workspace.blood`.
- A package that depends on `outside` writes `allow_ffi: true` in that `Dep`. Without it `outside` can lose the right to
  call Apple's SHA-256, for every package at once, and its tests don't compile.
- **Only an entry gets the system's services.** `main` in `mac` has the clock, files and network; it passes on what a
  package needs, and each function says what it uses with `needs`. `base` and `kit` have `caps: []`, so they can't.
- A package that uses `shell` writes `caps: [.Fs, .Random]` on that line of its `package.blood` and for itself, and so does one
  that uses `board`: pasted pictures are saved through `files`. Without it `blood check` says that it "hands 'shell' the
  capability 'Fs' it may not reach". `needs` still shows which function uses them, and none in `board` does.
- **Nothing reads the time by itself.** Take a `base.Moment`, or a clock, as a parameter.
- Missing things are Objective-C in `shell`, through `ffi`. Don't use Blood's `objc` package (it fails `blood check`), nor
  its crypto or TLS.

## Names to build on

| Name | What |
| --- | --- |
| `base.Moment` | UTC to the millisecond, `Moment.parse(text)` and `.text()`, JSON as the older app writes it |
| `base.Span` | The time between two: `t.since(earlier)`, `Span.minutes(5)`, `.compact()` "3h", `.ago()` "3h ago" |
| `base.Id<base.of.Card>` | A UUID that can only be a card's: `Id.parse`, `.text()`, JSON. `base.of` has every kind |
| `base.TextId<base.of.Thread>` | An id someone else gave out, as they wrote it |
| `files.Folder.open(path)`, `.save(name, bytes)`, `.load(name, most)`, `.remove(name)` | Bytes under a name, whole even after a crash or a power cut, readable only by the user. `.clear_leftovers()` once at the start. `.remove_older(".png", before)` for what piles up, `.path_of(name)` for what takes a path. `save(…, .Ordered)` is for what is saved at every key. `.append(name, entry, most)` is for logs, one caller at a time for each file. `.known_by(file, id)` is the same folder, which fails with `Gone` once it was moved or replaced. Tests provide `files.Fake` |
| `files.Failed` | What went wrong; `.text()` is a sentence without paths or content |
| `store.Held.take(place, .Engine)`, `.open()`, `.save(boards)`, `.release()` | The data folder, held against a second engine. `open` gives one of the five cases of `data.Opened`; only after a good one does `save` write. The app takes its own with `.App`, for `clawban-ui.bdb` |
| `held.doc(key)`, `.keep(changes)` | One value of `clawban.bdb`, and several saved at once, all or none. Whatever is new to remember is a key there and no file of its own. `store.canvas_key(file)` and the other keys are in `store/import.blood`. The engine asks through its `Keeper` |
| `held.prefs<T>("settings", now)`, `.save_prefs(p)` | A value that may start over: what doesn't read falls back alone, and a copy stays. Change `p.file.value` in place |
| `held.inner(.Icons)` | A `files.Folder` for the icons, or `.Logs` and what else stays a file. Like `held.folder`, it fails once the data folder was moved or replaced |
| `store.NotHeld.refusal(place)`, `NotSaved.text()`, `NoPrefs.text()` | What to tell the user |
| `keys.Stored(folder, state)` | `outside.Secrets` for real. `folder` is `held.folder`, never one opened by its path. `state` is `Shared.new_mutex<keys.Redactor>(keys.Redactor.new())`, which learns each key that is read or saved. The names are in `outside`: `outside.LINEAR_KEY` |
| `redactor.clean(text)` | `text` without keys, tokens and terminal codes. Whatever is logged or came from a program goes through it. `redactor.line(text)` is the same on one line. `facts.py deps` lists every place that writes such text |
| `kit.Theme.new(look, device, zoom)` | Everything to draw with. Make it once per change, pass it by reference |
| `kit.built_in_themes()`, `built_in_theme(id)`, `kit.ThemeSource` | T3 Code's themes and two of ours, and one from T3's roles and their CSS colours: `Theme.of(source.palette(look), device, zoom)`. `t.mark` is another number once colours or zoom change: keep it with what was made from a theme |
| `kit.parse_css(text)` | `#hex`, `oklch()`, `rgb()` and `hsl()` as a `kit.Srgb`; nothing for anything else |
| `t.color(.Card)` | A `kit.Tone` as a `ui.Color`. The table with dark and light side by side is `kit/theme/tones.blood` |
| `t.traits`, `kit.glow`, `kit.ground`, `kit.weather`, `kit.creature`, `t.page()`, `t.named(name)` | What a theme has besides colours, from `kit/theme/traits.blood`; every one but Blood and Hemo has none of it. A screen calls these and never asks which theme it is in. `shell/native/flair.m` draws them |
| `kit.avatar`, `kit.Bearing`, `t.avatar_side(spare)` | The captain as the claw of the app's icon, alive, in every theme while Effects is on. `shell/native/avatar.m` draws it with Metal, and only while something of it moves |
| `kit.medallion`, `kit.accent_tone` | A persona's medallion, a cut stone in a frame that its seed says. `shell/native/medallion.m` draws it with the captain's engine: one picture, and a slow turn now and then while its agent works |
| `kit.crew`, `kit.Hand` | Its crew, the icon's blocks, one for each kind of work, in one strip that `shell/native/crew.m` draws the same way. `screens/captain/crew.blood` says which work gets whom |
| `t.dry(pun, says)` | A dry word before what an empty place says. Never in an error, a question, a button or a setting, nor in what agents read |
| `t.font(.Body)` | A `kit.TextRole`: Title, Body, Meta, Mono, Micro. No other sizes |
| `t.icon(.Body)`, `t.icon_button()`, `t.bar(.Header)` | Sizes that follow the zoom |
| `t.wash(0.06)`, `t.shadow(0.4)` | Neutral ink for hover and press; shadows. What floats over the window gets `kit.draw_shadow` |
| `t.scaled(32.0)` | A height that has to grow with the text |
| `kit.SPACE_XS`..`XL`, `kit.RADIUS_SM`..`LG` | Gaps and corners. They don't zoom |
| `base.hex_color(text)` | A colour someone wrote, `#RGB` or `#RRGGBB`, as `#RRGGBB`; `.None` for what is none |
| `base.Fence` | Marks round text from outside for an agent: `Fence.new(uuid)` for each message, `.instruction()`, `.block(text)`, `.inline(text)`; `Fence.found_in(text)` |
| `base.LookMode`, `kit.Look` | What Settings holds: System, Dark, Light; and what is drawn, by `Look.of(mode, system_dark)` |
| `kit.Srgb` | A colour as themes write it. Mix and compare in this, draw with `.color()`. `t.shade(.Card)` gives a tone's. Draw a see-through one with `t.laid(c, 0.3)`, or `t.written(c, 0.8)` for text, never by thinning a finished colour: Blood mixes in linear light, where it comes out far too strong. `check.sh` looks for `scale_alpha` |
| `kit.head(v, key, look, t) { v => … }` | The bar over a page or a panel, with its rule: icon, title, a dim line, and what the body puts at the right. Without words the bar is the body's own |
| `kit.fold(…)` | The line that shows and hides what stands under it |
| `kit.Scroll`, `kit.scroll(…)` | Any list that scrolls, down or across. Call `.measured(scene, id)` after a layout. One inside another sets `inside` and passes `.Past` on. `kit.held` is the box of a row that has the keyboard itself, for a list with a `kept` row |
| `kit.button`, `icon_button`, `field`, `toggle`, `menu_button`, `calendar`, `segmented`, `badge`, `empty_state`, `board_icon`, `colour_picker` | The parts. Their colours are one table, `Theme.paint` |
| `kit.flow(v, key, room, gap, widths) { v, i => … }` | A row whose parts go under each other where `room` is less than they take. For any row that also stands on an iPhone or in a narrow panel; `badge_width`, `button_width`, `segmented_width`, `toggle_width` say what a part takes, `.Whole` keeps every part's name for what the focus is sent to, and `ButtonLook.room` lets a long button go on in a second line |
| `kit.sheet_body(v, title, list, bars, t, send) { v => … }` | The body of a `kit.sheet` that can be higher than its room, as at the largest text or over a phone's keyboard. The screen keeps `list`, a `Scroll` of one row, and calls its `measured` with `kit.sheet_list`; `SheetLook.taken` is what a phone's clock and keyboard take |
| `kit.menu_press(e)` | Whether an input event asks for a menu, where, and whether by key. For every `on_input` of something that has one |
| `kit.Layers`, with `sheet`, `question`, `foot`, `popover`, `menu`, `tooltip` | What lies over a screen, and where the focus goes back to. A sheet or a question is always a `sheet`, a `question` or a `plain_sheet`: `kit.sheets(scene)` counts those, and an agent's place waits while one is open. `facts.py` refuses any other |
| `kit.composer.Offers` | What a `/` or an `@` lists over a box to write in: skills or names, as `Offer`s. `look` after each change of the draft, `key` before the box, `on`, `draw`, and `measured` after a layout |
| `hands.CanvasUse.of(scene)` | For the tests of what draws on a canvas: assert `!….lost`. Blood takes 128 triangles and 256 strokes a canvas and drops the rest without a word |
| `kit.Toasts` | The stack of toasts and their timers. Hand `to_say()` on in `asks`, or VoiceOver is silent about them |
| `Theme.new(look, device, zoom, contrast)` | `contrast` follows Increase Contrast; `shell.System` says whether it is on, and which `kit.Bars` a list gets |

`windows parts` shows them all and `scripts/parts/scenes.blood` is the example for each.

Put a new colour or size in those tables, never in a screen.

## When something goes wrong

A trap ends the whole app. `recover` has a second process, the guard (`clawban-guard`), that then writes `crash-<time>.txt` without anything private in
it and opens the app again, with only a message at the third time within a minute or the fifth within ten. `Mac.work` says what comes
back: add the screen and the unsent text of every new screen there. What ends what, tried with Blood 0.0.19 on a Mac and in an iPhone simulator:

| Fault | Mac | iPhone |
| --- | --- | --- |
| A trap: an index past the end, text cut inside a character, a number too big or below zero, division by zero, a shift too far, `assert`, `requires`, `ensures`, far too much memory | The app ends with status 101. macOS writes no report and tells the user nothing | Only the call into Blood ends. Blood's view then stays there and answers nothing, so our own looks after each call |
| The same in a parallel task | The same, with the right line | The same, but without the line |
| Endless recursion, bad memory access in native code | The app ends with `SIGSEGV`, and macOS writes a report | The app ends, and only Apple's report has it |
| An Objective-C exception, `abort()` | The app ends with `SIGABRT`, and macOS writes a report | The app ends, and only Apple's report has it |

So that it is rarely needed:

- Read lists with `get_view(i)` and `let .Some(x) = … else { … }`. Write `v[i]` only where the line above proves `i`.
- Cut text only at `floor_char_boundary` or a place `find` gave. `a - b` on unsigned numbers needs `a >= b` first, and sums of
  outside numbers `checked_add`. `to_u8()` and its kind cut without a word: check the range before.
- Anything from a file, the network or another program may be wrong: ids that are gone, lengths, sizes. Give each a limit, don't
  write what you would refuse to read, and use `assert` and `requires` only for our own mistakes.
- No recursion over outside data without a depth limit: a stack that runs over can't be caught.
- Never print messages, tokens or paths.
- Ship with `--symbols`, or the reports have no names of functions.

`CLAWBAN_REOPEN=off` runs the app without all this, as `play.sh` does for the cases that aren't about it, and as a measurement
of the app's own process should.

## Tests

- `foo_tests.blood` beside `foo.blood`. Use a table where cases are alike.
- `docs/test-map/<area>.md` says which Blood test covers what each test of the older app checked. Who renames or removes one of ours changes its row; `check.sh` checks it.
- A PR that brings a feature changes its line in `docs/features.md`. One without a line there gets it first.
  `not covered: why` means never, `later: step 6: why` means then.
- **A step isn't done while a row waits for it:** `blood/scripts/facts.py map 6` lists those rows and fails.
- A case whose app opens again by itself has parts named `again` or `updated`, and runs only when nobody is at the Mac: see the
  top of `play.sh`.
- In a case, `expect WORDS` waits for words to show up in the accessibility tree, and fails the run if they don't.
  `see WORDS` does so in the window's picture. The picture can be a few tenths of a second behind the
  tree: use it before a `shot`.
- `check.sh` always runs the facts. The rest goes by what changed since the branch left `main` (`--base REF` for another): `blood check` and
  lint for anything in `blood/`, the tests of each changed package and of all that use it, and the build. What it can't tell, it runs. `facts.py chosen` shows it without running.
  **The sanitizers run only with `--all`**, for all packages: beside the rest they took half an hour more. `--sanitizers` runs them alone, which `main` does once a day
  (`docs/releasing.md`, "The sanitizers, once a day"). The check of a pull request names them as left out, with the changed
  packages that have native code. If you change native code, run `scripts/facts.py tests asan PACKAGE..` and `ubsan` for those yourself, and say so in the PR.
  The slow steps beside the tests (`MOVED` in `facts.py`) a pull request leaves to `main`, where the release check runs publishing, pack and recover,
  and `slow.yml` the others after a release, two at a time and giving way to any other check, unless it changes their own scripts (`OWN` there; `docs/releasing.md`, "What a PR's check leaves to `main`"). If you change what one of them
  checks, run it yourself (`scripts/bar_test.sh`, `scripts/drive/box_tests.sh`, `scripts/engine/check.sh` ..), and say so in the PR.
- The release check leaves out what a green check proved for the same tree, or for all that `publishing`, `pack` and `recover` read: `scripts/proofs.py`, and
  "What the release check leaves out as proven" in `docs/releasing.md`. A step that begins to read something else has to have it in `READS` there.
- `scripts/grouped.py` runs the tests in three groups side by side, each with a database of its own, `build/db/test-1` to `-3`. It is red unless every test in the
  source ran in exactly one of them, and says how many ran and how many Blood took over from an earlier run. Three were the fastest: all tests, alone and from nothing on a
  developer's Mac, took 16.1 minutes in one group, 15.9 in two, 8.9 in three and 11.0 in four. `CLAWBAN_TEST_GROUPS=N` measures another number. The groups are split by the times that main's fill from nothing measured, and kept as the databases were made (`groups.json` and `test-times.json` beside them; "What happens on a push to main" in `docs/releasing.md`). With `--all`, `--asan` and `--ubsan` begin after them. A test stands in a file that ends with `_tests.blood`.
- `scripts/not-on-27.txt` names the tests that aren't run on macOS 27, which the build Mac has. Whoever mends one takes its line out.
- Tests don't run Objective-C: play a case for that.

## The user's Mac

**Never take the keyboard, the pointer or the front of the screen while someone uses this Mac.** `play.sh` is made for that:
the app gets no Dock icon, never becomes active, stays behind all windows, ignores the real pointer and has a pasteboard of
its own. Events go straight into its own queue, and pictures are taken of the window even when it is covered.

- `--takes-focus` is only for what really needs the keyboard: typing into a native text box, input methods, and AppKit
  menus. It refuses unless nobody is at the Mac, and ends the app at the first touch. Say in the PR which cases
  need it. No case does yet.
- Don't open the app any other way for a check, and don't write a second harness. Add commands to `scripts/drive/drive.m`.
- The bundle id is `dev.clawban.blood`. Never use `com.sidpremkumar.clawban`, its preferences, `~/Library/Application
  Support/Clawban` or port 47821. `play.sh` sets `CLAWBAN_HOME` to a folder of its own.
- Never `pkill`, `killall` or kill by name. End only what you started, by pid, after a look at its command, children first.
- The repo is public: made-up data only, and no user names, home paths or thread ids in files, pictures or PRs.

## What may run beside what

Every worktree shares this Mac, and a measurement is worthless if anything else works beside it. Ask before you start; the
answer is exit 0, or exit 1 with the reason:

| Command | Before | Refuses beside |
| --- | --- | --- |
| `blood/scripts/facts.py busy check` | Blood's `check.sh` (asks it itself) | a measurement |
| `blood/scripts/facts.py busy` | a simulator, a release build | a measurement |
| `blood/scripts/facts.py busy play` | a window that a script plays in (`play.sh` asks it itself) | a measurement, a run of the tests with `--asan` or `--ubsan` |
| `blood/scripts/facts.py busy timed` | the second run of a `(timed)` test (`check.sh` asks it itself) | a measurement |
| `blood/scripts/facts.py busy measurement` | a measurement | another one, a Blood check, a run with `--asan` or `--ubsan` |

- **Several Blood checks at a time, as many as the Mac has places for.** The next one waits up to 50 minutes and says for
  whom. The places are locks outside the worktrees, and each ends with the process that has it, also after a crash. All run under `nice`.
  `facts.py` counts the places from the cores and the memory: 10 cores and 18 GB for each, with 12 GB left for everything else, and two at least. That is
  what the check of a large change takes, with nothing built before: it keeps most of 12 cores busy by itself, so more places give no more
  checks in an hour, only less waiting for the small ones. Two large ones swap on a Mac with 36 GB, and stay green.
  A Mac can have another number: `CLAWBAN_CHECK_PLACES`, or else the number in `~/Library/Caches/clawban-blood-trials/places`, goes before the count.
  With `CLAWBAN_CHECK_FIRST=1` a check goes before the others that wait, and with `CLAWBAN_CHECK_GIVES_WAY=FILE` it gives its place to any that waits.
- **A check shares nothing with another one but the Mac.** Build output goes into `blood/build`, temporary files into a folder made with `mktemp`, ports are
  those that macOS picks, and whatever is kept under a name for the whole Mac (settings, a pasteboard, a job) has this run's own number in the name.
- **Nothing is skipped or shortened for that, and no test gets a looser time limit.** Put `(timed)` in the name of a test that
  depends on speed: if only such tests fail, `check.sh` runs them again alone, and shows both results. The one alone counts. It waits up to 20 minutes until
  no check on this Mac builds or tests, and those that want to begin such a step meanwhile wait for it: whatever `check.sh` starts that keeps the Mac
  busy stands behind `facts.py beside`, and the second run behind `facts.py quiet`. Only `check.sh` does that: the builds of a release and of the iPhone app stay out
  of it, as a release must not wait on a check. In the step `test` that goes for each test that Blood ended for its time too, at most ten, with its usual limit. In `asan` and `ubsan` it goes
  for whatever failed, at most ten too, but never when the sanitizer found something or a program crashed. `usage_tests.sh`, `gate_tests.sh` and `box_tests.sh` end with 75 when only a time limit was missed, and `hands`
  and `box` get the same. So does `guard`, when `facts_tests.py` had nothing wrong but programs that took longer than their time limit.

## Limits of Blood 0.0.19 that cost the trials time

- `describe`, `decorative` and `on_key` go to the node declared last, which after a closed container is its last descendant:
  write them as the first lines inside it. `on_input` does go to the container just closed, and makes it a stop for Tab.
- A box with the `overlay` style takes the pointer and keys from whatever it covers, also from the box around it.
- `[T; N]` takes a number, not a named constant. A labelled argument can't skip one with a default before it.
- No `Copy` over 64 bytes: `lint` counts it as a finding. Parameters borrow anyway.
- `ui.app.Runner` draws before the app can place a native view, so it trails by a frame: hence our loop in `shell`.
- The loop has one autorelease pool, emptied each turn before it waits (`shell_drain`). Native code that it calls needs none
  of its own; what may run on another thread, such as `shell_wake`, does.
- In our Objective-C, `fileSystemRepresentation` throws for a path with a NUL or one too long, and that ends the app: use
  `getFileSystemRepresentation:maxLength:`.
- Blood sees no right clicks, no system dark mode, no Increase Contrast, and can't type into its own editor of several lines.
- A moving thing redraws the whole window at the display's rate, also when hidden: a spinner took 23% of a core. Use a Core
  Animation layer.
- `View.scroll` keeps its offset when content shrinks; `ui.VList` doesn't.
- `blood lint` also reports on Blood's own packages. `check.sh` drops those.
