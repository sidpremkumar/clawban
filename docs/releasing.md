# Releasing

**Merging or pushing to `main` publishes a beta.** Copies opted in to beta updates (Settings → Updates → Beta
updates, off by default) offer it within 30 min. **Merging a PR labelled `release` also releases it to everyone.**

This page is the Mac app. The iPhone app ships to TestFlight from its own workflow: `docs/ios.md`.

## Two tracks

| Track | Who | Gets | Feed |
|---|---|---|---|
| Beta | copies with *Beta updates* on | every build of `main` | `releases/download/beta-feed/appcast.xml` |
| Stable | everyone else (the default) | builds promoted to a release | `releases/latest/download/appcast.xml` |

- Every build is a GitHub **prerelease** (`v0.1.<commit count>`). GitHub never makes a prerelease "latest", so the
  stable feed doesn't see it. The rolling prerelease `beta-feed` holds a copy of the newest build's `appcast.xml`;
  don't delete it. Its `<description>` groups commits by beta (`scripts/beta-notes.py`) with `data-sparkle-version`
  so Sparkle hides sections at or below the installed build, showing only what changed since the copy's current beta
  (or everything since the last stable release when upgrading from stable).
- **Promoting** turns the newest beta's prerelease into the latest release. Nothing is rebuilt: stable copies get the
  same zip and Sparkle signature beta copies already have, and the notes are rewritten to cover every commit since
  the previous release.
- The app picks the feed in `UpdateTrack` (`UpdateController.swift`); the beta URL is `ClawbanBetaFeedURL` in
  `project.yml`. Turning beta off keeps the current build until a release passes it (Sparkle never downgrades).

## Releasing to everyone

Any of these promotes the newest beta on the next run of the release job:

- Label the PR **`release`** before merging it.
- A commit pushed straight to `main` with a `Release: stable` line in its message.
- Actions → CI → Run workflow with *promote* (`gh workflow run ci.yml -f promote=true`), e.g. for a PR you forgot to
  label before merging.

If the labelled PR changed the app, its own build is published first and then released. If it didn't (docs only),
the newest existing beta is released. Check with `./scripts/ci-promote-plan.sh -v`.
So a docs-only PR labelled `release` is the way to just bump stable to the newest beta without building anything.

## What happens on a push to main

`.github/workflows/ci.yml`:

Both jobs run on the self-hosted runner `clawban-build-mac` on Sid's Mac. Nothing uses GitHub-hosted runners.

1. **build-and-test**: builds and runs the tests (about a minute when the build is warm), signed ad hoc. The same
   job runs on PRs from branches of this repo. PRs from forks get no CI: the repo is public, and their code would
   run on Sid's Mac.

   A PR that changes only the Rust port skips the Swift build: its first step lists the PR's changed files (the
   merge commit against the base branch) and `.github/scripts/ci-needs-swift.sh` prints `false` only when every path
   is under `rust/` or `docs/proof/rune/`, or is `.github/workflows/rust.yml` or `rust-ios.yml`. The job then skips
   XcodeGen and the build and still passes in seconds, so the build Mac stays free for the port's own checks. Any
   other path (`Sources/`, `Tests/`, `project.yml`, `scripts/`, `ci.yml`, ...), a mixed PR, or a file list it
   couldn't read builds Swift as usual. Pushes and manual runs always build. Test the rule with
   `.github/scripts/ci-needs-swift-test.sh`.
2. **release**, only after the tests pass:
   - **Plan**: `scripts/ci-release-plan.sh` compares `main` with the commit the newest build (beta or release) was
     built from (its body says ``Built from `sha` ``). If only docs, tests, `design/`, `.github/`, `*.md` or the
     tooling scripts changed, it prints `none` and no beta is built. `scripts/ci-promote-plan.sh` prints `promote`
     when a PR labelled `release` was merged (or a `Release: stable` commit landed) after the commit the latest
     release names as ``Promoted at `sha` ``.
   - **Publish beta**: `scripts/publish-update.sh` builds Release signed with the Apple Development identity, signs the
     zip for Sparkle, writes `appcast.xml`, creates the prerelease `v0.1.<commit count>` and uploads the appcast to
     `beta-feed`.
   - **Release to everyone**: `scripts/promote-release.sh` promotes the newest beta (see above).

The run summary shows both plans and the links.

- Pushes that land during a run wait, and a burst of them becomes one beta of the newest `main`. A build that fails
  is retried by the next push, since the plan compares against the last *published* build. The same goes for a
  promotion: a label stays pending until a release records a newer ``Promoted at``.
- Opt a commit out with `[skip release]` in its message (or a `Release: none` line). Its changes go out with the next
  build that something else triggers.
- Check the plans before pushing: `./scripts/ci-release-plan.sh -v` and `./scripts/ci-promote-plan.sh -v`.
- Force a beta (e.g. re-run after fixing the runner): Actions → CI → Run workflow with *force*, or
  `gh workflow run ci.yml -f force=true`. Only after a new commit: the version is the commit count, and
  `publish-update.sh` refuses a tag that already exists.
- **Don't also run `scripts/publish-update.sh` or `scripts/promote-release.sh` by hand after pushing.** Check
  `gh run list --workflow ci.yml -L 3` first. Manual runs are for when the runner is down: `publish-update.sh`, then
  `promote-release.sh` (`--dry-run` shows what it would release) to release it.

## The runner on the build Mac

- `~/actions-runner-clawban`, name and label `clawban-build-mac`, a LaunchAgent (`./svc.sh status|stop|start` there).
  It checks out into `_work/clawban/clawban` and keeps `build/ReleaseDD` between runs.
- `build-and-test` keeps one Swift build folder per base branch, `build/DerivedData-<branch>` (`/` becomes `-`, so
  `build/DerivedData-main` and `build/DerivedData-feat-rune-port`): PRs onto different base branches no longer reuse each
  other's objects. If the link still fails on stale objects (`Undefined symbols`), the job wipes that folder and builds
  once more from clean (a warning in the log says so); other failures are not retried.
- The LaunchAgent plist (`~/Library/LaunchAgents/actions.runner.sidpremkumar-clawban.clawban-build-mac.plist`) must
  **not** have `SessionCreate`. Some `svc.sh install` versions add it, and it cuts the runner off from the login
  keychain, so `codesign` can't find the Apple Development identity. After any reinstall:
  `/usr/libexec/PlistBuddy -c "Delete :SessionCreate" <plist>`, then `./svc.sh stop && ./svc.sh start`.
- `PATH` is in `~/actions-runner-clawban/.path` (needs `/opt/homebrew/bin` for xcodegen and gh).
- `gh` uses the job's `GITHUB_TOKEN`, so the runner doesn't need a gh login.
- **Sparkle key**: `~/.clawban-release/sparkle-ed25519.key` (mode 600). It must be the private half of
  `SUPublicEDKey` in `project.yml`, or installed copies reject the update. Export it on the Mac that has the key in
  its keychain and copy it over:

  ```sh
  # on the Mac that has it (Sparkle's tools are in any Clawban build's SourcePackages/artifacts/sparkle/Sparkle/bin)
  generate_keys --account clawban -x sparkle-ed25519.key
  generate_keys --account clawban -p     # must print a0l3wPUw1dDt0WuUw1fvNFBK6tykiGOI5OFsjNHqgSA=
  # on the build Mac
  mkdir -p ~/.clawban-release && mv sparkle-ed25519.key ~/.clawban-release/ && chmod 600 ~/.clawban-release/sparkle-ed25519.key
  ```

  Without the file, `publish-update.sh` falls back to the keychain key `clawban`.
- Code signing uses `Apple Development: Sidhartha Premkumar (FE376MLGWE)` from the login keychain. Keep that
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
