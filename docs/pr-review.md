# PR review boards

A board can be a **PR review board**: a code review inbox in the style of GitHub's own pull request page, with a chat
about the open PR. Turn it on in Board Settings ("Review pull requests on this board"), in the board's ⋯ menu ("Use as a
PR Review Board"), or when creating a board. It works on an existing board: the cards stay, and the toolbar's
Review / Cards switch moves between the two views. Turning it off leaves the cards as they were.

## What it shows

- **Queue (left).** GitHub searches (default: `review-requested:@me`, editable in the sliders menu) plus PRs added by link.
  A PR's number (`27731`, `#27731`, `web-app#27731`) or link in the search is looked up on GitHub, whoever is asked to review it: a pasted link
  opens at once, and an open PR joins the queue. A bare number is looked for in the repos that the queue and your boards know.
  PRs you wrote stay out unless you added them by link (or turn on "Also show PRs I wrote" in the settings). Grouped by repo:
  click a repo to fold it, or its eye to hide the whole repo (a "hidden repos" link at the bottom brings them back). Each row
  has the author's avatar, the CI state, the review decision, the comment count and the PR's labels. The queue is read again
  every minute.
- **PR (middle).** Title, state, branches, labels and requested reviewers; the CI checks (each CheckRun *and* each legacy
  commit status, required ones marked, failing ones first, "Rerun failed" on Actions jobs), refreshed every 20 s while the
  PR is open. The **Conversation** tab renders the description as markdown (tables, code, HTML, and pictures that open in
  a zoom view; private `user-attachments` pictures load through the signed addresses in GitHub's own HTML rendering) and the
  comments and reviews with avatars. The **Files** tab has the file tree (folders that hold one folder run together, a
  filter, "viewed" ticks) and a unified diff with the review threads inline.
- **Review bar.** Comment on a line (hover the gutter, shift-click to extend over several lines): "Comment Now" posts it,
  "Add to Review" queues it. Review → Approve / Request changes / Comment sends one review with every queued comment.
  Replying to and resolving threads work in place. Merge is two clicks (the first arms it), the arrow picks the method,
  and when the rules block the merge but you may bypass them it turns red and says "admin". Buttons of your own (shell
  commands with `{url}`, `{number}` and `{repo}`) can sit in the bar; add them in the sliders menu.
- **Chat (right).** A T3 thread per PR, started with the title, description, changed files and open threads, and told
  to be read-only. It needs the board linked to a T3 Code project. **⌘-click** a PR, a file, a diff line, a comment or a
  check anywhere in the view and it lands in the message box (`⌘` shows "Click to add to the chat").

## How it works

Everything goes through the signed-in `gh` (no token of Clawban's own): GraphQL for the queue, the PR, its checks and its
threads, REST for the files (only REST has the patches, 100 a page, five pages) and for posting line comments and
reviews. In `blood/`: `data/` (the data), `github/` (the calls) and `screens/review/`.

To see it without touching real data: the tests in `blood/screens/review/` have made-up pull requests.

## Not yet

Syntax highlighting, split diffs, mermaid diagrams in descriptions, a worktree at the PR's head for the chat, and
clickable `path:line` citations in the chat.

## Chat and review buddies

The chat column never starts anything on its own. With no chat chosen it asks: keep going with a review buddy, make a new
one, or start a chat just for the open PR (its prompt buttons send the PR to T3 with your question).

A **review buddy** is a named T3 thread (with an emoji) you keep for a whole project's reviews instead of a thread per PR.
It follows you from PR to PR and also works with no PR open: just talk to it. Creating one only names the chat; it reviews
nothing. "Bring it into this chat" puts a link to the open PR in the message box (you press send), so one buddy can discuss
many PRs and a PR can come up in many buddies. Buddies are listed in the queue sidebar; the chat column's ⋯ menu switches
between a PR's own chat and any buddy. Removing a buddy only forgets it here: its T3 thread stays in T3 Code.

### Asking another board's captain or a mission's mate

Type `@` in the chat's message box and a few letters of another board, one of its canvases, its captain or a mission's
mate: the picker offers them next to cards and missions. A board's **captain** is its own thread (`@captain-of-<board>`),
a **mate** belongs to one open mission (`@mate-of-<mission>`). They insert:

| You pick | The message gets |
| --- | --- |
| a captain | `[Captain: Name](clawban://board/<board id>/mate)` |
| a mission's mate | `[Mate: Title](clawban://mission/<mission id>)` |
| a board | `[Board: Name](clawban://board/<id>)` |
| a canvas | `[Canvas: Title](clawban://canvas/<board id>/<canvas id>)` |

**⌘-click** does the same without typing: ⌘-click a board in the sidebar (or a mission link) while a PR review board is on
show and its captain (or the mission's mate) lands in the chat instead of switching boards. Boards or missions with no
thread yet can't be asked, so they aren't offered.

The review agent is told how to use the links: it calls `clawban_ask_board_mate` with `board` (the id from a captain or
board link) or `mission` (the id from a mate link; `board` is optional then) and a `question` that says what it is deciding
and links the PR. Clawban sends the question, framed as coming from the review agent, waits up to about 90 seconds for the
next reply, and hands it back to the agent in the same thread, wrapped as untrusted text, so the agent can ask and confirm
before it tells you. If no answer comes in time the question is still delivered and the answer lands in that chat. Rex
captains and mates can't be read back from here, so the agent is told to look in their chat. For a linked canvas the agent
reads it with `clawban_canvas_get` (the canvas link alone is enough). Only chats with you can ask: cards, minions, captains
and mates don't get the tool. (The tool's name still says "mate" for the board's thread; that is the old name.)

## Reviewers

Under the labels, every reviewer is a chip: asked (clock), approved, asked for changes, or commented. Click a chip to
re-request a review (or ask again), remove a pending request, or open the profile. The plus asks someone new: pick from
the people who can review in that repo, or type a GitHub login and press return.

## Files tab

All the changed files scroll in one column, like GitHub's review: each file is a card whose header folds it. Files start
unfolded from the top until about 1,500 lines, so a huge PR doesn't build everything at once; the rest open on click.
Clicking a file in the tree opens it and scrolls to it. "Viewed" on a file folds it (unticking opens it); the circle on a
folder row marks every file under it viewed, or clears them when all already are. The chat column's left edge drags to resize
it (double-click resets), and the width is kept.

## The PR Review section

The sidebar has a "PR Review" section under Boards for everyone. It holds two boards, each made with one click:
**Needs My Review** (PRs people asked you to review) and **My PRs** (your own open PRs, with CI, reviewers and comments).
They are the same review view with different searches. A review board made earlier moves into the section on its own: the
first one that reads review requests becomes Needs My Review, the first that reads only your own PRs becomes My PRs, and its
name, cards, searches and chats stay as they were. A PR you have a chat about (its own thread, or one a buddy discussed)
shows a chat bubble in the queue and rises above the other PRs in its repo.

## Keeping the queue the way you want it

- **Only open PRs.** Merged and closed PRs never show in the queue, even when a search or a pin still finds them.
- **Repo order.** Drag a repo heading to move it (a line shows where it lands), or right-click it: Move to Top, Move Up/Down, Reset Repo Order to A to Z. Your order is kept; repos that show up later follow A to Z.
- **Folds are kept.** A repo you fold stays folded next time, per board.
- **Updates are flagged.** A PR that changed since you last looked (or is new) is bold with a dot, rises within its repo, and its repo heading says "n updated". Opening it clears the flag. The first read flags nothing. The queue is read every 45 seconds and the last read is cached on disk (`Application Support/Clawban/PRQueue`), so a board opens with its PRs at once.
- **Retire a buddy.** A buddy's ⋯ menu has Retire This Buddy: it leaves the lists and pickers but keeps its thread; "Retired" in the sidebar brings it back.
- **Linear links.** "Add a PR" also takes a `linear.app/<workspace>/review/…` link. Linear builds that slug from the PR's title, so Clawban searches GitHub for those words and keeps the PR whose title makes the same slug.

## Review bar buttons

Settings → Review bar buttons. A button runs a shell command (login shell, five-minute limit) for the open PR, with a spinner of its own and a banner with the exit status and the tail of the output. Fill-ins, quoted for you: `{url} {number} {repo} {owner} {name} {head} {base} {title}`, or Donzo's `$PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE`. Pick an icon from the menu. The list is kept once per Mac, so "Needs My Review" and "My PRs" share it; a board's older list is used until you save.
