# The interfaces

What the cards of steps 6 to 10 build against. With this page and your card you can start on any area: every package below
compiles and tests alone, against the types in `data` and the fakes in `outside`. Nobody waits for another card's code.

The types are the truth, and this page says what they can't. `blood show data.Command` prints one, and
`blood map --sig 'outside.*'` lists a package. To change one of `json`, `data`, `outside` or `tables`, ask the mission mate
first: others are building on them. Adding an `Option` field or a variant is a small change, and renaming isn't.

## Contents

- [Three programs](#three-programs)
- [The packages](#the-packages)
- [The files and who may change them](#the-files-and-who-may-change-them)
- [Asking the engine](#asking-the-engine)
- [What the engine needs from outside](#what-the-engine-needs-from-outside)
- [What the screens read](#what-the-screens-read)
- [The iPhone](#the-iphone)
- [The tools](#the-tools)
- [The settings](#the-settings)
- [Where each area of the older app goes](#where-each-area-of-the-older-app-goes)
- [What isn't built twice](#what-isnt-built-twice)
- [Decided, and still open](#decided-and-still-open)

## Three programs

| Program | Has | Talks to the engine |
| --- | --- | --- |
| The Mac app, `mac` | The windows, how they were left (`clawban-ui.bdb`), and what only AppKit can do | over `engine.sock` |
| The engine, `engine` | The boards, the settings, all rules, all watchers, all connections to T3, Rex, Linear, GitHub and Grafana | is it |
| The MCP server, `mcp` | The token check and the 55 tools | over `engine.sock` |

`clawban-gate`, in Swift in `link`, lets the user's paired iPhones look at the boards. The engine keeps it running beside itself: [the design](../../docs/ios-connection.md).
`mcp.bridge`, which an agent's command line starts, and `rex.hook` are small programs of their own.

**The engine runs beside the app, not in it.** Both ways use the same `data.Engine`, so a change of mind costs one layer.
Measured in #388 and #380 on made-up boards:

| | Beside the app | In the app |
| --- | --- | --- |
| Memory | 1.5 MB more for a process, 1.9 MB after 1,000 calls | none more for a process |
| CPU at rest | 0.00 ms in 20 s | the same |
| A read of the boards | 0.22 ms, of which the extra step is 0.08 ms | about 0.14 ms |
| A change, saved | 5.3 ms, nearly all of it the disk | the same |
| A trap in a rule or watcher | the windows stay; the engine is back in about 0.1 s | the windows go too, back in 65 to 103 ms, with what was being typed lost |
| A trap in a screen | agents are watched and tools answer without a break | both stop as well |

Blood has no way to catch a trap, so the last two rows decide. The captain agreed on
these conditions; `data.connect`, `data.is_left_behind` and their tests hold what code can hold of them.

1. **Only the engine writes the boards' files.** The app asks it, and never opens them for writing.
2. **The app starts the engine, and it ends when the app quits.** The app says `Call.Quit`. An app that dies says nothing, but
   its `News` connection closes: the engine ends by itself 30 seconds later, unless an app has come back. A restart after a
   trap takes about 0.1 s. Nobody has to call at intervals, so both sleep while nothing happens.
3. **When the engine dies, the app starts it again** and reads all it shows anew (`News.missed`). An `Answer` comes only
   after the save, so nothing confirmed is lost; what wasn't confirmed is asked again with the same `change`.
4. **Both say their build first**, with `Hello`. The app asks nothing of an engine of any other build, older or
   newer, but to `Quit`. An engine takes that only from the app it lies beside, whose code it read at its start. So one that an
   update left behind refuses it, and ends by itself 30 seconds after its own app is gone. The app waits for that, and then starts
   its own. The MCP server starts and ends none: it waits up to 10 seconds for one of its own build, then says that Clawban
   isn't running.
5. **One engine for a data folder**, whichever copy of the app starts it. It takes the folder's lock (`store`) before it reads
   anything, and ends at once when another has it. The app then talks to that one, if it is of its build.
   Two copies of different builds on one folder would replace each other's engine for ever, so the app keeps the lock for
   its own process as well, as today: the second copy shows the first and quits.
6. **Memory is measured, never estimated, and always counted together:** app, engine and MCP server.

- What the engine asks of the app (notifications, badge, sounds, links, drawing a canvas) goes through one small interface,
  `outside.Desktop`, with a fake.
- **Values are there twice only for what a screen shows**, as a page. The app never holds whole boards.
- **Not measured: 5,000 cards.** The figures are from small boards. `engine`'s card measures a read, a change with its save,
  and the memory of all three programs with that many before it builds further.

## The packages

Every package may use `base`. Lines are what each package was planned to have while the app was ported. They are
no limit any more.

| Package | Owns | May use | Step | Product | Tests |
| --- | --- | --- | --- | --- | --- |
| `json` | `Kept` and what else `std.json` lacks. `edit.blood` changes one part of somebody else's JSON file and no other byte, for the hooks and `t3.json`; `reading.blood` reads odd JSON a field at a time. Both count in step 6 | | 5 | 110 | 40 |
| `data` | Records of the files, commands, events, pages, `Engine`, `Pages`, whose word counts | `json` | 5 | 2,817 | 655 |
| `outside` | Interfaces to the system and the services, with fakes | `json`, `data` | 5 | 501 | 555 |
| `tables` | The settings and the tools, a row each. `tools.blood` and `tools_tests.blood` count in step 7, as part of what `mcp.tools` may have | | 5 | 240 | 50 |
| `files` | Saving a file whole or not at all (card 2f), a folder that takes no link in its place at any step (`unlinked`), and `append` for logs: one caller at a time for each file, and a power cut can cost the last entries. An entry stays as it is, so whoever writes a log with one line for each takes the line breaks out first: `engine` for `moves.log`, `rex` for its audit log | | 5 | 285 | 215 |
| `store` | Reading, checking and saving the three files, the backup, the lock, the rule for [old Swift data](#a-folder-with-only-the-old-swift-data) | `json`, `data`, `files`, `outside` (only `Hashes`) | 5 | 500 | 805 |
| `web` | `outside.Web` and `outside.Sockets` for real: URLSession | `outside` | 5 | 1,370 | 1,265 |
| `keys` | `outside.Secrets` for real, and taking secrets out of logs | `outside`, `files` | 5 | 265 | 220 |
| `rules` | What a command does to boards, cards, columns, sections, inbox and canvases, and what the pages of those say; what a captain and a minion are told when they start | `json`, `data`, `prompts` | 6 | 4,750 | 4,830 |
| `missions` | The same for missions: phases, plan, stages, proofs, checks, amendments, digests | `json`, `data`, `outside` (only `Hashes`), `prompts` | 6 | 3,050 | 2,190 |
| `prompts` | The sections that the captain's prompt in `rules` and a mission mate's in `missions` share, and the tools they may name, from `tables` | `tables` | 6 | 131 | 52 |
| `engine` | One owner of the boards: takes commands in turn, saves, tells, answers pages; the socket | `json`, `data`, `outside`, `store`, `files`; in `engine.main` alone also all of step 6 and the live packages | 6 | 3,680 | 4,350 |
| `engine.main` | The engine's program, in `engine/main`: T3 Code and Rex as one `outside.Agents`, the live `outside.Accounts` (whose lines are step 8's), `outside.Restarts` in its file and how the program begins and ends. Its lines are among `engine`'s | what `engine` may, all of step 6 and the live packages | 6 | | |
| `monitor` | What happens by itself: watching agents and pull requests, moving cards, waking coordinators, reminders, due today, sweeps | `json`, `data`, `outside` | 6 | 1,526 | 1,710 |
| `crew` | Starting, replacing and restarting captains, minions and mission mates, and how an agent on a card starts | `json`, `data`, `outside`, `prompts` | 6 | 950 | 990 |
| `t3` | `outside.Agents` for T3 Code | `json`, `data`, `outside`, `keys` (only its `Redactor`) | 6 | 2,595 | 1,935 |
| `rex` | `outside.Agents` for Rex, its events, and `outside.RexHooks`. It alone writes `rex-audit.log`: one caller at a time, under a lock, and every line goes through `keys.Redactor.clean` before `append` | `json`, `data`, `outside`, `files`, `keys` (only its `Redactor`) | 6 | 1,880 | 1,511 |
| `skills` | The skills and slash commands to choose from after a `/`, the same for T3 Code and Rex: `skills.skills(places, runtime)`, which the engine asks for `Source.Skills`. `Agents.names` doesn't answer for them | `json`, `data`, `outside` | 6 | 260 | 125 |
| `linear` | `outside.Linear`, the sign-in, and the plan of a sync; `linear` and `milestones` in `monitor`, with their tests, count here | `json`, `data`, `outside` | 6 | 1,900 | 2,060 |
| `github` | `outside.GitHub` over `gh`, and `outside.Grafana` | `json`, `data`, `outside` | 6 | 1,520 | 867 |
| `work` | `outside.Repos`: git, Clove; `outside.Programs` for real | `json`, `data`, `outside`, `files` | 6 | 1,560 | 1,173 |
| `usage` | What is left of the AI providers' quotas, from T3 Code or else a command of an allowlist | `json`, `data`, `outside` | Flow Overhaul | 191 | 145 |
| `themes` | T3 Code's theme, read from its files and handed over as plain strings; `kit` works out the colours | `json`, `data`, `outside`, `files` | 6 | 508 | 240 |
| `mcp` | The local server: tokens, callers, limits, one text for each answer with marks round what came from outside | `json`, `data`, `tables`, `files` | 7 | 1,800 | 1,100 |
| `mcp.tools` | The 55 tools: arguments to a command or a page, and the answer's words | `json`, `data`, `tables` | 7 | 5,000 | 3,200 |
| `mcp.bridge` | The stdio server that agents' command lines start, and registering it | `json`, `outside`, `files` | 7 | 700 | 400 |
| `rex.hook` | The program Rex's agents call | `json`, `files`, `store` | 7 | 500 | 300 |
| `screens.board` | The board's page as columns, counts and tools of `board`, and what is done there as commands; the new card that the menu bar shares | `data`, `kit`, `shell`, `board` | 8 | 1,200 | 700 |
| `screens.captain` | The captain's panel, chat, composer. Its missions are `screens.missions` | `data`, `kit`, `screens.pick`, `shell`, `tables` | 8 | 4,500 | 1,330 |
| `screens.card` | The card's panel | the same | 8 | 1,500 | 424 |
| `screens.board_settings` | A board's settings | `data`, `kit` | 8 | 1,000 | 300 |
| `screens.review` | Pull requests and review boards | the same | 8 | 3,000 | 889 |
| `screens.settings` | Settings, from `tables` | the same | 8 | 1,800 | 525 |
| `screens.canvases` | Canvases, and drawing one as a picture | the same | 8 | 900 | 281 |
| `screens.page` | One web page an agent made, wherever one is shown, also cut to a height inside something longer | `data`, `kit` | 8 | in `screens.canvases` | |
| `screens.bridge` | The Bridge | the same | 8 | 900 | 281 |
| `screens.inbox` | The inbox and its tray | the same | 8 | 700 | 202 |
| `screens.pick` | The menu of models, and a field with a list under it, for the other screens | `base`, `data`, `kit`, `ui` | 8 | with those | – |
| `screens.search` | Search, quick task, import | the same | 8 | 1,200 | 343 |
| `screens.talk` | A thread's page as the chat's entries, for the Mac and the phone | `chat`, `data` | 8 | in `screens.captain` | |
| `screens.tour` | Getting Started, Diagnostics | `data`, `kit`, `screens.settings` | 8 | 500 | 167 |
| `screens.yard` | The Shipping Yard's list | `data`, `kit` | 8 | 620 | 200 |
| `screens.home` | Home, where the app opens: what needs the user and what still goes on | `base`, `data`, `json`, `kit`, `screens.sent` | F | – | – |
| `screens.work` | Work: tasks and missions in four states or in a project's columns, and the page of one of them with its talk, result, plan and changes | `base`, `data`, `json`, `kit`, `screens.board`, `screens.pulls`, `screens.sent` | F | – | – |
| `screens.command` | The Clawban bar: goes to a place, answers with its source, or shows what would be done until the user confirms it | `base`, `data`, `kit`, `screens.sent` | F | – | – |
| `screens.memory` | The screen of a later card of Flow Overhaul, a stub until then | `kit` | F | – | – |
| `ios` | The iPhone app, with a UIKit view of its own | `chat`, `data`, `files`, `kit`, `screens.bridge`, `screens.inbox`, `screens.missions`, `screens.page`, `screens.talk`, `screens.yard` | 9 | 3,000 | 1,000 |
| `update` | Beta and release updates, in the app's process | `outside` | 10 | 2,000 | 1,000 |

- `rules` and `missions` do no I/O and don't know each other. They fill in `data.BoardRules` and `data.MissionRules`, and the
  engine lends them the boards. What follows from a command (a mission's step that makes cards, an agent to start) comes back
  as commands in `Outcome.next`: the engine runs changes to boards in the same save, and the rest after it.
- **A picture from a file on this Mac**: the rules say who may ask, and give `.Board(.Edit { board, edits: [.IconFrom { path }] })` back
  in `next`, alone in its `Edit`. The engine keeps that one to itself: it reads the file, puts it into `icons` under a new name, and has
  the rules set `Icon` instead, in the same save. If the picture can't be read, is over 5 MB or is no PNG, JPEG, GIF or WebP, the whole
  command is refused and nothing is written. The path is a whole one: whoever takes a `~/` from the user writes it out.
- **Pictures pasted into a chat** go to its agent with `AgentCommand.Send`, ten at most. The app puts each, a PNG up to 5 MB, into a
  folder of its own as `attachments/<name>/image.png`, 0700 and 0600, and `pictures` has the names: 32 of `0-9a-f`, never a path. Only
  the user's message may have any. The engine refuses the whole message over a link, another file or one that is missing, and else
  puts a line with each path under the words. **What was sent stays**, as the agent opens it later. The app removes one that the user
  takes off a message, or gives up with it before anything was sent. An empty file `unsent` lies beside each until the engine has taken
  its message. A picture that still has it after a week, and that neither the boards nor the app's unsent text name, is cleared once the engine
  has started, and no other ever is: `engine/clearing.blood`. Clearing renames the mark to `.clearing` first, in one step, so a copy goes
  either with its message or away. For an attached file in an older draft the app makes the mark young again right before it sends.
  Take back puts the paths of a waiting message's pictures into the box, and sent again the app copies them anew, under new names.
- **What the boards need from outside first**, a project for `CreateForProject` or an icon from an `https` address
  (`BoardCommand.asks_first`): the rules check the whole command, change nothing and give it back. `engine.first` makes or fetches it
  on the errands' thread and asks for the same with what it has, `by: .Clawban`, in one save; whoever asked is answered then. A picture
  waits in memory (`Pocket`) for the engine. A board's agents may name an address, but no file.
- **What was seen outside comes in as `data.Seen`**, to `page` and, in `Now`, to `apply`: the moment, the time zone, issues,
  threads, pull requests, the states of the issues' teams, the cards being started, and the repo's file names when a plan is submitted.
  - `CardCommand.MoveIssue` follows from a move and changes Linear. It comes only from `Outcome.next`, `by: .Clawban`; no
    agent has it, and it goes through the gate for dry runs.
  - The engine fills it in from what it has. For a command that names something, such as `LinkIssue` or `Import`, it has that
    read before it asks the rules: `engine.lookups` says what, one of its workers reads it, and the engine goes on meanwhile. What was
    read counts for that command alone. If it can't be read, the command is refused and nothing was changed. It never does so for a
    page, nor for a command from inside its own process or one that follows from a rule.
  - What isn't in it wasn't looked up, so a command takes it with `Seen.issue`, `.all_due`, `.thread`, `.pull` or
    `.repo_files`. These refuse in Clawban's words, and nothing is changed.
  - `files` is the repo's when a plan is submitted (`Submit`). For a board without a repo the engine passes `.Some([])`: with
    `.None` every plan is refused, as nobody can tell whether two stages would write the same file. A folder that is no git repository
    counts as none.
  - A page says the same for any `seen.at`. Each rules package has a test for that.
- **What a sync with Linear says of issues is `data.SyncRules`**, in `linear`: `Noticed.Issues` and
  `Noticed.IssuePushed`; `Noticed.Synced` is `BoardRules`'. The engine lends it the boards like the other two, so an edit made while Linear was asked is there.
  - `Issues` names the team and project it was read for. With another link on the board by now, or none, the rules drop it.
  - A pass reads Linear first, then says `Issues` once. What has to be sent comes back in `Outcome.next` as a `PushIssue` for each
    card, and is sent after the save, one after the other. How each went comes back as `IssuePushed`.
  - After `Went.Refused` the next one still goes. After `NotSent` or `Unknown` the rest isn't sent: each comes back as `NotSent`.
  - `PushIssue` comes only from `Outcome.next`, like `MoveIssue`. The engine sends it after the save, with `outside.Linear`; all
    rules refuse it, whoever gives it.
  - What `outside.Linear` fails with says how it went: `Refused` and `NotFound` are `Went.Refused`; `Busy`, `NotReady` and `DryRun`
    are `NotSent`; all else is `Unknown`, since the request may have got there.
- **A mission's cards ask `MissionRules.allows` first.** The engine calls it before every command, whoever asks: an agent on a
  stage starts only when the plan lets it, and a card leaves an approved plan only at the user's hand or by an amendment.
  What follows from a command isn't asked about: the rules made that themselves.
- **What counts as told is what arrived.** A `CrewCommand.Tell` can carry notes, `Owed`: what a mission owes, inbox items, a pull
  request somebody watches. The engine reports them in the same save once the message got through, a mission's as
  `Noticed.NoteTold` and the others together as `Noticed.Heard`; never after a dry run or a failure. Until then the rules ask
  again, `missions` at every `Noticed.LookAtMissions`. The engine keeps what is on its way over a restart, and never sends the same
  note beside itself. An agent can't send a note, so it can't make anything count as told. A text with notes goes in a message of
  its own, and a card that goes hands-off doesn't take it back. While nobody has the seat none is sent. After five tries it is given
  up and shown like any other, and goes again when it is still owed an hour later. In a dry run it is held back once.
- **When the engine sends a message, and when it doesn't:**
  - What follows from something Clawban noticed waits five seconds for more; what somebody said goes at once and takes it along.
  - All of these go into the turn. New instructions aren't among them: `crew` sends those with `Keeps.tell`.
  - A plan's review that isn't the one asked for by now is dropped without a word.
  - A plain message for a mission's mate goes to the captain once it was given up, or when the mission has no mate.
  - Completing a board forgets all its messages, and opening it again brings none back.
- **`BoardRules.reminders` and then `MissionRules.reminders` go behind the user's own words** when they send to a coordinator's
  thread, never behind an agent's. The Inbox items in the first are an agent's words, so they come in the message's own fence.
  A captain gets at most six items it hasn't heard of, and none that is in a digest on its way; the rest stays for the digest.
  What counts as heard is in `Aside.notes`. The engine says it as `Noticed.Heard` once the message got through, and after any
  failure not at all: after `TimedOut` nobody knows, and hearing an item twice is better than never.
- **Who waits for an agent's answer** is `Workspace.asked`. The engine says `Noticed.Asked` once a coordinator's message to a card's
  agent got through, and the rules do the rest: one entry for a card, none when the coordinator hears of the agent anyway. It goes when
  the run ends, after twelve hours, and when the card is gone or has another agent or board.
- **What got stuck** is `BoardPage.stuck`: messages that were given up, and inbox items the captain hasn't finished reviewing. A letter
  that is given up, sent again or cleared changes that page.
- **The engine finds two things itself, by comparing the boards before and after a command**; no rule reports them:
  - A line for `moves.log`, for each card whose `last_move` is another one now. Not for one whose column changed without it: a
    move to another board isn't logged. Linking an issue may take the card to the column of its state: that gets a line.
  - Hands-off, for each card whose `hands_off` changed. The coordinators hear how many entries of the board's `watched_prs` went
    with it. Setting it to what it is already changes nothing, and nobody is told.
  - So a comparison misses nothing that these rules know. What kept a card from moving isn't a change of the boards, and
    is in `Outcome.log`.
- What a rule leaves out because a card is hands-off, it says in `Outcome.log`, and the engine writes that to `moves.log`. A `Tell`
  names the `card` it is about, so the engine can drop and count what waits for a card that goes hands-off.
- `monitor` is a caller like any other: it reads all boards (`data.Boards`), looks outside, and says what it saw as
  `Command.Noticed`. What that means for a card is a rule and not the watcher's to decide.
  - `Noticed.Watched` says which pull requests a seat may be told of now. When that is, is `monitor`'s to say: settled, and at a lull in
    the chat (`Run.is_quiet`). What is news, and to whom it isn't told, is the rules';
    a merge can be told a second time when the hearer's own message ended the watch.
  - `Noticed.Clock` says only that time went by: every 15 seconds while a board with a captain and a minion has something in its Inbox
    that somebody may still have to hear of, once a minute while a card or another board's item waits, and otherwise never. The rules
    count reminders and notices themselves, so one that changes nothing is neither saved nor told. What the captain left open is
    brought up in its chat only while the user has that chat and the item's card before them, so the clock wakes at `Topic.Looking` too.
  - `Noticed.LookAtMissions` goes to a board whose missions have something to go on with, or a review or checks to ask for: at the start,
    once the board or its missions have news (at most every five seconds), and every five minutes for a message that was given up.
  - The watchers look at agents at work every 5 seconds while `Read.Looking` has a place, and every 20 while it has none: then the app
    isn't in front. A board that comes to the front is looked at right away, though not within ten seconds of the last.
  - `monitor/syncing.blood` reads Linear by `Passes` and says `Synced` once `Read.Pushes` is empty, asks for the board of the day (after
    20 seconds, then every ten minutes, if it is wanted or there) and says `Noticed.Fleeting(.Suggested)` when the user's projects are others. While
    nobody is signed in it has no timer and waits for another `SettingsPage.ready`.
  - `Event.SyncNow` starts a pass of that board, also when Linear asked for a pause or nobody was signed in. What Linear refused is said in
    `Synced.trouble`, before what is wrong with a mission; when only `unsure` is set, nothing is said and the next pass finds out.
  - After `Topic.LookAtPull` and `Topic.LookAtThread` it looks within a second at just those, once for acts close together. The usual turns
    stay as they are, and make up for a look that fails.
- **`Read.Looking` is what the user looks at**, as the app said last with `AppCommand.Look`: the place, and beside it the
  coordinator's chat in view, with when that chat came into view. `monitor` needs it for the Inbox: a captain may ask the user
  only while its chat is open, and nobody is notified of what they see. Only the app says it. The watchers within the engine's process
  read it, and the MCP server, so that `list_boards` can say which board is open. It is in memory and nowhere else, and empty once
  the app's connections have ended. `board` is the board that place is on, and
  `crew.Keeps.shown()` is answered with it. `Topic.Looking` says that the place or the chat is another one than before, or
  none, as when the app goes to the back or ends. The same `Look` again says nothing, and over the socket nobody hears of it.
- **A thread gets one thing at a time**, whether from the outbox, from somebody's `Agent.Send` or from `crew`. The rest waits in its order, in
  memory, and other threads wait for none of it. `crew` gets at a thread only through `crew.Keeps`, which `engine.InKeeps` fills in: it fails
  as `NotFound` when the thread has lost its seat, and as `Busy` while something else is done with it. `carry_out` says with
  `Chairs.sent` that an `Agent.Send` is over; without that the thread is free again after three minutes. A mate that was let go of gets
  nothing more until `crew` has reported it as settled.
- **A coordinator starts** from the boards as they are when it is its turn: whoever carries out a `Crew.Start` or a `Crew.Replace` asks
  `Chairs` for the start, and says there when it is over. Nobody else is started for the seat meanwhile. Whoever sits there keeps the seat
  until the new one runs; then its token ends, and its pane goes on
  without Clawban, or its thread is put aside when it left a handoff. A minion that
  starts at the same time as the captain goes first. Why a captain or a minion couldn't start is in `Read.Health` for a day.
- **A card's agent starts** the same way, and `Seen.starting` has the card from the save that asks for it until `Chairs.card_ended`. From its
  ticket it starts only when the issue that was read is still the card's.
- **A fresh look** (`Agent.LookAgain`) and what goes past forks (`keep_forks` of `Agent.Settle`) are the user's alone.
- **An engine that keeps dying starts quiet.** The app counts the deaths nobody planned in `engine-starts.json`: after the third in a row the next engine gets
  `CLAWBAN_QUIET`, and also when the count can't be read or written. Ten minutes of healthy running set it back. A quiet engine changes and
  sends nothing and refuses every command in plain words, never keeping one for later; a change that was done before is still said to be
  done. Pages are read as always. It ends only with the user's Start Normally.
  It says in its `Hello` that it is quiet, and the app's line over the boards follows that. In the installed app too it stands behind `outside.DryRun`. After five deaths within ten minutes no engine is started until the user asks.
- **What the engine gives out is done by `engine.work_off`**, twelve things at once, until its process ends. What is for the same thread, card, board
  or pull request goes in its order, and so does all that goes to Linear; nothing else waits for it. How long a call may take is for the live
  services to say: nobody can call one off, and one without an answer keeps its worker. Whoever carries out errands never lets an
  `Agent.Send` wait for a start, and never lets a later message to the same thread pass it: the thread is held for three minutes at most. What couldn't be done is in `Read.Health` for an
  hour. A message that surely didn't get there is tried again each minute and doesn't count as a try. `engine.carry` is for
  `monitor.Carries`: the engine does the command as Clawban, and what is outside is done on the caller's thread. When the rules made
  something else of it, that is a failure. Each command has a lane by name in `lane_of`, so a sign-in or a canvas that is drawn holds
  up nothing else. In a dry run one line in `Read.Health` says that nothing is done outside.
- **`Read.Sessions(words)` is what a new session's words are about**: cards with an agent, with why (`LikeWhy`), and in `ticket` an issue
  they name that no card has, as `Page.Own(.Sessions)`. `Page.Search` has cards without an agent in `plain`. No tool reads either `Sessions` or `plain`.
- `Read.Usage` is what is left of the AI providers' quotas, as the engine heard last, and nobody outside is asked for it. It comes as `Page.Own(.Usage)`, and `Topic.Usage`
  says when it changed. A `data.ProviderQuota` can only be made by `UsageReading.quota`, which takes keys and long words out of the two labels that come from outside.
- `Read.Spent` is what each board and mission used, as `Page.Own(.Spent)`, added up from `data.SpentBook` for whoever asks. The task that reads the quotas also reads the turns
  in T3 Code's database (`t3.spent`): at most every five minutes, only while the app says that its window is in sight (`Look.seen`), and after the first time only the
  threads that changed. A thread that leaves the boards keeps its last place in the book (`Owner.keeps_places`).
- `Read.Pushes { board }` are the cards of which something is on its way to Linear, and `Topic.Pushes(board)` says that they changed. A
  pass of the sync is over once there is none. A card is there from the save that asks for the push until its `IssuePushed` was
  answered, whatever that says, and also when it was refused or couldn't be saved. Only what runs in the engine's process may
  read it. So whoever carries out the pushes has to report each of them.
  The page also has `refused`, why Linear didn't take a change, in Linear's own words, which go into no log; and `unsure`, when something
  wasn't sent, may have arrived, or was answered and couldn't be taken. Both are there in the same step as the last answer, and begin
  anew when the board's next `Noticed.Issues` is taken.
- **What only the loops in the engine's process hear** `Event.is_inside` lists; over the socket it is never said. `Event.LabelNow { board }`
  has `monitor` label a board's open pull requests again, for `BoardCommand.LabelPulls`, and the app hears once what came of it as
  `Event.PullsLabelled { board, went }`. `Event.SyncNow { board }`
  comes once for each `Board.Sync` that was accepted. `Topic.LookAtPull(url)` and `Topic.LookAtThread(thread)` come once after each act of
  Clawban's that shows only at a look: a merge, labels, a comment, an answered or resolved review thread; a message taken back or
  pushed, an answer, a stop. They come also after a time-out or an answer nobody can read, and after no other failure. If `missed` is
  true one of these may be lost, and the next look at its usual time finds it.
- `Noticed.Fleeting` is what the engine only keeps in memory; no rule hears of it. `.Suggested { projects }` are all of the user's projects in Linear. `BoardsPage.suggested` has
  those with a team and without a board. The app leaves out those that the user doesn't want to see: only it knows them.
- `Noticed.Fleeting(.Asks { thread, requests })` is all that the agent in that thread waits with, read by `monitor` once the boards say that it waits,
  and cleaned like its chat. When it can't be read nothing is said. The engine keeps it in memory by thread until the agent waits no more,
  has another thread, was answered (`Topic.LookAtThread`) or its card is gone. Over the socket only the app gets it, in `CardPage.requests` and the Bridge's rows. It is only to be shown: `Agent.Answer` goes by the
  request as it is read at that moment. An agent in Rex has none, as Rex takes no answers from outside.
- **The time zone** is asked anew for each command with `engine.MacZone`, so that a journey or the change to summer time counts at once.
- `outside.Agents.news(since)` tells `monitor` which threads T3 wrote to since the last time, so that a quiet T3 costs one
  question. `threads: .None` is "I don't know since when", never "nothing": `monitor` then looks at everything once. When
  `news` itself fails, only the agents whose turn it is are looked at.
- `outside.Agents.said`, `runs` and `filled` answer for each thread by itself, and `.None` is "can't say", never "nothing" or "over":
  that the user typed nothing yet is `Typed.Nothing`. A message is news after `Nothing` or another message, not after `.None` alone.
  `monitor` asks the first two, about what the user typed to an agent and whether a captain's chat is quiet; `crew` the last.
- **What `monitor` wants done outside goes through `monitor.Carries`**, which the engine fills in: `carry(command)` is applied
  `by: .Clawban` like any command, and comes back once what it does outside has ended, with `Refused` or `outside.Failed` when it
  failed. The rules refuse it for a hands-off card, but for the labels of its pull requests. `monitor` counts the tries, and says how
  it ended as `Noticed.SettledInDone` or `Labelled`; the engine says neither.
- A T3 that knows none of the threads it is asked for may only have a new database. Whoever acts on `Gone` keeps an `outside.Doubt` and
  asks it first: `monitor` from two threads on, `crew` from one.
- `outside.Agents.look` never says that an agent is running when its program has ended: it is `Completed` or `Failed` then, with
  the time it ended. What it knows of the branch's pull requests may come in the same `Agent`.
- The loop guard's failures are forgotten by `rules`' `forgive(...)`. Checks that pass do so. So does a message to an agent,
  once it got through: whoever sent it reports `Noticed.UserWrote` when it was the user's own, `LoopReset` when somebody else sent it with
  `reset_loop`, and never both. After a dry run or a failure they report neither.
- **`monitor` and `crew`** are two callers beside each other, each with loops of its own, and neither calls the other. The border:
  - `crew` starts, replaces and restarts captains, minions and mates, tells them of new instructions, lets a finished mission's mate
    go, closes the Rex pane of a seat that was emptied, and makes the `outside.Launch` of a card's agent: words, branch, title.
  - `monitor` does the rest: looks, settling, labels, telling coordinators and the user, reminders, Linear's pace, due today and
    suggestions. It starts nobody: for the day's board it asks with `CrewCommand.Start`, and it tells with `CrewCommand.Tell`.
  - `crew` says what came of a start as `Noticed.Crew`, and `Noticed.StartFailed` or `MateFailed`. What that means is a rule's to say.
  - The engine says of a card's agent that runs now `Noticed.Started`. Refused, the agent isn't its card's: the engine stops it and ends its token.
  - Messages wait and are repeated in the engine's outbox only, and whatever either wants done outside, the engine does.
- The save comes before the user's notification, as in the older app: a crash between the two loses the notification, and never shows it twice.
- `t3`, `rex`, `skills`, `linear`, `github`, `work` and `themes` don't know each other or the engine. `engine` and `monitor` see only
  `data` and `outside`, and only `engine.main` puts the live ones in. That file is written last. `engine` also asks
  `skills`, which has no service of its own.
- Nothing in step 7 or 8 may use `rules`, `missions` or `engine`. A screen that needs a rule needs a field in its page.
- The board screen and the sidebar come from step 3 and read the same pages. `mac` puts all screens together, and holds
  `clawban-ui.bdb` with `store`.

## The files and who may change them

Everything Clawban itself has to remember is in one BloodDB file, `clawban.bdb`. `clawban-engine` has it open under BloodDB's exclusive
`flock` for as long as it runs, and nobody else writes or reads it. `store.AppDb` is the one place that opens it. `clawban-workshop` has a file
of its own, `world-graph.bdb`, through `graph`: neither program ever opens the other's.

| Key in `clawban.bdb` | What | Before, in |
| --- | --- | --- |
| `workspace`, `order` | what belongs to no single board, and the order of the lists | `workspace.json` |
| `boards/`, `cards/`, `missions/`, `linear/`, `outbox/` | one row for each, so that a save writes only what changed (`store/split.blood`) | `workspace.json` |
| `settings` | `data.Settings` | `settings.json` |
| `seen` | how far Catch Up was read | `journal/seen.json` |
| `journal/<board>/<number>` | a row of Catch Up, `data.JournalEntry` | `journal/<board>.jsonl` and `.jsonl.1` |
| `canvases/<file>` | a canvas's page; the name in small letters, as macOS ignores case | `canvases/<id>.html` |
| `restarts/threads` | `data.SessionRestarts`, for `outside.Restarts` | `session-restarts.json` |
| `spent/threads` | `data.SpentBook`: what each thread in T3 Code used, by day, for 90 days. Numbers, thread ids, days, and the ids of the board and mission it was on last | |
| `rust-outbox` | what the older app hadn't sent, until the engine has taken it | `outbox.json` |
| `about` | the schema, and the hashes of the files that were taken over | |

- **How the windows were left is in `clawban-ui.bdb`**, under `ui-state` (before: `ui-state.json`). The app writes it before there is an
  engine and after the engine has gone, and `clawban.bdb` is the engine's alone. One writer for each file, so two files.
- **A save is one BloodDB commit**: all of it or nothing, and on the drive before it is confirmed. A commit that was cut off
  (`ERR_TORN_TAIL`) is taken off at the next start, and what was confirmed before it is there. Any other damage is refused with its reason,
  and the file isn't written.
- **`clawban.backup.bdb`** is a whole copy without Catch Up, made at most once a day before the first save of a run. To go back to it, quit
  Clawban and give it the name `clawban.bdb`. Clawban then holds back what waited to go out, as at a first start.
- Words that Catch Up forgets are gone from the file too: BloodDB only appends, so the file is written anew without them.

These stay files, each for a reason:

| File | Why | Who writes | Who reads |
| --- | --- | --- | --- |
| `clawban-ui.bdb` | see above | the Mac app | the Mac app |
| `mcp.json`, 0600 | port and token, while the server runs: the bridge finds the server with it | the MCP server | the bridge |
| `phones.json`, 0600 | the paired iPhones and the Mac's own key for them | `clawban-gate` | `clawban-gate` |
| `workshop.json`, 0600 | the process of `clawban-workshop` while it runs, for whoever looks from outside | the workshop | `scripts/workshop/check.sh` |
| `tokens/<agent>.token`, 0600 | the bridge in an agent's pane reads that agent's own | the engine | the bridge |
| `tokens/registry.json`, 0600 | whose those tokens are. It has hashes alone, has to fit the files beside it, and never goes into a copy | the engine | the engine |
| `secrets.json`, `t3-token`, 0600 | keys and sign-ins never lie in `clawban.bdb`. By name, through `outside.Secrets` | the engine | the engine |
| `rex-state/<agent>.<block>.json` | the Rex hook, a program of its own, writes them | `rex.hook` | `rex` |
| `rex-prompts/` | an agent's command line gets the path | the engine | the agent |
| `older-clawban-<date>/` | the older files, with `copy.json` | the engine, once | the user |
| `*.unreadable-*.json` | a value that couldn't be read, kept for the user | whoever read it | the user |
| `clawban.aside-<time>.bdb`, `clawban.changed-<time>.bdb` | a `clawban.bdb` that another one took the place of | the engine | the user |
| `engine-starts.json` | the app counts dying engines, so it can't be the engine's | the Mac app | the Mac app |
| `icons/<name>` | a picture as it is | the engine | the app |
| `renders/<name>.png` | a canvas's picture nobody named a file for | the app, where `engine.draw` says | who asked for it |
| `attachments/<name>/image.png` | a picture pasted into a message | the app | the agent that gets its path |
| `digests/`, `recovery/` | text for agents and the user | the engine | who gets the path |
| `logs/`, `*.log` | only grow | each program its own | the user |
| `store.lock` and other locks | empty | | |

- **A key nobody knows stays where it was, at every level.** Each object in a file is a `json.Kept<T>`: the record in
  `.value`, the unknown keys in `.extras`. Change `.value` in place. Never build a new `Kept` from an old one's value, or its
  extras are gone. `json.keep(x)` is for what is new.
- `Kept` finds the unknown keys by writing the record again, so no list of known keys can fall behind. A `null` counts as
  absent. A key that stands twice in one object is refused.
- A field nobody set isn't written. `Option<bool>` is for a flag whose absence means something, and its comment says what.
- An unknown word in an enum (`"phase": "paused"`) makes the file unreadable, as in the older app: guessing would lose it.
  The kind of a Linear state isn't kept, so nothing depends on it.
- `std.json` turns half a surrogate pair into U+FFFD unless told otherwise. `store` parses with
  `std.json.ParseOptions { surrogates: .Reject }`, so it refuses such a file, and has no scanner of its own.
- Put together, the rows of the boards are the JSON object that `workspace.json` was, and it is read with the same doubts. Keys are in the order of their names.
- **Messages to captains, minions and mission mates** are `outbox` in the boards, saved with the change they come from.
  After a spell with the older app they are old: one that waited for more than a day, or whose board, mission or thread is gone,
  is given up and shown, and only the user sends it again (`CrewCommand.SendAgain` / `SendGivenUp`) or clears it (`DropGivenUp` / `DropLetters`, by the ids
  that were on screen). A cleared note that a mission or a rule still owes is asked for again, with the words of then. A message's age
  is its own `since`, never the file's.
- **The older app's unsent messages**, in its `outbox.json`, are taken over once. The import puts the file under `rust-outbox` as it is, and the engine takes it from there when it starts: for each captain, minion and
  mission mate they are shown as from before the change, and go out only if the user sends them again. Our copy is saved first, and then `rust-outbox` goes. Until it is gone,
  `taken` in the boards has the ids, so that none is shown again that the user sent or dropped meanwhile. Left there, the older app would
  send them by itself after a change back, a second time if they went out here. So the older app
  doesn't know of them any more, and they wait with the boards. A list that can't be read stays, and Clawban says so.
  All of them go out as ones that may be there already: the older app saves only after a send.
  One for a thread that no board has any more is left out, with a line in `moves.log`; the list goes only once that line is there.
- **No answer to a secret request is saved.** It is handed to the agent's app and forgotten; if it doesn't arrive, the
  request is still open and asks again. The hash in `changes` leaves out the text of an answer and the value of a key.
- Ids and time come from `base`. An id Clawban makes is a `base.Id`; one from elsewhere is a `base.TextId`.

- **JSON is derived; only three things are written by hand.** Blood's derive reads and writes every record here, so no record has
  code for its fields. By hand, once in `json` and `base`: keeping unknown keys (`Kept`; the derive drops them), whole numbers
  as `3.0` (`Order`), and ids. The order of the keys is that of the fields, which stand in the order the older app writes. A wrong
  type deep inside makes the whole file unreadable, with its place, and nothing is written over it.
- **Nothing in a file stays raw.** Missions and review boards are typed down to their last part, and the round-trip test has
  unknown keys down to the deepest of them.

### What Rex's agents say

`rex-state/` holds a file for each pane, written by `rex.hook` and read by `rex`. The older app's hook and app use the same, so
either program works with the other app.

- An agent's command line starts `clawban-rex-hook --provider claude|codex|agy --state-dir <folder>`, with the event as JSON on its
  input. `CLAWBAN_AGENT_ID` and `REX_BLOCK` say whose it is.
- The name is `<agent>.<block>.json`, with `_` for whatever isn't an ASCII letter, a digit or `-`: `cb_….block_01ab-02.json`.
- One line of JSON, its keys in the order of the alphabet: `agent_id`, `block_id`, `cwd`, `event`, `message` (at most 400
  characters), `provider`, `state` (`running`, `waiting`, `completed`, `failed`), `tool_name` (at most 120), `transcript_path`,
  `updated_at` (`2026-12-15T12:00:00Z`), `updated_at_epoch` (seconds, with a fraction).
- `rex` reads at most 256 KB, only an ordinary file, and only when the ids in it are those of its name. It goes with its agent, or
  after a week.
- A notification of Claude Code's whose kind nobody here knows counts as `waiting`, like an approval.
- Only the user answers approvals: for a message the user didn't type, `rex` looks at the file, and once more right before it types.
- In T3 Code, while an agent waits for the user, whatever anybody else sends it waits in T3's queue for the end of that turn. Without a
  turn it fails as `NotReady`, as stopping, restarting, settling and another model do then. Whoever settles by itself tries again later. A
  question that comes up between Clawban's look and T3's receipt is missed.

### Opening the folder

`files.Folder.load` answers "nothing" both when a file is missing and when the whole folder is gone. So "nothing" is never
taken for a new user. `store` looks at the folder first and answers with one case of `data.Opened`:

| Case | When | Then |
| --- | --- | --- |
| `New` | no file, and no sign that there were boards | the first board |
| `Boards` | `clawban.bdb`, or the `workspace.json` of before it, reads well | they are shown |
| `Missing` | no folder, or neither `clawban.bdb` nor `workspace.json`, but a sign | nothing is written, and Clawban says so |
| `OldSwift` | only `store.json` | see below |
| `Unreadable` | anything else, also a file that may not be read | nothing is written, and Clawban says so |

The sign lies next to the folder and not in it, since the folder can go: an empty file `<folder's name>.had-boards`, made after
the first save, and again whenever boards are read and it isn't there. The settings, a backup or a canvas in the folder count as a sign too. So a folder of the older app's
where somebody began empty and changed only a setting is `Missing`: rare, and nothing is lost. `Opened.refusal(folder)` has the
words. Whoever wants to begin anew moves the sign away as well.
After `New`, a `clawban.bdb` or `workspace.json` that turns up before the first save makes that save refuse: nobody has read it.
`store`'s card tests each case on a real disk.

### A folder with only the old Swift data

Blood doesn't take over the Swift app's data; the older app does. When a folder has `store.json` and no `workspace.json`:

1. **Nothing in the folder is changed or made**, neither a file nor a lock that stays.
2. **Clawban doesn't start with an empty board.** That would look as if all boards were lost.
3. It says: "Your boards are from an older Clawban. Get Clawban 0.1.515 from its releases on GitHub, open it once and let it update. Until then your boards stay as they are."

`store` finds it out before anything else (`Opened.OldSwift`) and has the test: a folder with only `store.json` is byte for byte the same
afterwards and gives that refusal; with both files `workspace.json` counts; with neither it is a new user, who gets the first
board. The engine then writes a `data.Refused` as one line of JSON to its standard output, where it writes nothing
else, and ends. No path with the user's name and no token stands in it. The app always sets `CLAWBAN_HOME` and passes on nothing but 0, 1 and 2. `EngineHost.start` fails with those words as `Refused.why`, and the app shows them instead of its
boards, with a button to quit. That screen is `update`'s, in step 10.
A `workspace.json` of an older schema than 3 is refused in the same way.

### The first start in the folder of an older Clawban

**First a copy.** Before the engine writes anything there, `store.Held.keep_older` copies every file that this Clawban may replace or
take away and an older one may have written. `store/older.blood` has the one list of them. Whoever writes a new kind of file into the
folder puts it there and saves it with `Folder.save_noted`, or `scripts/engine/trial/check.py` fails.

- The copy is `older-clawban-<date>` in the data folder. It is made as `.older-clawban.clawban-tmp`, each file synced, read back and
  compared, and renamed last, so half of one never counts. When it can't be made, the engine doesn't start, nothing is changed, and the
  user reads why.
- **Every file there counts, at any depth.** Left out by name are only `.DS_Store` and `.localized`, which are macOS's own, and `.<name>.clawban-tmp`, half a
  save (`NOT_COPIED`). Any other name with a dot in front is copied. Links aren't followed.
- **A file that iCloud hasn't brought to this Mac** has the start refused, the app's and the engine's: `Held.take` looks for one before it writes
  anything, a lock included, and the user reads which it is. It looks only at what the copy is meant to hold: a picture of an old message that
  is away keeps nobody out, and nothing at a start removes or replaces one. macOS marks such a file as dataless, or `.<name>.icloud` is in its place. The mark is read without opening the file, as reading it would wait for iCloud.
  Once the file is there, the next start works.
- **A file that isn't in the copy and is away** (`Folder.load_here`) counts as one that can't be read: the engine starts all the same and doesn't wait,
  Settings says so, and what would change it is refused with the reason and not saved over it. It is looked at again at each use.
- **Who wrote last?** Each file on the list has a note of its content's hash as an extended attribute, put on the temporary file before
  the rename. A file whose note is missing or doesn't fit was written by somebody else. Then there is a further copy beside the first, and
  the start counts as a first one again if it was `workspace.json`. No copy is ever replaced, and only the user deletes one. All this is about the
  files from before `clawban.bdb`: once that is there and none of them is, nobody else writes the boards.
  `workspace.backup.json` made from an older Clawban's boards has no note either, and one made from our own has a note that fits only a backup.
  So with either in the boards' place everything is held again: what waited in it may have gone out since.
- A disk that takes no notes: a Clawban before `clawban.bdb` left the hash of its last save in `workspace.saved`. While it fits, the start is no first one,
  also when only the settings, a canvas or an icon was changed elsewhere. When it doesn't fit, as after a save that was cut off, everything is held again.
- Catch Up (`journal/`) is in the copy too, or going back would lose it. So what the user has Clawban forget afterwards is still in the copy,
  as with everything else in it, until the user deletes that.
- Not in the copy, as Clawban leaves what is there alone: logs, which only grow, `renders`, `attachments`, `digests`, locks, and what
  nobody knows. Nor keys and sign-ins (`secrets.json`, `tokens`, `mcp.json`): Settings says so beside the copy's place.

**Then the files are taken over, all in one step** (`store/import.blood`). It needs nobody to ask for it, and is done once:

1. The engine reads `workspace.json` with every doubt refused, as above. If it can't, nothing is changed and Clawban says why.
2. The first save builds the new file as `.clawban.bdb.<random>.clawban-tmp`, with the boards and all that the files in the table above
   have, and with the hash of each of those files under `about`.
3. Each value is read back from it and compared, all of BloodDB's checksums are looked at, and the file is synced. Only then does it get its name, `clawban.bdb`. That
   rename is the one moment of the change.
4. Each former file goes, if its content still has the hash that was taken over. Another one is somebody's, and stays. `canvases` and
   `journal` go once they are empty.

- **When the process ends before the rename**, every former file is as it was, and the next start begins again. **After the rename**
  `clawban.bdb` counts, and the next start goes on with step 4. `store/app_db_tests.blood` ends it at every single write, and
  `scripts/store/check.sh` with `kill -9`.
- What can't be taken over stays a file and is read there: a page that is no text and larger than 4 MB, or the second of two names that
  differ only in capitals.
- **A `workspace.json` that turns up beside `clawban.bdb` later** was put there by the user, unless it has a hash from `about`. It is taken
  over in the same way, and what was in `clawban.bdb` stays as `clawban.aside-<time>.bdb`.
- An engine that starts quiet writes nothing, so it reads the former files where they are.
- `ui-state.json` is the app's: it goes into `clawban-ui.bdb` in the same way.

**Then what is under way there waits.** In the same save, `Workspace.before` gets the time and what it holds (`data.Before`). A start that is
cut off before that save is a first start again. Nothing from up to then goes out by itself, neither now nor at a later start:

- Unsent messages are given up until the user sends or drops each. What Linear hasn't of a card waits for one
  button, or until the user changes that card.
- Missions under way wait for Continue. Threads of captains, minions and mates aren't renamed, restarted, instructed or settled until
  the user writes to them. News from after the first start still reaches them.
- The first look at each agent and each pull request is taken in without a word, a move or a notification, unless it ended, failed or was
  merged since. Cards stay where they are, and a thread whose card already lay in Done isn't settled. Agents that wait for the user
  are shown as always. What happens between the start and that first look, a few seconds, is taken in quietly too: rather that than
  twice. What has no time counts as old, and a pull request found late is as old as GitHub says.
- `Read.Before` has the rows for Settings, and the window says in one line how many there are. Closing that line starts nothing.

**Going back.** A Clawban from before `clawban.bdb` doesn't open the folder: it finds the sign and no `workspace.json`, writes nothing and says that
the boards are missing. To go back, quit Clawban and copy what is in `older-clawban-<date>`, but for `copy.json`, into the data folder. That is how the boards were at the
change: whatever came later is only in `clawban.bdb`, which stays. The next start of this Clawban then takes those files over, as above.

## Asking the engine

`data.Engine` has three functions: `act` changes, `read` gives a page, `news` waits for events.

**A command.** `Ask { change, by, command }`. Who asks first makes up `change`, a UUID; the MCP bridge does it for a tool.

1. The engine looks for `change` in `workspace.changes`. When it is there with the same `Ask.hash()`, the first answer
   comes again and nothing changes. With another hash it is refused.
2. `rules` or `missions` changes the boards in memory, or refuses. A refusal changes nothing and isn't remembered.
3. The change goes into `changes` (the last 200 stay), and all is saved in one write.
4. Only then do the answer and the events go out. When the save fails, the memory goes back to what the file has, the
   caller is refused, and `Health` says why. Commands that wait at the same time may share a write, and then share its fate.

What a command starts outside, such as an agent or an issue in Linear, comes after the save. How that ended is a command of
its own, `by: .Clawban`. So nothing outside is started twice, and a crash between the two is seen by the watchers.
What has to tell the caller how it went answers only when it is done or surely isn't: `Command.takes_long` names those commands:
what T3 Code, Rex or GitHub is asked to do for the user or an agent, such as a start, a message, an answer or a stop, and a board that needs
something from outside. In a dry run the user is refused, as nothing comes of it that a screen could wait for.
An agent sees `dry_run` in the answer. Whatever fails after its answer is told in Health. A message says in `notes` what became of the turn that ran, and isn't taken
from a tool while the agent asks the user something. `CreateTicket` is done with its save: the sync with Linear makes the ticket, and the
card shows it.

**From inside.** What runs beside the engine in its process, such as `monitor`, has `data.Engine` too: `engine.Inside`. It asks from
its own thread and gets the answer without JSON. Only `by: .Clawban` comes this way. When the engine ends it hears `Gone`. Whoever
wants all boards again and again takes them from `data.Boards` (`engine.InView`): one copy that nobody can change, shared by all that look,
and as new as their question.

**The end.** After `Quit` the engine finishes the save it is at, answers, takes its socket away and ends the process. It doesn't
wait for anything beside it: a service that never answers can't hold it up.

**A page.** `read(Read)` gives a `Page` from memory. Pages that need the network say so in `Read`; the engine may answer with
what it had, and says `Changed` when it has newer.

**News.** `news(engine, after, wait_ms)` waits up to `wait_ms`, then gives the events after number `after`. The engine keeps
the last 1,000. When it started anew or has no longer kept them, `missed` is true, and the caller reads again all that it
shows. Nothing is lost by a slow or dead listener, and none can hold up the engine.

**Over the socket.** `engine.sock` lies in the app's folder (0700, the socket 0600), and each side checks the other's user
with `getpeereid`. A path is at most 103 bytes. A line is `{"v":1,"call":…}` with a `data.Call`, and the answer
`{"v":1,"reply":…}` with a `data.Reply`, one connection for each call after
`Hello`; the app keeps one open for `News`. The engine says its `Hello` first, and hangs up on whoever spoke before it. The
other side waits for that, says its own, and then asks one thing at a time. A line is at most 32 MB. Another `v` is answered with `Refused`, and
nothing else is read. `engine.Beside` is the layer that does this for `data.Engine`. Every call through it comes back: after 30 seconds,
or five and a half minutes for what `Command.takes_long` names. A connection that breaks is tried once more, a command with the
same `change`, and an engine that isn't there is waited for up to 10 seconds. After a time limit nothing is asked again: `Gone` says
that it may have happened. What takes long isn't asked again: it is
answered only once something outside is done, and the next engine wouldn't know it. The same
`change` from another connection meanwhile waits for the same answer, which comes through `engine.Lates` (`engine/late.blood`). Tests of screens, tools and watchers take `data.FakeEngine`.

**Why a socket and not pipes.** With pipes nobody would have to look who is at the other end: only the child has them. Two things weigh more.

- *An end that is gone can come back.* For up to 10 seconds a call waits for the next engine and asks it again with the same `change`. A pipe can't
  be joined again: every call that waits would end with the engine.
- *Many calls at once.* Each has a connection of its own, macOS keeps them apart, and closing one takes that call back. One stream would need numbers for
  calls, a message for cancelling, and a rule against one large answer that holds up the rest.

The price is the look at who connects, under "Whose word counts" below. An early proof with two programs showed it before the engine was written: 40 kills at
random moments, of either program or both, with three agents adding 675 notes, and each note was there once. Of today's
programs, `scripts/engine/check.sh` kills the engine 100 times while it saves, and `scripts/mcp/check.sh` has the bridge go on after another engine and server.

**Pages from outside.** `Pull`, `Sources`, `AllPulls` and a review board's `Pulls` are read by one of the engine's workers
(`engine/reads.blood`), at most four at once: whoever asked waits, for up to five and a half minutes, and nobody else does. Of each only one is
under way, and who asks meanwhile gets the next one, so that nobody hears of a time before they asked. `AllPulls` is kept for two minutes and a
review board's for 45 seconds, both in memory: a screen may ask as often as it likes. What GitHub can't say now stays as it was, and `trouble`
says why. A page that an agent drew in its chat (`Drawn`) is read the same way: only an `<id>.html` right in T3 Code's folder of attachments,
through no link, up to 2 MB, and only for the app.

`Importable` is read that way too: what one board can take in from T3's threads, Rex's panes, or the issues of its day. The first two need no board. Only the app gets it. One
app is asked, and what it fails with is the answer, never an empty list. Then `rules/importable.blood` says what is on a card already and what the
user deleted from the day's board, and the commands that import go by the same.

**Whose word counts.** `Ask.by` is only a claim. Any program of the user's can open the socket, an agent too, and say
`by: User`. So the engine asks macOS for the audit token of the other end (`LOCAL_PEERTOKEN`) and by it for the hash of that
program's code, and compares that with the two in its own bundle, read at the start. Every signature has the hash, also the
ones without a certificate our own builds have. A path or a pid could be another program's by then. `Call.may_come_from` is the rule:

| Program | May |
| --- | --- |
| The app of the same bundle | speak for `User`, and send `Quit` and `Granted` |
| The MCP server of the same bundle | speak for any agent, but only with a command that has a tool (`Command.has_tool`); `Answer` and `Continue` of a mission only as the board's `Captain` or that mission's own `MissionMate`. It alone may ask `Read.Who` and send `Denied` |
| Any other, or one macOS can't name | nothing: it gets `Refused` and the connection closes |

- What has no tool is the user's alone: deleting a card, approving a mission, merging, settings, keys. `has_tool` names every
  command an agent may send, and every `BoardEdit` and `CardEdit` it may make. What isn't named there is refused, a new one
  too, and so is the user's word inside a record. What an agent hands in comes as a draft, such as `StageDraft`,
  `AcceptanceDraft`, `ReviewDraft`, `InboxDraft` or `CanvasDraft`, which has no room for it, for who sent it, or for what became
  of it. A tool that takes a `status` for a criterion refuses any but `failing`. On the Bridge, screens show the rows of which
  `BridgeRow.waits(at)` is true. The groups of agents in the menu bar and the Shipping Yard are `CardRow.group(at)`, and `MarkRead`
  without a card reads by the same.
- **A mission's `Answer` and `Continue` may be passed on** for the user, by the board's captain or that mission's own mate.
  `missions` alone checks that `Ask.by` is one of the two and refuses all other agents; the engine passes `Ask.by` on as it is.
  `Decision.answered_by` and `Stage.continued_by` say whose word it was, by who asked and never by what they claim. Missing is
  "not known". `Approve`, `SendBack`, `ResolveAmendment`, `Cancel`, `Rerun` and `FinishAnyway` stay the user's alone.
  The engine refuses all of these when they follow from another command, whatever the rules say, and the user's alone from any other
  caller. It looks inside a `Together` too, however deep. Until `missions` is plugged in, `Answer` and `Continue` are the user's alone.
  `Approve` and `SendBack` name the plan's revision that was on screen, so a plan handed in just before the click isn't meant.
- **`Together` is one tool call that changes several things of a mission**, its `Cards` included, all or none. Each part is checked as if it came by
  itself, by `has_tool` and by `MissionRules`, so nothing the user alone may do gets in that way.
- **An agent can't delete a board with a hands-off card on it**, as that card would go with it. The user can.
- `has_tool` sees only the command. What needs the boards is `rules`' and `missions`' to refuse, such as a hands-off card, or a
  `T3` or `Rex` edit by an agent that changes the board's `project_folder`.
- **What somebody asks for goes to `BoardRules.apply` with their `Ask.by` before anything is done outside**, also `Start`,
  `Send`, `Watch` and the like. There an agent is refused for a hands-off card, and for `Start.worktree: false` where the
  user didn't choose the project's folder.
- **The list of tokens says only that there was one; whether it works the boards say, at each call** (`Tokens.whose`). Its board is there, and the card, the
  seat or the mission that it was made for names its agent by `rex.agent_id`. Named anywhere else it hears `Nobody`: no agent in Rex changes its
  card or its seat. So does one that is settled or whose board is gone. One that no board names hears `NotYet`, as it may be just starting. Neither opens
  a tool. That ends no token: `revoke`, `end_on` and `end_gone` do. Whoever gives a pane to somebody new adds the place to `agent_named`.
- **Who made a call to the MCP server** the engine says, with `Read.Who`: by the hash of a pane's token, or by the pane or the thread the
  caller names. The token itself never leaves the server. `engine.Bearers` has the panes' tokens and takes what was refused, which
  `engine.main.run` has `rex.note_denied` write into `rex-audit.log`. A tool that refuses its caller what isn't theirs gives a word for
  that log with it, `mcp.tools.reason_of`.
- **The engine starts the MCP server** with `engine.keep_server`, and again after it ended, with a pause that grows up to a minute.
- An agent no board knows is `Caller.Agent`, never `User`. `Clawban` and `Noticed` come only from inside the engine.
- `rex.know(state, pane, folder)` gets the folder from the engine: the card's worktree, or else the board's repository, from its own
  boards and never from the pane or the hook, also after a restart. Only transcripts of that folder are read.
- `Wish.Show` with an empty `what` and an `app` brings only that app to the front; with neither it is refused.
- `Wish.Draw` names a board and a canvas and holds no page. The engine has looked whether whoever asked may have that canvas, the app reads it as
  it is by then, and refuses when it is gone: it never draws another in its place.
- Only the app gets the `Wished` events. The build in `Hello` is for telling versions apart, and proves nothing.
- macOS names whoever used the connection last, so a program could speak and then become the app's. That is why the engine
  speaks first, and why the token has to be the same after every line. The app and the MCP server do their part: they never
  use a socket they were started with, not even as their output.

Three things have to hold before any app starts the engine:

1. **A program counts only when it runs with the hardened runtime**, or anybody could start it with a library of theirs in it
   (`DYLD_INSERT_LIBRARIES`) and its code would still be ours. The engine asks macOS for that of the running process, and says no
   to one without, the app and the MCP server too. Builds for tests get in by being signed for it as well, which takes no
   certificate: `codesign --force --options runtime --sign - <program>`. The engine has no switch, setting or debug build that lets
   others in. Whatever packs the app signs it so (`pack/pack.sh`). A program with an entitlement that opens it again is told no, and so is one
   that can't be read: `allow-dyld-environment-variables` and `get-task-allow` always, `disable-library-validation` too, except on the app of
   an engine that is itself signed without a certificate and isn't the installed Clawban's. An engine with a certificate takes only programs that Apple's
   certificate for its own team signed: macOS checks the certificate itself, not only the team that the signature names.
2. **The app and the MCP server call `engine.begins_clean()` first in `main`** and end at once when it says false. It closes all they
   were started with above 2, and says false when 0, 1 or 2 leads to `engine.sock`. It is written; steps 7 and 8 call it.
3. **The engine finds the two programs beside its own**, as `Clawban` and `clawban-mcp-server`, and only macOS says where that is
   (`Own.read`): no argument, environment or link does.
4. **The bridge shows no token before the server has proved to be the one that wrote `mcp.json`**, at each request: after a crash another
   program can have its port. The proof is `outside.server_proof`, over a question that is new each time and the port.

`scripts/engine/check.sh` tries all three with programs of our own. This doesn't hold against a program that changes Clawban's
own files.

**When no engine answers**, `Gone` says whether it may have acted. The caller asks again with the same `change`, at most for
10 seconds. An engine that hangs looks the same after a time limit of 30 seconds, except for the three commands above, which
get five minutes.

**What may have happened.** `Refused.may_have_happened` says that something was begun outside and no answer came in time. The
screen offers a look, and nobody tries again by itself.

**Text from outside.** `Refused.why` is in Clawban's words and `quoted` isn't. The same goes for `outside.Failed`. Whoever
shows both keeps them apart, and `mcp` marks the second as data.

## What the engine needs from outside

| Need | Interface | Live | Fake |
| --- | --- | --- | --- |
| Files | `files.Folder` (`open`, `save`, `load`, `remove`, `clear_leftovers`) | `files` | `files.Fake`, a disk in memory |
| Time, sleeping | `std.sys.Clock` | `std` | `std.sys.Clock.Test`, `.Fixed` |
| Random bytes | `std.sys.Random` | `std` | `std.sys.Random.Fixed` |
| HTTP | `outside.Web` | `web` | `outside.FakeSystem` |
| WebSockets | `outside.Sockets` | `web` | `FakeSystem` |
| Programs | `outside.Programs` | `work` | `FakeSystem` |
| Other programs' files: `t3.json`, the command lines' hooks and tools | `outside.Others` | `work` | `FakeSystem` |
| Keys and tokens | `outside.Secrets` | `keys` | `FakeSystem` |
| Notifications, badge, sounds, opening, drawing | `outside.Desktop`, one function with a `data.Wish` | an event `Wished` to the app, which answers `Call.Granted` | `FakeSystem` |
| SHA-256: digests, sign-ins, tokens | `outside.Hashes`, 32 bytes | `outside.AppleHashes` with `outside.CommonCrypto`, both from the entry | none: the real one works in tests |
| T3 Code, Rex | `outside.Agents` | `t3`, `rex` | `outside.FakeAgents` |
| What happens in Rex's panes, so that `monitor` looks at once | `outside.RexStirs`, for one listener | `rex`, over `Programs` | `FakeRexStirs` |
| Trying a key, signing in, how a service stands | `outside.Accounts` | `engine.main`, over `linear`, `github`, `t3` and `rex` | `FakeSystem` |
| Dictation with Hex: the app records between the user's two presses (`shell.Take`), and Hex writes the file down | `outside.Dictation` | `work`, over `Programs` | a layer in the test |
| Clawban's hook in the command lines' settings | `outside.RexHooks` | `rex`, over `Others` | `FakeRexHooks` |
| Restarts of coordinators' sessions | `outside.Restarts` | `engine`, over the data folder | `FakeRestarts` in `crew`'s tests |
| Linear | `outside.Linear` | `linear` | `FakeLinear` |
| GitHub | `outside.GitHub` | `github` | `FakeGitHub` |
| Grafana | `outside.Grafana` | `github` | `FakeGrafana` |
| Git and Clove | `outside.Repos` | `work` | `FakeRepos` |

- A test of `t3` takes `FakeSystem` for what is below it, and `outside.asked(state)` says what the system was asked. A test of
  `monitor` or `engine` takes the fakes of the services, which share one `outside.Known`: what they know, what fails, and
  what they were asked. All fakes, `data.FakeEngine` too, lie in `_tests` files, so only tests can use them.
- An address that isn't ours, such as a board's icon, is asked for with `Request.guarded`. Redirects are followed only as often
  as `Request.redirects` says, which is never unless somebody asks for it.
- `Programs.find` gives the path of a program for a pane of Rex to start, and only a copy that nobody else can have changed.
- A file that grows, such as an agent's transcript, is read with `Others.part`. Its `file` says when the path leads to another one.
- A worktree is removed only by `Repos.remove`, which checks everything right before. Ask `Repos.can_remove` before the pane of the
  agent in it is closed. Both take a `Going`: `Merged` with the pull requests of its branch for a sweep and whatever Clawban does by
  itself, `GivenUp` for the user's own hand. The one exception: Clawban may say `GivenUp` by itself within the same start, for the
  path `make` has just given, when the agent surely didn't start. After `Fault.TimedOut` it may be running in there, so the
  worktree stays. `steps` is true only when the user has approved them.
- `Worktree.ignored` has what git ignores in it, but for what the project's folder has too, byte for byte, and for folders that a tool or a
  build makes again. `Repos.remove` refuses while there is any.
- A pane's agent gets a `PaneOwner`, with its card or its mission in the role: the engine makes its id and its token first, passes only the token's file, and lets the token
  work once `start` has given the pane.
- `PullAct.Merge` has the head the user saw, never an empty one. When the pull request has moved on, the merge is refused and says so.
- `PullAct.Run` names one of the user's own commands. Only the engine knows their settings, so it looks the text up and calls
  `GitHub.run`; `GitHub.act` refuses it. No text of a program ever comes in over the socket. What `run` gives may hold a secret:
  it is shown, never logged.
- `SearchThreads` finds threads that no card has, by their titles: at most 50, the best first. It asks T3 Code and Rex each by itself, once in
  half a minute whatever the words are. An app that isn't on this Mac has none, and Rex isn't asked while it is off in the settings.
  `FoundThreads.trouble` names an app that couldn't be read: show it with what the other one gave.
- `GitHub.look` and `find` leave out what changes with every word somebody writes, such as `Pull.updated_at`; `search` and `open`
  have it. `PullPage.text` holds addresses that open its pictures without a sign-in, so it is neither saved nor logged. Nor are
  people's names.
- No function here reads the time. Pass a `base.Moment` in.
- One error type for all, `outside.Failed`: its `fault` says whether asking again makes sense, and `Busy` until when.
- **Nobody writes a file outside Clawban's own folder but through `outside.Others`**: Clove's `t3.json`, the Rex hooks, the command
  lines' tools. `save` makes no folder, or a repository that is gone would come back; `make_folder` does, below one that is there.
  Hex's MCP server goes into the command lines' files by `save_unlinked`, so through no link, and only at the user's own press.
  `files.Folder` is for our own folder only. Worktrees are git's (`Programs`), and a canvas is drawn by
  the app (`Desktop`) into `renders/` of our own folder. `engine.draw` alone takes it from there to the file that was asked for, and
  refuses one in our own folder, behind a link, or where a file is already: a picture is always a new file. An agent's goes into its
  own worktree, its board's repo or `/tmp`.
- **Such a file is read through `Others` too, but for a chat's pictures**, which `shell/native/picture.m` reads itself. Their paths come
  from anyone and lie anywhere, so it tells a network's disk before it touches the path, and checks and reads through one open file.
  `Others` knows no disks, and its `part` needs a folder that the file has to be in. Take this as no pattern. Beside it only
  `shell/native/opening.m` looks at a file itself: at the start of a picture or a video that the user opens.
- A dry run is one layer, `outside.DryRun`, over `Web`, `Sockets`, `Programs`, `Others`, `Secrets`, `Desktop` and `Accounts`, so neither the engine nor
  any other caller checks for it. A `GET` passes, and so do loading a file or a key and what says that it `reads`: a `Request`, a `Run`, a message to
  a socket. Everything else is held back, so what forgets to say it is too. It fails with `Fault.DryRun`: the caller tells it
  from a real refusal by that, never by the text, and doesn't try again. Of our own folder only the keys are behind this gate:
  `Secrets.may_set` is asked before one is tried on its service. It is given a `Wall`, the reason that the user reads: `.Dry`, or `.Quiet` for an engine
  that was started quiet. `Owner.is_dry_run` is only the first.
- **Where the engine lies decides whether it is a dry run, and nothing it is told**: in the installed app everything is real, and every
  other build is a dry run. When nobody can tell, it doesn't begin. No argument, variable or switch changes that in either direction. A dry run
  still reads `$HOME/.t3` and the like, so a development build refuses the user's own `HOME`, and a trial gives it a throwaway folder.
- The bridge starts one program, `/usr/bin/open`, with the full path of the installed app it lies in: `opening` decides. `HOME` decides
  which folder the bridge looks in, so it can prevent a start or change where the bridge looks, but never which program or bundle is
  opened. This doesn't go through `outside.DryRun`: a dry run is a setting of the engine, which isn't there yet when the bridge opens
  its app.
- The app's guard, `clawban-guard` in `recover`, opens the app again after a fault: for the installed app `/usr/bin/open` with the bundle that
  `store.installed_app` names, an empty environment, and `CLAWBAN_HOME` in `--env` alone. It opens nothing when it can't tell which app it is in.
- `work` sets `Run.reads` on every program that only looks, such as `git status`, and never on one that writes, such as `git fetch`.
- `outside.Secret` can't be printed, compared or written as JSON. Only the line that fills a header calls `expose()`.

- **Keys and sign-ins take minutes, and go past the owner.** `Server.came` gives what `engine.is_set_up` names straight to the workers,
  through `Outside.set_up`, and only from the user. So neither such a command nor its answer is in a file, and `Bearers.hide` has the key out of every log
  before anything is tried. `engine.InSettingUp` does it, `Owner.has_set_up` takes what came of it, and only then the caller hears: a refusal
  when that fails. `Recheck` also marks anew which of the saved repositories are set up for Clove.
  The window sends one with `by_itself` at the start and every five minutes while it can be seen: that one starts nothing that only
  Settings shows, and none of it happens in a dry run. All of one call has to end within the five and a half minutes. All share one `SignIns`:
  the live `Accounts.sign_in` goes on only while its number is the last, so a new sign-in and `EndSignIn` wait for none. A key goes nowhere before `may_set` passed, and is
  taken out of every failure.
- **Grafana's token belongs to a server.** `grafana-address` beside it says which: `?`, which is none, while a new token is written and
  after one is taken away. `base.is_same_server` alone compares, and whoever sends the token asks it first. Without
  one the token goes nowhere: `SettingsPage.confirms_grafana` has Settings ask, and the user's press sends `AppCommand.ConfirmGrafana` with
  the address they saw. No start of the engine writes into the file of keys.

## What the screens read

| Screen | `Read` | Again at `Changed` |
| --- | --- | --- |
| Sidebar | `Boards` | `Boards` |
| Board | `Board(id)` | `Board(id)` |
| Card panel | `Card(id)`, `Chat` | `Card(id)`, `Chat(thread)` |
| Board settings | `Board(id)`, `Sources` | `Board(id)` |
| Captain's panel, yard | `Board(id)`, `Chat` | `Board(id)`, `Chat(thread)` |
| Missions | `Missions(board)` | `Missions(board)` |
| Inbox and tray | `Inbox` | `Inbox(board)` |
| Bridge | `Bridge` | `Boards`, any `Card`, `Inbox` or `Missions` |
| Pull requests, review board | `AllPulls`, `Pulls(board)`, `Pull(url)` | `AllPulls`, `Pulls(board)`, `Pull(url)` |
| Canvases | `Board(id)`, `Canvas` | `Board(id)`, `Canvas(id)` |
| Search, a new session | `Search`, `Sessions` | `Boards`, any `Board` or `Card`, once a second at most |
| The threads in the search | `SearchThreads` | when the words change |
| Quick task | `Sources` | each time it opens |
| Import | `Importable`, `SearchIssues` | asked for with `Fresh`: when it opens, for another app or other words, and at its button to read again. No news does it: the window closes once something was imported, and what a list no longer has right the engine refuses |
| Settings, tour, themes | `Settings` | `Settings` |
| Diagnostics, banners | `Health` | `Health` |
| Copy Debug Info | `Debug(board)`, for the app alone and without secrets; the last 300 events of pull requests are in memory only | when it is pressed |
| The sidebar's connections | `Connections` | `Settings`, `Health` |

- **An event names what changed**, so a screen reads one page again and never goes through all boards. The app keeps a page
  as long as its topic is on screen, and reads again at most once a frame.
- **A keystroke or a redraw goes through no boards at all.** The app holds its pages in `data.Pages`: each is one value that
  nobody changes, with a `revision`. `heard(news)` notes what is old, `refresh(shown)` reads only that before a frame, and a
  page that reads the same keeps its revision. One that the engine refuses goes to `unread` with the reason, and the others are read. What goes through all cards, `Search` and `Sessions`, is read again a second after the last time at the earliest (`data.REST`), however much changes meanwhile; `due` says when. What a screen makes of one (a sorted list) is a `data.Made`, good until the
  revision changes, or the minute where the clock matters. A test shows that 100 redraws ask for nothing. Text being typed
  stays in the screen until it is sent.
- A change to a card says `Card(id)` and `Board(its board)`, and `Boards` only when a count, a name or an agent in the sidebar changed.
  `engine` works that out once, by comparing the rows, and no command lists its topics by hand.
- **A canvas and a pull request have topics of their own**, since reading one goes out to Grafana or GitHub. What a canvas shows
  of the live board the screen takes from `Board(id)`, so a card that moves runs no query again. A pull request that changed says
  `Pull(url)`, and `Pulls(board)` when its row did.
- **The clock isn't an event.** A page has moments, not "3h ago". A list that depends on the time (a date passing, how long a
  card waits) is made again once a minute by the screen, from the page it has.
  Two rules end by the clock: a coordinator has a card for three days at most, and a finished agent is news for twelve
  hours. So a card's row has `held_until` and `finished_at`, and a board's row has `held`. `CardRow.asks`, `.has_news` and
  `BoardRow.waiting` work out the rest for a moment. Whoever notifies the user reads there when to look again.
- **Attached files are copied when they are attached, not when the message goes** (`mac/attach.blood`). The chat asks with `CopyFile`,
  hears with `Screen.copied`, and from then on has the copy's path among its pictures. The engine gets the copy's name. Without the
  mark `unsent` beside it a copy is a message's, and nobody removes it. Two are copied at once, so one
  that iCloud doesn't bring holds up no other. Each counts the other as written when it asks how much room the disk has.
- **Whoever takes a chat's `Out.Send` removes its pasted pictures** (step 8, which sends for real): their files are the app's own
  temporary ones, and the chat keeps them for the agent and the message's bubble. Once neither needs them, the app calls
  `chat.Screen.received(pictures)`, which gives an `Order.Forget` for each. Not before the engine has answered, as a message that
  has to be sent again still needs them.
- **What a call drew stands under its row in the chat.** `chat` makes the room and says with `Out.Drew` which are in view, with none once the
  chat leaves the screen; it can't know that a panel around it closed, so whoever closes one empties the cards. The owner of the chat keeps the
  `screens.page.Cards`, gives `Screen.draw` a closure that draws one, and tells the height back with `size_drawn`; 0 leaves the plain row. A
  row out of view has no page, and one `Cards` has at most six at once (`MOST`), as each costs a web process.
  An entry's `ChatDrawn` is a page of the agent's own (`Read.Drawn`) or a canvas of ours, by the id in the answer of our own server's two tools
  that draw one (`data.canvas_drawn`). An id that the store doesn't have leaves the plain row, too.
- **A canvas beside a screen** (the Shipping Yard, a mission's workbench) is the window's, not the screen's. `mac` calls
  `Window.canvas_beside(.Some((place, room)))` after each message, with the id of the box it draws `draw_canvases(w, BESIDE, …)` in, and with
  `.None` once that isn't on screen. It has a slot and a pick of its own. A canvas out of sight has no page, asks nothing, and is read again when it comes back; in a
  window that is only covered it stays loaded, asks nothing and takes no click.
- **A mission's workbench** is `screens.missions` twice: `draw` in the panel's column shows the one thing the mission asks, and
  `draw_blueprint` its plan beside it. `mac` says with `Screen.stands_at_bench` after each message and before each layout whether it is on
  show, where the blueprint is drawn and what the mate is at (`Mate`, from its chat). While `Screen.hides_chat` is true, `mac` draws no chat
  there. What is half typed on missions goes into `recover.Work.missions` through `Screen.unsent`, and nowhere else.
- **What the user sends stays on screen until a page has it**, and `chat` finds it there by its words. The app says how the command
  ended: `taken`, `not_sent`, which puts it back into the box, or `unsure`, when the engine was gone and may have acted. Then
  the message says so, and only the user sends it again. An answer goes the same way with `answer_went`; one to a secret is
  shown nowhere and never comes back.
- What the user is looking at goes to the engine as `AppCommand.Look`, so that nobody is notified of what they see.
- **Updates are the app's own**, and no page or command has them. `update` tells the app one of: none, there is one,
  downloading, ready, failed. "Restart to Update" may be asked for at any of them: `update` remembers it and does it once the
  update is ready. The app then ends the engine, which answers what it has saved and refuses the rest, and starts both anew.
- Zoom, widths, scrolling, open tabs and dismissed hints are `ui-state` in `clawban-ui.bdb` and stay in the app.
- After a fault `recover` brings back the open screen and the text that wasn't sent, from a file of its own: each chat's
  draft with its pasted pictures, and each message the engine hasn't answered for. That one says that it may have arrived, and a
  button puts it back into the box. A picture whose file is gone is said. An answer that
  is half typed in a chat isn't kept. In the Inbox, the Bridge and on a card it is, with the question it is for; a secret never is.

## The iPhone

The iPhone app of today shows made-up data and has no connection, and step 9 keeps that. It draws the
same pages: `ios` gets a layer for `data.Engine` that answers from made-up ones. Of `Read` it needs `Boards`, `Board`, `Card`,
`Inbox`, `Missions`, `Canvas`, `Chat`; of the commands `Move`, `Edit` and `MarkRead` of a card, `Send` and `Answer` of an agent,
`Tell` of the crew, `Answer`, `Dismiss` and `Discuss` of the inbox, and `Approve`, `SendBack`, `Answer` and `Continue` of a
mission. A connection later is one more layer that carries `Call` and `Reply`, with its own sign-in: `engine.sock` never
leaves the Mac. A chat entry's `by` tells a captain from a mission mate, since the phone heads them differently.

`ios` leaves out `shell` and `board`, which are for a Mac's window. The made-up engine is `ios/made_up.blood` and stays in that
package, so that the Mac app never has it. Only `ios/host.blood` and the tests name it, which `scripts/facts.py deps`
checks, so the real connection takes its place there. Until then no build of the phone app goes to users.

Its Inbox is the Bridge and its Captain the Missions screen over the chat, each drawn by its own package; `ios` carries out what they
ask for. `screens.talk` turns a `ChatPage` into the chat's entries, for the Mac and for the phone. The phone draws the chat without its
box, whose place UIKit's text view has, and with `draw_foot` what the agent asks. A picture in it has only its name there: its file is on
the Mac.

An item of the Inbox and what an agent asks are answered in the tray over the captain's chat, which is that of `screens.inbox`, and
"Open Inbox" leads there. The message board isn't on the phone: its box is a text view of the Mac's.

The canvas of the captain, or of the mission's mate, lies over the whole screen, and beside the chat where there are 600 points. It is a
`screens.page.Holder`, as on the Mac, and an item's page in the Inbox is `Bridge.pages`. `phone_pages` says after each event where every
page stands, how much of it shows and which version it has; `ios/app/PageView.m` holds a web view for each, locked down as in
`shell/native/page.m`, and tells what the page did with `phone_page_did`. A page that iOS ended for its memory loads once more by itself.
Its queries to Grafana are answered with a refusal until the phone has a connection.

What is typed and not sent is saved after each key in `Application Support/Unsent`, a folder that is private from the moment it is made,
can be read only while the phone is unlocked and is in no backup. `files` writes it, no secret is in it, and words leave it once they are
sent. After one fault they are back. After a second one in a row they may be what the app fails over, so they wait under another name
until the app is started anew.

`phone_due` says when a time on screen reads differently, and the view asks Blood for a frame then. While nothing changes nothing else
runs. In a window lower than 500 points the bars, the missions, the tray and the text box stop growing at text size 1.3, and lower than
720 points at 1.8, or the chat between them would have no room. The chat itself goes on.

A field of Blood's has no UIKit field behind it, so `ios/app` keeps one that nobody sees and passes on what is typed there: marked
words, words, an input method's words, Return and Backspace. It is emptied when the focus goes, a form closes or the app goes to the
background. Marked words are finished where they were typed before a finger, VoiceOver or the background takes the focus away; when Blood
itself moves it, they are dropped. `kit.types_secret(w)` says that the focused field takes a secret; UIKit's is then a secure one that
learns nothing. Its type is that of a one-time code, which keeps iOS from offering saved passwords or to save this one; a code that has just
come in Messages is all it may offer.

Blood's own list for UIKit has only what has a name. The text of a chat is a description, so `spoken` in `ios/host.blood` makes the whole
list after each frame, and `PhoneView` takes only that one. Of a secret it says "Filled in", never the words or how many.

Nothing in `ios` may make a `Shared` with a mutex: its lock brings Blood's threads along, and up to 0.0.20 those looked up `__ulock_wait`, which
Apple doesn't publish, by name. Nobody has tried it with a newer one. What has to outlive a call stands in a box of `std.hot` instead, as `Host` does.

## The tools

A row in `tables/tools.blood` has a tool's name, family, who may use it, words and arguments. The server's list, the check of
the arguments and the docs come from it: `tables/generated/`. The function in `mcp.tools` turns arguments into one of these.

| Tool, without `clawban_` | Becomes |
| --- | --- |
| `list_boards`, `board_status` | `Read.Boards`, `Read.Looking`; `Read.Board`, `Read.Cards` |
| `get_board` | `Read.Board`, `Read.Cards`, `Read.Inbox`, `Read.Missions` |
| `create_board`, `update_board` | `BoardCommand.Create`, `CreateForProject`, `Edit` |
| `create_due_today_board` | `BoardCommand.DueToday` |
| `delete_board`, `set_board_icon` | `BoardCommand.Delete`, `Edit` |
| `show_board` | `Read.Board`, `Read.Cards`. The tool makes the page and the server saves it: beside `mcp.json` in a folder of its own that only the user can open, under a random name, and pages older than a day go with the next one. It loads nothing, and all that comes from cards is escaped |
| `open` | `AppCommand.Open` |
| `list_repos`, `list_t3_projects`, `list_linear_teams`, `list_linear_projects` | `Read.Sources` |
| `add_cards`, `update_card` | `CardCommand.Add`; `Edit`, `Move`, `SetParent`, `SetAutoMove`, in one `Together` |
| `import_linear_issue` | `CardCommand.ImportIssue` |
| `import_t3_thread`, `import_rex_session` | `AgentCommand.Import`, always onto a new card; only here may an agent say hands-off |
| `set_pr_labels` | `BoardCommand.Edit` |
| `watch_pr` | `PullCommand.Watch`, `Unwatch`, whose is decided by the seat; `thread` only from the user; without `pr`, `Read.Board` |
| `start_agent`, `send_to_agent`, `answer_agent` | `AgentCommand.Start`, `Send`, `Answer` |
| `read_agent` | `Read.Chat` |
| `detach_agent`, `settle_thread` | `AgentCommand.Detach`, `Settle`, which keeps the worktree |
| `start_mate`, `set_mate` | `CrewCommand.Start`, `Seat` |
| `tell_mate` | `InboxCommand.Add`: an item for the user |
| `tell_minion`, `tell_mission_mate` | `CrewCommand.Tell` |
| `ask_board_mate` | `CrewCommand.Tell`, then `Read.Chat` until there is a reply |
| `post_to_board`, `notify_user` | `CrewCommand.Post`, `NotifyUser` |
| `inbox`, `inbox_resolve` | `InboxCommand.Add`, `Read.Inbox`; `Answer`, `Dismiss` (`by: mate` is `on_own`), `Withdraw`, `Discuss` |
| `start_mission` | `MissionCommand.Propose` |
| `mission_ask` | `MissionCommand.Ask` |
| `update_mission` | `MissionCommand.Edit`, `Amend`, `Escaped`, and `Cards`, in one `Together`; `Answer` (`decided`) and `Continue`, only from the board's captain or that mission's own mate |
| `submit_plan`, `stage_proof` | `MissionCommand.Submit`, `Prove` |
| `review_plan`, `check_result` | `MissionCommand.Review`, `Check` |
| `canvas_publish`, `sketch`, `canvas_delete` | `CanvasCommand.Publish`, `ForMission`, `Delete` |
| `canvas_get`, `canvas_list`, `get_canvases` | `Read.Canvas` with 0 minutes, which runs no query, `Read.Canvases`, `Read.Board` |
| `canvas_png` | `CanvasCommand.Draw`; what came of it is `Answer.drawn` |
| `link_canvas`, `unlink_canvas` | `CanvasCommand.Link`, `Unlink` |
| `grafana_datasources`, `grafana_query` | `Read.Sources`, `Read.Query` |

What only the user may do has no tool, and the engine takes it only [from the app](#asking-the-engine). The server finds out who calls, only from its token check and never from arguments or the environment, since an
agent can start that program too; the engine decides what they may do. Neither trusts the other's half.

## The settings

A row in `tables/settings.blood` has a setting's key, kind, first value, title and words, the section of the Settings window it
is in (none when it is set elsewhere) and what its menu offers. The sections stand there too. `blood run tables.make.main` writes
`data/generated/settings.blood` from it, and the docs. Of the 57 keys that the older app had

- 41 are choices and have a row; `t3.models` is one row for three of them;
- 13 say how the windows were left and are `ui-state`'s in `clawban-ui.bdb`, under the same names as in the older app: `boards.captainPanels`,
  `boards.scrollX`, `bridge.groupByBoard`, `collapsed.activeAgents`, `.completedBoards`, `.suggestedCaptains`,
  `dismissed.rexBanner`, `.suggestedCaptains`, `panels.captain`, `.card`, `.reviewChat`, `.sidebar` and `zoom`. Their record
  belongs to `mac`, with `json.Kept` and `store` like the others;
- 3 (`mcpSession…`) the older app dropped already.

`hex.enabled` isn't in that list yet: it came with the commit 04779963f on `main`.

A setting changes with `AppCommand.Set { key, value }`,
and the engine refuses a key without a row or a value that doesn't decode. Only the user changes one (`engine/settings.blood`). It is
saved before the memory changes, by itself: never with the boards, whose rules don't see it, nor kept back when they refuse something.

`voice.holdKey` is the key that is held to speak: `option` (either one, at first), `rightOption`, `rightCommand`, `control`, `controlOption` or `fn`. Only the window needs it: `Window.rules_voice`
sends it to `native/voice.m` with who hears and speaks, in `VoiceAsk.Rules`, whenever `Settings` brings other voice settings, and `Window.names_key`
gives the bar, Home and Getting Started what it is called (`VoiceHoldKey.sign`). A hold counts from 160 ms on (with pre-roll capture from key-down when already authorized, flushed on commit and discarded immediately on release or shortcut), and a key, a click or another
modifier in that time makes it none. When Hex.app is running on Option, `shell_voice_hex_option` reports it read-only (zero TCC permissions) so Settings → Voice, the command bar and Getting Started offer a 1-click switch.

Sparkle's two settings (look for updates, install them by itself) stay in the preferences and belong to `update`.

## Where each area of the older app goes

| Area in the older app | What it does for a user | Goes to |
| --- | --- | --- |
| `domain`: `board`, `card`, `inbox`, `subtask`, `color`, `yard` | Boards, columns, cards, priorities, subtasks, "Your Turn", inbox items, canvases, the yard's list | records in `data`, rules in `rules` |
| `domain`: `mission` | Missions from proposal to checks, the plan's order, stages, proofs, amendments, digests | records in `data`, rules in `missions` |
| `domain`: `coordinator`, `bridge`, `search` | What coordinators report and are reminded of; the Bridge's order; finding | `rules`, reminders in `monitor` |
| `domain`: `chat` | Entries of a chat, who said it, activity | `data.ChatItem`; reading them in `t3` and `rex`; text in `kit` |
| `domain`: `pr`, `agent_runtime`, `ids`, `time`, `secrets` | Pull requests, agents, ids, time, secrets | `data.Pull`, `outside.Agents`, `base`, `outside.Secret` |
| `store`: `workspace`, `settings`, `atomic`, `files`, `lock`, `paths`, `takeover`, `migrate`, `report` | The files, saved whole; one app at a time in a folder; older files | `store`, on `files` |
| `store`: `import_v1`, `settings/prefs` | Taking over the Swift app's boards and preferences | not taken over: [one rule](#a-folder-with-only-the-old-swift-data) in `store` |
| `store`: `secrets`; `integrations`: `rex/redact` | Keys in a file only the user can read; keys kept out of logs | `keys` |
| `store`: `seed`; `engine`: `demo` | The first board; the demo's boards | `rules`; the demo in `scenes` |
| `engine`: `engine`, `command`, `events`, `query`, `ports`, `outbox`, `files` | One owner, commands, events, pages | `engine`; the rules of each command in `rules` and `missions` |
| `engine`: `monitor`, `automation`, `notify`, `sync`, `services` | Watching agents and pull requests, moving and settling cards, labels, notifications, Linear every few minutes, due today, suggested captains, loop guards | `monitor`; starting an agent's words and branch in `crew`; the plan of a sync in `linear` |
| `engine`: `crew`, `recycle` | Starting coordinators with their words, handing over when a chat is full, restarts for new tools | `crew`; the words in `missions` and `rules` |
| `engine`: `outbound`, `tokens` | Doing things outside, or saying so in a dry run; a token for each Rex pane | `engine` |
| `integrations`: `t3` | T3 Code's database, server, models, skills, requests, transcripts | `t3` |
| `integrations`: `rex`; `rex-protocol` | Rex's sessions, panes, events, hooks, transcripts, audit log | `rex`; `rex.hook` for the program |
| `integrations`: `linear` | Sign-in, issues, two-way sync, milestones, Donzo links | `linear` |
| `integrations`: `github` | Pull requests, reviews, diffs, labels, pictures, the user's own actions | `github` |
| `integrations`: `grafana` | Sources and queries | `github` |
| `integrations`: `git`, `clove`, `worktree`, `process` | Branches, worktrees and which may go, running programs | `work` |
| `integrations`: `http`, `poller` | HTTP with limits; guarded addresses for pictures | `web`; the pace of looking in `monitor` |
| `integrations`: `theme_sync`; `engine`: `theme` | T3 Code's theme | `themes` |
| `mcp`: `registry`, `schemas`, `guides` | The tools and how agents should use them | `tables`; the guides in `mcp.tools` |
| `mcp`: `server`, `auth`, `authz`, `fencing`, `profile` | The local server, tokens, who may do what, marks round outside text | `mcp`; what a caller may do in `engine` |
| `mcp`: `tools` | The 55 tools | `mcp.tools` |
| `mcp`: `setup`; `bins/clawban-mcp-bridge` | Telling the agents' command lines of Clawban; the bridge | `mcp`; `mcp.bridge` |
| `kit`, `apps/workbench` | Parts of the screens, Markdown, the chat, web views; scenes | `kit`, `shell` and `scenes` (steps 2, 3) |
| `apps/mac`: `board`, sidebar | The board and the sidebar | step 3 |
| `apps/mac`: other `screens` | As their names say | `screens.*` |
| `apps/mac`: `app`, `shell`, `platform`, `ports`, `startup`, `services` | Windows, menus, links, notifications, one copy at a time | `mac`, with `shell` |
| `apps/mac`: `update` | Updates | `update` |
| `apps/ios` | The iPhone app | `ios` |

## What isn't built twice

What the older app has more than once, or only because of its language or toolkit. The new packages have it once or not at all.

- **One record, not three.** The older app has a stored type, a draft and a view of cards, missions, reviews and inbox items,
  with code between them. Here a command and a page carry the record of the file.
- **One set of commands.** The MCP tools have a layer of their own over the engine (`for_mcp.rs`); here they ask as a screen.
- **One way out.** Hands, eyes, look-ups, runtimes and ports are five sets of interfaces with fakes each. Here it is
  `outside`, with one fake for the system and one for the services.
- **One reading of a pull request, a thread and a transcript**, not one each for monitor, screen and tool.
- **One agent interface.** T3 and Rex fill in the same functions, and the "what can it do" table is the failure `Refused`.
- **One table for the settings**, where the record, the preferences' list, the Settings window and the docs each had one; and
  one for the tools instead of 55 schema files, a registry and a docs table.
- **No rows by hand for what changed.** The engine compares pages' rows.
- Only because of its language: shared pointers for each board and card so that a view is cheap, separate types for each error of
  each client, and builders for test data. Only because of its toolkit: caches of element trees and of made lists for each frame.
- Not needed with the engine beside the app: handing work back to the main thread, and guarding the windows from slow reads.

## Decided, and still open

| Question | Answer |
| --- | --- |
| The Swift app's boards and preferences | Not taken over (the captain): [one rule](#a-folder-with-only-the-old-swift-data) instead |
| The iPhone | As in the older app today: a fake engine and no connection, with the same pages as the Mac |
| Keys and tokens | In `secrets.json` (0600), as in the older app, so that going back loses nothing |
| A secret while it is typed | `shell` has macOS keep the keys from other programs while a `kit.field` with `secret` has them, so a secret never goes into any other kind of field |
| The old names `set_master`, `tell_master` and their arguments | They go on working: `mcp.Request` puts the new ones in their place |
| The dry run; Diagnostics with its timings | Both stay. Every build but the installed app is a dry run, and no switch such as `--live` changes that |
| Boards missing, and the user wants to begin anew | Decided: no button to begin anew. The words name the folder and say that nothing was written, and which file beside it to move away |
| The engine beside the app | Yes, on the captain's six conditions, see [Three programs](#three-programs) |

## Default Durable Workflow Mode, Schema-2 Cutover & Recovery Hold (D4 / D5)

Per-board workflow mode (`data.WorkflowMode`: `.Legacy | .Shadow | .Durable`) and per-repo D2 auto-merge / kill-switch settings (`data.RepoAutoMergePolicy`, `data.AutoMergeKillSwitch`) are `.User`-only edits (`rules/boards.blood`).

- **Default Durable (`.Durable`, D4)**:
  1. Newly created boards (`plain_board`, `first_board`, review boards, due-today boards) start with `Board.workflow = .Some(.Durable, .Active, epoch: 1)` on Schema-2 `clawban.bdb` (`store.DB_SCHEMA_DURABLE`).
  2. On live engine startup (`engine.order.begun` -> `Owner.start(..., auto_durable: !is_quiet)` and `Owner.due`), any existing board with `Board.workflow == .None` (never explicitly rolled back to `.Legacy` or set to `.Shadow`) is automatically promoted to `.Durable` once `Owner.legacy_drain_blockers` is empty (deferring cleanly until drained if active Legacy work exists at boot). Before upgrading from Schema 1, `Held.verified_backup` writes and verifies `clawban.pre-schema2.backup.bdb` at Schema 1, then `Held.save_with_workflows(..., .UpgradeToSchema2)` atomically upgrades `About.schema` from `1` to `2`, rotates `owner_epoch`, and writes `wf:meta`. Older Schema-1 binaries refuse Schema-2 folders with `NoDb.Newer` without mutating disk bytes.
  3. Quiet opens (`is_quiet: true`) remain strictly read-only with zero writes and zero schema mutation.
  4. Competing Legacy scheduling (`crew/upkeep.blood` auto-pull and `engine/outbox.blood` legacy dispatch) is suppressed on `.Durable` boards.
- **Explicit Legacy & Shadow overrides (`.Legacy`, `.Shadow`)**:
  - **Legacy (`.Legacy`)**: Persists `Board.workflow = .Some(.Legacy)` across restarts so explicit rollbacks/overrides are never silently re-promoted. Untouched Legacy-only folders that never upgrade stay at `About.schema = 1` (`store.DB_SCHEMA_LEGACY`).
  - **Shadow (`.Shadow`)**: Diagnostic override that runs `Owner.observe_shadow_parity` strictly in memory after Legacy `Owner.due` commits; performs zero live `wf:` writes and zero external effects/mail/approvals, logging redacted parity diffs (`data.ShadowParityDiff`).
- **D2 auto-merge & `IsolationUnverified` scoping**:
  - D2 auto-merge (`RepoAutoMergePolicy.opt_in`) stays strictly **default-OFF per repository**.
  - Autonomous writer isolation (`.AutonomousWriter`, failing closed with `IsolationUnverified` when `t3_sandbox_verified == false`) is scoped strictly to `.Durable` boards/repos with D2 auto-merge enabled (`Board.requires_autonomous_writer_isolation` / `Owner.requires_autonomous_writer_isolation`). Standard `.Durable` boards with D2 auto-merge OFF use `.Interactive` so Captain, Mission Mate, Minion, card agents, and Deckhands keep working on ambient T3.
- **Persisted Stop & Rollback (D4 / D5)**:
  - `WorkflowCommand.StopDurable` fences dispatch in memory BEFORE touching disk (so Stop wins immediately even under `ENOSPC` / disk-full), then persists `stopped = true`, rotated `owner_epoch`, and `wf:op:stop-*` using reserved quota.
  - `WorkflowCommand.RollbackDurable` (or `.Durable -> .Legacy` Board Settings edit via `kit.question`) cancels open `wf:run:` and `wf:gate:` rows, removes pending `wf:due:` rows, retains `wf:exit:` and `wf:proof:` receipts, rotates `owner_epoch`, persists an explicit `.Legacy` override, and stops durable scheduling while **`clawban.bdb` stays at `About.schema = 2`** (older binaries require restoring `clawban.pre-schema2.backup.bdb` or running a drained export).
- **Backup restore recovery-hold UX**: Restoring a backup strips `wf:`, suspends all `.Durable` boards with zero auto-starts, populates `BeforePage.holds` (`active_threads`, `worktrees`, `outbox`, `prs`, `workshop_ops`), and displays the amber top banner (`mac/banners.blood`) with **Review & Rearm…** (`kit.sheet`, inline failure state on rearm commit error, rotating `owner_epoch` on confirm) and **Keep Paused** (dismissing the banner while boards stay paused; also accessible in Settings → `From Before`).
