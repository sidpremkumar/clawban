# Clawban: notes for agents

## Merging to `main` ships a beta; a PR labelled `release` ships to every installed copy

A push or merge to `main` is a beta. CI runs on Sid's Mac (self-hosted runner `clawban-build-mac`, never
GitHub-hosted runners): after the checks pass, `.github/workflows/rune-release.yml` runs `scripts/rune/publish-update.sh`, and copies opted in
to beta updates offer it within 30 min. It only builds when something the app is built from changed since the last build
(`scripts/ci-release-plan.sh -v` shows the plan); docs, tests, CI, release script and iPhone changes build nothing. When the merged PR is
labelled `release`, the same job then runs `scripts/rune/promote-release.sh` and every installed copy gets the newest beta
(`scripts/ci-promote-plan.sh -v`). Only label a PR `release` when Sid asks for it. No switch has to be on for this: a push
to `main` is enough. `gh workflow disable rune-release.yml` stops it.

- Only push to `main` what you're happy to have on every beta install within the hour.
- `[skip release]` in a commit message (or a `Release: none` line) keeps that commit from triggering a release, but `scripts/ci-release-plan.sh` sweeps earlier commits since the last tag — for multi-PR epics (such as `feat/rex-runtime`), land staged PRs onto the integration branch first and open **one** consolidated PR to `main` once closing sweeps pass.
- Don't also run `scripts/rune/publish-update.sh` by hand after pushing; check `gh run list --workflow rune-release.yml -L 3`.
- `blood/pack/switch` with the word `on` makes all of this about the app in `blood/` instead of `rust/`. Only change it when the user you work for asks for exactly that. Never run
  `blood/pack/publish.sh` or `promote.sh` by hand (`docs/releasing.md`, "The app in blood/, and its switch").
- Never touch `project.yml`'s Apple Development certificate lines or `Sources/Clawban/Services/Clove.swift` (T3-only).

Details (the two tracks, promoting), the runner setup and the keys: `docs/releasing.md` and `rust/docs/releasing-rune.md`. For Rex Runtime architecture and setup, see `docs/rex-runtime.md`.

## The Mac app is `rust/`

Read `rust/AGENTS.md` first. `cd rust && scripts/check.sh` is what CI runs on every PR; it needs rustup and no signing
identity. The earlier Swift app is gone; its last release is the tag `v0.1.509`.

Never open a bundle with the id `com.sidpremkumar.clawban` that you built: it takes over the user's own Clawban, its folder
and its MCP port. `cargo run -p clawban-mac` and `rust/scripts/bundle-mac.sh` make development builds that don't.

## Clawban for iPhone: pushing to `main` uploads a TestFlight build

`blood/ios` is the iPhone app; `blood/ios/app/build.sh` builds it, unsigned. `.github/workflows/ios.yml` builds it on PRs that
touch it and, on `main`, uploads a TestFlight build when it changed (`scripts/ci-ios-plan.sh -v`; opt out with
`[skip testflight]`). iOS-only commits don't build a Mac beta. Don't run `scripts/testflight.sh` by hand after pushing;
check `gh run list --workflow ios.yml -L 3`. Details: `docs/ios.md`.

## Getting Started tour

The first-run tour (Help → Getting Started) is `rust/apps/mac/src/screens/tour/`: `steps.rs` has the words, `mock.rs` the
moving pictures, and the setup steps are the Settings window's own controls. It takes the mission's phases from
`clawban-domain` rather than retyping them, and its tests fail if it drifts. The README video and pictures
(`docs/getting-started.mp4`, `docs/tour/`) are filmed from it by `rust/scripts/render-tour-video.sh`: run it, look at the
result and commit it when you change a scene or a step. If you add a first-run setting worth walking a new user through, add a
step.
