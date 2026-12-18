# Clawban: notes for agents

## Merging to `main` ships a beta; a PR labelled `release` ships to every installed copy

A push or merge to `main` is a beta. CI runs on Sid's Mac (self-hosted runner `clawban-build-mac`, never
GitHub-hosted runners): after the tests pass, job `release` in `.github/workflows/ci.yml` runs `scripts/publish-update.sh`, and copies opted in
to beta updates offer it within 30 min. It only builds when something the app is built from changed since the last build
(`scripts/ci-release-plan.sh -v` shows the plan); docs, tests and CI changes build nothing. When the merged PR is
labelled `release`, the same job then runs `scripts/promote-release.sh` and every installed copy gets the newest beta
(`scripts/ci-promote-plan.sh -v`). Only label a PR `release` when Sid asks for it.

- Only push to `main` what you're happy to have on every beta install within the hour.
- `[skip release]` in a commit message (or a `Release: none` line) keeps that commit from triggering a release, but `scripts/ci-release-plan.sh` sweeps earlier commits since the last tag — for multi-PR epics (such as `feat/rex-runtime`), land staged PRs onto the integration branch first and open **one** consolidated PR to `main` once closing sweeps pass.
- Don't also run `scripts/publish-update.sh` by hand after pushing; check `gh run list --workflow ci.yml -L 3`.
- Contributors without the release Apple Development signing identity can run tests and local builds with ad-hoc signing:
  `xcodebuild -project Clawban.xcodeproj -scheme Clawban test -derivedDataPath build/DerivedData CODE_SIGN_IDENTITY="-" CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM=""`
- Never touch `project.yml`'s Apple Development certificate lines or `Sources/Clawban/Services/Clove.swift` (T3-only).

Details (the two tracks, promoting), the runner setup and the Sparkle key: `docs/releasing.md`. For Rex Runtime architecture and setup, see `docs/rex-runtime.md`.

## Clawban for iPhone: pushing to `main` uploads a TestFlight build

`Sources/ClawbanIOS` (target/scheme `ClawbanIOS`) is the iPhone app. `.github/workflows/ios.yml` builds it on PRs that
touch it and, on `main`, uploads a TestFlight build when it changed (`scripts/ci-ios-plan.sh -v`; opt out with
`[skip testflight]`). iOS-only commits don't build a Mac beta. Don't run `scripts/testflight.sh` by hand after pushing;
check `gh run list --workflow ios.yml -L 3`. Details: `docs/ios.md`.

## Getting Started tour

The first-run tour (Help → Getting Started) is `Models/GettingStarted.swift` (the words) and `Views/GettingStartedView.swift`
(the animations and setup steps). It reads `MissionPhase.steps`, `IntegrationStatus.Kind` and real settings state rather
than retyping them, and `GettingStartedTests` fails if it drifts. Adding a mission phase or an integration `Kind` won't
compile until `TourStep` says what to show. The README video and pictures (`docs/getting-started.mp4`, `docs/tour/`) are rendered from this view by `scripts/render-tour-video.sh`: run it and commit the result when you change a scene or a step. If you add a first-run setting worth walking a new user through, add a `TourStep`.
