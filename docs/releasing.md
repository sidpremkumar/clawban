# Releasing

**Merging or pushing to `main` publishes a beta.** Copies opted in to beta updates (Settings → Updates → Beta
updates, off by default) offer it within 30 min. **Merging a PR labelled `release` also releases it to everyone.**

No switch has to be on for it. How to stop it: ["Stopping releases"](#stopping-releases).

This page is the Mac app (`rust/`). The keys, the feeds' format, the switch from the Swift app and withdrawing a release
are in [`rust/docs/releasing-rune.md`](../rust/docs/releasing-rune.md). The iPhone app ships to TestFlight from its own workflow: `docs/ios.md`.

## Two tracks

| Track | Who | Gets | Feed |
|---|---|---|---|
| Beta | copies with *Beta updates* on | every build of `main` | `releases/download/beta-feed/beta.json` |
| Stable | everyone else (the default) | builds promoted to a release | `releases/latest/download/stable.json` |

Copies of the earlier Swift app read `appcast.xml` at the same two places, and update into this app through Sparkle. Every
build publishes it for them.

- Every build is a GitHub **prerelease** (`v0.1.<commit count>`). GitHub never makes a prerelease "latest", so the
  stable feed doesn't see it. The rolling prerelease `beta-feed` holds a copy of the newest build's feeds; don't delete
  it. The notes group commits by beta (`clawban-xtask beta-notes`).
- **Promoting** turns the newest beta's prerelease into the latest release. Nothing is rebuilt or signed again: stable
  copies get the same zip beta copies already have, and the notes are rewritten to cover every commit since the previous
  release.
- Turning beta off keeps the current build until a release passes it (`rust/apps/mac/src/update/leaving_beta.rs`).

## Releasing to everyone

Any of these promotes the newest beta on the next run of the release job:

- Label the PR **`release`** before merging it.
- A commit pushed straight to `main` with a `Release: stable` line in its message.
  This is also the way to release a PR you forgot to label before merging.

If the labelled PR changed the app, its own build is published first and then released. If it didn't (docs only),
the newest existing beta is released. Check with `./scripts/ci-promote-plan.sh -v`.
So a docs-only PR labelled `release` is the way to just bump stable to the newest beta without building anything.

## What happens on a push to main

Everything runs on the self-hosted runner `clawban-build-mac` on Sid's Mac. Nothing uses GitHub-hosted runners.

Before the merge, `.github/workflows/ci.yml` runs `rust/scripts/check.sh` on the PR. When the PR changes `blood/`, or what its tests
read beside it, it then runs as much of `blood/scripts/check.sh` as that change needs, in the same job. Blood comes from
`blood/pack/toolchain.sh`, into a folder that the run removes at its end, with all that was built. Before that it looks whether the disk has room. The job has a token that can only read.
Tests that aren't run on macOS 27 are in `blood/scripts/not-on-27.txt`, and every run names them.
PRs from forks get no CI: the repo is public, and their code would run on Sid's Mac.

On the push, `.github/workflows/rune-release.yml`:

1. **check**: `rust/scripts/check.sh` again, on the commit that would ship. Then the plan:
   - `scripts/ci-release-plan.sh` compares `main` with the commit the newest build (beta or release) was built from (its
     body says ``Built from `sha` ``). Only what the app is built from in `rust/` counts. If only docs, tests, the iPhone app,
     `.github/` or the release scripts changed, it prints `none` and no beta is built.
   - `scripts/ci-promote-plan.sh` prints `promote` when a PR labelled `release` was merged (or a `Release: stable` commit
     landed) after the commit the latest release names as ``Promoted at `sha` ``.
2. **release**, only after the check, and only on a push to `main`:
   - **Publish beta**: `scripts/rune/publish-update.sh` builds the app signed with the Apple Development identity, signs
     the feeds, creates the prerelease `v0.1.<commit count>` and copies the feeds to `beta-feed`.
   - **Release to everyone**: `scripts/rune/promote-release.sh` promotes the newest beta (see above).

The run summary shows both plans and the links.

- Pushes that land during a run wait, and a burst of them becomes one beta of the newest `main`. A build that fails
  is retried by the next push, since the plan compares against the last *published* build. The same goes for a
  promotion: a label stays pending until a release records a newer ``Promoted at``.
- Opt a commit out with `[skip release]` in its message (or a `Release: none` line). Its changes go out with the next
  build that something else triggers.
- Check the plans before pushing: `./scripts/ci-release-plan.sh -v` and `./scripts/ci-promote-plan.sh -v`.
- After fixing the runner, re-run the failed jobs of the last run (`gh run rerun <id> --failed`), or push again. The
  version is the commit count, and `publish-update.sh` refuses a tag that already exists.
- Actions → Rune release → Run workflow is a dry run: it builds and signs everything and uploads nothing.
- **Don't also run `scripts/rune/publish-update.sh` or `scripts/rune/promote-release.sh` by hand after pushing.** Check
  `gh run list --workflow rune-release.yml -L 3` first. Manual runs are for when the runner is down, on the build
  Mac and on an up-to-date `main`: `publish-update.sh`, then `promote-release.sh` to release it (`--dry-run` shows what either
  would do). Both are for the app in `rust/` only: `promote-release.sh` refuses when the newest build is one of
  [the app in `blood/`](#the-app-in-blood-and-its-switch), whose own scripts nobody runs by hand.

## Stopping releases

- **Everything**: `gh workflow disable rune-release.yml`. Pushes to `main` are then not checked, built, published or promoted by
  it, and it can't do a dry run. A run that has started goes on: `gh run list --workflow rune-release.yml -L 3`, and
  `gh run cancel <id>` if it has to stop. `gh workflow enable rune-release.yml` turns it on again. Nothing is lost: the next push compares with
  the last published build and the last promotion.
- **One commit**: `[skip release]` in its message, or a `Release: none` line. For a squash merge that is the message of the squash.
  It doesn't hold back earlier commits that still wait for a build, and it doesn't stop a promotion.

Neither takes back a build that is out: ["A bad release"](#a-bad-release).

## A bad release

A bad build is fixed by a newer one:

1. **Stop publishing**: `gh workflow disable rune-release.yml`, and cancel a run that is still going (above). Then nothing is
   built or promoted on top of it. The bad build itself stays on offer until a newer one takes its place.
2. **Fix it** in a PR to `main`. If everyone already has the bad build, label the PR `release` (only when Sid asks for it, as
   always).
3. **Publish the fix**: `gh workflow enable rune-release.yml`, then merge. Copies on beta get it within the hour, and with the
   label everyone else does too.

If stable copies can't wait for a fix, a release can be withdrawn in favour of an earlier one of this app:
["Withdrawing a release"](../rust/docs/releasing-rune.md#withdrawing-a-release).

## The app in blood/, and its switch

`blood/pack/switch` is a file with one word. With `on` in the pushed commit, all of the above is about the app in `blood/`; with anything else it
is about the one in `rust/`, as described. A PR to `main` turns it on, and merging that one
publishes a beta at once; another turns it off. The tracks, the label, the two plans, the version and
`[skip release]` stay as they are. What differs with it on:

- **Check**: `blood/scripts/check.sh --release`, with a Blood that the run fetches into a folder of its own and removes again. It runs the facts, `blood check`,
  lint, the build, the tests of these scripts, and the checks of the packed app and of taking an older app's place.
  **It doesn't run the tests of the app**: not `blood test`, neither sanitizer, and not the steps `hands`, `bar`, `drain`, `frame`, `drop`, `box`, `engine`
  and `mcp`. Some of those don't pass on the build Mac yet. So whoever merges a release runs `blood/scripts/check.sh --all` by hand first, on exactly the
  commit that is merged. Bringing the tests back into the job is the next piece of work.
- **What counts as a change of the app**: what is built from in `blood/`, the switch itself, and another version of Blood (`blood/pack/toolchain.sh`).
- **Room**: before the check, and again before the beta, `blood/scripts/pack/space.sh` looks at how much of the disk is free. With less than a release
  needs, the run ends there and says so. It asks for 8 GB: measured from nothing on a developer's Mac, the check took 2.8 GB at once, and the release 3.3
  without the zip and the copy that `publish.sh` unpacks.
- **Every run builds from nothing**: right after the checkout, and at its end, also after a failure, each job removes `blood/build` in its own checkout with
  `blood/scripts/pack/clear.sh`, and at its end the folder with Blood itself. The script removes no other path, and nothing that is a link or that git
  tracks or doesn't ignore: then it says so and leaves it. `rust/target` stays, but for
  `ci-feat-blood-port` and `ci-clawban-blood-ci-checks` in it, which were built for a branch that is merged and for runs by hand, and go once. The log says what was free before and after, and how much went.
- **Before the beta** the job starts an engine signed as for a release, with the certificate that the beta gets, and tries it with `blood/scripts/pack/signed.sh`.
  Unless it takes its own app and MCP server and refuses all others, nothing is uploaded.
- **Publish beta**: the job empties `blood/build/pack`. Then `blood/pack/publish.sh` packs and signs the app from the commit, zips it, unpacks that and checks it again, and uploads last of all.
  The body of its prerelease says `App: blood`. `appcast.xml` is the feed it reads itself, on both tracks.
- **Release to everyone**: `blood/pack/promote.sh`. Nothing is built again, but `appcast.xml` is signed as a whole, so with its new notes it is
  signed once more. **Releasing therefore needs the update key on the build Mac too.** It releases only a build that says `App: blood`.
- **Copies of the app in `rust/`** read two signed files, `beta.json` on the beta feed and `stable.json` on the latest release. Nobody makes new ones: the
  `beta.json` that is there stays, and `promote.sh` attaches the newest `stable.json` that any build has to each release, unchanged, and releases nothing
  when there is none. Such a copy gets the build that its file names, however late it comes, and takes everything after that from `appcast.xml`. So
  **never delete the releases that these two files name, or their zips**. No script of ours deletes a release. `blood/scripts/pack/older_copies.sh` only
  downloads, says which releases they are, and looks whether both files still lead to a build of this app as those copies check it.
- **Run workflow** uploads nothing and makes an app for development: with an id of its own, the certificate, and an update key made for that run. It
  doesn't open the real update key or make an app with the installed one's id, so a real beta is the first that has both. `promote.sh` has no dry run.

**Turning it off** publishes nothing by itself: the next change in `rust/` does. As long as the newest build is one from `blood/`, the job and
`scripts/rune/promote-release.sh` refuse to release it with the switch off, and say so. Copies of the app in `blood/` stay on what they have: they take only newer builds that their own feed offers.

**A bad build** of this app is mended by publishing a newer one ([as above](#a-bad-release)). It never goes to an older build, neither by itself nor because a
feed offers one, so don't withdraw a release of it in favour of an earlier one.

## The runner on the build Mac

- `~/actions-runner-clawban`, name and label `clawban-build-mac`, a LaunchAgent (`./svc.sh status|stop|start` there).
  It checks out into `_work/clawban/clawban` and keeps `rust/target` between runs. It needs rustup, installed once.
  It is the only runner, and it takes one job at a time: that is what keeps a dry run from running beside a release. Don't register
  a second one.
  `build/DerivedData*` and `build/ReleaseDD` there are the Swift app's, and can be deleted.
- The LaunchAgent plist (`~/Library/LaunchAgents/actions.runner.sidpremkumar-clawban.clawban-build-mac.plist`) must
  **not** have `SessionCreate`. Some `svc.sh install` versions add it, and it cuts the runner off from the login
  keychain, so `codesign` can't find the Apple Development identity. After any reinstall:
  `/usr/libexec/PlistBuddy -c "Delete :SessionCreate" <plist>`, then `./svc.sh stop && ./svc.sh start`.
- `PATH` is in `~/actions-runner-clawban/.path` (needs `/opt/homebrew/bin` for xcodegen, which the iPhone app needs, and gh).
- `gh` uses the job's `GITHUB_TOKEN`, so the runner doesn't need a gh login.
- **Update key**: `~/.clawban-release/sparkle-ed25519.key` (mode 600), the Sparkle key. It signs `beta.json` and
  `stable.json`, and the zip for copies of the Swift app, so there is no second key to make
  ([what that means](../rust/docs/releasing-rune.md#the-update-key)). It must be the private half of `SUPublicEDKey` in
  `project.yml`, or every copy rejects the update. If the build Mac ever has to get it again, export it on the Mac that has the key in
  its keychain and copy it over:

  ```sh
  # on the Mac that has it (Sparkle's tools are in any Clawban build's SourcePackages/artifacts/sparkle/Sparkle/bin)
  generate_keys --account clawban -x sparkle-ed25519.key
  generate_keys --account clawban -p     # must print a0l3wPUw1dDt0WuUw1fvNFBK6tykiGOI5OFsjNHqgSA=
  # on the build Mac
  mkdir -p ~/.clawban-release && mv sparkle-ed25519.key ~/.clawban-release/ && chmod 600 ~/.clawban-release/sparkle-ed25519.key
  ```

- Code signing uses `Apple Development: Sidhartha Premkumar (FE376MLGWE)` from the login keychain. The keychain may hold
  several valid certificates with that name: `rust/scripts/signing-identity.sh` takes the one of our team that expires last, and the
  run says which. Updates check the name and the team, so which one it is makes no difference to installed copies. Keep that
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
