# PR review boards

A board can be a **PR review board**: a code review inbox in the style of GitHub's own pull request page, with a chat
about the open PR. Turn it on in Board Settings ("Review pull requests on this board"), in the board's ⋯ menu ("Use as a
PR Review Board"), or when creating a board. It works on an existing board: the cards stay, and the toolbar's
Review / Cards switch moves between the two views. Turning it off leaves the cards as they were.

## What it shows

- **Queue (left).** GitHub searches (default: `review-requested:@me`, editable in the sliders menu) plus PRs added by link.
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
reviews. `Models/PRReview.swift` (data and parsing), `Services/PRReviewClient.swift` (the calls),
`Services/PRReviewModel.swift` (live state), `Services/PRDiff.swift` (patch rows and the file tree),
`Services/PRBody.swift` (description blocks) and `Views/PR*.swift`. A board is a review board when `Board.review` is set.

Try it without touching real data: `open Clawban.app --args -demo -demo-review` (needs `gh` signed in).

## Not yet

Syntax highlighting, split diffs, mermaid diagrams in descriptions, a worktree at the PR's head for the chat, and
clickable `path:line` citations in the chat.

## Review buddies

A review buddy is a named T3 thread (with an emoji) you keep for a whole project's reviews instead of starting a thread per PR.
Make one from the chat column's ⋯ menu → New Review Buddy…, or switch between "this PR's own thread" and any buddy in the same menu.
Buddies are listed under "Review buddies" in the queue sidebar; click one to talk to it.

- A buddy can be attached to many PRs, and a PR can have several buddies. Attaching sends the buddy a one-time message with the PR's
  description, files and open threads; "Attach" appears above the chat when the buddy hasn't seen the open PR.
- Detach, or remove a buddy from the board, from the ⋯ menu. Removing only forgets it here: the T3 thread stays in T3 Code.
