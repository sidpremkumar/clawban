# Blood trial: a Blood screen in an iPhone app

Can a screen written in [Blood](https://github.com/anomalyco/blood) 0.0.19 run inside an iPhone app, with working text input, and be archived?

**Yes, in the simulator and as an unsigned archive, if we write our own UIKit view.** Blood draws the board; about 550 lines
of our Objective-C and C add Apple's own text field, scrolling and web view. Blood stays unpatched.

**Blood's own iPhone view controller isn't enough.** It has no autocorrect, no way to select or paste text, no momentum
when scrolling, and ignores light mode and the text size.

**Not tried: a real iPhone, a signed archive, and a TestFlight upload.**

## Run it

Needs Blood 0.0.19 in `PATH`, Xcode 26.5 and `xcodegen`.

```sh
cd blood/spikes/ios
scripts/build-lib.sh        # the Blood library for iPhone and simulator, as an XCFramework
scripts/uitest.sh build
scripts/uitest.sh <simulator id>
```

`scripts/build-lib.sh` contains the two `blood build` commands. The tests tap the keys of the real software keyboard on an iPhone
17 Pro simulator with iOS 26.5, and leave pictures in `build/pictures`. Restart a newly made
simulator once before you run them. Both of mine ignored the switch to dark mode at first. On one, Apple's Settings stayed light too,
and a restart fixed it; the other was deleted without trying that, so `testDarkMode` last failed there.

## Results

"Ours" is `app/BoardView.m`. "Blood's" is its `BloodViewController`, unchanged, with the same board. The Rune column comes from
`rust/docs/spikes/ios.md`, which tried a different screen.

| Part | Ours | Blood's | Rune |
|---|---|---|---|
| Typing | Works | Works, at the end of the text only | Works |
| Autocorrect | "teh helo" became "the help" | Off: stays "teh helo" | "the help" |
| Suggestions above the keys | Work | None | Work |
| Double-tap to select, handles | Work; dragging a handle works | None | Work |
| Edit menu | Cut, Copy, Paste, Replace…, AutoFill | None | Cut, Copy, Paste, Select All |
| Paste | Works | No | Works |
| Field above the keyboard | Yes, upright and on its side | Yes, upright | |
| Flick scrolling | Carries on, and a scroll bar shows | Stops with the finger | |
| Dragging down puts the keyboard away | Works | Not tried | |
| Rotation, safe areas | Works; clear of the camera and the home bar | Works | |
| Dark mode | Follows the phone, also while running | Always dark | |
| Larger text | Follows the phone; a card grew from 65 to 132 points | Not passed on | |
| Background and back | The half-typed title is still there | Not tried | |
| VoiceOver names | Cards and Add are buttons with names; the field is a text field | The field is plain text | |
| Add with the keyboard open | One tap | Two taps: the first only puts the keyboard away | |
| `WKWebView` in the Blood screen | Scrolls with the page, is cut off at its edge, buttons work | Not tried | |

That Blood's controller has no paste, and types only at the end of the text, comes from reading its source; the rest was seen.
VoiceOver itself wasn't switched on. What it reads was checked through the UI tests. The loupe, dictation and other keyboards
weren't checked.

iOS turned "Buy" into "buy" on this simulator. A plain `UITextField` without Blood did the same.

Pictures, taken by `scripts/proof.sh`: [typing](proof/typing.png), [the new card in the list](proof/list.png),
[the card opened](proof/card.png).

### CPU and memory

Release build, iPhone 17 Pro simulator, 120 cards. Two runs of `scripts/measure.sh` gave the same memory figures.
**These are simulator figures. They don't stand for a real iPhone,** which has another graphics driver and processor.

| | CPU, of one core | Memory footprint |
|---|---|---|
| Ours, idle | 0.0% | 25 MB |
| Ours, scrolling by itself, 1500 points a second | 12 to 14% | 26 MB (peak 27 MB) |
| Ours, after scrolling | 0.0% | 26 MB |
| Blood's controller, idle | 0.0% | 20 MB |

It drew 1200 frames in 20 seconds and dropped none. Each figure covers 5 or 10 seconds, with other work running on the Mac. The
web view's own processes, which only run while a canvas is open, aren't counted. **There is no Rust figure to compare with:**
`rust/docs/spikes/ios.md` has none for CPU or memory, and I didn't build the Rust iPhone app.

```sh
xcodebuild build-for-testing -project BloodSpike.xcodeproj -scheme BloodSpike -configuration Release -destination 'generic/platform=iOS Simulator' -derivedDataPath build/DD
mkdir -p build/Release && cp -R build/DD/Build/Products/Release-iphonesimulator/BloodSpike{,Stock}.app build/Release/
scripts/measure.sh <simulator id>
```

### The archive

```sh
xcodebuild archive -project BloodSpike.xcodeproj -scheme BloodSpike -configuration Release -destination 'generic/platform=iOS' -archivePath build/BloodSpike.xcarchive -derivedDataPath build/DD CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= DEVELOPMENT_TEAM=
codesign -dvv build/BloodSpike.xcarchive/Products/Applications/BloodSpike.app
scripts/scan.py build/BloodSpike.xcarchive/Products/Applications/BloodSpike.app/BloodSpike
```

| | This trial | The Rune spike |
|---|---|---|
| Archive | Succeeds; `codesign` says "code object is not signed at all" | Not signed either |
| The program | 1,073,736 bytes | 34,427,568 bytes |
| The app, zipped | 0.49 MB | 16.6 MB |
| Library build, iPhone and simulator | About 10 s, with Blood's cache warm | 3 min 51 s cold, 12 s after a change |
| `xcodebuild archive` | 4 s, with the library already built | |

The two spikes show different screens, so the sizes say which way it goes, not how big a whole Clawban would be.
Lowest iOS version: 18.0. Blood's own library is made for 17.0 and links without warnings.

### Private Apple names

Blood's runtime calls `__ulock_wait` and `__ulock_wake`, which Apple doesn't publish. Any Blood iPhone app imports them, and Apple
may refuse an upload for that. `app/PublicWaits.c` gives the app its own functions with those names, built on Apple's public
`os_sync_wait_on_address` (iOS 17.4 and later). With it, the archive no longer imports them.

One name is left: Blood's profiler carries the text `proc_pid_rusage`, which it can look up while running. It isn't imported, and
there is no way to remove it without changing Blood. Whether Apple minds can only be learned by uploading.

### Privacy manifest

It declares boot time (`35F9.1`), because Blood calls `mach_absolute_time`, and `UserDefaults` (`CA92.1`), only because
`-scroll` on the launch line is read that way. Blood reads no file timestamps on iPhone. No tracking and no data collected.

## Gaps, and the smallest way round each

| Gap | Way round, with Blood unpatched |
|---|---|
| Blood's controller has no real text editing | A `UITextField` on a slot that Blood leaves free (`View.surface`), moved with every frame |
| No momentum when scrolling | A `UIScrollView` that draws nothing; Blood scrolls to where it says |
| No light mode or text size | The view passes both in, and the board scales its own fonts |
| A clickable card has no name for VoiceOver | A `button_box` as big as the card, with the words on top as decoration |
| The private `__ulock` calls | `app/PublicWaits.c` |
| `proc_pid_rusage` in the binary | None found |
| Multi-line text wasn't tried | Probably a `UITextView` in the same kind of slot |

With the slot, text in a Blood iPhone app is Apple's own field, not Blood's. That is also why it behaves so well.

### Drafts for the Blood repo (not filed)

- **iOS: a clickable `col` disappears from VoiceOver.** `ui.ios.visible` drops nodes without a label, and a `col` with `on_click`
  is a button without one. Its texts are still read, but nothing says it can be pressed. It could take its texts as its name.
- **iOS: the runtime imports `__ulock_wait` and `__ulock_wake`.** From iOS 17.4, `os_sync_wait_on_address` does the same in
  public.
- **iOS: `BloodViewController` turns autocorrect off and hides the field,** so there is no caret, selection or paste. It also
  doesn't pass on light mode or the text size.
- **iOS: a tap on a button while the keyboard is open is lost.** The finger going down takes the focus from the field, the keyboard
  leaves, and the button isn't pressed. The second tap works. Probably because the resize cancels the press; I didn't trace it.

## Not tried

- A real iPhone, a signed archive, a TestFlight upload, and how Apple reacts to the names above
- iPad, more than one text field, multi-line text, pictures in the list, and lists longer than 120 cards
- Crash reports, and Clawban's real screens or data. Everything on the board is made up

## Size and time

- 398 lines of Blood and 135 of its tests
- 548 lines of Objective-C and C: the view (475), the app around it (49) and `PublicWaits.c` (24)
- 320 lines of UI tests in Swift, and 155 of scripts
- About 50 minutes by an AI agent, of which about 20 were spent waiting for other trials to finish measuring

## Files

- `src/`: the board (`board.blood`), the screen (`screen.blood`), and the C functions UIKit calls (`host.blood`), with 8 tests
- `app/`: our view, the app around it, the made-up canvas and the privacy manifest
- `uitests/`: the UI tests. `StockTests.swift` records what Blood's own controller does
- `scripts/`: the library build, the UI tests, `measure.sh`, `scan.py`, and `when-quiet.sh`, which waits for the Rust checks
