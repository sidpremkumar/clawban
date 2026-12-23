# Clawban for iPhone

Target and scheme `ClawbanIOS` in `project.yml`, bundle ID `com.sidpremkumar.clawban.ios`. Every screen is drawn by Rune
from Rust in `rust/apps/ios`, inside a small Swift shell. It runs on mock data for now (no networking or sync).

| Piece | Where |
| --- | --- |
| Data, navigation and screens | `rust/apps/ios/src/` (`lib.rs` says what each module is) |
| The Swift shell: the app, and the web view for canvases | `rust/apps/ios/shell/` |
| The C functions between them | `rust/apps/ios/src/ffi.rs`, `rust/apps/ios/include/ClawbanRune.h` |
| Rune's SwiftUI host, an unmodified copy | `rust/apps/ios/RuneView/` |
| App icon and accent colour | `Sources/ClawbanIOS/Assets.xcassets` |

Home is the chat with the board's captain. From 600 pt wide (landscape on a large phone, the iPhone Duo's open screen) the
canvas is beside it. Phones that keep a column free for the clock get a side rail there in place of the tabs.

**Merging or pushing to `main` uploads a TestFlight build** when the iOS app changed. Testers in the App Store
Connect internal group get it once Apple finishes processing (usually 5–15 min).

## Working on it

Once: install [rustup](https://rustup.rs), then `cd rust && rustup toolchain install && rustup target add
aarch64-apple-ios aarch64-apple-ios-sim`. Building the app builds the Rust first (`rust/scripts/build-ios-xcframework.sh`):
about 4 minutes the first time, then seconds. The Simulator needs an Apple silicon Mac.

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

- Most work needs no Xcode: `cd rust && cargo test -p clawban-ios` runs the state, touch and keyboard tests, and compares
  each screen with its picture in `rust/goldens/ios/`. After a change you meant, run it with `CLAWBAN_BLESS=1` and look at
  every picture it wrote.
- Shared code with the Mac app is in `rust/crates/clawban-domain` and `rust/crates/clawban-kit`, and changes there ship to
  TestFlight too. When the app starts to depend on another crate, add it to `IOS_APP` in `scripts/ci-ios-plan.sh` and to
  the paths in `ios.yml`; a test fails until you do.
- New `Info.plist` keys (usage descriptions, URL schemes) go under the target's `info.properties` in
  `project.yml`; `rust/apps/ios/shell/Info.plist` is generated and git-ignored.
- Capabilities (push, App Groups, Sign in with Apple…) need the bundle ID's capability turned on at
  developer.apple.com and the profile regenerated: delete "Clawban iOS App Store" there and the next build
  makes a new one.

## Seeing the UI without a phone

`scripts/ios-shots.sh` builds Debug, opens screens in the Simulator and saves screenshots to `build/shots/`:

```sh
scripts/ios-shots.sh                       # mate, mission:review-gate, inbox, card:CLW-212 on both frames
scripts/ios-shots.sh board card:OPS-77     # just these
DEVICES=duo NO_BUILD=1 scripts/ios-shots.sh mate
```

- `duo` is the iPhone Duo simulator (it has its own runtime, `iOS-27-2-iPhone19-4`; screenshots its main screen, the
  one with the status-bar column and side rail). `phone` is an iPhone 18 Pro.
- Screens are picked with launch arguments, which only Debug builds read. `rust/apps/ios/src/shots.rs` has the
  scenarios: add one there when you add a screen, and a golden of it.
- If `xcrun simctl` hangs or says CoreSimulator is out of date (after an Xcode update), run
  `sudo xcodebuild -runFirstLaunch` once.

## What happens on a push to main

`.github/workflows/ios.yml` runs on the same self-hosted runners as `ci.yml` (`clawban-build-mac`, on Sid's Mac).

1. **build**: the Rust, then an unsigned Debug build for a generic iPhone. Also runs on PRs that touch the iOS app (not forks).
2. **testflight**, `main` only, after the build:
   - **Plan**: `scripts/ci-ios-plan.sh` compares `main` with the newest `ios-build-<n>` tag. If nothing the
     app is built from changed (`rust/apps/ios/`, the crates it depends on, the Cargo files, its assets, `project.yml`),
     it prints `none` and nothing is uploaded.
   - **Upload**: `scripts/testflight.sh` archives Release, signs it with the "Apple Distribution" identity and the
     "Clawban iOS App Store" profile, uploads it, tags the commit `ios-build-<n>` and waits for TestFlight to
     finish processing. The run summary shows the result.

- **Version**: every upload bumps the last number: 1.0.1, 1.0.2, … (one more than the newest version already in
  App Store Connect, so a failed upload doesn't skip a number). `MARKETING_VERSION` on the `ClawbanIOS` target in
  `project.yml` holds just major.minor; change it to `"1.1"` and the next upload is 1.1.0. The build number is the
  commit count of `main`, so it always goes up.
- Opt a commit out with `[skip testflight]` in its message (or a `TestFlight: none` line).
- iOS-only commits don't build a Mac beta (`scripts/ci-release-plan.sh` ignores `rust/apps/ios/`, `Sources/ClawbanIOS/`
  and the iOS scripts). `project.yml` is the iPhone app's, so changing it uploads a TestFlight build.
- Force an upload: `gh workflow run ios.yml -f force=true` (Actions → iOS → Run workflow).
- Check the plan before pushing: `./scripts/ci-ios-plan.sh -v`.
- Manual upload when the runner is down (on the build Mac): `./scripts/testflight.sh`. `ARCHIVE_ONLY=1` stops
  before uploading. Check `gh run list --workflow ios.yml -L 3` first so you don't race a CI upload.

## The build Mac

Nothing is stored in GitHub. The runner reads everything from the Mac, which needs rustup installed once:

- **App Store Connect API key**: `~/.donzo-release/env` (`DONZO_ASC_KEY_ID`, `DONZO_ASC_ISSUER_ID`,
  `DONZO_ASC_KEY_PATH`), shared with Sid's other apps. Point `CLAWBAN_ASC_ENV` at another file to use a different key.
- **Signing**: "Apple Distribution: SpareChange Incorporated (NYC)" in the login keychain (the runner's
  LaunchAgent must not have `SessionCreate`; see `docs/releasing.md`). `clawban-xtask ios-signing` registers the bundle
  ID, and creates/renews the "Clawban iOS App Store" profile through the API when it's missing or within 14 days of
  expiring, installing it in `~/Library/Developer/Xcode/UserData/Provisioning Profiles`.
- **App Store Connect app record**: made by hand (the API can't). Without it `clawban-xtask ios-signing` stops the upload
  with a message saying so.

## One-time setup (done once per app)

1. App Store Connect → Apps → **+** → New App: platform iOS, name "Clawban" (or whatever is free), bundle ID
   `com.sidpremkumar.clawban.ios`, any SKU.
2. TestFlight → Internal Testing → create a group, add testers, and turn on automatic distribution so every new
   build reaches them.
3. Push to `main` (or `gh workflow run ios.yml -f force=true`).
