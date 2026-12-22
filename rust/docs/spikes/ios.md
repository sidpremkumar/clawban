# Spike: the iPhone app, a Swift shell hosting Rune

**Verdict: go on D12.** A 15-line SwiftUI shell hosts a Rune screen built from our Rust. It runs in the Simulator, builds
for a device and archives, and the archive has none of the private APIs from Rune #9385. Typing, autocorrect, selection
and keyboard avoidance work. Before cutover it still needs a run on a real iPhone, which this spike didn't have.

Four things to know before porting screens:

1. **We would be early.** opencode-mobile, the reference for this route, doesn't host a Rune view. Its
   `ios/tools/rune-ios-bridge` compiles Rune's Mermaid and SVG code against a stub and returns JSON and bitmaps; its
   screens are SwiftUI. It says nothing about review, text input or frame rate for an app drawn by Rune.
2. **The app gets bigger.** The spike is a 34.4 MB binary, 16.6 MB zipped, before any real screen.
3. **Rune's kit is sized for the desktop.** Its body text is smaller than iOS's, and it ignores the user's text size
   unless the app passes it in. The port needs its own iPhone type scale.

4. **`clawban-kit` doesn't build for the iPhone.** Since S3, its `webview` uses `WKWebView` through AppKit. The spike
   doesn't need the kit, so `apps/ios/Cargo.toml` leaves it out. Before a real screen uses the kit, `webview` and its
   AppKit dependencies have to be limited to `cfg(target_os = "macos")`. Once they are, `rust-ios.yml` should also watch
   `rust/crates/clawban-kit/**`: today nothing would notice the kit breaking the iPhone build.

## What was built

| Piece | Where |
| --- | --- |
| The screen, and `clawban_ios_create_view()` | `rust/apps/ios/src/` |
| The Swift shell and its privacy manifest | `rust/apps/ios/shell/` |
| The build script, a wrapper around Rune's own `scripts/ios-lib` | `rust/scripts/build-ios-xcframework.sh` |
| Rune's `RuneView` Swift package, copied unmodified | `rust/apps/ios/RuneView/` |
| Target and scheme `ClawbanIOSRuneSpike`, never signed | `project.yml` |

```sh
xcodegen generate
xcodebuild -project Clawban.xcodeproj -scheme ClawbanIOSRuneSpike \
  -destination 'platform=iOS Simulator,name=iPhone 17 Pro' -derivedDataPath build/SpikeDD build
xcrun simctl boot 'iPhone 17 Pro'; open -a Simulator
xcrun simctl install booted build/SpikeDD/Build/Products/Debug-iphonesimulator/ClawbanIOSRuneSpike.app
xcrun simctl launch booted com.sidpremkumar.clawban.ios.runespike
```

It needs `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`, and an iOS Simulator runtime to run
(`xcodebuild -downloadPlatform iOS`).

**`RuneView` is a copy, not a reference.** SwiftPM can only depend on a repo whose `Package.swift` is at its root, and
Rune's is in `ios/RuneView`. Pointing at Cargo's checkout would break `xcodegen generate` on any machine that hasn't
fetched it, the Mac app's CI included. The build script compares the copy with the pinned Rune and fails if they differ.

**The Rust is built twice per Xcode build.** Xcode looks for the XCFramework while it plans a build, before any script
phase runs, so a phase alone fails on a fresh clone, and naming the XCFramework as its output is a dependency cycle. The
scheme's pre-action builds it; the phase repeats it, because a failing pre-action doesn't fail the build. The repeat takes
about 4 seconds.

**Rune's module map is incomplete.** The one `ios-lib` writes leaves out AVFoundation, AudioToolbox, CoreMedia,
CoreVideo, IOSurface, Network and Security, and the app doesn't link. `include/module.modulemap` has the full list.

## Build times and size

Apple M3 Pro, Xcode 26.6, Rust 1.99.1, release profile:

| Build of the XCFramework (device and Simulator) | Time |
| --- | --- |
| Cold | 3 min 51 s, with a small test build running beside it |
| After touching `apps/ios` | 12 s |
| Nothing changed | 4 s |

| Archive | Size |
| --- | --- |
| `ClawbanIOSRuneSpike` (binary, stripped) | 34,427,568 bytes |
| `Info.plist` | 1,146 bytes |
| `PrivacyInfo.xcprivacy` | 719 bytes |
| `PkgInfo` | 8 bytes |
| The app, zipped | 16.6 MB |

App Store Connect reports its own download size, so take the zip as a guide. Link-time optimisation and dropping Rune's
unused default features (video, camera, spelling dictionaries) weren't tried and should shrink it. Dropping features
means changing how `rust/Cargo.toml` declares Rune. The binary has symbol names but no line numbers for Rust, so crash
reports will name functions only.

## Text input

iPhone 17 Pro Simulator, iOS 26.5, driven by UI tests that tap the real software keyboard. A plain SwiftUI `TextField`
got the same taps.

| | Rune | SwiftUI field |
| --- | --- | --- |
| Autocorrect | Works: "teh helo" became "the help" | The same text |
| Suggestions above the keyboard | Work | Work |
| Spelling marks | **None**, with the default settings | Red dots under the misspelt word |
| Double-tap to select, with handles | Works | Works |
| Dragging a handle | Works, and the menu hides and comes back | Not reached by the test |
| Loupe while dragging | **Missing**. `IOS.md` lists it as a follow-up | Not compared |
| Edit menu | Cut, Copy, Paste, Select All | Also has "Replace…" |
| Dictation | The key shows and iOS asks to turn it on. **No speech was tried** | The same |
| Return key | A blue tick, for a one-line field | Return |

- **Keyboard:** the field rises with it and is never covered, in any frame of a recording, in portrait and landscape.
  Dragging the list down over the keyboard puts it away.
- **Scrolling:** a flick carries on and slows down. The list builds only the rows near the screen.
- **Rotation, safe areas, dark mode, larger text and coming back from the background** all work. Larger text needs
  `cx.kit().with_text_scale(cx.system_text_scale())`.
- **Accessibility:** iOS sees the title, button, rows and field with the right roles, labels and values. VoiceOver itself
  wasn't tried.

The missing loupe is the one a user would notice. It is a gap to accept or fix in Rune, not a reason to stop.

**Not tested:** a real iPhone, frame rate and 120 Hz, battery, speech, the space-bar cursor, and keyboards for Chinese,
Japanese or Korean.

## Private APIs

Rune #9385 was fixed by #10069, which our pin includes: the private calls are behind the Cargo feature
`apple-private-apis`, off by default. **The opt-out is to leave that feature off**, along with `macos-backdrop` and
`macos-background-cursor`. Nothing in `rust/` turns them on.

Rune's own audit searches the binary's symbols and strings for the whole list (`_windowResize`, `_helpCursor`,
`_zoomInCursor`, `_zoomOutCursor`, `busyButClickableCursor`, `CGSMainConnectionID`, `CGSSetWindowBackgroundBlurRadius`,
`_wantsKeyDownForEvent:`, `libicucore`, `ubrk_` and more). On the archived app:

```
OK: …/ClawbanIOSRuneSpike.app/ClawbanIOSRuneSpike (nm + strings)
check-apple-private-apis: passed (1 artifact(s) clean)
```

Run it on the linked app. On the static library it fails, because Apple's `nm` can't read some of rustc's objects. Also:

- `dlopen` and `dlsym` are used for public CoreGraphics colour space names (`rune-gpu`, `metal/surface/edr.rs`).
- Rune's camera and microphone code is linked in but stripped from the Release binary, which has no `AVCaptureDevice` and
  no `requestRecordPermission`. So no camera or microphone usage text is needed. Check again if the port uses media.

This doesn't predict review: only an upload runs Apple's own scan.

## Info.plist and privacy manifest

| Key | Spike | opencode-mobile |
| --- | --- | --- |
| `ITSAppUsesNonExemptEncryption` | `false` | `false` |
| `CADisableMinimumFrameDurationOnPhone` | `true` | `true` |
| `UIApplicationSupportsIndirectInputEvents` | `true`, as Rune's `ios-app` sets | not set |
| Privacy: tracking | none | none |
| Privacy: file timestamps | `C617.1` | `C617.1`, `3B52.1` |
| Privacy: UserDefaults, boot time | not declared, not in the binary | declared, for its Swift code |

`ClawbanIOS` has no privacy manifest and doesn't set the frame-rate key today. Rune's default manifest declares no API
use, which is wrong for us: the binary imports `stat`, `fstat`, `lstat` and `fstatat`, which Apple wants a reason for.

## At cutover

The shell moves into the existing `ClawbanIOS` target, with bundle id `com.sidpremkumar.clawban.ios`, and
`ClawbanIOSRuneSpike` is deleted.

**`project.yml`**, target `ClawbanIOS`: change `sources` to `rust/apps/ios/shell`, and add the `RuneView` and XCFramework
dependencies, the build phase, the scheme's pre-action, `CADisableMinimumFrameDurationOnPhone` and `EXCLUDED_ARCHS`. Keep
its signing settings, icon and version. **Don't bring `CODE_SIGNING_ALLOWED: "NO"` across**: the upload would fail.

**`scripts/testflight.sh`**: one line before `xcodegen generate` (line 40). The scheme would build it anyway, but here a
failure stops the script with a clear error.

```sh
rust/scripts/build-ios-xcframework.sh
```

**`scripts/ci-ios-plan.sh`**: `IOS_APP` (line 20). Without this, a Rust change never reaches TestFlight.

```sh
IOS_APP='^rust/(apps/ios|crates)/|^rust/(Cargo\.(toml|lock)|rust-toolchain\.toml)$|^rust/scripts/build-ios-xcframework\.sh$|^project\.yml$'
```

**`.github/workflows/ios.yml`**:

- Lines 14 to 18, the watched paths: replace `Sources/ClawbanIOS/**` with `rust/apps/ios/**`, `rust/crates/**`,
  `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/rust-toolchain.toml` and `rust/scripts/build-ios-xcframework.sh`.
- Line 34, `timeout-minutes: 20`: raise to 60 for a cold Rust build.
- Before "Generate the Xcode project" (line 43), add the "Find rustup", "Install the pinned toolchain and the iPhone
  targets" and "Build the XCFramework" steps from `rust-ios.yml`. The `testflight` job needs the first two before
  "Upload to TestFlight"; the script builds the XCFramework there.

Then delete `rust-ios.yml`. One more file, which the brief didn't list: `scripts/ci-release-plan.sh` line 27 keeps
iPhone-only commits from building a Mac beta by naming `Sources/ClawbanIOS/`. Add `rust/apps/ios/` there.

**First upload.** Run the app on a real iPhone first. Then send the first build to an **internal testers group only**, and
read App Store Connect's processing email for private-API or privacy-manifest warnings before anyone else gets it.
Internal builds skip Beta App Review, so also put one through external review before relying on this for a release.
