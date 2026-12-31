# Clawban for iPhone

The app is in `blood/ios`, bundle ID `com.sidpremkumar.clawban.ios`. Every screen is drawn by Blood, inside a small shell in
Objective-C. It shows made-up boards until it is paired with a Mac, and
then that Mac's, to look at only: [ios-connection.md](ios-connection.md).

| Piece | Where |
| --- | --- |
| Data, navigation and screens | `blood/ios/*.blood`; what it shares with the Mac app is in `blood/kit`, `blood/screens` and others |
| The connection to the Mac, in Swift | `blood/ios/app/MacConnection.swift` and the package in `blood/link` |
| The shell: the app, its view, and the web view for canvases | `blood/ios/app/` |
| The Xcode project, made by XcodeGen | `blood/ios/app/project.yml` |
| App icon and accent colour | `blood/ios/app/Assets.xcassets` |

Home is the chat with the board's captain. From 600 pt wide (landscape on a large phone, the iPhone Duo's open screen) the
canvas is beside it. Phones that keep a column free for the clock get a side rail there in place of the tabs.

**Merging or pushing to `main` uploads a TestFlight build** when the iOS app changed. Testers in the App Store
Connect internal group get it once Apple finishes processing (usually 5–15 min).

## Working on it

`blood/AGENTS.md` says how to get Blood. Then, on an Apple silicon Mac with Xcode and XcodeGen:

```sh
blood/ios/app/build.sh                     # for the simulator
blood/ios/app/build.sh test                # and its UI tests, in a simulator of its own without a window
blood/ios/app/build.sh archive 0.0.1 1     # for a real iPhone, looked over; neither signed nor sent. What CI runs on PRs
```

- Builds made this way have the id `dev.clawban.blood.phone`. Only `scripts/testflight.sh` gives the app its real one.
- An archive is checked by `blood/ios/app/public.sh`: every name the app asks iOS for is in Apple's headers or is one of Swift's own, and the icon, the line
  about encryption and the file about privacy are right.
- When the app starts to use another package, add it to `IOS_APP` in `scripts/ci-ios-plan.sh`; a test fails until you do.
- `Info.plist` says that the app uses no encryption that Apple wants to hear about: all of it is Apple's CryptoKit.
- New `Info.plist` keys (usage descriptions, URL schemes) go under the target's `info.properties` in `blood/ios/app/project.yml`.

## What happens on a push to main

`.github/workflows/ios.yml` runs on the same self-hosted runners as `ci.yml` (`clawban-build-mac`, on Sid's Mac).

1. **build**, on PRs that change the iPhone's own things (not forks): the unsigned archive above. A PR that only changes a package that both
   apps use doesn't run it. If such a change breaks only the iPhone's archive, that shows on `main` as a red iOS run, and nothing is uploaded.
2. **testflight**, `main` only:
   - **Plan**: `scripts/ci-ios-plan.sh` compares `main` with the newest `ios-build-<n>` tag. If nothing the
     app is built from changed (`blood/ios`, the packages it uses, the version of Blood), it prints `none` and nothing is uploaded.
   - **At most one upload a day**: what changes within 24 hours of the last one goes along with the first push after that. The price: a shared
     change that breaks only the iPhone's archive can stay unseen until the next upload.
   - **Upload**: `scripts/testflight.sh` archives Release, signs it with the "Apple Distribution" identity and the
     "Clawban iOS App Store" profile, looks it over, uploads it and tags the commit `ios-build-<n>`.

- **Version**: every upload bumps the last number: 1.0.1, 1.0.2, … (one more than the newest version already in
  App Store Connect, so a failed upload doesn't skip a number). `BASE` in `scripts/testflight.sh` holds just major.minor; change
  it to `1.1` and the next upload is 1.1.0. The build number is the commit count of `main`, so it always goes up.
- Opt a commit out with `[skip testflight]` in its message (or a `TestFlight: none` line).
- A commit that only changes `blood/ios` doesn't build a Mac beta (`scripts/ci-release-plan.sh`). One in a package that both apps use
  builds both.
- Force an upload, also within the day: `gh workflow run ios.yml -f force=true` (Actions → iOS → Run workflow).
- Check the plan before pushing: `./scripts/ci-ios-plan.sh -v`.
- Manual upload when the runner is down (on the build Mac): `./scripts/testflight.sh`. `ARCHIVE_ONLY=1` stops
  before uploading. Check `gh run list --workflow ios.yml -L 3` first so you don't race a CI upload.

## The build Mac

Nothing is stored in GitHub. The runner reads everything from the Mac. `scripts/app-store.sh` asks App Store Connect,
with the tools that come with macOS (`curl`, `jq`, `openssl`):

- **App Store Connect API key**: `~/.donzo-release/env` (`DONZO_ASC_KEY_ID`, `DONZO_ASC_ISSUER_ID`,
  `DONZO_ASC_KEY_PATH`), shared with Sid's other apps. Point `CLAWBAN_ASC_ENV` at another file to use a different key.
- **Signing**: "Apple Distribution: SpareChange Incorporated (NYC)" in the login keychain (the runner's
  LaunchAgent must not have `SessionCreate`; see `docs/releasing.md`). `scripts/app-store.sh ios-signing`
  creates/renews the "Clawban iOS App Store" profile through the API when it's missing or within 14 days of
  expiring, installing it in `~/Library/Developer/Xcode/UserData/Provisioning Profiles`.
- **App Store Connect app record**: made by hand (the API can't). Without it the upload stops
  with a message saying so.

## One-time setup (done once per app)

1. App Store Connect → Apps → **+** → New App: platform iOS, name "Clawban" (or whatever is free), bundle ID
   `com.sidpremkumar.clawban.ios`, any SKU.
2. TestFlight → Internal Testing → create a group, add testers, and turn on automatic distribution so every new
   build reaches them.
3. Push to `main` (or `gh workflow run ios.yml -f force=true`).
