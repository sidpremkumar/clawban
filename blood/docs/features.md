# What was built, and what is open

Every feature of the app that was listed while it was built, with who built it and how far it is. **As of 30 December 2026, 21 lines are not done**: those
that say "not begun" or "in part". Each says what it waits for. Ten are trials by hand on a Mac, and four are the iPhone's. [Sign-off](sign-off.md) names what they
leave unproven. [Step 12](../PLAN.md#12-qa) asked that every line says "merged", or one of the words for what won't be built.

- **State** is one of: not begun, being built, in PR #n, merged, in part with what is missing, overtaken, or not built or not covered with the reason, once that is decided. The PR that brings a feature changes its line; a line is never taken out.
- **Owner** is the card that builds it. "Open" means that nobody has it yet.
- **(A)** at the end of a feature, **A:** in front of it, or **A** beside "not begun", means that somebody who uses the app daily would miss it or lose work, and **(B)** or **B:** is the rest. A is built first.
- **Lines** are estimates, product / tests, made before the work. A dash means that nobody has counted.
- Read up to `main` at 4d34c6ede, the last commit that changed the older app's code.
- [The test map](test-map/README.md) says for each test of the older app what covers it.

| Feature | Step | Owner | State | Lines |
| --- | --- | --- | --- | --- |
| The pull requests of agents that work in Rex | 6 | 6d | merged | 220 / 130, with the next four |
| The board's mark on a T3 thread | 6 | 6d | merged |  |
| Rex's events | 6 | 6d | merged | |
| After a restart of the engine, the panes of Rex on cards and in coordinators' seats are known before the first look | 6 | 6d | merged | |
| A board that comes to the front is looked at right away | 6 | 6d | merged |  |
| Labels on pull requests that are open already | 6 | 6d | merged |  |
| Missions move on after a merge, and what only the user sees is looked at only while the app is in front | 6 | 6d | merged | 60 / 45 |
| A notification is taken back once it no longer holds | 6 | 6c | merged | – |
| A message that is there while the agent's old turn couldn't be stopped counts as sent, and Send now on it only stops the turn | 6 | 6c | merged | – |
| Pasted pictures in the chat of an agent in Rex, and not the lines with their paths or Clawban's notes | 6 | 6c | merged | – |
| Who wrote a message in the chat of an agent in Rex, when it wasn't the user | 6 | 6e | merged | – |
| The first board's name, the line, name and size of a pasted picture, and whether a service needs the user: written down once, in `data` | 6 | 6c | merged | – |
| A fresh look at a card's agent when the user asks for one | 6 | 6e | merged | – |
| Copies of pasted pictures that no message needs are cleared when the engine starts. **Has to be in before any app starts an engine on a real folder** | 6 | 6c | merged | – |
| Filing an agent's thread away while its forks stay | 6 | 6e | merged | – |
| Titles in the notes to a captain, a minion or a mission's mate are one line and cut. **Has to be in before anyone uses this on real data** | 6 | 6e | merged | – |
| One helper for both texts, the moves log's lines and the debug text (B) | 6 | 6e | merged | – |
| One helper for every text that is logged, noted or shown for a look inside. **Has to be in before anyone uses this on real data** | 6 | 6e | merged | – |
| Comments of an issue are marked as such for a card's agent | 6 | 6e | merged | – |
| A sentence goes before the handoff that a new captain, minion or mission's mate gets | 6 | 6e | merged | – |
| The first start in the folder of an older Clawban: a copy first, nothing old goes out by itself, and the way back. **Has to be in before any app starts an engine on a real folder** | 6 | 6c | merged | – |
| An engine that keeps dying: when it isn't started again, a quiet start, and why one didn't start. **Has to be in before any app starts an engine on a real folder** | 6 | 6c | merged | – |
| The copy of an older Clawban's files is whole or there is none: one that iCloud hasn't brought to this Mac has the start refused, by its name, before anything is written. **Has to be in before any app starts an engine on a real folder** | 6 | 6c | merged | – |
| Which board syncs an issue, and whether an issue that was found fits the board | 6 | 6g | merged | – |
| What an agent waits with reaches the Bridge and its card | 6 | 6f | merged | – |
| The card's page says which card its own is part of | 6 | 3c | merged | – |
| The settings say which model a project starts with | 6 | 6e | merged | – |
| Sending for real to Grafana and to the services whose accounts the settings connect | 6 | 6e | merged | – |
| The tools for agents that draw a sketch and take a canvas as a picture | 7 | 6h | merged | – |
| The engine as a program of its own, which the app starts beside it | 6 | 6a | merged | 400 / 780 |
| The program keeps the MCP server running | 6 | 6a, right after the program | merged | 10 / – |
| An engine says which starts of agents the one before it left unfinished | 6 | 6a | merged | 74 / 44 |
| With many cards the engine copies, reads and draws only what changed, and a start of it saves nothing without a reason | 6 | 6a | merged | 88 / 285 |
| The small jobs around Rex, and ending the tokens of panes that are gone | 6 | 6a | merged | – |
| The page of a canvas that an agent publishes is kept, or the change is refused | 7 | 6h | merged | 40 / 45 |
| A chat is read by the engine, for the app and for the agents' tools, and agents get only the chats that are theirs | 7 | 6h | merged | 25 / 45 |
| An agent opens Clawban at a board or card, without the user losing what they are writing | 7 | 6h | merged | 75 / 105 |
| Each pane in Rex has a token of its own for the MCP server | 7 | 6h | merged | – |
| The MCP server that ships has its 55 tools, each for whoever may use it, and refused ones are in the log | 7 | 6h | merged | 90 / 390 |
| A tool says so when nothing really happened because of a dry run: starting, messages, settling, and setting up a board | 7 | 6h | merged | 20 / 65 |
| A tool that takes long tells the agent so before the agent's own program gives up waiting | 7 | 6h | merged | 20 / 25 |
| Whatever sheet the user has open, an agent that opens a place leaves it there: every sheet counts by itself, also one that is built later. **Has to be in before anyone uses this on real data** | 7 | 6h | merged | 70 / 140 |
| `clawban_notify_user` says in a dry run that nobody was notified. **Has to be in before anyone uses this on real data** | 7 | 6h | merged | 1 / 3 |
| Whoever turns the Shipping Yard or opens a pull request while an agent's place waits isn't taken away from there. **Has to be in before anyone uses this on real data** | 8 | 6h | merged | 2 / 5 |
| A name of a card or a column that is half typed is saved before the app quits. **Has to be in before anyone uses this on real data** | 8 | 6h | merged | 1 / 10 |
| The saved Grafana token is used once you confirm its address. **Has to be in before anyone uses this on real data** | 8 | 6h | merged | 40 / 110 |
| A: how T3 Code, Rex, Linear and Grafana are doing is asked by itself: at the start, every five minutes while the app is seen, and when the list in the sidebar opens. Now only a button in Settings asks, so the sidebar, the lines over a board and the offer of Rex know nothing until then | 8 | 6h | merged | 75 / 270 |
| A: a board's name that is half typed in the sidebar is saved before the app quits | 8 | 6h | merged | 2 / 4 |
| A: whoever leaves the Shipping Yard or a pull request while an agent's place waits isn't taken away from there: it is seen in where the window stands, not said at each way there | 8 | 6h | merged | 15 / 12 |
| While the display is off nobody sees the window, so it asks for nothing: one place says so for the whole app | 2 | 6h | merged | 10 / 5 |
| A: a card that was made from an issue, on a board that doesn't sync with Linear, takes its issue along when it moves to another column: to the state with the column's name, else to the one for its role | 6 | 6g | merged | 75 / 125 |
| B: the sidebar's list of services leaves out T3 Code where only Rex is used and Rex where it is off, and says how long ago Linear synced, or why it didn't | 8 | 6g | merged | 45 / 55 |
| B: the board list of Quick add shows each board's icon | 8 | 6h | merged | 10 / 5 |
| B: the agents in the menu of the menu bar item have their state beside their name; now they are grouped by it | 8 | 6h | merged | 10 / 5 |
| B: a right click on a pull request in the board's list offers its labels, as in the list of all pull requests | 8 | 6h | merged | 40 / 25 |
| B: the settings of a board say whether the GitHub CLI is there and signed in, and that pull requests aren't labelled until it is | 8 | 6h | merged | 25 / 15 |
| The chat | 8 | 3b | merged | – |
| The captain's panel: starting, replacing and picking a captain, and how full its chat is | 8 | 3c | merged | – |
| The captain's chat: messages that wait, and links that open | 8 | 3b | merged | 400 / 150, with the next one |
| The captain's chat: sending pasted pictures | 8 | 3b; the engine's part 6c | merged | |
| The captain's chat: its model | 8 | 3c | merged | – |
| Skills after a slash in a chat | 8 | 6e | merged | – |
| What an "@" lists in a chat, and links to pull requests and issues in messages | 8 | 6e | merged | – |
| Attached files in a chat: picked, dropped or pasted, copied, and sent as paths | 8 | 6e | merged | 300 / 150 |
| Files that another app only promises when they are dropped, such as a mail or a photo | 8 | 6e | merged | – |
| Such a file dropped while Settings are open goes nowhere, as other files do | 8 | 6e | merged | – |
| QA with real windows: a mail and a photo dropped on a chat from their own apps, and one that its app only writes after the two minutes | 12 | Open | not begun: B, waits for a trial by hand on a Mac | – |
| QA with a real Clove, on a throwaway repository made for it: "Remove this clone, keep those made from it", and those are still whole afterwards | 12 | Open | not begun: A, waits for a trial by hand on a Mac | – |
| Notes for a coordinator that go with a message | 8 | 6e | merged | 100 / 60 |
| Settings: Integrations, Reviews and Appearance | 8 | 6e | merged | – |
| The look of T3 Code's theme, in the window and to pick under Appearance | 8 | 6e | merged | – |
| Canvases in the colours of T3 Code's theme | 8 | 6e | merged | – |
| B: two themes of ours, Blood and Hemo, light and dark, after the look of the Blood language's site | 8 | Open | merged | 59 / 20 |
| B: effects of Blood and Hemo: glow, serif titles, ink edges, halftone, a filling drop, rain, a sweep and a stamp, a creature; with a switch | 8 | Open | merged | – |
| The captain's avatar in every theme: the claw of the app's icon in 3D in the captain's panel, which shows how the captain is: ripped at work, folded up where there is none; the switch Effects turns it off | – | – | merged | – |
| The captain's crew beside it, one for each kind of work on the board: the Shipwright builds, the Lookout reviews and hunts bugs, the Bosun mends failed checks and conflicts, the Navigator plans and reads. The claw brings and takes them, four and a number at most, and a press opens the work | – | – | merged | – |
| Settings: the models | 8 | 6e | merged | – |
| Settings: where agents run | 8 | 6e | merged | – |
| Settings: what Rex still needs, line by line | 8 | 6e | merged | 112 / 94 |
| Hex, from the commit 04779963f on `main`: its switch in Settings → Integrations, off at first; how it stands there, and in the sidebar while it is on. Only Blood Hex, 4 and later: the one before it had another program. The tests cover each answer of its command line, that it is asked only while it is on, and that a dry run starts nothing | 8 | 6f | merged | 230 / 175 |
| Hex's MCP server in Claude Code, Codex and Antigravity, added and taken out only by the user's press, from the same commit. The tests cover each form an entry has, that all else in the file stays, the copy made first, links, files that can't be read, development builds, dry runs, and an agent that asks for it | 8 | 6f | merged | 230 / 305 |
| Dictation in a chat and in New Session. "Speech to text" in Settings → Voice says who listens, there and for the key that is held: macOS, whisper.cpp or MLX Audio on this Mac, or Hex, which also needs its own switch. The key and a box never have the microphone at once, and leaving the box ends it. With a program or Hex, Clawban records between the user's two presses, for 10 minutes at most, and that writes the file down; Blood Hex by `blood-hex --transcribe-wav`: it needn't run, and pastes nothing. The tests cover each answer Hex gives, where the text goes in, a box that is left meanwhile, a question that takes its place, after which what was said is in the draft, no microphone, and an agent that asks for it. Known gap: that Hex has no speech model shows only after the first dictation | 8 | 6f | merged | 236 / 279 |
| B: Settings show the entry of Hex's MCP server for other clients, to copy | 8 | Open | not begun: B, waits for somebody to take it | 10 / 5 |
| Settings: asking Claude, the last part | 8 | 6e | merged | – |
| Missions, with their questions | 8 | 6b | merged | 1,609 / 644 |
| A mission's workbench: its blueprint, and the rail with what it asks | 8 | 3c | merged | 452 / 313 |
| The claw that carries an answer to a mission's mate | 8 | 3c | merged | 250 / 60 |
| A: What is half written to a captain, a minion or a mission's mate goes along to the new one when the seat changes | 8 | 3c | merged | 40 / 40 |
| A: The chat of a card's agent whose thread is gone says so over its box: a new agent that gets what was typed, another thread, or Dismiss; and the same for a seat sends what was typed along | 8 | 3c | merged | 90 / 60 |
| A: A chat that couldn't be read says why, with Try Again, and doesn't stay at "Opening the chat" | 8 | 3c | merged | 30 / 30 |
| A: What an agent drew in a chat is shown in the window: its page or canvas as a card, taller or smaller, opened among the board's canvases, and what it says once the canvas is deleted | 8 | 3c | merged | 140 / 90 |
| A: An agent that waits with a question that can't be answered here: its chat says so, with the button that opens its own app | 8 | 3c | merged | 30 / 25 |
| A: Over the chat of a card's agent whose loop is paused: that it is stuck and why, with the button that lets it go on | 8 | 3c | merged | 35 / 30 |
| A: The pull requests of a card's agent over its chat, one as a link and more of them as a menu | 8 | 3c | merged | 40 / 25 |
| B: A run that failed says why in the chat, and not only that it failed | 8 | 3c | merged | – |
| B: While an agent works, how many messages wait for it, and what a message that waits is: by whom, and when it goes | 8 | 3c | merged | – |
| B: What the box of a chat hints at: that it waits for an answer, what Return and the other keys do, and that files go without words | 8 | 3c | merged | – |
| B: The card of a pull request while the pointer rests on its link in a chat | 8 | 3c | merged | – |
| B: A pull request's link in a chat, on the Mac and the phone: the start of the title in place of a bare number or address, and a small mark of its state behind the link | 8 | 6a | in part: on the Mac a number or a bare address has its title behind it, with [#882](https://github.com/sidpremkumar/clawban/pull/882). The mark of its state waits for somebody to take it, the phone for its connection to a Mac | – |
| Several questions of an agent at once: each has its choices and a field of its own, in the chats, the Inbox, the Bridge, on the card and the phone. Each answer goes to its own question, all go together once every question has one. In the Inbox, the Bridge and on the card a draft comes back whole | 8 | 6g | merged | 130 / 100 |
| B: A press with ⌘ on a link in a message names it in the box | 8 | 3c | merged | – |
| B: How full a chat is: the state of the handoff notes, which is when they were written, and whether by the one who is there | 8 | 3c | merged | – |
| B: The state of an agent in words over its chat | 8 | 3c | merged | – |
| B: What says that a new captain started and got the message | 8 | 3c | merged | – |
| B: What the Yard's bar says of its chat: its state, how full it is, and the button that opens it in its app | 8 | 6e | merged | – |
| The Shipping Yard: its list | 8 | 6e | merged | – |
| The Shipping Yard in the window, with its chats and the message board | 8 | 6e | merged | – |
| The Shipping Yard: the board's canvas beside the chats, and asking the captain for one | 8 | 6e | merged | – |
| The Shipping Yard: a finished mission's row says its goal while the pointer rests on it (B) | 8 | 6e | merged | – |
| The Bridge | 8 | 6f | merged | – |
| The Inbox: what waits, and the tray over the captain's chat | 8 | 6a | merged | – |
| The Inbox: the message board | 8 | 6a | merged | – |
| The Inbox: an item's full message as Markdown, with its links and code | 8 | 6a | merged | – |
| The Inbox in the app's window, the tab and the tray | 8 | 6a | merged | – |
| The Inbox: a message's words selected with the mouse, on the message board and in an item | 8 | 6a | merged | 60 / 30 |
| Canvases: a list of them with when each was made and changed, favorites first, one at a time open, their menus and sheets, also to link one to a board | 8 | 6h | merged | – |
| Canvases: what a page can use, which is the app's colours, styles, charts and diagrams | 8 | 6h | merged | – |
| Canvases: the page on show, with its board, its links, and a part of it quoted in the chat | 8 | 6h | merged | 330 / 200, with the next one |
| Canvases: the queries of the page on show, and the button that runs them again | 8 | 6h | merged |  |
| Canvases: in the window, in the board's place with the chat beside them, and beside a screen that asks for one | 8 | 6h | merged | 260 / 170 |
| Canvases: "Show the Captain's Canvas" and "Link Canvas…" in the board's toolbar | 8 | 6h | merged | 25 / 40 |
| Canvases: the page of an inbox item, in the Bridge | 8 | 6h | merged | 260 / 150 with the next one |
| Canvases: the page of an inbox item, in the Inbox, in the same frame | 8 | 6a | merged | – |
| Canvases: a page and a canvas in a chat, as the chat draws them; the window gives it their pages with the line under A above | 8 | 6h, 3b | merged | |
| Canvases: a canvas drawn by a Codex agent shows in the chat | 12 | 6h | not begun: waits for a recording of such a call | – |
| Canvases: pictures of a page, for the tools of agents | 8 | 6h | merged | 440 / 330 |
| The menu of the menu bar item and the import list say how an agent is as its card does, also while the state of a pull request isn't known | 8 | 6h | merged | – |
| The canvas beside a mission's decisions | 8 | 6h | merged | 150 / 50 |
| The card's page: its title, facts, due date with a calendar, notes and menu | 8 | 3c | merged | 1,965 / 550 for this and the next two, and 170 / 40 in step 2 |
| The card's page: its agent with the main button, and its pull requests | 8 | 3c | merged | |
| The card's page: starting an agent | 8 | 3c | merged | |
| The card's page: a half-typed secret goes with the page, the window and the engine, as in the chats | 8 | 3c | merged | with the lines above |
| The card's sheets for labels and for its thread | 8 | 3c | merged | |
| The card's sheet for a ticket in Linear | 8 | 3c | merged | 230 / 165 |
| The rows to pick a model from, for every screen that asks for one | 8 | 3c | merged | – |
| The rows to pick a project, a repository or a folder from | 8 | 6g | merged | 59 / 32 |
| The rows to pick labels from | 8 | 3c | merged | 45 / 20 |
| Board settings | 8 | 6g | merged | 1,900 / 600 |
| "Color columns by status" in Settings colors the columns and cards of the board | 8 | 6g | merged | 5 / 15 |
| A captain who has no place to work leads to the board's settings, from its panel | 8 | 6g | merged | 5 / 10 |
| Clove for a board in T3 Code: the switch in its settings, and why there is none: Clove isn't installed, or the repository's `t3.json` has a command of its own or can't be read | 8 | 6g | merged | 90 / 70 |
| Board settings say when a project's folder is no git repository, so that its agents work in the folder itself | 8 | 6g | merged | 15 / 15 |
| The settings for links say which of the apps aren't on this Mac | 8 | 6g | merged | 40 / 25 |
| Return in the search of Settings asks Claude when nothing was found, and Claude's first answer opens by itself | 8 | 6g | merged | 10 / 15 |
| A card at work has only its small sign and a quiet edge, so that one that waits for the user stands out; "Cards at work stand out" in Settings colors it whole, with a light round it | 8 | 6g | merged | 20 / 15 |
| Settings show all that is wrong with the engine, and "Check Again" tries to save Clawban's own files once more | 8 | 6g | merged | 45 / 40 |
| An address for a board's icon shows its picture before Save | 8 | 6g | merged | 90 / 60 |
| A board's settings don't open over New Session or the form for a new board | 8 | 6g | merged | 1 / 7 |
| One list says which addresses are Linear's, for the window and the engine | 8 | 6g | merged | – |
| A board's settings, New Session, the form for a new board and Getting Started don't open from the menu bar over a question such as Delete Board or Cancel Mission | 8 | 6f | merged | 5 / 15 |
| Settings: whether macOS lets Clawban notify, asking for it, and a test notification | 8 | 6f | merged | – |
| The board in the app's window: its cards as the engine has them, and what the user does with them goes to the engine | 8 | 3b | merged | – |
| The other screens in the app's window: the Bridge, Missions and Settings | 8 | 3b | merged | – |
| A card's page in the app's window, in the panel's place, with its sheets | 8 | 3c | merged | 510 / 510 |
| Why a card stays in its column, and where it goes next | 8 | 3c | merged | 90 / – |
| Days in words, such as "Tomorrow" and "5m ago" | 8 | 3c | merged | 50 / – |
| On a card's face: filed away, only on this Mac, and subtasks that were cancelled | 8 | 6a | merged | 15 / – |
| A card's menu has all that can be done with it: another board, hands-off, moving along with its agent, settling or bringing back, putting the turn aside, its ticket, its pull requests and another thread | 8 | 6a | merged | 110 / 90 |
| A card's sheets for labels, a ticket and a thread open from the board too, without its page | 8 | 6a | merged | 45 / 15 |
| On a card's face a press on the issue opens Linear and one on the parent shows that card, and an answer for an agent in Rex goes to Rex | 8 | 6a | merged | 45 / 30 |
| On a card's face: that it doesn't move along with its agent and why, the column Linear has it in, and that it isn't in Linear yet | 8 | 6a | merged | 50 / 60 |
| Sessions and issues come into a column from its own menu | 8 | 6a | merged | 30 / 30 |
| The agent's own app opens from the chat beside a pull request, from the search and from the line over the board, too | 8 | 6a | merged | 15 / 40 |
| The window without any board offers a new one, Getting Started, and Rex where only that is there | 8 | 6a | merged | 15 / 20 |
| One list says which files tell that a data folder isn't a new user's | 8 | 6a | merged | 25 / 35 |
| What to do about a failed agent shows when the pointer rests on its card | 8 | 6a | merged | 10 / 15 |
| A click with Command names a card in the message that is being written | 8 | 6a | merged | 10 / 10 |
| The folder an agent works in is shown in the Finder | 8 | 6a | merged | 5 / – |
| A column gets its usual colour back from its menu | 8 | 6a | merged | 10 / 5 |
| A column gets a colour of the user's own from its menu, with the picker of the board's settings | 8 | 6a | merged | 60 / 30 |
| A board is as far to the side as it was left, also after a restart | 8 | 6a | merged | 25 / 25 |
| A button on a card's face for its name and its column, without the menu | 8 | 6a | merged | 25 / 15 |
| Before a card is deleted, from the board or from its page, Clawban asks, and says what becomes of its ticket and its agent | 8 | 6a | merged | 45 / 60 |
| Create Linear Ticket pressed twice makes one ticket | 8 | 6a | merged | 5 / 30 |
| What is wrong with the board's services, over the board: Linear, or an app for agents that doesn't answer, with Start Rex | 8 | 6c | merged | 110 / 60 |
| Pull requests: the list of all, and the page of one to read | 8 | 6d | merged | 790 / 390 |
| Pull requests: the files as a tree, their diffs, and the threads on their lines, to read | 8 | 6d | merged | 400 / 140 |
| Pull requests: text of a diff can be selected and copied | 8 | 6d | merged | 40 / 15 |
| Pull requests: the user comments, replies to a thread, and resolves or reopens it | 8 | 6d | merged | 200 / 140 |
| Pull requests: the user comments on lines, and sends a review of the commit that was on show | 8 | 6d | merged | 280 / 240 |
| Pull requests: the user merges the commit that was on show, also as an admin with a press of its own | 8 | 6d | merged | 830 / 380, with the next one |
| Pull requests: the user asks for reviewers, runs failed checks again, and has the buttons they made themselves | 8 | 6d | merged |  |
| Pull requests: a review board's queue with its settings, and what was viewed | 8 | 3c | merged | 540 / 450 |
| B: The review bots whose open threads the queue counts can also be picked in the review board's own sheet, and the count calls them by their names, such as Bugbot | 8 | 3c | merged | 25 / 15 |
| Pull requests: a number or a link in the search of a review board's queue, or a number in the list of all, is looked up on GitHub (`Read.FindPull`), also when nobody asked the user to review it | F | – | merged | 330 / 200 |
| Pull requests: the chat beside the page | 8 | 6d | merged | 365 / 480 |
| The chat beside a pull request runs in T3 Code only, by design | 8 | 6a | merged | – |
| Pull requests: the rest of the page of one | 8 | 6d | merged | 200 / – |
| Pull requests: Try Again where a page or a list couldn't be read | 8 | 6d | merged | 40 / 30 |
| Pull requests: pictures of the pages for the tests | 8 | 6d | merged | – / 100 |
| Pull requests: once the page is in the window, unsent words (`PullScreen.has_draft`) are asked about before the page closes, before the app quits and before another pull request takes its place, with a test for each; and they are in the unsent work that is kept after a fault, as the inbox's are | 8 | 6d, with the page in the window | merged | 30 / 30 |
| In a list, the keys of a picked row that is scrolled out of sight: the shared part, and in the Bridge | 8 | 6f | merged | – |
| The same in the sheet for a captain's thread and in the board's lists of cards and pull requests; and the Bridge's picked row keeps the keyboard when the window gets narrow or wide | 8 | 6f | merged | – |
| The same in the lists of pull requests, and on a line of a diff, where the keyboard also stays while the page is read again | 8 | 6d | merged | 25 / 45 |
| Refresh in the board's list of pull requests asks GitHub again | 8 | 6d | merged | 15 / 5 |
| Pull requests: what a read of the pages found: titles in the notes to an agent are one line and cut, the line about threads opens the files, a check says why it waits, the header says what the reviews came to, a file's header names it in the chat, the arrows fold a folder, a copied link shows it, sizes and all labels in the lists, and a way to the board's settings | 8 | 6d | merged | 60 / 60 |
| B: a pull request can be right clicked where the user chooses which to review | 8 | 6d | merged | 20 / 10 |
| What the window asks for while it hears an answer goes out at once. Now it waits for the next event, so after Refresh the list of all pull requests stays on "Reading the pull requests" until then | 8 | 3b | merged | – |
| Why GitHub is silent, in the list of pull requests | 8 | 6d | merged | 20 / – |
| A pull request's link that is pasted names its card, also from the menu bar | 8 | 6f, with search | merged | 85 / 170 |
| Times on screen are renewed every minute, but not in a hidden window | 8 | 3b | merged | 15 / – |
| The captain's panel is a pane beside the board that is resized at its edge, with one width for all boards; it comes back as it was left, takes the board's place where there is no room for both, and what closes it | 8 | 3b | merged | 150 / – |
| `--demo`: made-up boards in a folder of their own, never in the folder of the installed app | 8 | 6a, with the program | merged | 136 / – |
| The first board of a new user, with its two hints | 6 | 6a | merged | – |
| The sheet for a new card, the board's counts with their popovers, and the filter by mission, also when the Missions screen asks for one mission's cards | 8 | 6a | merged | 265 / 85 |
| The question before a board is completed, with what will be settled and what is skipped | 8 | 6g | merged | 75 / 30 |
| Where a link opens, as the settings `links` say: Linear's pages and pull requests, in the browser, in an app or at the user's own address | 8 | 6g | merged | – |
| Pull requests: their pages and lists | 8 | 6d | merged | 3,000 / 889 |
| Quick add from the menu bar, with the board picked in it | 8 | 6e | merged | 234 / 152 |
| Threads that no card has, found by their titles: the engine's part | 8 | 6h | merged | – |
| Search, and what a new session's words are about already | 8 | 6f | merged | 966 / 191, with the next line |
| Import: Linear's issues, T3's sessions and Rex's panes: what the engine gives for it | 8 | 6f | merged | |
| Import: its window | 8 | 6f | merged | 532 / 282 |
| The search's section "Threads": T3's threads and Rex's panes that no card has, and which app couldn't be read | 8 | 6f | merged | – |
| The search and the import window in the app's window | 8 | 6f | merged | 260 / 235 |
| Pull requests: the list and the page of one in the app's window | 8 | 6d | merged | – |
| Getting Started and Diagnostics in the app's window, and the Bridge from the menu bar | 8 | 6f, after the search | merged | 140 / 150 |
| macOS is asked to allow notifications once by itself when the installed app first has its window up, or at a press in Settings or the tour; its settings are opened and a test is sent at a press | 8 | 6f | merged | 85 / 30 |
| Mended from the review of #727: only the board its own command made leads there, the search and the import open over no other sheet, and the lists of all sheets have the system's scroll bars | 8 | 6f | merged | 50 / 110 |
| Find Agent's keys open nothing over a sheet; only Settings, a board's settings and Getting Started make way for it. **Has to be in before anyone uses this on real data** | 8 | 6f | merged | 10 / 20 |
| ⌘V outside a field: a pull request's or issue's link goes to the one agent that has it, or into the search | 8 | 6f | merged | 45 / 35 |
| From the review of #743: what is pasted, and a thread or an agent that the search found, open in the app the agent runs in; what is pasted only when Settings say so | 8 | 6f | merged | 25 / 40 |
| From the review of #743: every list follows the system's scroll bars, also Diagnostics, the board's lists and a card's pull requests | 8 | 6f | merged | 5 / 15 |
| A: the mouse's own Back and Forward buttons go back and forward, as the tips of the two buttons say already | 8 | 3b | merged | – |
| A: a click on a notification about a card whose agent waits for the user, or is done and waits, opens the agent's chat; about any other card, its page | 8 | 6f | merged | 15 / 30 |
| A: a link to a mission opens the mission on its board | 8 | 6g | merged | – |
| A: a click on a notification about a mission opens the mission's chat, or its plan before it has started | 8 | 6f | merged | 5 / 15 |
| A: after a click on a notification, a bar over the board says what it was and who asked, until it is dismissed or the board is left, and the board scrolls to the card it is about and points at it | 8 | 6f | merged | 50 / 50 |
| B: opening what a notification is about takes the others that lead to the same place out of Notification Center | 8 | 6f | merged | 20 / 25 |
| B: macOS is asked to allow notifications by itself at the first start of the installed app, once its window is up and never after a no, so that the first one isn't lost to the question; a development build asks only at a press | 8 | 6f | merged | 5 / 10 |
| B: a canvas in a chat has the colours of the app's theme, T3 Code's among them, as it has in its tab | 8 | 6h | merged | 5 / 15 |
| B: the sidebar and the search show an agent as merged only once all its pull requests are known to be merged, as its card does | 8 | 6h | merged | 5 / 15 |
| B: a repository that is spelled in two ways is one group in the list of pull requests | 8 | 6h | merged | 5 / 10 |
| B: whoever opens another agent's chat by hand in the panel while an agent's place waits for the window counts as gone elsewhere, so they aren't taken away from it | 8 | 6h | merged | 5 / 10 |
| B: with no board at all, the window offers New Board and Getting Started, and Rex on a Mac that has Rex and no T3 Code | 8 | 6a | merged | – |
| B: Choose Image… in a board's settings opens the dialog for its icon | 8 | 6g | merged | – |
| B: Check Again in the settings has Clawban look at its own files once more | 8 | 6g | merged | – |
| B: where there are no boards yet, a copy of the boards of a Clawban from before can be chosen and imported, and the reason is said when it can't | 8 | 6g | not built: it would take only the very first app's `store.json`, and that import was decided against. Clawban changes nothing in such a folder and says which version to open once first | – |
| New Session: its sheet, from the prompt to the start | 8 | 6a | merged | – |
| New Session: in the window, with the form for a board beside it | 8 | 6a | merged | – |
| New Session and the form for a board: what is typed is there again after a fault, and the same card never starts twice | 8 | 6a | merged | 80 / 50 |
| Quick add: what is typed is there again after a fault, as in the chats | 8 | 6a | merged | – |
| The missions: an answer or a note that is half typed is there again after a fault, and after another board | 8 | 3c | merged | in the workbench's |
| New Session: skills after a slash, similar sessions and a pasted pull request, and its form for a board opened for a suggested project | 8 | 6a, with 6e's lists | merged | 350 / 150 for this and the next line |
| An agent opens in its own app: T3 Code, or the browser without it, and Rex | 8 | 6a | merged | – |
| A trial by hand: a press opens the thread in T3 Code, in the browser on a Mac without T3 Code, and the pane in Rex; without Rex.app the window says so | 12 | Open | not begun: A, waits for a trial by hand on a Mac | – |
| Linear's answer to a renewal of the sign-in gets lost on the way: what the user sees then, and whether signing in again mends it | 12 | Open | not begun: B, waits for a trial by hand on a Mac | – |
| New Session: files and pictures that go with the prompt | 8 | 6a | merged | – |
| A: when a board's agents run in T3 Code and it is installed but doesn't run, the window says so before anything else, with a button that opens T3 Code and one to go on without it. It goes by itself once T3 Code answers, and one missed answer, as at a restart, doesn't bring it up | 8 | 6a | merged | 100 / 155 |
| A picture as a board's icon: choosing one, its preview, and showing it wherever the icon is | 8 | 6g | merged | – |
| A board's icon that is an animated GIF moves | 8 | 6g | merged | – |
| New Session: the form for a board filled in for a suggested project | 8 | 6g | merged | – |
| New Session: the form for a board | 8 | 6g | merged | |
| Worktrees, with Sweep | 8 | 6g | merged | 170 / 70 for the screen |
| Worktrees: one press ticks every worktree that may go (B) | 8 | 6e | merged | – |
| Worktrees: each row says whether Clove or git made it, and which merged pull request lets it go (B) | 8 | 6e | merged | – |
| Mac notifications, what a click on one opens, the number in the Dock, and sounds | 8 | 6c | merged | 250 / 80 |
| The menu bar item with its popover | 8 | 6e | merged | 180 / 50 |
| Where a `clawban://` link and Back and Forward lead | 8 | 6c | merged | 120 / 40 |
| A `clawban://` link to a mission opens it on its board | 8 | 6g | merged | – |
| The length and the still picture of a video in a chat | 8 | 3b | merged | 80 / 25 |
| A: Files dropped anywhere on a chat go with the message, not only on its box, and the whole chat says so while they are over it | 8 | 3b | merged | 60 / 40 |
| A: The mouse's own back and forward buttons do what Back and Forward do | 8 | 3b | merged | 25 / 15 |
| A: Beside a pull request's page its chat takes only its own width. Now it gets half the room, with an empty strip on its right | 8 | 3b | merged | 5 / 15 |
| B: A file or picture that goes with a message shows what it is, a picture or a video opens when it is pressed, and has a button of its own that takes it out again. Now a press takes it out | 8 | 3b | merged | 60 / 30 |
| B: An empty comment box shows no scroll bar | 8 | 3b | merged | 2 / 5 |
| B: Beside a page, the counts over the list of pull requests stay on one line | 8 | 3b | merged | 5 / 5 |
| B: The first message of a chat beside a pull request keeps its distance from the line over it | 8 | 3b | merged | 3 / 5 |
| A: QA with real windows and a real mouse: the buttons in the window's top bar answer, dragging the bar moves the window, and two presses on it do what the system's settings say | 12 | 3b | not begun: A, waits for a trial by hand on a Mac | – |
| B: QA with real windows: into full screen and back, minimized, and closed and opened again, with what was typed still there and the window's own buttons in their place | 12 | 3b | not begun: B, waits for a trial by hand on a Mac | – |
| A: QA with a real window: while another window covers it, a board's change and an answer in a chat both arrive without a touch | 12 | 3b | not begun: A, waits for a trial by hand on a Mac | – |
| B: That a web playlist named `.mov` asks no server is what macOS does by itself, and no doing of the app: look at those cases of `picture_tests.m` again when a new macOS changes it | 12 | 3b | not begun: B, waits for a new macOS that changes it | – |
| The texts for a bug report and for a chat's debug text | 8 | 6e | merged | 100 / 30 |
| The log of pull request events for each coordinator, which a chat's debug text shows | 8 | 6e | merged | 60 / 20 |
| The debug text also has how each chat's run stands and how full it is, Rex's panes and hooks, and the mates of missions (B) | 8 | 6e | merged | – |
| Copy Debug Info also in the chats of agents and of missions' mates (B) | 8 | 6e | merged | – |
| The Getting Started tour, and Diagnostics | 8 | 6e | merged | 748 / 165 |
| Hangs of the window and slow frames are written to `logs/hangs.log` and `logs/perf.log` | 8 | 6e | merged | 277 / 162 |
| No other program on the Mac can read a secret while it is typed into a field of the app | 2 | 3b | merged | 55 / 100 |
| macOS and VoiceOver know a field for a secret as one (`AXSecureTextField`), which Blood can't say yet | 2 | Open | not begun: B, waits for Blood | – |
| A list scrolls also while the pointer is over a text field in it | 2 | 3c | merged | 50 / 30 |
| B: "Back to the captain" over an agent's chat leads to the captain's chat also when the Inbox or a canvas was open before | 8 | 3c | merged | 5 / 17 |
| A: a worktree stays when one of its folders is a repository of its own, also when that can't be found out or takes too long. The reason names the folder | 6 | 3c | merged | 14 / 61 |
| A: a page may copy only after the user's own press in it, and connects to nothing ahead of a click | 8 | 3c | merged | 31 / 73 |
| The window says what is wrong with the engine itself: boards or settings that can't be saved, messages that were given up, starts that failed, a disk that takes no notes. The engine lists it already | 8 | 6c | merged | 90 / 90 |
| What macOS draws in the window, such as menus and dialogs, is light or dark as the theme is | 8 | 6c | merged | 20 / 10 |
| **Needed before real data:** of the agents' files in `rex-state` and `rex-prompts` only our own are ever cleared, and a file with a byte that is no text counts as unread, both where it names pictures and in the list of the agents' tokens | 6 | 6c | merged | 15 / 40 |
| A file that iCloud takes away while Clawban runs counts as unread, not as gone, also for the settings an older Clawban may have written, for which sessions were restarted, and for the older app's unsent messages: nothing is saved over it, and what was taken over stays known. A first save makes no boards beside some that only iCloud has, and no backup in the place of one. **Has to be in before anyone uses this on real data** | 6 | 6c | merged | 8 / 120 |
| Every other file in the data folder that iCloud takes away while Clawban runs counts as unread too, and nothing waits for it: the boards before the first save, backups, handoffs, canvases, pictures, logs, Rex's state files and the file that names the engine's door. A first save over boards that only iCloud has is refused, and the window says why; boards that somebody else changed since the start are copied before it. **Has to be in before anyone uses this on real data** | 6 | 6c | merged | 15 / 221 |
| A start with the backup in the boards' place holds what waited in it: messages, missions, changes for Linear and the crew's upkeep. Settings lists it under "From Before", and it goes at the user's press | 6 | 6d | merged | 14 / 80 |
| A connection to T3 Code made in the older app is kept, and "Disconnect" ends it in both places. **Has to be in before anyone uses this on real data** | 5 | 6d | merged | 28 / 185 |
| Clawban open on two Macs over the same iCloud folder | 6 | – | not covered, on purpose | – |
| Boards of the earlier Clawban (`store.json`) are not taken over, neither from the folder nor from a copy that the user picks at the first start: this app imports nothing from there. Such a folder never counts as a new user's; the window says which version to open first | 10 | – | not built, for that reason | – |
| The iPhone app | 9 | 6b | merged | 4,413 / 2,291 |
| Rows of the missions, the Bridge and the chat go under each other where there is little room or large text | 9 | 6b | merged | 190 / 113 |
| The iPhone app's UIKit view, its build and the tests that touch the screen | 9 | 6b | merged | 660 / 180 |
| The iPhone app's build keeps what it needs of the TestFlight trial in `ios/app`; the trial is gone | 9 | 6b | merged | – |
| A finger that is taken away as the iPhone app goes to the background lets go of what it pressed | 9 | 6b | merged | – |
| The iPhone's Inbox has what waits on every board, answered in place, and leads to its card, board, mission or web page | 9 | 6b | merged | – |
| The iPhone shows the missions with their plans, runs and questions, and changes them | 9 | 6b | merged | – |
| The iPhone shows the chats with the captain and the missions' mates as the Mac does, with their questions, links and older entries | 9 | 6b | merged | – |
| The iPhone's keyboard types into Blood's own fields, also with an input method and for a secret | 9 | 6b | merged | – |
| In an empty field, words that an input method hasn't finished show in place of the hint, on the Mac and the iPhone | 9 | 6b | merged | 35 / 105 |
| The iPhone shows canvases, over the whole screen or beside the chat, with a box to ask for changes, and hands them on as a PDF; an item's page stands in the Inbox and in the tray | 9 | 6b | merged | – |
| The times on the iPhone go on while nothing else changes | 9 | 6b | merged | – |
| The body of a sheet scrolls where it is higher than its room, such as at the largest text or over a phone's keyboard; first those of the missions | 9 | 6b | merged | 40 / 50 |
| What memory each restart after a fault leaves behind on the iPhone is measured | 9 | 6b | merged | – |
| What wasn't sent on the iPhone is there again after a fault, in a file that is private from the start; a damaged one is said once and kept | 9 | 6b | merged | – |
| On the iPhone what a board's Inbox, its agents and its missions ask is answered in the tray over the captain's chat, which has the rest of the screen | 9 | 6b | merged | – |
| The iPhone has the message board of a board's Inbox, with a text box of UIKit's (B) | 9 | 6b | merged | – |
| The iPhone's boards are found by name and switched in a sheet, and Settings has one | 9 | 6b | merged | – |
| VoiceOver reads the iPhone app and works its controls | 9 | 6b | merged | – |
| What a captain's message is about stands under it on the iPhone as it is now, a mission, a question or a review, and is answered there (B) | 9 | 6b | merged | – |
| Each answer given on the iPhone looks first whether it is still asked, says so if not, and goes once: in the tray, the Inbox, a card and a mission (A) | 9 | 6b | merged | – |
| A card's chat on the iPhone has Markdown, links and older entries as the captain's has (A) | 9 | 6b | merged | – |
| A sheet on the iPhone goes away when it is pulled down (B) | 9 | 6b | merged | – |
| A finger that rests on a chat message on the iPhone selects its text, with handles at both ends and Apple's menu to copy it, all of it or the whole message as it was written; VoiceOver copies a message too (A) | 9 | Open | merged | 330 / 260 |
| A chat that can't be read on the iPhone says why and has Try Again (A) | 9 | 6b | merged | 15 / 25 |
| The line over the iPhone's text box says what the Mac's does: how a run ended, in red when it failed, and how many messages wait (B) | 9 | 6b | merged | – |
| Without an answer from Clawban the iPhone says so, keeps what it had read, and asks again by itself; a board that is gone makes way for the first there is | 9 | 6b | merged | 70 / 75 |
| In the largest text, and with long words, the iPhone's screens keep their bars, badges and text box whole | 9 | 6b | merged | 60 / 50 |
| On the iPhone a page may copy only after the user's own press in it, and an open page follows the text size (A) | 9 | 6b | merged | 45 / 35 |
| On the iPhone a card in hand stays that card when the board changes, and is let go when somebody else moved it; what is half written goes along to whoever has the card or the seat next, and to nobody else (A) | 9 | 3c | merged | 55 / 120 |
| The iPhone's buttons beside the clock begin where iOS says that a bar may, under the clock and the Dynamic Island (A) | 9 | 3c | merged | 55 / 35 |
| On the iPhone canvas pages stay offline, and open links only on a click (A) | 9 | 3c | merged | 35 / 10 |
| The iPhone app uses only functions from Apple's headers, and has its icon and all that Apple asks for in the build | 9 | 3c | merged | 85 / 95 |
| The iPhone's Settings have what can be set from the phone, in the place of the page that only says that the connection will be there | 9 | Open | not begun: A, waits for the connection to a Mac, below | – |
| An item of the iPhone's Inbox says its question once, and a card whose agent is done is a row, as in the captain's chat | 9 | Open | merged | – |
| On the iPhone a finger from the left edge goes one step back: out of a sheet, the canvas, the message board, a card or a mission | 9 | Open | merged | – |
| After a swipe the iPhone's board comes to rest with a column at the edge | 9 | Open | merged | – |
| On the iPhone what waits for something turns, as on the Mac: Core Animation turns it where Blood keeps its place | 9 | Open | merged | – |
| On the iPhone the board's name and the three places share one bar, controls are painted less high than the 44 points a finger presses, and Settings is at the foot of the boards | 9 | Open | merged | – |
| The iPhone has the Shipping Yard: what is next on a board, its chats, missions and agents, in a sheet over the captain's chat that a finger from the left edge brings too | 9 | Open | merged | – |
| On the iPhone a mission names over its box the cards that wait for the user, each a way to its chat | 9 | Open | merged | – |
| A card on the iPhone and its chat are one page, and a mission's stages are among its details, so that its chat has the room | 9 | Open | merged | – |
| The iPhone's connection to a Mac: the app shows made-up data, and Settings only says that the connection will be there | 9 | Open | not begun: A, waits for Sid, as [sign-off](sign-off.md#the-lines-that-were-left-on-the-builds-lists) says | – |
| The iPhone app is built with Xcode 27.1 or later, so that it reaches under the clock at the right, and is looked at there with a live activity running | 9 | Open | not begun: A, waits for Xcode 27.1 and a trial by hand | – |
| The iPhone app runs on a real phone and goes through TestFlight, which the user does | 9 | Open | in part: build 1.0.11 (4816) went to App Store Connect on 25 December 2026 ([run](https://github.com/sidpremkumar/clawban/actions/runs/51859643711)). A: waits for a trial on a real phone | – |
| New Session shows small pictures of the images that go with it, and opens images and videos on a press, as a chat does | 8 | 3b | merged | – |
| Updates, signing, and the switch to the new app | 10 | 3b | merged, and released to everybody as 0.1.4734 on 25 December 2026 | 1,513 / 1,317 |
| Taking the older app's place when its updater starts this one, and going back when this one doesn't come up | 10 | 6d | not built any more: release 0.1.4734 does it for every copy of the older app, and gets the next versions itself | – |
| How long the app takes until it is up after a takeover, in its real window, at rest and on a busy Mac: up to 0.9 seconds from the moment it is in its place, in ten rounds. Its limit is two minutes | 10 | 6d, in a lab round with a window | not built any more: release 0.1.4734 does it for every copy of the older app, and gets the next versions itself | – |
| Clawban stays in the background after an update that went in by itself, instead of coming to the front. **It does nothing until updates go in by themselves**, and none does without the user's press today | 10 | 6d | merged | in the row above |
| Whether macOS really leaves it in the back then. Sparkle's own helper opens the new app, and may bring it to the front whatever the app does. To be seen with a window before automatic installs are turned on | 12 | 6d | not begun: B, waits for a trial by hand on a Mac | – |
| Updates: the app looks for a new version, says so, and gets it when the user presses for it, after our own look at who signed it. No setting, stored value or feed puts one in without that press | 10 | 3b | merged | – |
| Updates: a feed that isn't signed with our key is never taken, however long that lasts. So if the key is ever lost, every copy has to be replaced by hand | 10 | 3b | merged | – |
| A program signed with the release's certificate takes its own Sparkle and refuses another one: seen on made-up test apps | 10 | 3b | merged. Two such apps were signed with that certificate on 24 December 2026 ([run](https://github.com/sidpremkumar/clawban/actions/runs/51657757597)) and tried on another Mac: the one with its own Sparkle loaded it, the other was refused | – |
| The engine of a release takes its own app and MCP server and nobody else's: `scripts/pack/signed.sh` has passed with programs signed ad hoc, and with the real certificate, before every beta | 10 | 3b | merged: the step "Whom the engine listens to" of the release job, which uploads nothing when it fails ([run](https://github.com/sidpremkumar/clawban/actions/runs/51876122217)) | – |
| Updates: the whole trial of `scripts/update/check.sh`, the kill between the unpacking and our look included, a build that is taken back while it waits for the app to quit, and a press while Sparkle is busy that leads all the way to the new version. On 24 December 2026 it ran in full on one Mac, behind the locked screen: all steps passed, the script's own verdict was STOP because of two lines it didn't know, read and judged by the captain. It has not run on the build Mac, and no step of `scripts/check.sh` runs it. Automatic installs stay off until it has passed there | 10 | Open | in part: A, waits for a run of that script on the build Mac | – |
| A: a restart, a logout or a shutdown of the Mac goes on by itself once Clawban is gone, and waits for the answer when Clawban asks about an unsent draft on a pull request: Quit lets it go on, and Keep Writing calls it off | 10 | 6h | merged | 60 / 35 |
| A: what is typed or pressed right before the app quits is with the engine first, which has up to five seconds for it. What the app doesn't hear to be saved by then is named at the next start | 8 | 6h | merged | 65 / 75 |
| A: after a fault the app opens again by itself, and when somebody ended it, by force too, it stays closed | 10 | 6h | merged | 20 / 20 |
| A: a start that doesn't get the data folder writes nothing in it, and unsent words are kept only in the folder that the app holds | 8 | 6h | merged | 10 / 35 |
| A quiet look, with nothing half done on the Mac, whether a real restart goes through with Clawban open: with its window open, and with only its item in the menu bar | 12 | Open, the user | not begun: B, waits for the user | – |
| B: Clawban opened again while the last one is still ending opens once that is gone. Today the press does nothing then | 10 | Open | not begun: B, waits for somebody to take it | – |
| B: going back to an older release after the newer one was withdrawn | 10 | 6h | not built, different on purpose: Clawban never goes back to an older build, and a withdrawn release is mended with a newer one | – |
| No Blood release build, and no update offered to anybody, before the full run has passed: an install that the user presses for takes the same path | 10 | Open | overtaken: 0.1.4734 went out on 25 December 2026. What still has to run is in the line of `scripts/update/check.sh` above | – |
| The packed app looks at macOS's input monitoring when it starts, and asks for nothing. That macOS itself does this, and nothing of ours, isn't proved: look at the packed app again | 12 | 3b | not begun: B, waits for a trial by hand on a Mac | – |
| Flow Overhaul: one page says what waits on the user, by board and with teammates' pull requests that are on no board counted once. The Bridge, the sidebar, the Dock and the menu bar count from it | F | S3 | merged: [#803](https://github.com/sidpremkumar/clawban/pull/803) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: a journal for each board of what was decided, proven, merged and what failed, with what the user has seen; a decision or a default can be taken back; what Workshop remembers for a board can be read, changed and forgotten | F | S3 | merged: [#803](https://github.com/sidpremkumar/clawban/pull/803) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: the app opens on Home, which says what needs the user, what the captain decided for them, what happened since they were last caught up and what still goes on. Only its button "Caught up" marks that as seen, and can be taken back. The sidebar has Home, Work, Reviews and the projects; the Bridge, the Workshop and the Shipping Yard are in the menus | F | S4 | merged: [#810](https://github.com/sidpremkumar/clawban/pull/810) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: "Caught up" on Home has the lines it is about sink: the list is the new one at once, and over the room that they leave their backings go down by 2 points and away in 135 ms, beneath whatever stands there now. "Undo" brings each back in its own place and its upper edge comes up in 145 ms, with nothing over its words. Lines out of sight, a window that changes its size and Reduce Motion have none of it, another press or another layout ends it, and nothing runs at rest | F | S10 | merged: [#860](https://github.com/sidpremkumar/clawban/pull/860) and [#863](https://github.com/sidpremkumar/clawban/pull/863) | – |
| Flow Overhaul: Work lists every project's tasks and missions in four states, Planned, In progress, Needs you and Done, or shows a project's own columns, whose drags still go to Linear. A task and a mission open the same page: the talk with whoever answers on the left, with its steps folded, and Result, Plan and Changes on the right, side by side from 1040 points and one at a time below that. A draft stays with whom it was written to. "I'll steer this one myself" is another name for what is stored as before | F | S5 | merged: [#816](https://github.com/sidpremkumar/clawban/pull/816) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: "Try it" on a task or a pull request shows the running app on its page, and one press gives it the whole window: it grows there from its place on the page in 210 ms over its own shadow, and goes back in 155 ms. A press on the way turns it round from where it is seen, and with Reduce Motion it is there at once. The page isn't loaded again on the way there or back, Esc leads back also while the page has the keyboard, and the place, the draft and the lines of the changes are as they were. Only the exact commit is shown: an app of another version, or of one that nobody knows, says "Check unavailable" and why, and can be started again. Workshop says in plain words what it does; its own terms are under Diagnostics | F | S7 | merged: [#822](https://github.com/sidpremkumar/clawban/pull/822) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: Compare (Shift Command M) opens from the shared divider: the version on the canvas stays where it is, and those beside it come out from beneath it in 175 ms, with a thin shadow at the divider that goes into the hairline. With three versions both dividers open together. No page is moved, scaled or tilted, the headers are level from the first frame, and with Reduce Motion it is there at once. A version whose server hasn't answered says that it loads, and one that can't be opened says so | F | S10 | merged: [#841](https://github.com/sidpremkumar/clawban/pull/841) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: the Time Strip (Shift Command E) has an axis with a tick at the start of each request that was measured, and a playhead over it. A press lifts its tab by 3 points in 75 ms and it goes along with the pointer in the same frame; what was picked stays marked meanwhile. A release near a start seats it there in 105 ms and picks that request; between two starts it says "No sample" and picks nothing, and Esc takes it back. A request without a measured start is never on the axis, and that is so for all that go to the World's own address, as its proxy reports no start; with none measured the strip is as before. With Reduce Motion it is up and seated at once | F | S10 | merged: [#844](https://github.com/sidpremkumar/clawban/pull/844) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: ⌘K opens the Clawban bar over every screen, Workshop too, in place of its palette. Return on a name goes there at once and Back leads to where the user was; a question is answered from the engine's pages and one project's memory, with the source, or with "I don't know"; what is to be done stands there with whom it is for until the user confirms it. Beside a box to write in it is a small button. The engine refuses whatever words alone propose: merges, deletes, plan approvals, keys, messages to agents and what goes to GitHub or Linear. | F | S8 | merged: [#825](https://github.com/sidpremkumar/clawban/pull/825) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Clawban bar assistant: "New card" stands in the bar's list and natural card/agent phrasings open an inline card draft with clickable board and column pickers, Add Card, and a Start Agent handoff into New Session from any screen. Freeform queries or unknown questions fall back on typed Return or button press to Claude Haiku (no tools, secret-scrubbed workspace summary, validated IDs, never auto-sent by voice), turning proposed actions into confirmable drafts | 8 | Flow Overhaul | merged: [#878](https://github.com/sidpremkumar/clawban/pull/878) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| Flow Overhaul: "What Clawban Knows" in Work shows what a project remembers: how the user likes it, what is decided, what works, what didn't, and what might be out of date with the reason. Each says where it comes from and leads there. It can be searched, edited in its place, and forgotten, which erases it from every file of the project's memory; what it came from stays. "Check again" also has Workshop look at the files it learned the repository from. Two projects on one repository see only their own | F | S9 | merged: [#832](https://github.com/sidpremkumar/clawban/pull/832) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: Getting Started is four beats that the user plays, first run or "Replay Tour" in ⌘K: hold `⌥` (or the key picked in Settings → Voice) and see it hear, approve a practice card and undo it, lift a practice app and Esc back, then pick a repo and set up what they like, Hex too. Home says what is quiet with the emblem and real numbers. The one vermilion light is only on what is live | F | S10 | merged: [#838](https://github.com/sidpremkumar/clawban/pull/838) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: Settings → Integrations and the last beat of Getting Started lead to the page of Blood Hex when it isn't on this Mac. Clawban installs nothing: Blood Hex is in no package manager yet | F | S10 | merged: [#866](https://github.com/sidpremkumar/clawban/pull/866) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Flow Overhaul: hold `⌥` and speak: either Option key, or only the right one or `fn`, as picked in Settings → Voice. Option with another key or a click stays a shortcut and nothing listens. The words come into the Clawban bar as a proposal, which only the user's own press carries out. macOS writes them down on this Mac and never sends them away; without its model or the permission the bar opens to type in and says why. A short word answers at once, and answers to what was spoken are read aloud. The user's own whisper.cpp, MLX Audio or Hex can do it instead, once they allowed that very copy | F | S10 | merged: [#827](https://github.com/sidpremkumar/clawban/pull/827) and [#854](https://github.com/sidpremkumar/clawban/pull/854), the choice of the key with [#859](https://github.com/sidpremkumar/clawban/pull/859) and [#863](https://github.com/sidpremkumar/clawban/pull/863) | – |
| Flow Overhaul: while the key is held a wave stands over the words and moves with the microphone, loudness and pitch, on the GPU. Once the key is up it falls flat under the words so far, and runs into the caret when all of them are there. It turns in a ring while the user's own program writes a recording down, and moves with the words that are read aloud. With Reduce Motion it is a line that stands still. Nothing of it runs once nobody speaks. | F | S11 | merged: [#830](https://github.com/sidpremkumar/clawban/pull/830) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Flow Overhaul: Reviews opens any pull request, with no review board and no task. The private chat about it and what goes to GitHub have their own places, badges and buttons, and each pull request keeps its own unsent words. A review shows its verdict, its comments and its commit before it goes out, and never goes out without that commit. After a push a comment follows its lines, or says that it is outdated | F | S6 | merged: [#821](https://github.com/sidpremkumar/clawban/pull/821) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Settings → Voice: the key that is held to speak (`voice.holdKey`: Option at first, Right Option, Right Command, Control, Control + Option or `fn`), read-only Hex Option collision detection with 1-click switch in Settings → Voice, the command bar and Getting Started, what turns speech into text and what reads aloud, each from a closed list, and never a command to run | 8 | Flow Overhaul | merged | 40 / 40 |
| Settings → Skill Packs: the user's own `SKILL.md` packs and those in a repository's `.claude/skills`, once the user trusts that repository, go into the prompt of every agent that starts | 8 | Flow Overhaul | merged | 330 / 230 |
| Settings → Provider quotas: what is left of Claude, Codex, Gemini and Cursor and when it comes back, read every three minutes in the engine from T3 Code or, when that knows nothing, an installed `codexbar` or `ai-usage-cli`. A badge beside the Clawban bar below 15 percent, ⌘K and the voice answer "how much quota do I have left?", and agents ask the read-only `clawban_usage`. No key or token is kept, shown or passed on | 8 | Flow Overhaul | merged: [#849](https://github.com/sidpremkumar/clawban/pull/849) and [#854](https://github.com/sidpremkumar/clawban/pull/854) | – |
| Settings → Provider quotas → Tokens used by board: what each board and each of its missions used today, in 7 and in 30 days, added up from T3 Code's own count for each turn. A thread counts once: under its card's mission, else on its board, and "Other" has those of no board. Also after its captain was replaced or its card deleted. What T3 Code doesn't say is "not known", as is any cost. Read at most every five minutes, only while the window is in sight; `clawban_usage` with `board` says the same | 8 | Flow Overhaul | in this PR | – |
| A quieter look in every theme: surfaces a step apart, lines between things at 4 to 7 percent, a press that shows on every control, and layers that fade in, or are there at once where a key opens them | 8 | Flow Overhaul | merged | 90 / 80 |
| Missions: the workbench in the Shipping Yard is a mission's one home, and Work's page of it opens it. On top stand the way back to the board, the mission's name with a menu of all the board's missions and what each is at, and its phase | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Missions: a board that shows one mission's cards says so on its own line, first and at every width: "Only" and the mission's name, how many cards are hidden, and one press that shows them all | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Missions: a mission can be marked as done from every phase. What is still open is listed first, nothing is deleted, and Reopen puts it back where it was | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Missions: in every state a mission says what goes on now and who is at it, and has at most one main button, the same in the workbench and in Work. Nothing asks for what is already under way | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Missions: "Mission settings" has what a mission can be set to in one place, and a board's settings have how new missions begin | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Missions: a node of a `clawban.diagram` may name a card with `card`. Its status then follows the card on the board, also where a filter hides it, and a press opens the card | F | Backlog 2 | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| A chat that wasn't on show for a while lets go of its box and of old entries, and opens with its words, its place and what was unfolded. macOS keeps none of its pictures decoded | 8 | Backlog 4 | merged | 55 / 65 |
| The Inbox and the canvases open in the board's place from the toolbar and leave the captain's chat open, with its draft and its place in the talk | 8 | Flow Overhaul | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| The toolbar in groups: what is only for the cards, what can take their place, New Session as its one main button, and the captain over its pane. A board without cards leads to New Session, too | 8 | Flow Overhaul | merged: [#865](https://github.com/sidpremkumar/clawban/pull/865) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Several pull requests as one icon have the colour of the one that is least far: draft, open, in the merge queue, merged; one that was closed counts only alone | 8 | Backlog 1 | merged | 25 / 25 |
| A card's title is typed in a box that grows with it and then scrolls: for a new card, for its name on the board, and on its page | 8 | Backlog 1 | merged | 110 / 90 |
| Where a board's agents work stands over the board only when that is another project or branch than usual | 8 | Backlog 1 | merged | 15 / 15 |
| A pull request that a chat names by its number has its title behind it | 8 | Backlog 1 | merged | 45 / 20 |
| An agent's approval is declined with a reason, on the card, in the chat, the Inbox and the Bridge | 8 | Backlog 1 | merged | 35 / 60 |
| A card without an agent, whose parent or a parent of that has one, says "With: " and that card with how its agent does, in place of Start; a press opens it. In review there is no Start on the card either. Its menu and its page still start one, with a word that the other agent may already do it | 8 | Backlog | merged: [#882](https://github.com/sidpremkumar/clawban/pull/882) | 75 / 120 |
| One Inbox: a board's Inbox has an item for everything on it that waits on the user, also a mission's question, plan or Continue, finished work to try or review, a failed agent and a pull request, each settled there or leading to its place. Its tab says the sidebar's number, and the captain points the user there instead of asking again in chat | 8 | One Inbox | merged: [#882](https://github.com/sidpremkumar/clawban/pull/882) | 260 / 120 |
| The board's list of its agents at work stands out on the board's line, and Home names each board with agents at work once, leading to that list | 8 | One Inbox | merged: [#882](https://github.com/sidpremkumar/clawban/pull/882) | 60 / 30 |
| Programmable Lifecycle Hooks: declarative per-repo `.clawban/hooks.json` (fail-closed validation, explicit repository trust) and per-board overrides for PR review flavors (`strict \| fast \| security \| design`), per-task token/cost budgets, and UI verification recipes; injected into card agent prompts, exposed via read-only `clawban_hooks` MCP tool, and surfaced/editable in Board Settings and Work card metadata | 8 | Open | merged: [#874](https://github.com/sidpremkumar/clawban/pull/874) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Agent personas: a name, a role, words for the agent, a default model and a medallion, kept in Settings with three to begin with (Architect, Reviewer, UI Craft). A card's start has a picker for them, `clawban_personas` lists them for every agent, and the crew's engine draws the medallion, which stands still unless its agent works | 8 | Open | merged: [#871](https://github.com/sidpremkumar/clawban/pull/871) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| UI checkpoints: an agent puts pictures of what it built on its card with `clawban_ui_checkpoint`, each with its verdict beside the mockup, and the card's page shows them in order | 8 | Open | merged: [#869](https://github.com/sidpremkumar/clawban/pull/869) | – |
| `clawban_navigate`: an agent shows the user a page of the app, at most once every 30 seconds. A user who is busy there is asked first, and nothing else is done | 8 | Open | merged: [#870](https://github.com/sidpremkumar/clawban/pull/870) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| ⌘K and the voice answer from what Memory and Workshop know of a board, and talking or Esc stops what is read aloud | 8 | Open | merged: [#870](https://github.com/sidpremkumar/clawban/pull/870) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Reviews load the pull requests in parts, 50 a repository at first, with "Load more", and have a filter for GitHub, a choice of whose reviews, and a switch that turns them off | 8 | Open | merged: [#873](https://github.com/sidpremkumar/clawban/pull/873) and [#882](https://github.com/sidpremkumar/clawban/pull/882) | – |
| Agent Topology Graph (`screens.graph`): native Blood vector hierarchy (Captain -> Minion & Mission Mates -> Worker Card Agents -> linked/delegated T3 Agent Threads) with hover/select lineage highlight, active/done filters, and pan/scroll — embedded directly in Home's "Still Going" right panel (standalone Graph sidebar tab & `⌘4` removed) | 8 | Flow Overhaul | merged: [#881](https://github.com/sidpremkumar/clawban/pull/881) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| ⌘K makes a card with its board and column picked in the bar, or hands the words to New Session. Words that nothing fits go to the user's own Claude Code with Return, never by voice and never with a secret in them, and what comes back is a draft that waits for a yes | 8 | Open | merged: [#878](https://github.com/sidpremkumar/clawban/pull/878) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| Workshop in the sidebar, and an agent that writes a missing recipe: "Set up with agent" starts it on the board of that repository, and the first start still waits for the user's yes | 8 | Open | merged: [#877](https://github.com/sidpremkumar/clawban/pull/877) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| The small Clawban button stands in the top bar, where it lies over nothing | 8 | Open | merged: [#875](https://github.com/sidpremkumar/clawban/pull/875) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| Agents ask with their app's own question tool, on cards and as captain, minion and mate, so that every question reaches the Inbox | 8 | Open | merged: [#876](https://github.com/sidpremkumar/clawban/pull/876) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| "Restart to Update" is in the menu only while an update waits | 8 | Open | merged: [#879](https://github.com/sidpremkumar/clawban/pull/879) and [#884](https://github.com/sidpremkumar/clawban/pull/884) | – |
| The Harbour Master: one chat beside the Bridge over all boards. It answers about any board, asks a captain (`clawban_ask_board_mate`) and hands captains work (`clawban_tell_captain`), held to tools that change nothing on a board; a board without a captain is the user's to man. Only the user's press on Start in its pane starts it, in the first board's project in T3 Code; not on the iPhone, and not in Rex | F | Harbour Master | merged: [#896](https://github.com/sidpremkumar/clawban/pull/896), its button with [#903](https://github.com/sidpremkumar/clawban/pull/903) | – |
| Deckhands: helpers that the user signs on in Board Settings, each with a name, a face drawn from it and instructions. When a card comes to its column, with or without a pull request and with a label if asked, its agent starts once for that arrival, also across a restart, and its runs show on the card. Switched off, it does nothing | 8 | Deckhands | merged: [#896](https://github.com/sidpremkumar/clawban/pull/896) | 780 / 540 |
| Home clear-to-calm transition: clearing the last Needs-You item parts the split-pane queue, divider and inspector desk (or sinks narrow cards) with a radial horizon pulse from the arriving Claw Mark, springs the "Nothing needs you" hero and "Zero fires." headline in with staggered motion, and plays an optical Metal claw ceremony (hoist-drop with open prongs clamping a cradled kanban core, flashing visor, sweeping dashed orbital ring, chromatic caustic shockwave, 3 cradle + 6 radial spark rays, diagonal softbox sheen, settling to 0 CPU at rest or calm vermilion breath and gentle hover while agents work); Reduce Motion and live resize cancel or settle cleanly | F | S10 | covered: `screens.home` + `mac` + `forge_tests.m` + `recess_tests.m` | – |
| Home "Still Going" right-panel graph & inline chat: clicking a board under "Still Going" on desktop Home opens that board's embedded Agent Topology Graph in Home's right panel (even when "Nothing needs you"), and clicking any seated Captain, Minion, Mission Mate, Worker, or T3 thread node opens its live chat inline in the right panel with a "Back to graph" button and Escape return, plus an "Open board" / "Open on board" escape hatch (narrow widths fall back to opening the board directly) | F | Flow Overhaul | covered: `screens.home` + `screens.graph` + `mac` | – |
| Home PR review description, images, on-demand Haiku summary & virtualized inline diff: PR reviews in Home's inbox show a collapsed description preview that expands into rendered Markdown, PR images pulled from the description and comments (`Read.PullPhotos`, cached in `renders/`, click to open in Preview, collapsed past 4 with GPU textures dropped on switch/leave/close), an on-demand "Summarize" button (`AppCommand.SummarizePull`, Claude Code Haiku with no tools, secret scrubbing, signed-image URL stripping, fencing, cached in memory per PR head), and a full-height virtualized inline Diff tab (`kit.Scroll` + lazy single-pass patch parsing, auto-folding past 1,500 lines, file filter, and collapse/expand controls) | F | Flow Overhaul | covered: `engine` + `screens.home` + `mac` | – |
| Window-wide text selection: any Blood text across Home (decision titles, context, options, PR details, checklists), Bridge, Card, Work, Missions, Review, Settings and dialogs can be highlighted by dragging, double-clicking a word, triple-clicking a paragraph, Shift+clicking to extend, or ⌘A while selected, and copied with ⌘C or right-click Copy, while buttons keep normal clicks and chat, inbox, text fields and draggable cards keep priority | 8 | Open | covered: `shell` (`select_tests.blood`) | – |
| Missions: when open stage pull requests wait for the user, the Now card (in the workbench, panel and Work) lists each waiting PR inline with stage tag, PR number, title, status cue and direct open action, overflowing past 5 into a scrollable popover (or Work's Changes tab), and folded missions keep the waiting count in reach | F | Open | covered: `data` + `screens.missions` + `screens.work` | – |
| PR review diff syntax highlighting (`kit.code`): both the Reviews PR diff (`screens.review`) and Home's inline PR diff inspector (`screens.home`) parse unified patches via Blood's `diff` package (`diff.patch_rows`) and syntax-highlight code lines via Blood's `syntax` package (`syntax.start` / `syntax.lex_line`), keeping old/new multiline lexer state separate per hunk, mapping tokens to Clawban's dark/light theme tones, wrapping long highlighted lines cleanly, and keeping prose files plain | F | Flow Overhaul | covered: `kit` (`code_tests.blood`) + `screens.review` + `screens.home` | – |
| Card Work-like view on Home & Boards (Work tab removed): the standalone Work sidebar tab and menu item are removed (`Reviews` moves to `⌘2`, "What Clawban Knows" remains reachable via `⌘K` and `clawban_navigate`); focusing a card from Home's "Still Going" graph opens the Work-like task view (Chat + Result / Plan / Changes) inline in Home's right panel with "Back to graph", and clicking a card on a board opens the same full-pane Work-like view over the board with "Back to board", keeping the existing Card details inspector one click away via a "Card details" toggle in the task header | F | Flow Overhaul | covered: `sidebar` + `screens.work` + `screens.command` + `mac` | – |
| First-class missions: `BoardsPage` carries compact open mission summaries (`BoardMission`) for every open board; the sidebar nests each board's open missions underneath it with phase/progress and waiting/working cues (click opens workbench, right-click offers Filter Board to Mission); Home surfaces a "Missions in Progress" section with live status, workbench click, and filtered-board quick action; and the board toolbar adds an independent Missions filter dropdown (All Missions / each open mission / No Mission) beside the text filter | F | Open | covered: `data` + `rules` + `sidebar` + `board` + `screens.board` + `screens.home` + `mac` | – |
| Missions, short first: long texts show their first sentence with "Show all", amendments, escapes and more than three criteria stand behind a one-line sum, and what waits for the user (amendments, a plan's approval, Continue, questions) comes before the rest, amendments in the timeline card. A long question in the Mac's chat scrolls over its answer field, and the missions give a chat that asks more room | F | Missions | covered: `screens.missions` + `chat` (`sync_tests.blood`) | – |
| Pull request merge queues across the app: PRs already in a merge queue no longer fire "PR ready for review" notifications, drop out of Needs You (Home, Bridge, Reviews, Dock), To Review, and Mission "waits for you", show "Queued" / "In merge queue" across board cards, Card, Work, Missions, Home, Reviews, and iPhone, and branches with a merge queue enabled (`isMergeQueueEnabled`) offer "Add to Merge Queue" (running `gh pr merge` without a strategy flag and marking the PR queued locally instead of merged, while admin bypass still merges directly) | 8 | Open | covered: `data` + `github` + `monitor` + `rules` + `engine` + `board` + `screens.home` + `screens.review` + `screens.card` + `screens.work` + `screens.command` + `ios` | – |
| Home Inbox Live Thread First & exact board chat routing: Needs-You items with a live agent or coordinator chat open straight into `DeskTab.Thread` (full scrollable `chat.Screen` above a collapsible, T3-style pinned answer/action bar with `Steer in chat`, `Dismiss`, `Discuss with captain`, `o` open shortcut, and `700pt` split threshold); Overview renders Markdown Inbox details with horizontal code scroll & Copy, embedded `InboxItem.html` pages, full agent messages even alongside question forms, and mission amendment details; jumping out from Home/Search/Bridge carries the item id and card so Inbox opens beside the right agent or minion chat (with `Inbox.reveal`), Captain clears stale `left.mission`, MissionMate unfolds its chat, and Gate opens Inbox beside Captain | F | Flow Overhaul | covered: `screens.home` + `screens.inbox` + `screens.sent` + `mac` | – |
| Paper Cuts MCP tools & two-pane Triage Desk (`screens.papercuts`): agents log project or Clawban friction via `clawban_report_papercut` (auto-filled board/project/mission/card/role/thread context, behavioral 4-tier severity `blocked \| misled \| slowed \| annoyed`, secret redaction before truncation, deduplication by distinct threads, and automatic reopening on recurrence), query with `clawban_list_papercuts`, and resolve/plan with `clawban_resolve_papercut` (dismissal restricted to user/interactive callers); persisted under `store.PAPERCUTS` in `clawban.bdb` and surfaced in a two-pane Paper Cuts triage desk in the sidebar, `⌘K`, Board menu, and `clawban_navigate` with 1-click Create Card (`local_only`, auto-tracking Planned → Fixed on merge/Done), Resolve, Won't fix, Undo (`⌘Z`), and privacy-safe Copy | F | Open | covered: `data` + `engine` + `tables` + `mcp` + `mcp.tools` + `sidebar` + `screens.papercuts` + `screens.command` + `mac` | – |
| Linear V1: unread actionable Linear notifications (`@mentions`, comment replies, direct assignments, triage pings — excluding firehose status-change chatter) surface in Home Power Inbox with inline reply (`commentCreate` + auto-mark-read), Mark Read, Snooze (2h / Tomorrow), Archive, Open in Linear, and 1-click Send to Board / Dive in & Start Agent (optimistic removal with restore + error toast on failure), alongside a dedicated **My Linear** sidebar view + `⌘K` jump showing open assigned Linear issues outside synced boards (with State/Priority grouping, search, Show on boards toggle, recent comments, inline reply, and 1-click Dive in) that degrades cleanly with zero errors when Linear isn't connected | F | Linear V1 | covered: `data` + `outside` + `linear` + `rules` + `engine` + `sidebar` + `screens.home` + `screens.linear` + `screens.command` + `mac` | – |

## Known limits

- A move of an issue that Linear didn't answer in time, and carries out later, can land after a newer one of the same issue.
