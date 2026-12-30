# Releasing

**Merging or pushing to `main` publishes a beta.** Copies opted in to beta updates (Settings → Updates → Beta
updates, off by default) offer it within 30 min. **Merging a PR labelled `release` also releases it to everyone.**

No switch has to be on for it. How to stop it: ["Stopping releases"](#stopping-releases).

This page is the Mac app (`blood/`). The iPhone app ships to TestFlight from its own workflow: `docs/ios.md`.

## Two tracks

| Track | Who | Gets | Feed |
|---|---|---|---|
| Beta | copies with *Beta updates* on | every build of `main` | `releases/download/beta-feed/appcast.xml` |
| Stable | everyone else (the default) | builds promoted to a release | `releases/latest/download/appcast.xml` |

Copies of the two earlier apps update into this one too: ["Copies of the earlier apps"](#copies-of-the-earlier-apps).

- Every build is a GitHub **prerelease** (`v0.1.<commit count>`). GitHub never makes a prerelease "latest", so the
  stable feed doesn't see it. The rolling prerelease `beta-feed` holds a copy of the newest build's feed; don't delete
  it. The notes are written by `blood/pack/notes.sh`.
- **Promoting** turns the newest beta's prerelease into the latest release. Nothing is rebuilt: stable
  copies get the same zip beta copies already have, and the notes are [a short text by hand](#the-text-of-a-release). `appcast.xml` is signed as a whole, so with its new notes it is signed once more: **releasing needs the update key too**.
- Turning beta off keeps the current build until a release passes it. No copy ever goes back to an older build.

## Releasing to everyone

Any of these promotes the newest beta on the next run of the release job:

- Label the PR **`release`** before merging it.
- A commit pushed straight to `main` with a `Release: stable` line in its message.
  This is also the way to release a PR you forgot to label before merging.

If the labelled PR changed the app, its own build is published first and then released. If it didn't (docs only),
the newest existing beta is released. Check with `./scripts/ci-promote-plan.sh -v`.
So a docs-only PR labelled `release` is the way to just bump stable to the newest beta without building anything.

### The text of a release

What a release says of itself, in the update window and on GitHub, is written by hand in `blood/pack/release.txt`. Betas need none: theirs list their commits.

```
After v0.1.4734
- A line for each thing that is new, in words for whoever uses the app.
- Another one.
```

- The first line names the release that is the latest one now: `gh release view --repo sidpremkumar/clawban --json tagName --jq .tagName`. The number of the new
  one isn't known before the merge. Each line below it begins with `- `.
- **When**: once it is decided that a release comes, in the PR that gets the label `release`, or in one merged before it. The file can stay after the
  release. It then names an older one, so it can't be used again, and the next text takes its place.
- Without a text, or with one for another release, `promote.sh` says so and stops before it changes anything. A beta that the same run built is out by
  then, and stays a beta. The label waits: merge a PR with the text, and that run releases.
- The text alone builds no beta and no iPhone app.

## What happens on a push to main

Everything runs on the self-hosted runner `clawban-build-mac` on Sid's Mac. Nothing uses GitHub-hosted runners.

Before the merge, `.github/workflows/ci.yml` runs as much of `blood/scripts/check.sh` on the PR as its change needs, and nothing when it changes
neither `blood/` nor what its tests read beside it. Blood comes from
`blood/pack/toolchain.sh`. For the checks (`scripts/ci-bundle.sh`, in `ci.yml` and `slow.yml`) it goes into a folder that stays,
`~/Library/Caches/clawban-blood-kept/bloods/blood-HASH`, one for each `toolchain.sh` and `package.lock`, made by one run at a
time: Blood keeps the verdicts of tests by where it is, and from a new folder each run no test was ever reused. A run holds the one it takes shared
(`blood-HASH.using`) to its end; one that no run took for 7 days goes, and where room is short `space.sh` gives up those that no run holds. The
release and iPhone jobs fetch theirs into a folder that the run removes at its end, with all that was built. Before that it looks whether the disk has room.
The archive it fetched, checked against its sum each time, and the packages, which Blood checks against `package.lock` itself, stay in
`~/Library/Caches/clawban-blood-kept/toolchain` for the next run: that takes about 2 s in place of about 20.
A check of PRs begins from a copy (`cp -c`) of main's own Blood database, which only main fills: `slow.yml` first runs `check.sh --keep` (check,
lint, the build and all tests) from a copy of it, and when all of that passes, what it leaves takes the place of what was kept, in
`~/Library/Caches/clawban-blood-kept`, one at a time and in one step (`take` and `keep` in `blood/scripts/facts.py`). A check writes nothing there,
so what a PR leaves reaches no other PR. Blood reuses a test only when nothing it reaches changed, and never one that reads files, starts programs
or asks the system (`HostEffectful`), nor where it can't prove the native code it links; those always run. Of another Blood, macOS build, clang,
SDK or processor (the same that the proofs below hang on), or when it isn't whole, too big (16 GB) or there is too little room beside it, a check
begins from nothing. Where a job finds less room than it needs, `space.sh` first gives up what is kept.
A PR's check from that copy also leaves out the tests that reach exactly the code that main's green run had: beside what is kept lie the cones
of all its tests (what each reaches, as `blood test --list --json` names it). Only those whose cone isn't one of them run, new ones too, and the log
and the PR's result count the others ("left out, as the same code as main's green run of ..."). So that also those that read files or start
programs, which Blood never reuses, aren't run again for nothing. When in doubt, all that the PR reaches runs: nothing kept, a cone that can't be read
or listed, or a change of a native file, a `package.blood`, `workspace.blood` or `package.lock`, anything under `blood/` that isn't Blood code but `blood/docs/`, `blood/AGENTS.md` and `blood/PLAN.md` (`TEXT` in `facts.py`: no test reads them, and a test looks that what Blood code reads is in `READS`, which has none of them), or
anything outside it but docs (`whole_why` in `facts.py`). Main's fill runs all tests, and once a day from nothing. The line of the database in
the log says whether the cones came with it, and that of the tests what was left out or why all run. The tests that run are asked for with the
files of main's run and `-k NAME --exact` (Blood refuses over 500 named tests, and with main's files its check goes on from main's). The tests
run in three groups side by side, each with a database of its own. Blood makes one test program of at most 512 tests, one after the other, and each takes about as long
as all that its tests reach: so `mac`, which has more, is in two parts, by its test files, in two groups (`PARTS` in `grouped.py`). Which package goes
to which group is split by measured times, so that the three end together as tests come: main's fill asks Blood how long each test took
(`--slowest`) and shares each group's time out among its packages (`test-times.json`). Only a fill from nothing, once in 20 hours, splits them anew by
those times, as it makes the databases anew anyway. Every other check keeps the groups that the databases were made with (`groups.json`, which
goes with them in what is kept, offered and adopted), so that no package lands in a database that has none of its verdicts. A new package goes to
the group that takes least.

A PR doesn't wait for main's fill, but for one that is overdue (below): `slow.yml`'s keeping, its cones and the slow steps after them give way at once to a PR's check that wants the
place, also when they hold it already, and also a fill from nothing that isn't overdue. As a PR's check with both runners taken never gets so far as to ask for the
place, keeping and the cones also look on GitHub, at once and every 20 s, for another run that waits for a runner, and end when one does
(`scripts/ci-gives-way.sh`); a run that only runs, as Release, doesn't count. So that what is kept still keeps up on a busy evening, most merges need no fill:
a PR's check that passes as a whole, of what is committed, offers its database and the cones of all tests beside what is kept (`offer`, at most 2,
none older than a day), and when main comes to have exactly that tree, as when the PR is merged right after its check, it is taken in one step
in place of a fill (`adopt`) and nothing runs for it. Release's check takes it first, at the start of `check.sh --release` and before it waits for its
place, on every push to main; `slow.yml` only when it comes to keep. So the next merge, which cancels that release and changes the tree, loses nothing:
its release check takes an offer of the tree of a commit behind main's head too (`adopt --behind`, up to 100 commits back on main's first parents),
the nearest one, and never one of what is kept or behind it. That one is kept as of its commit, not of main's head, just as main's fill at that commit would
have kept it: it is main's own tree there, so its database and its cones are those of main's green run there. A check compares with it as with any
kept database a few merges behind main: a test whose code changed since has another cone and runs, and Blood's database only reuses what is the same. And
`slow.yml` still sees that `blood/` changed since what is kept, and fills when its turn comes. Its cones are main's with those that the PR's check listed over them; a test that the PR left out
reaches nothing it changed. A PR's check of which all that is reached ran (as main's database had no cones, or something changed that isn't Blood
code) lists cones itself, each group's right after its run while the others still run, and offers them: of what ran over main's cones, or, when main
has none, of all tests, also those of a group that didn't run. So an adopted database has cones even on an evening when the cones step never gets
its turn. A PR's check that runs no test, or whose packages have none, offers main's cones, which hold for it. A few late tests cost neither these nor those of main's fill: check.sh runs them again and keeps or offers nothing unless they pass. Where what is kept is of main's head and has no cones, `check.sh --cones` only lists them, and runs no test. Each says
whether cones came along ("the cones of N tests" or "no cones"), and the test step of a check shows why none were listed ("cones: none, as ...").
Keeping gets its turn: `slow.yml` keeps whenever what is kept is behind main's `blood/` and no PR's check of that tree offered one, also while PRs'
checks run or wait, and then waits for its place on the Mac as a PR's check does. But what was kept less than 2 hours ago lets runs that run or wait
go first, and only takes an offer then, so that PRs wait for one fill of a batch of merges, not one after each; the hourly clock tries again. Once in 20 hours (`FRESH_HOURS`) `--keep`
takes no offer and begins from nothing, so main has check, lint, the build and all tests from nothing about once a day. On a busy day a PR's check
always waits, and a fill that gives way to each never ends: what is kept then falls behind, and every check runs more tests. So when it began from nothing 24 hours
ago or more, or nothing is kept, the fill has a turn (`scripts/ci-turn.sh`): it gives way to nobody, no PR's check and no release, until it is done or
50 minutes have passed. There is one turn in 6 hours, whatever became of the last (`turn` beside what is kept says when it began); between them the fill gives way as before. That is not promised: it needs the Mac
to run `slow.yml` (its clock asks every hour), and while main's head is red it waits for the next push. Red then, what was kept is thrown away, and
the checks begin from nothing until a run from nothing is green again. When what is kept began from nothing 24 hours ago or more, or nothing is
kept, every run of Release says so, as a warning ("The check from nothing doesn't keep up") and in its summary. What a PR's check proved from a copy counts for the release check as well,
which leaves it out (below) and runs the rest from nothing; the beta itself `publish.sh` builds from nothing. The daily sanitizers run every test
from nothing too.
(Until 25 Dec 2026 PR checks kept their own databases of check, lint and the build; that was given up, as Blood 0.0.20 then could hang.)
The job has a token that can only read.
Tests that aren't run on macOS 27 are in `blood/scripts/not-on-27.txt`, and every run names them.
PRs from forks get no CI: the repo is public, and their code would run on Sid's Mac.

### PRs are checked in bulk

Only one check of PRs runs at a time, as two at once on the build Mac run out of time. Of the runs that wait, only the newest stays, and when it
starts it takes along the open PRs of this repo whose newest head has no result yet (drafts only for their own run), **at most four, the oldest
first**. The others wait for the next check, which `report` starts at the end of this one. `scripts/ci-bundle.sh` merges the
PRs to one branch by their number onto it and runs `check.sh --base` against that branch once for all of them; PRs to another branch are a bundle of
their own, checked after. Each head then gets the check `build-and-test`, which `main` requires, with the PRs and heads of the bundle in its text.

- A bundle that fails tells each of its PRs, in the text of its check, which steps failed and what in them (a step that passed when run again alone
  isn't named). Then **the PRs whose own files choose a step that failed are taken out** (`facts.py chosen --base BASE --of HEAD`: the same choice
  as `check.sh`, from READS, OWN and the rest, of what that PR changed alone), when that leaves others. These are checked again without them, and
  `check.sh` runs of that only what those taken out reach (`CLAWBAN_CHECK_REACH`): all else passed in the bundle, and what they don't reach is the
  same without them. Such a check offers main nothing, as it didn't pass as a whole. Then those taken out are checked, by the same rule, in this run.
  So one PR that breaks `publishing` costs the others a second round of `publishing` and what else it reaches, not two more rounds of all tests.
- When that can't be told, or every PR of the bundle chose a step that failed (a test, say), only its **first half** is checked again, by the same
  rule; the second half is marked "Checked next" and goes to the next check. So a run of four takes two rounds when the first half passes and three
  at most (four, two, one), and the oldest PR has a result at its end. Only a PR that fails alone fails. One PR alone is checked as before.
- A PR that conflicts with its branch fails at once. One that conflicts only with an earlier PR of the bundle gets no result in that run, so the
  others have theirs as soon as they are checked: it is marked "Checked next", and `report` starts the next check (main's, with `bundle`), which takes it.
- **A PR labelled `ci-first`** is checked alone and before all others; of several, the oldest. The next check takes those that waited. The label
  starts nothing by itself: it counts for the next check that starts.
- The check that `report` starts runs `scripts/ci-bundle.sh` of `main` as it is when that check begins, so a merged change of it counts at once. The
  jobs of `ci.yml` themselves are those of `main` when the check was started: GitHub reads them then, before the run waits in the line. So a merged
  change of `ci.yml` is first in the check that starts after the merge. A run of a PR's own push has its PR's `ci.yml` and scripts.
- A re-run asked for while another check runs waits, and a newer run may take its place. GitHub then cancels it and gives the head its earlier result
  back. The next check takes that PR all the same, until a check that ran after the re-run was asked for has a result.
- A head pushed after a bundle began isn't in it: that push has a run of its own. So before each round `ci-bundle.sh` asks the remote which of its
  PRs have another head now (`git ls-remote` of `refs/pull/NUMBER/head`, which needs no token): those have no result in this run ("No result").
  While a round runs it asks every 30 s, and when all of the round's PRs were replaced, it ends that round at once and goes on with the next. A
  check that ends early marks the PRs it didn't come to as cancelled, and the next run takes them again.
- A passed bundle says that the PRs work together. Merged without the others, a PR is checked once more on `main` before anything is published.
- A PR that changes `ci.yml` is checked alone, by its own rules, and afterwards starts main's check of those that waited (Actions → CI → Run
  workflow with `bundle` does the same by hand).
- Rights: the job `check` runs the PRs' code and can only read. The jobs `bundle` and `report` may write checks, check out nothing and run nothing of
  the repo.
- One whole check at a time on the build Mac, of PRs and releases together: `ci.yml` and `release.yml` set `CLAWBAN_CHECK_PLACES=1`, so each waits
  for the one place of `facts.py placed`. A release that waits there (`CLAWBAN_CHECK_FIRST=1`) goes before the PR checks that wait with it, also between
  the rounds of a bundle that failed. It can't cut short a check that already runs.

### What a PR's check leaves to `main`

A PR's check runs the facts, `blood check`, lint, the tests of the packages that the change reaches, and the build. The slow steps that ran beside the
tests (`hands`, `bar`, `drain`, `frame`, `drop`, `box`, `publishing`, `pack`, `recover`, `engine`, `mcp`, `workshop`: `MOVED` in `blood/scripts/facts.py`) it
leaves to `main`. There the release check runs `publishing`, `pack` and `recover` (`FOR_A_RELEASE`), as they guard updating and coming back after a
crash, and a copy that can't update can't be mended by the next beta: they hold up a beta, and cost little beside the build. The other nine
(`SLOW`) `.github/workflows/slow.yml` runs, after a release run that passed (`check.sh --slow`): after the programs they start are built, two at a
time, and `box`, which counts frames, alone. Neither a beta nor a PR's check waits for them.

- A PR still runs one when it changes that step's own scripts (`OWN` there), such as `scripts/bar_test.sh` for `bar`, `.github/workflows` or the
  top `scripts/` for `publishing`, and the list of tools (`mcp/tools`) for `mcp`. For `box`, `bar`, `drain`, `frame` and `drop` that is also the files of
  `shell/native` that each one compiles, with what those include; for `box` also its `*_tests.m` and `still.h`. A test follows the includes. That a change reaches a step is not enough. When what changed can't be told, all of them run.
- `box` takes a program that was built before from the same files, flags and clang (`~/Library/Caches/clawban-blood-kept/box`), as a hard link:
  only what changed is built again.
- Of `guard`, the tests that make up repos of their own and read only scripts (`APART` in `facts.py`, and what they read is `GUARD_READS`) take
  most of its time. A PR that changes none of `blood/scripts`, `blood/pack/toolchain.sh`, `workspace.blood`, `.github` or the top `scripts/` runs
  the others alone, as the step `tree`, in seconds: those read the tree, the packages and the Mac. `main`'s runs have all of guard.
- A busy Mac is no fault of a PR: when `box` couldn't look in time, it runs once more alone, and when it couldn't then either, a PR's check says
  "late  box, not seen" with the cases and passes. What it did see wrong fails. In `slow.yml` (and with `--all`) a second late `box` is red.
- In a PR's check, up to 10 tests that failed in any way, also with an assert, and a `guard` that failed, get one second run alone, a test with
  120 s as its limit: on a full Mac a test that waits on real programs can fail without its time running out. Red again is red; right alone is green,
  and the log, the PR's result and its title say "failed once, right alone" with the name. A real fault fails twice. On `main` only what was late
  runs again.
- `slow.yml` is built like the daily sanitizers (below): it begins only when no other run of this repo runs or waits, and gives its place to any
  check of a PR or a release that comes while it runs; that run is cancelled, not failed. The release that came starts the next one, and every hour
  the clock tries again for one that found the Mac busy. It runs on `main` as it is when it starts, so of several pushes in a row the newest counts,
  and only when something in `blood/` changed since its last run that passed or failed: none of the nine reads anything else.
- When one of them is red, the run of Slow steps is red, and its step "What came since the last green run" names, as an error and in the run's
  summary, every change that landed on `main` since its last run that passed. It holds up no PR and no release: mend it on `main`.
- A beta can go out before those nine have run, and with one of them red: they cover the hands, the frames, the box and the programs beside the
  app, not updating.
- **It can't starve unseen.** As it only begins when nothing else runs, a busy Mac may hold it back. When its last run that passed or failed ended
  more than a day ago and something in `blood/` changed since, every run of Release says so, as a warning ("The slow steps don't keep up") and in
  its summary. Run it by hand then, when the Mac is free. The same holds for the sanitizers, after two days ("The sanitizers don't keep up").
- Actions → Slow steps → Run workflow runs it now, but still not beside another run.

### The sanitizers, once a day

A PR's check and a release leave out `asan` and `ubsan`. `.github/workflows/sanitizers.yml` runs them on `main` (`check.sh --sanitizers`, all packages)
every three hours when something in `blood/` changed since its last run that passed or failed, and at most once in 20 hours. It holds up nothing:

- It begins only when no other run of this repo runs or waits.
- A run that comes while it runs takes its place. A watch beside it sees a run that waits for the runner, and `facts.py placed` a check that waits for
  the Mac (`CLAWBAN_CHECK_GIVES_WAY`). Either ends it, and its run is cancelled, not failed, so a later one tries again.
- A failure is a red run of Sanitizers, and holds up no PR and no release. Mend it on `main`: the next run after that change checks again.
- Actions → Sanitizers → Run workflow runs it now, however long ago the last one was, but still not beside another run.

On the push, `.github/workflows/release.yml`:

1. **check**: `blood/scripts/check.sh --release`, on the commit that would ship ([what it leaves out](#what-the-release-job-checks)). Then the plan:
   - `scripts/ci-release-plan.sh` compares `main` with the commit the newest build (beta or release) was built from (its
     body says ``Built from `sha` ``). Only what the app is built from in `blood/` counts, and another version of
     Blood (`blood/pack/toolchain.sh`). If only docs, tests, the iPhone app, `.github/` or the release scripts changed, it prints `none` and no beta is built.
   - `scripts/ci-promote-plan.sh` prints `promote` when a PR labelled `release` was merged (or a `Release: stable` commit
     landed) after the commit the latest release names as ``Promoted at `sha` ``.
2. **release**, only after the check, and only on a push to `main`:
   - **Whom the engine listens to**: the job starts an engine signed as for a release, with the certificate that the beta gets, and tries it with
     `blood/scripts/pack/signed.sh`. Unless it takes its own app and MCP server and refuses all others, nothing is uploaded.
   - **Publish beta**: the job empties `blood/build/pack`. Then `blood/pack/publish.sh` packs and signs the app from the commit, zips it, unpacks that
     and checks it again, creates the prerelease `v0.1.<commit count>` and copies the feed to `beta-feed`, last of all. The body of the prerelease says
     `App: blood`.
   - **Release to everyone**: `blood/pack/promote.sh` promotes the newest beta (see above). It releases only a build that says `App: blood`.
     Its notes come from `blood/pack/release.txt` ([The text of a release](#the-text-of-a-release)).

The run summary shows both plans and the links.

- Pushes that land during a run wait, and a burst of them becomes one beta of the newest `main`. That holds for PRs merged soon after each other
  too, and for a bundle's branch merged as a whole: every commit in it counts, and a `[skip release]` holds back only its own commit, also when it
  stands in the bundle's merge. A PR labelled `release` that reached `main` inside a bundle's branch releases as well: GitHub marks it merged, and
  `ci-promote-plan.sh` looks for its head in `main`. Merge a bundle, don't squash it: then the PRs aren't marked merged, and a squash message with one
  `[skip release]` holds back all of it. A build that fails
  is retried by the next push, since the plan compares against the last *published* build. The same goes for a
  promotion: a label stays pending until a release records a newer ``Promoted at``.
- Opt a commit out with `[skip release]` in its message (or a `Release: none` line). Its changes go out with the next
  build that something else triggers.
- Check the plans before pushing: `./scripts/ci-release-plan.sh -v` and `./scripts/ci-promote-plan.sh -v`.
- After fixing the runner, re-run the failed jobs of the last run (`gh run rerun <id> --failed`), or push again. The
  version is the commit count, and `publish.sh` refuses a tag that already exists.
- Actions → Release → Run workflow is a dry run: it uploads nothing and makes an app for development, with an id of its own, the certificate, and
  an update key made for that run. It doesn't open the real update key or make an app with the installed one's id, so a real beta is the first that
  has both. `promote.sh` has no dry run.
- **Don't run `blood/pack/publish.sh` or `blood/pack/promote.sh` by hand.** Only the workflow starts them. Check
  `gh run list --workflow release.yml -L 3`. While the runner is down nothing is published, and nothing is lost.

### What the release job checks

- `blood/scripts/check.sh --release` uses a Blood that the run fetches into a folder of its own and removes again. It runs the facts, `blood check`,
  lint, the build, the tests of these scripts, and the checks of the packed app and of the guard that opens it again after a crash. **It doesn't run
  the tests of the app**, which every PR's check runs, nor the sanitizers, which `main` runs once a day, nor the other slow steps, which `slow.yml`
  runs after it (above).
- Of several pushes to `main` in a row only the newest is checked: a newer push cancels the check of an older one, and the plan compares with the
  last published build, so nothing is lost. A release that has begun is never cancelled.
- **What was just proven isn't run again** ([below](#what-the-release-check-leaves-out-as-proven)).
- **Room**: before the check, and again before the beta, `blood/scripts/pack/space.sh` looks at how much of the disk is free. With less than a release
  needs, the run ends there and says so. It asks for 8 GB: measured from nothing on a developer's Mac, the check took 2.8 GB at once, and the release 3.3
  without the zip and the copy that `publish.sh` unpacks.
- **Every run builds from nothing**: right after the checkout, and at its end, also after a failure, each job removes `blood/build` in its own checkout with
  `blood/scripts/pack/clear.sh`, and at its end the folder with Blood itself. The script removes no other path, and nothing that is a link or that git
  tracks or doesn't ignore: then it says so and leaves it. The log says what was free before and after, and how much went.

### What the release check leaves out as proven

A PR's check merges its PRs onto `main`, so once all of a bundle are merged, `main` has the very tree that was checked. Its release check doesn't run the
same steps on it again (`blood/scripts/proofs.py`).

- **The proof**: a check of `ci.yml` or `release.yml` that was green as a whole leaves a small file for each step that was right at its first run, in a folder
  of the build Mac's user, outside the checkouts. Nothing in a PR's text, a comment or on GitHub counts. A PR's code runs as that user and could write
  there, as it could already make its own check green: that is why PRs from forks never run.
- **What it holds for**: the same Blood, macOS, clang and SDK, for 7 days, and
  - `deps`, `map`, `guard`, `check`, `lint` and `build`: exactly the same tree of the whole repo;
  - `publishing`, `pack` and `recover`: the same content of all that they read, below. So they are left out also when a merge changed other things.
- **Everything else runs as before**: no proof, another tree, a red check, a step that was right only when run again alone, a damaged or old file, one that
  somebody else could have written, something not committed, or an error in the script itself. When it can't tell which Blood,
  macOS, clang or SDK there is, the log names which: `note  no proofs: .. can't be told: SDK (..)`. A step that fails loses its proof.
- **The log says it**: `left STEP:` with why, how long ago and in which run. `proven for tree` names what a check leaves behind.
- **To run everything once more**: Actions → CI → Run workflow without `bundle` runs all of `check.sh` on a branch, whatever is proven.

| Step | What it protects | What it reads |
|---|---|---|
| `publishing` | the workflows, the plans, and `publish.sh` and `promote.sh`: that a beta or a release goes out only when it should, and whole | `.github`, `scripts`, `blood/scripts`, `blood/pack`, the names of all files in `blood/`, and what each package there uses |
| `pack` | that `pack.sh` makes a right app, and that `pack/check.sh` finds a wrong one | `blood/pack`, `blood/scripts/pack`, `blood/data/engine.blood` |
| `recover` | that the guard opens the app again after a crash, once, and not after a normal end | all of `blood/`, as Blood reads the whole workspace for its two programs |

All three also hang on `check.sh`, `facts.py` and `proofs.py`. Who makes one of them read something else adds that to `READS`
in `proofs.py`.

**What the job `release` does is never left out**: whom the engine listens to, and building, signing, checking and publishing the beta itself. It goes by no proof.

**The place on the build Mac**: a release check with nothing left but some of `publishing`, `pack` and `recover` takes no place, so it neither waits for a PR's
check nor holds up the next. These build only two small programs with Blood, and run beside other steps in a PR's check too. With more left, it waits for the
place as before, and goes first. The place is free again when the check ends: the job `release` never held one.

## Stopping releases

- **Everything**: `gh workflow disable release.yml`. Pushes to `main` are then not checked, built, published or promoted by
  it, and it can't do a dry run. A run that has started goes on: `gh run list --workflow release.yml -L 3`, and
  `gh run cancel <id>` if it has to stop. `gh workflow enable release.yml` turns it on again. Nothing is lost: the next push compares with
  the last published build and the last promotion.
- **One commit**: `[skip release]` in its message, or a `Release: none` line. For a squash merge that is the message of the squash.
  It doesn't hold back earlier commits that still wait for a build, and it doesn't stop a promotion.

Neither takes back a build that is out: ["A bad release"](#a-bad-release).

## A bad release

A bad build is fixed by a newer one:

1. **Stop publishing**: `gh workflow disable release.yml`, and cancel a run that is still going (above). Then nothing is
   built or promoted on top of it. The bad build itself stays on offer until a newer one takes its place.
2. **Fix it** in a PR to `main`. If everyone already has the bad build, label the PR `release` (only when Sid asks for it, as
   always).
3. **Publish the fix**: `gh workflow enable release.yml`, then merge. Copies on beta get it within the hour, and with the
   label everyone else does too.

A copy never goes to an older build, neither by itself nor because a feed offers one, so withdrawing a release in favour of an earlier one helps nobody.

## Copies of the earlier apps

- **The one before this**, in Rust, reads two signed files, `beta.json` on the beta feed and `stable.json` on the latest release. Nobody makes new ones: the
  `beta.json` that is there stays, and `promote.sh` attaches the newest `stable.json` that any build has to each release, unchanged, and releases nothing
  when there is none. Such a copy gets the build that its file names, however late it comes, and takes everything after that from `appcast.xml`. That build
  is `v0.1.4734`, and **the two files never name another one**. No script of ours deletes a release. `blood/scripts/pack/older_copies.sh` only
  downloads, says which releases they are, and looks whether both files still lead to a build of this app as those copies check it.
- **The first one**, in Swift (last release `v0.1.509`), reads `appcast.xml` at the same two places as this app, and updates into it through Sparkle.
  Keep `SUPublicEDKey` in the bundle for as long as such a copy may still be opened: Sparkle refuses an update that drops the key.
  This app can't read its boards. It leaves them as they are and tells the user to open `v0.1.515` once, which takes them over.

**Never delete these two releases, or their zips:**

- `v0.1.515`: the only way over for the boards of the app in Swift.
- `v0.1.4734`: `beta.json` and `stable.json` name it, so without it no copy of the app in Rust gets any further.

The scripts read five values from `project.yml`: the update key's public half and the two feeds (the setting group `sparkle`), the
team and the identity. Nothing is built from that file, and they take the first line with each name. Keep all five.

## The runner on the build Mac

- `~/actions-runner-clawban`, name and label `clawban-build-mac`, a LaunchAgent (`./svc.sh status|stop|start` there).
  It checks out into `_work/clawban/clawban`.
  It is the only runner, and it takes one job at a time: that is what keeps a dry run from running beside a release. Don't register
  a second one.
  `build/DerivedData*` and `build/ReleaseDD` there are the Swift app's, and can be deleted. So can what the Rust app and its iPhone
  app left in `rust/target`. No script does it.
- The LaunchAgent plist (`~/Library/LaunchAgents/actions.runner.sidpremkumar-clawban.clawban-build-mac.plist`) must
  **not** have `SessionCreate`. Some `svc.sh install` versions add it, and it cuts the runner off from the login
  keychain, so `codesign` can't find the Apple Development identity. After any reinstall:
  `/usr/libexec/PlistBuddy -c "Delete :SessionCreate" <plist>`, then `./svc.sh stop && ./svc.sh start`.
- `PATH` is in `~/actions-runner-clawban/.path` (needs `/opt/homebrew/bin` for xcodegen, which the iPhone app needs, and gh).
- `gh` uses the job's `GITHUB_TOKEN`, so the runner doesn't need a gh login.
- **Update key**: `~/.clawban-release/sparkle-ed25519.key` (mode 600, in a folder of mode 700, never committed), the Sparkle key. It signs the zip
  and `appcast.xml`. It must be the private half of `SUPublicEDKey` in
  `project.yml`, or every copy rejects the update. If the build Mac ever has to get it again, export it on the Mac that has the key in
  its keychain and copy it over:

  ```sh
  # on the Mac that has it (Sparkle's tools are in any Clawban build's SourcePackages/artifacts/sparkle/Sparkle/bin)
  generate_keys --account clawban -x sparkle-ed25519.key
  generate_keys --account clawban -p     # must print a0l3wPUw1dDt0WuUw1fvNFBK6tykiGOI5OFsjNHqgSA=
  # on the build Mac
  mkdir -p ~/.clawban-release && mv sparkle-ed25519.key ~/.clawban-release/ && chmod 600 ~/.clawban-release/sparkle-ed25519.key
  ```

  Sparkle's key file is base64 of a 32-byte seed or, from older versions of Sparkle, of 96 bytes. Either will do. Every run compares the key with
  `project.yml` before it builds, and never prints it.
  - **Lost**: no installed copy can update any more. Each trusts only the key in its own bundle, so everyone would have to download the app by hand. Keep
    it backed up.
  - **Leaked**: whoever has it can offer an update. The app's Apple signature is still checked separately, so a copy of this app refuses one that our Apple
    certificate didn't sign.
- Code signing uses `Apple Development: Sidhartha Premkumar (FE376MLGWE)` from the login keychain. The keychain may hold
  several valid certificates with that name: `blood/pack/certificate.sh` takes the one of our team that expires last. The log is public, so it doesn't say which. Updates check the name and the team, so which one it is makes no difference to installed copies. Keep that
  identity (same name) so the Keychain keeps trusting the app's saved secrets across updates. If a keychain dialog
  shows up on the build Mac, the run waits until someone clicks **Always Allow**.

## Re-registering the runner

```sh
cd ~/actions-runner-clawban
./svc.sh stop && ./svc.sh uninstall
./config.sh remove --token "$(gh api -X POST repos/sidpremkumar/clawban/actions/runners/remove-token --jq .token)"
./config.sh --unattended --url https://github.com/sidpremkumar/clawban --name clawban-build-mac \
  --labels clawban-build-mac --work _work \
  --token "$(gh api -X POST repos/sidpremkumar/clawban/actions/runners/registration-token --jq .token)"
./svc.sh install   # then remove SessionCreate (above) and ./svc.sh start
```
