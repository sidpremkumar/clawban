# Clawban: notes for agents

## Merging to `main` ships a beta; a PR labelled `release` ships to every installed copy

A push or merge to `main` is a beta. CI runs on Sid's Mac (self-hosted runner `clawban-build-mac`, never
GitHub-hosted runners): after the checks pass, `.github/workflows/release.yml` runs `blood/pack/publish.sh`, and copies opted in
to beta updates offer it within 30 min. It only builds when something the app is built from changed since the last build
(`scripts/ci-release-plan.sh -v` shows the plan); docs, tests, CI, release script and iPhone changes build nothing. When the merged PR is
labelled `release`, the same job then runs `blood/pack/promote.sh` and every installed copy gets the newest beta
(`scripts/ci-promote-plan.sh -v`). Only label a PR `release` when Sid asks for it. No switch has to be on for this: a push
to `main` is enough. `gh workflow disable release.yml` stops it.

- Only push to `main` what you're happy to have on every beta install within the hour.
- `[skip release]` in a commit message (or a `Release: none` line) keeps that commit from triggering a release, but `scripts/ci-release-plan.sh` sweeps earlier commits since the last tag — for multi-PR epics (such as `feat/rex-runtime`), land staged PRs onto the integration branch first and open **one** consolidated PR to `main` once closing sweeps pass.
- Never run `blood/pack/publish.sh` or `blood/pack/promote.sh` by hand, also not after pushing; check `gh run list --workflow release.yml -L 3`.
- Never touch `project.yml`'s Apple Development certificate lines or `Sources/Clawban/Services/Clove.swift` (T3-only).

Details (the two tracks, promoting), the runner setup and the keys: `docs/releasing.md`. For Rex Runtime architecture and setup, see `docs/rex-runtime.md`.

## The Mac app is `blood/`

Read `blood/AGENTS.md` first. `blood/scripts/check.sh` is what CI runs on every PR, as much of it as the change needs; it needs Blood in the
version it names and no signing identity. It is the only Mac app here, and `blood/ios` the only iPhone app: there is no Xcode project
for the Mac app. The two apps before it are gone from the repo and stay in git's history. What still reads their data, so that old copies can
update, stays: `docs/releasing.md`, "Copies of the earlier apps".

The top `project.yml` builds nothing. It holds the feeds, the update key's public half, the certificate's name and the team, and the release
scripts read them from it line by line.

Never open a bundle with the id `com.sidpremkumar.clawban` that you built: it takes over the user's own Clawban, its folder
and its MCP port. `blood/pack/pack.sh build/pack/Clawban.app` makes a development build that doesn't.

## Clawban for iPhone: pushing to `main` uploads a TestFlight build

`blood/ios` is the iPhone app; `blood/ios/app/build.sh` builds it, unsigned. `.github/workflows/ios.yml` builds it on PRs that
touch it and, on `main`, uploads a TestFlight build when it changed (`scripts/ci-ios-plan.sh -v`; opt out with
`[skip testflight]`). iOS-only commits don't build a Mac beta. Don't run `scripts/testflight.sh` by hand after pushing;
check `gh run list --workflow ios.yml -L 3`. Details: `docs/ios.md`.
At most one upload a day: a shared change that breaks only the iPhone archive can stay unseen until the next one.

## Getting Started tour

The first-run tour (Help → Getting Started) is `blood/screens/tour/`: `steps.blood` has the words, `mock.blood` the
moving pictures, and the setup steps are the Settings window's own controls. It takes the mission's phases from
`data.Phase` rather than retyping them, and its tests fail if it drifts. The README video and pictures
(`docs/getting-started.mp4`, `docs/tour/`) show the tour, and no script films it now: when you change a scene or a step, say in
the PR that they are behind. If you add a first-run setting worth walking a new user through, add a
step.
