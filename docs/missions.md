# Missions (design)

Status: v1 is built (see "Built so far" below). This doc captures the design and
the mockups. The mockups are drawn on
top of real screenshots of the app, so they use the real layout and colors.

Videos: [missions-quick.mp4](missions/missions-quick.mp4) (28 s, the plan-first
flow) and the older [missions-explainer.mp4](missions/missions-explainer.mp4),
which predates it.

## The problem

A board has one captain thread, and one thread has one context window. A big job
such as the security audit fills it, and the captain starts to lose track. A thread
that can't hold a big job can't follow it up either: nothing owns the
follow-up, so it depends on the captain remembering.

## The idea: a mission is a slice of the board

The captain belongs to a board, so a mission belongs to a board too. A mission is
a goal plus a set of that board's cards. It is done when its cards are done.
There is no separate checklist: the board's real progress is the mission's
progress.

A mission has:

- **Phase**: Plan, Approve, Build or Closing checks.
- **Goal**: one sentence.
- **Cards**: the board's cards that make up the work. The captain can add cards to
  the board for the mission as it goes. A card belongs to at most one mission.
- **Waiting on**: what the mission is blocked on (a PR review, an answer from
  you). Clawban watches this and wakes the captain when it changes.
- **Decisions**: numbered (D1, D2, ...), each tagged *owner decision* (your
  words) or *agent default*. The captain reads them first, every time. Untagged
  assumptions go to open questions, never into the plan.
- **Closing checks**: the performance and bug sweeps that must pass before the
  mission is done.
- **Autonomy**: how much the captain may do without asking.
- **A thread in the captain chat**: where you talk to the captain about this mission,
  and where its updates and questions show up.
- **A canvas for notes**: each mission is linked to its own Clawban canvas,
  the same kind boards link today. The captain keeps its working notes there as it
  goes (goal, waiting on, decisions, what it tried, activity log), and you can
  read or edit it. You see it as the mission's header and its Details; the captain
  resumes from it after a switch.

## In the chat: one line, and a canvas for the plan

The selected mission sits above the captain chat as one line: phase, title,
progress, the mission's canvas and Show on board. Its chevron folds the
mission's cards away (remembered per board); folded, the one thing it needs
from the user stays in reach (Review plan, Continue S<n>), and decisions the
captain asks always show. Unfolded it adds the goal, the stage list, and a Details
disclosure (decisions, assumptions, how it runs, Linear sync).

The big picture lives on the mission's canvas: the captain publishes it with
`clawban_canvas_publish {mission}` once planning starts and keeps it current
(goal, a diagram of the stages, decisions, assumptions, where each stage
stands). A mission without one shows **Make canvas**, which asks the captain for it.

The **Board chat** has the same thing in the Shipping Yard: the board's own canvas
(the newest favorite that isn't a mission's plan, else the newest) sits beside
the chat, with when it was last drawn and **Ask captain to refresh**. The captain keeps
it current after every `[Clawban]` event (captain instructions v23); a board without one
shows **Make canvas**. The button in the header hides it (remembered per board).

## Linear: milestones are missions

A board already links to a Linear project, and Linear milestones live inside
projects. So a Linear milestone maps to a mission, and the milestone's issues
are the mission's cards. Boards without Linear still get missions, made by the
captain from the board's own cards, and nothing about a mission ever needs Linear.

**Mirroring is opt-in, per mission.** A mission writes nothing to Linear until
the user turns on **Sync to Linear** under its header's Details (off by default, also for
missions saved before the switch existed). A board without Linear shows no
switch; a Linear board without a project shows "Pick a Linear project for this
board to sync missions". Turning it off stops syncing and leaves the milestone
in Linear as it is. The captain is told the switch exists, and not to manage it.

What syncs, once on and the mission has reached Build (or Checks or Done):

- The mission gets a milestone in the board's project, named after its title
  with its goal as the description. Title and goal sync both ways, field by
  field: Linear's change is taken unless the mission changed that field too,
  in which case the mission wins and is pushed.
- Its cards' issues are put in the milestone: an edited card carries it on its
  next push, and other cards are moved by a small separate call (one failure
  ends that loop until the next pass). A card taken out of the mission is taken
  out of the milestone.
- Moving an issue to another synced mission's milestone in Linear moves the
  card to that mission; taking it out of the mission's milestone takes the card
  out of the mission. A new issue in a synced milestone arrives in its mission.
  Milestones no mission mirrors are never imported.
  A move in Linear to a milestone no mission mirrors also takes the card out of
  its mission. A card with unpushed local edits keeps its mission, and its issue
  is put back in the mission's milestone (local wins, as for every field).
- A milestone deleted in Linear turns sync off for that mission, with a note in
  its header ("The Linear milestone was deleted, so sync was turned off.").

What never syncs: the phase, stages, checks, decisions, plan and notes stay in
Clawban. A milestone error never fails the board's sync; it shows in the
board's sync status until the next clean pass. Demo runs never reach Linear.

## How a mission runs: plan first, then build

This copies the workflow Joi built and uses day to day (`system-design`,
`autoplan`, `specToProvenPR` in
[jthorare/agentic-workflow](https://github.com/jthorare/agentic-workflow)):
build a big plan, grill it, then build autonomously. A mission has four phases.

1. **Plan.** You talk to the board's captain. When a job is big, it offers a
   mission (`clawban_start_mission`, shown as a confirm card). Nothing is built.
   The captain asks one decision at a time, with background, a concrete example
   and options, and records each answer in your words as **D1, D2, ...**. Every
   number or rule it has to assume is tagged **agent default** and listed as an
   open question until you decide it. No cards exist yet.
2. **Approve.** Five reviews run on the plan in parallel (product,
   architecture, design, developer experience, security) and merge into one
   verdict (PASS, NEEDS_WORK, BLOCKED) that names where the lenses disagree.
   You approve the plan. **Only then are the cards created**, one per stage.
3. **Build.** One PR per card. Each card's agent proves the change in the
   running app before it opens its PR; green tests alone don't count. The
   mission stops at each stage or runs on, per its autonomy setting, and always
   stops for you to merge.
4. **Closing checks.** A performance sweep and a bug sweep. They are checks,
   not PRs. The mission is done when its cards are done **and** both pass.

![The captain proposes a mission](missions/mate-proposes.png)

![Planning: one decision at a time, agent defaults kept apart](missions/mate-plan.png)

![Approve: the review verdict, the stages, the closing checks](missions/mate-approve.png)

**Autonomy** is asked once, up front, as in Joi's `specToProvenPR`: *pause after
each stage* (a checkpoint per PR, the default) or *run to the end* (the
autonomous contract). Merging, and anything outward-facing, is always your call.

**When the build finds something new.** Tanner asked how you stay in the loop as
things are uncovered. Beyond the per-stage checkpoint, a finding that shows the
plan is wrong (not a style or error-path issue) stops the card and sends the
mission back to Plan: the captain asks you the new decision in the thread, and the
mission shows "Plan" again until you answer. Blocking questions never run on a
guessed default, even under "run to the end".

A mission can start from a Linear project or milestone. Its decisions, plan and
notes sync to a Linear document so teammates can read them (see open questions).

## Missions live in the captain chat

The captain chat is where you spend most of your time, so that is where missions
live. Each mission gets its own mate: a T3 thread started when you press Start
planning, with only that mission in its context. The board's captain stays the
overview: it keeps track of every mission and the rest of the board, and talks
with you about anything else while a mission is running.

A mission's tab shows that mission's own chat, not the board captain's:

- **A compact header you can fold**: the goal, the phase, the mission's cards
  as status chips and how many are done, the autonomy setting, and Pause and
  Details. Details opens the decisions and the full activity log. The plan
  itself lives on the mission's canvas.
- **Updates as quiet rows**: a card moving column, a PR merging, an agent
  failing. They go to the mission's mate, not the board's.
- **Questions as cards you answer in place**: a question names the card it
  blocks and offers the likely answers as buttons, plus Reply. Your answer
  unblocks the captain and is saved as a decision if it is one.
  Answering by typing in the chat works too: Clawban reminds the captain which
  cards still wait, and it records your words (`clawban_update_mission
  {decided}`), which clears the card.
- **A composer tied to the mission**, so whatever you type goes to its captain.

### The message board

What you answer in one place counts everywhere: an answer to a card's agent, an Inbox item, a mission's question or a mate's own
prompt also goes to the board's captain, who then doesn't ask you the same again. Approvals and secrets don't.

The captain and the mates talk through a message board per board. A mission's mate posts status,
hand-offs and questions for the board's captain with `clawban_post_to_board`; the
board's captain writes to a mission's mate with `clawban_tell_mission_mate`. The
board's captain hears how missions are going from the board, not from every card
event. The "Crew" chip opens the board, where you read what the captain and the mates
said and can message any of them.

The panel's **Inbox** tab (next to Chat, Minion and Canvas) holds what waits on
you: agents blocked on an answer, then the minion's decisions, actions and FYIs.
Its second page, "Message board", is the same board as the "Crew" chip, so it
is reachable from any tab, with or without missions. `clawban://board/<id>/inbox`
and the next bar's "N in the inbox" open this tab.

### Missions from before mission mates

Missions started on an older build have no captain of their own. They load as
they were and keep going to the board's captain until you open their tab, which
hands the mission to a new mate of its own (briefed with the mission's state).
While that runs the tab says "handing off…"; if the start fails it says "with
board captain" and tries again the next time you open the tab, a few minutes
later.

### When a mission ends

A mission's mate is settled 10 minutes after the mission finishes or is
cancelled, so a last question can still be answered. Completing a board settles
the mates of its open missions too, and reopening the board brings them back.

### Cancelling a mission

A proposed mission is turned down with **Not now** on its proposal card. Once
planning has started (Plan, Approve, Build or Checks), **Cancel mission…** is in
the context menu of the mission's tab (docked panel) or row (Shipping Yard), and
in the "…" menu at the end of its header (the docked panel's mission header and
the Shipping Yard workbench's). It asks first, in a small sheet:

- What cancelling does: the mission closes and its tab goes away, its cards stay
  on the board without a mission, and its mate is told to stop.
- How many agents are still running and how many PRs are open on its cards.
  Cancelling leaves them alone: nothing is stopped, closed or merged.
- **Delete N unstarted cards**, on by default, shown only when there are some.
  A card is unstarted when no agent was ever attached to it (so no branch or
  worktree), it has no PR, it isn't hands-off and it isn't in Done
  (`Missions.isUnstarted`). Every other card stays. Deleting a card synced with
  Linear archives its issue, as Delete does.

Confirming sets the mission to Cancelled, drops its open questions, rejects any
pending amendment and takes every card out of it, frozen stage cards too:
cancelling is the user's act, so the rule that a mate can't detach a frozen
stage card without an amendment doesn't apply. The mission's mate (or the
board's captain, for a mission without one) gets `Missions.cancelledMessage`,
which names the kept cards whose agent is still running so it can tell you.
The board filter is cleared and, if the chat showed the mission, the Board tab
is selected. A mission mirrored to a Linear milestone stops pulling: issues in
its milestone no longer join it, while the push still takes the released cards
out of the milestone. Cancelling is only
in the app: no MCP tool cancels a mission, and a cancelled mission can't be
reopened.

### What a click opens

Clicking a mission, in the sidebar or as a tab, opens the captain on that
mission's thread. It does not open an agent. Agents stay per card: each card's
agent is its own T3 thread, which the captain starts and retries. You reach a
card's agent from the card, or from "Open in T3" on an update row in the
thread.

### Shipping Yard

The Shipping Yard is the captain's full-window view (it was called the "full view"). Open it from the
**Shipping Yard** button in the board's toolbar, the shipping-box button in the docked captain panel's header, or
**⌥⌘Y**; the same button, **Board**, **Show board** or Esc goes back to the board. The toolbar button shows how
many things wait on you (for example "Shipping Yard · 3", in amber), so it's worth a look from the board.

- **Left (collapsible)**: what to do next, then the captain's threads.
  - **Up next**: the one thing that waits on you, as a button that opens it: "Answer 2 questions" on a
    mission, "Approve the plan", or a card's agent that failed, needs input or handed the work back. "+N more"
    counts the rest. With nothing waiting it says "Nothing waits on you" and how many missions are shipping.
  - Board chat, the Crew message board, each open mission (the ones waiting on you first) with its progress and
    "asks" / "approve" badge, then the board's agents and recently done missions. Section headers show counts.
    Board and Missions are always open, and so are the groups that need you (Failed, Needs Input, Your Turn, To
    Review). With the Captain, Running, Waiting in Background, Recently Finished and Recently done fold behind a
    chevron; the chat on show keeps its own group open.
- Selecting an open mission opens its **workbench** split studio:
  - **Blueprint pane**: a compact decision lock strip (`D1 ✓`, `D2 ✓`, …, active `D# ●`, assumptions, and mission settings) over the mission's full-height live canvas (or a structured goal/decisions draft with a button to draw one).
  - **Action rail (resizable)**: one focused decision at a time with full-width stacked option rows (`1`–`4` keyboard shortcuts, `(Recommended)` badge, collapsible long context), or the Approve / Build / Checks card, plus a collapsible Mission Mate chat drawer at the bottom (which shows compact 1-line blueprint pills instead of duplicating the canvas).
  - **Claw delivery**: locking a decision or approving the plan dispatches a tagged crate from the option button to the **Captain Bay** in the workbench header using the gantry claw (`CarryingClaw` + `DentedCardShape` + `DoneSpark`).

The order of "Up next" is `ShippingYard.nextSteps`: mission questions, then plans to approve, then cards in
the board's own "needs you" order (failed, needs input, your turn).

![Shipping Yard: the captain chat, with missions as threads](missions/mate-home.png)

### Docked beside the board

With the board open, the captain panel has a tab per mission at the top. Picking
a mission's tab also filters the board to that mission's cards: the rest fade
back, and the status row says how many of the mission's cards are done. The
board's sidebar lists the same missions, and clicking one opens its tab.

![Docked: a mission tab, with the board filtered to its cards](missions/mate-docked.png)

## Switching

Each mission has its own mate, so switching is just picking a tab: the board
filters to that mission's cards and nothing is handed over, so several missions
can run at once. Only a mission still run by the board's captain (one from before
mission mates whose hand-off failed) gets the old switch, where the board's
captain saves where the last mission stands and reads the next one's canvas.

![Switching missions](missions/switching.png)

## Decisions made

- **A mission is a slice of its board**: a goal and a set of the board's cards.
  Done when its cards are done.
- **Linear milestones map to missions**, with their issues as the cards, only
  for missions the user opts in.
- **Plan first, then build** (from Joi's workflow): decisions, then an
  approved plan, then cards. The captain starts missions, with a confirm card.
- **Missions live in the captain chat.** Each mission's tab is its own mate's
  chat, with a compact header and its questions answered in place. The plan is
  on the canvas. The board and the canvas are views of the same mission, not
  separate places you have to go.
- **One mate per mission, plus the board's captain.** A mission's mate starts at
  Start planning and is settled 10 minutes after the mission ends. The board's
  captain is the overview; the captain and mates talk through the board's message board. Missions
  from older builds are handed to their own mate on first tab open.
- **Cancelling releases the cards** (decided 22 Dec 2026): the user is asked
  each time, with "Delete unstarted cards" on by default. Cards with an agent,
  a branch or a PR, hands-off cards and Done cards are never deleted; they stay
  on the board without a mission. Agents and PRs are left alone.
- **Ask first by default**: pause after each stage. Merging and anything outward-facing is always the
  user's call, whatever the autonomy setting is.

## Inbox

A mission's questions appear in its thread first, and the thread gets an "asks"
badge. They are asked where you are looking, too: the Board tab's chat shows
each open mission's next waiting decision as the same card, named by its
mission, with Open mission to jump to its chat. Answering it there goes to the
mission's own mate, exactly as on the mission's tab. If you answer in your own
words in the board's chat instead, the board's captain hears which decisions wait
(`Missions.boardQuestionsNote`), records the answer with `clawban_update_mission
{mission, decided}`, and Clawban passes it on to the mission's mate. They also go to the inbox the app already has, with the mission named on
each item; answering in either place answers both. A finished mission files an item there too, with a link to
its canvas.

### Answered somewhere else

You shouldn't be asked twice for something you already answered. Whenever your
words reach a thread, Clawban passes along what's still open, so the thread
that heard you can clear it:

- **To a card's agent** (typed in T3, or sent from Clawban, or an answer to
  the agent's question): the minion (or the card's mission mate) hears your
  message with the Inbox decisions and actions about that card, and withdraws
  or resolves the ones it settles. A hands-off card still tells the minion,
  only about its items.
- **In a mission mate's chat**: your message carries the board's open
  decisions and actions (the mission's own cards first) and the mission's
  question cards still waiting; the mission mate resolves what you answered.
- **In the board captain's chat**: the same, for the decisions it already has,
  plus every mission's question cards still waiting; one it records is passed
  on to that mission's mate.

While that happens an item's notification waits (10 minutes after you last
wrote about it), and once an item is resolved anywhere its notification is
taken out of Notification Center.

## Your Turn: what to do, and a nudge

The sidebar's "Your Turn" group only says an agent finished and handed the work back (`Board.awaitsUser`). The mission
and its captain say what to do about it (`YourTurnFocus`):

- In the captain view, cards of missions come first, in mission order, then the rest; within each, the longest wait first.
  A mission's row shows "N waiting" while any of its cards waits.
- A row's second line is the stage ("S3"), the summary of the captain's open decision or action about the card, and how
  long it has waited. With no ask yet it says "waiting for the captain's summary". The finish event tells the captain to make
  that summary the one concrete thing the person does next.
- The person gets their own macOS notification once a card has waited the chosen time (Settings → Notifications:
  2, 4 (default), 8 or 24 hours) since the captain's ask, or the agent's finish when there is none, then daily, three at
  most per wait, for up to a week. It stops when the agent runs again, the item is resolved or taken to the captain
  (`discussedAt`, `userSpokeAt`), or the card moves to Done. Hands-off cards are left alone. What was sent is kept on the
  agent (`CardAgent.reminder`). This is separate from `Nudger`, which only raises the wait with the captain.

## Wake-ups

Clawban already polls PRs and watches threads, so the wake-up reuses that: when
a card of the live mission changes column, its PR merges or gets a review, or a
milestone moves, Clawban sends the captain an update, the way `clawban_watch_pr`
does today.

## Risks

- A captain running unattended can do the wrong thing for hours. The default stays
  on "ask first", and every action the captain takes on its own is logged on the
  canvas.
- Resuming from a canvas is only as good as the canvas. The captain has to write
  state as it goes, not only when it pauses.
- Held events can pile up on a long-paused mission. Cap them and say so on the
  mission when they overflow.
- A captain that proposes missions too eagerly is noise. "Not now" should teach it
  to back off for that board.

## Built so far

Steps 1 to 4 below are built (branch `missions-v1`): the mission model on a
board, `clawban_start_mission` with the proposal card, the planning thread
(`clawban_mission_ask` decision cards, numbered D1, D2, ..., and agent defaults
kept apart via `clawban_update_mission`), and mission tabs in the docked captain
panel, with clean switching (picking a tab tells the captain).

Step 3, Approve, is built in a first form. The captain submits the plan with
`clawban_submit_plan` (a summary and stages, each a full card brief; thin
briefs are refused, and it waits until no decision is pending). Clawban asks
the board's minion to vet it cold with `clawban_review_plan`, which reads the
whole plan and then records one verdict (PASS, NEEDS WORK, BLOCKED) with
findings; the captain hears it. Without a minion the captain vets it itself. The
user sees an approve card: the plan, the verdict and findings, the stages
S1..Sn, the closing checks and how many things are still assumed. **Approve**
makes one card per stage in To Do, linked to the mission, and moves it to
Build; the captain is told the card ids, how far to build before stopping, that
each PR needs proof in the running app, and never to merge. **Keep planning** (with an optional note) sends it back to Plan with its stages kept. Every `clawban_submit_plan`
increments `plan_revision`; `clawban_review_plan` returns `plan_revision`, stage `deps`, `write_scopes`, `scoping`,
and `acceptance` alongside briefs, and accepts structured 5-lens verdicts (`product`, `architecture`, `design`,
`devex`, `security`), optional cross-lens `disagreements` (max 10), and matching `plan_revision` (rejecting stale
reviews cleanly; legacy flat `{verdict, summary, findings}` stays compatible). `effectiveVerdict` takes the max
severity (`blocked > needs_work > pass`) across overall `verdict` and every lens. On minion boards, primary Approve
waits for the current `plan_revision`'s review to complete while offering an explicit **Approve anyway** override
when review is pending or missing; a BLOCKED effective verdict always disables Approve.

Step 7, Build, is built in a first form. Stage briefs must carry a **Proof**
section (steps to run in the app, what to see, a screenshot path) or
`clawban_submit_plan` refuses them. Each stage's status comes from its card
(not started, agent working, PR open, merged). A stage's agent is told to put
its proof in the PR description under a `## Proof` heading, and Clawban takes it
from there: when the PR poll reads a PR, the first section headed Proof, Proof
of work, Verification, Verified or Screenshots (any level, any case; up to the
next heading of the same or a higher level, headings inside code blocks and
HTML comments ignored, capped at 1500 characters, links kept as written) fills
the stage's proof when it has none, and is taken again while that proof came
from the PR and the section's text changes. If the section is later removed or
emptied, the proof already taken is kept. Proof the captain records with
`clawban_stage_proof` (for a PR without the section) always wins and is never
replaced by the PR; recording again also replaces one taken from the PR.
Capture runs only in Build and reads only the PR description the poll already
fetched: it is the agent's own claim, trusted like the captain's, and Clawban
takes no screenshots and runs nothing itself. The checkpoint note says when the
proof was taken from the PR description, and the captain's mission info marks it
(`proof_source: pr`). The Build card in the mission tray lists S1..Sn with
status, proof ("proof", "proof · from PR", or "no proof"; a click shows the
whole text) and PR number. By default (`Mission.stackPrs`, on by default and
configurable per mission in Mission settings or per board under New missions),
dependent stages with a single unmerged prerequisite tip **stack on that open
non-draft PR's branch** once its agent finishes instead of waiting for the PR
to merge: Clawban cuts the child worktree from the parent PR's branch
automatically and tells the agent to open its PR targeting that branch. When a
stage depends on 2+ unmerged PRs (a diamond join), it waits until at most 1
remains unmerged so it can stack cleanly (or a coordinator can pass an explicit
`base_branch` on `clawban_start_agent`). Under *pause after each stage*, stages
unlock for Continue as soon as their own prerequisites deliver rather than
blocking on unrelated slow siblings in the same wave, and pressing Continue
starts ready stages immediately (stacked) without waiting for merges. Turning
**Stack PRs** off restores strict merge-gated waves. A mission whose staged PRs land on
an integration branch names it with `clawban_update_mission` `base_branch`
(`Mission.baseBranch`): its cards then start their worktrees from that branch
instead of the board's base branch (empty clears it). Clawban tells the captain once per
stage when its PR is up (record proof if missing, tell the user). With *pause
after each stage* the captain then stops, the Build card offers **Continue to S<n>**
once prerequisites are up, and Continue starts ready stages right away (or waits
on a merge when stacking is off or a diamond join still has 2+ unmerged PRs).
With *run to the end* the captain is told once when dependent stages can stack
or their prerequisites merge and starts them right away. When every stage is merged the mission
moves to Checks and the captain is told once. Merging is never automated. If the
build shows the plan is wrong, the captain stops the card and asks a new decision
with `clawban_mission_ask`; the stepper shows Plan and the Build card says
"Waiting on your decision" until it is answered. The demo's Screens menu has a mission in
Build (S1 merged with proof taken from its PR, S2 with its PR open and no
proof, S3 not started).

**Closing checks.** When every stage is merged the mission moves to Checks and
each check (performance sweep, bug sweep) is pending. Clawban sends the board's
minion (the captain when there is no minion) one request, once, and marks both
running; a failed send is tried again on the next poll without duplicates. The
request lists the goal, the user's decisions, each stage with its card, PR and
proof, and what each sweep means: the performance sweep looks at the merged
PRs for regressions (main-thread work, extra redraws, repeated network or disk
work, unbounded lists, memory) and measures in the running app where it can; the
bug sweep reads every PR's diff together for bugs, edge cases, error paths and
how the stages fit, and runs the tests. They are checks, not PRs: they never
open, merge or push anything. The runner calls `clawban_check_result` (minion or
captain only; Checks phase only): with just `mission` it returns everything the
sweeps need, then once per check with `check`, `result` (pass or fail),
`summary` and `findings`. The captain hears each result a minion records. When both
pass the mission is done and the captain is told once to say so in the chat; the
tab goes away, so that message is the user's confirmation. A failed check tells the captain to start fixing right away: fix work is new cards the captain adds with
`clawban_add_cards`, attaches with `clawban_update_mission` add_cards, and starts with `clawban_start_agent`, while
merging them stays the user's call. The Checks card shows each check's state
(Running…, PASS, FAIL, TIMED OUT), summary, findings and who ran it, and shows an in-progress Fixing banner (plus any attached fix cards) while findings are being fixed. Once every fix card merges, Clawban automatically clears both results and starts a fresh sweep round. **Run checks again** and **Finish anyway** (with a
confirmation) live in the header's **Mission actions** menu; **Run checks again** also appears on the card when a sweep times out after 20 minutes. The Screens menu also has one in Checks (stages merged, performance
passed with two findings, bug sweep failed with three).

**Board filter and Shipping Yard.** In a mission's header in the captain panel, **Show on
board** makes the board show only that mission's cards; the status row under the
toolbar then shows a chip "Mission: <title> · N cards, D done" and its ✕ (or
**Showing on board** in the header) turns the filter off. The filter follows you
when you switch to another mission's tab; the Board tab, or the mission
finishing or being cancelled, clears it. The **Shipping Yard** (see above) covers
the board with the captain: the toolbar's Shipping Yard button, ⌥⌘Y or the docked
panel's shipping-box button open it. Esc (also from the composer), **Show board**,
the header button, the Shipping Yard button again or the toolbar Captain button go
back to the board with the docked panel as it was.

**Linear milestones (opt-in).** Built as described under "Linear" above: the
**Sync to Linear** switch in the mission header, the milestone made and kept in
step by the board's Linear sync (before the card push), cards following their
issues' milestones, and the deleted-milestone note. Cards remember their issue's
last known milestone (`CardLinear.milestoneID`). The GraphQL path is checked by
tests against a fake server; the MCP tool names it uses (`list_milestones`,
`save_milestone`, `save_issue` with `milestone`) are unverified against Linear's
MCP server, so an MCP reply it can't read is treated as unknown, never as a
deleted milestone or a cleared issue.

The captain prompt teaches all of it (since v15, structured 5-lens review in v28; `INSTRUCTIONS` in
`blood/data/command.blood` has the version now). Not built yet: starting
a mission from an existing Linear project or milestone. Proof capture is built in the form above: from the PR description's
Proof section only, with no screenshots or app runs of Clawban's own. `blood/scripts/samples/missions.blood` has
made-up missions, for the tests of the screens.

A mission's one home is its workbench in the Shipping Yard; Work's page of a mission opens it. `data/now.blood` alone says
what goes on in each state, who is at it and which main button there is, if any; `data/now_tests.blood` lists the states.
The user can mark a mission as done from any phase: the sheet lists what is still open, nothing is deleted, and Reopen puts
it back into the phase it was in (`doneFrom`). "Mission settings" has its options, and a board's settings have how new
missions begin. A node of the canvas's diagram names its card with `card`, and its status then follows the board.

## Suggested first version

1. Mission model per board: goal, phase, decisions (tagged), cards, autonomy.
2. `clawban_start_mission` and the confirm card; the planning thread with
   decision cards answered in place.
3. Approve step: the five-lens review, then creating the cards.
4. Mission threads in the captain chat: tabs when docked, a pinned header with
   the phase, updates as rows.
5. The Shipping Yard, and filtering the board to one mission.
6. The canvas behind each thread, written by the captain, and the switch.
7. Build: proof before each PR, pause per stage, wake-ups on PR changes.
8. Closing checks (built), then Linear milestone sync (built, opt-in).

Not in the first version: mission templates, mate-to-mate handoffs between
boards, parallel live missions. Later, from Joi's workflow: a check that two
cards that aren't ordered don't write the same files (so a mission's cards can
run in parallel), and a token and time budget per card.

## Open questions

- Should a card be able to belong to two missions? This doc says no.
- When a Linear milestone gains an issue, does the card join the mission on its
  own, or does the captain ask?
- Should the Shipping Yard be the default when you open a board that has missions,
  or should the board stay the default?
- Where should the mission live for teammates: a Linear project (Joi), a
  milestone (Tanner), or either? The plan and decisions would sync there so it
  works for more than one person.
- **Mission mates and the message board** (now built, see "The message
  board"): should mission mates be able to talk to each other directly, not
  only through the board's captain? And how much of the board should a human see
  by default?
