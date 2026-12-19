# Clawban for iPhone

A SwiftUI app in `Sources/ClawbanIOS`, target and scheme `ClawbanIOS` in `project.yml`, bundle ID
`com.sidpremkumar.clawban.ios`. The Yard-first UI runs on mock data for now (no networking or sync): `HomeView` is the Shipping Yard, and `RootView` splits it into two panes at 600pt wide or more (iPhone Duo open screen, landscape).

**Merging or pushing to `main` uploads a TestFlight build** when the iOS app changed. Testers in the App Store
Connect internal group get it once Apple finishes processing (usually 5–15 min).

## Working on it

```sh
xcodegen generate
open Clawban.xcodeproj        # pick the ClawbanIOS scheme, then a simulator or your phone
```

Debug builds sign automatically with whatever team you're signed in to in Xcode. To run on your own phone with
your own Apple account, change Signing & Capabilities → Team locally (don't commit it).

Command-line build, no signing needed (what CI runs on PRs):

```sh
xcodebuild -project Clawban.xcodeproj -scheme ClawbanIOS -destination 'generic/platform=iOS' \
  -derivedDataPath build/iOSDD build CODE_SIGNING_ALLOWED=NO
```

- Shared code with the Mac app: there is none yet. If you add some (say a `Sources/ClawbanShared` folder used by
  both targets), add its path to `IOS_APP` in `scripts/ci-ios-plan.sh` so changes to it ship to TestFlight.
- New `Info.plist` keys (usage descriptions, URL schemes) go under the target's `info.properties` in
  `project.yml`; `Sources/ClawbanIOS/Info.plist` is generated and git-ignored.
- Capabilities (push, App Groups, Sign in with Apple…) need the bundle ID's capability turned on at
  developer.apple.com and the profile regenerated: delete "Clawban iOS App Store" there and the next build
  makes a new one.

## Seeing the UI without a phone

`scripts/ios-shots.sh` builds Debug, opens screens in the Simulator and saves screenshots to `build/shots/`:

```sh
scripts/ios-shots.sh                       # yard, board, card:CLW-212, card:CLW-208 on both frames
scripts/ios-shots.sh board card:OPS-77     # just these
DEVICES=duo NO_BUILD=1 scripts/ios-shots.sh yard
```

- `duo` draws the iPhone Duo's open screen (680×1000pt with the 110pt status-bar column on the right) 1:1 in an iPad mini
  simulator; `phone` is a regular iPhone. Debug builds run on iPad for this; TestFlight builds stay iPhone-only.
- Screens are picked with launch arguments read by `Sources/ClawbanIOS/Debug/ShotHarness.swift` (Debug only). Add a
  scenario there when you add a screen.
- If `xcrun simctl` hangs or says CoreSimulator is out of date (after an Xcode update), run
  `sudo xcodebuild -runFirstLaunch` once.

## What happens on a push to main

`.github/workflows/ios.yml` runs on the same self-hosted runners as `ci.yml` (`clawban-build-mac`, on Sid's Mac).

1. **build**: an unsigned Debug build for a generic iPhone. Also runs on PRs that touch the iOS app (not forks).
2. **testflight**, `main` only, after the build:
   - **Plan**: `scripts/ci-ios-plan.sh` compares `main` with the newest `ios-build-<n>` tag. If nothing under
     `Sources/ClawbanIOS/` (or `project.yml`) changed, it prints `none` and nothing is uploaded.
   - **Upload**: `scripts/testflight.sh` archives Release, signs it with the "Apple Distribution" identity and the
     "Clawban iOS App Store" profile, uploads it, tags the commit `ios-build-<n>` and waits for TestFlight to
     finish processing. The run summary shows the result.

- **Version**: every upload bumps the last number: 1.0.1, 1.0.2, … (one more than the newest version already in
  App Store Connect, so a failed upload doesn't skip a number). `MARKETING_VERSION` on the `ClawbanIOS` target in
  `project.yml` holds just major.minor; change it to `"1.1"` and the next upload is 1.1.0. The build number is the
  commit count of `main`, so it always goes up.
- Opt a commit out with `[skip testflight]` in its message (or a `TestFlight: none` line).
- iOS-only commits don't build a Mac beta (`scripts/ci-release-plan.sh` ignores `Sources/ClawbanIOS/` and the iOS
  scripts). Commits that change `project.yml` count for both.
- Force an upload: `gh workflow run ios.yml -f force=true` (Actions → iOS → Run workflow).
- Check the plan before pushing: `./scripts/ci-ios-plan.sh -v`.
- Manual upload when the runner is down (on the build Mac): `./scripts/testflight.sh`. `ARCHIVE_ONLY=1` stops
  before uploading. Check `gh run list --workflow ios.yml -L 3` first so you don't race a CI upload.

## The build Mac

Nothing is stored in GitHub. The runner reads everything from the Mac:

- **App Store Connect API key**: `~/.donzo-release/env` (`DONZO_ASC_KEY_ID`, `DONZO_ASC_ISSUER_ID`,
  `DONZO_ASC_KEY_PATH`), shared with Sid's other apps. Point `CLAWBAN_ASC_ENV` at another file to use a different key.
- **Signing**: "Apple Distribution: SpareChange Incorporated (NYC)" in the login keychain (the runner's
  LaunchAgent must not have `SessionCreate`; see `docs/releasing.md`). `scripts/ios-signing.py` registers the bundle
  ID, and creates/renews the "Clawban iOS App Store" profile through the API when it's missing or within 14 days of
  expiring, installing it in `~/Library/Developer/Xcode/UserData/Provisioning Profiles`.
- **App Store Connect app record**: made by hand (the API can't). Without it `ios-signing.py` stops the upload
  with a message saying so.

## One-time setup (done once per app)

1. App Store Connect → Apps → **+** → New App: platform iOS, name "Clawban" (or whatever is free), bundle ID
   `com.sidpremkumar.clawban.ios`, any SKU.
2. TestFlight → Internal Testing → create a group, add testers, and turn on automatic distribution so every new
   build reaches them.
3. Push to `main` (or `gh workflow run ios.yml -f force=true`).
