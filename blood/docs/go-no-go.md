# What the seven Blood trials found

Can Clawban be rewritten in [Blood](https://github.com/anomalyco/blood) 0.0.19, as released? **Yes, with Apple-native code beside it. But
nothing so far shows that Blood itself saves memory or CPU.** The user has seen these figures and chose to build; lower memory and CPU stays
the goal. This report says what was found and how to build with it. It asks for no decision. The plan is in [PLAN.md](../PLAN.md).

- [Memory and CPU](#memory-and-cpu)
- [The seven trials](#the-seven-trials)
- [What the build takes from this](#what-the-build-takes-from-this)
- [Intel Macs](#intel-macs)
- [Proposal: CI for Blood](#proposal-ci-for-blood)
- [Draft issues for the Blood repo](#draft-issues-for-the-blood-repo)

## Memory and CPU

Release builds in a real 1400 × 900 window on an M3 Pro, beside screens in Rune, the toolkit the Rust app uses. CPU is a share of one core.
Unless a row says otherwise, figures are averages of one run a scene.

**The board** ([figures](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#cpu-memory-and-start-time)):

| Scene | Blood | Rune | |
| --- | --- | --- | --- |
| Memory, idle and hidden | 71 MB | 49 MB | **Blood is worse** |
| Memory, idle and visible | 64 MB, plus a 10 MB helper | 68 MB | **Blood is slightly worse** with its helper counted |
| Start to the first window, middle of five | 189 ms | 152 ms | **Blood is worse** |
| Highest memory while starting | 260 MB | 192 MB | **Blood is worse** |
| Highest memory during a drag | 286 MB | 230 MB | **Blood is worse** |
| Memory while scrolling 2,000 cards | 210 MB | 224 MB | About even |
| CPU, idle | 0.01% | 0.01% | Even |
| CPU, scrolling 2,000 cards | 16.9% | 17.4% | About even |
| CPU, dragging | 14.7% | 28.7% | Blood is better, but Rune's board draws more, and frames weren't counted |

**The chat, with one spinner** ([figures](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#cpu-memory-and-start-time)). Rune's chat is shorter and has a sidebar:

| Scene | Blood | Rune | |
| --- | --- | --- | --- |
| Blood's own spinner | 23.4% CPU, 223 MB | 9.8% CPU, 216 MB | **Blood is worse** |
| The same, window hidden | 16.6% CPU, 239 MB | 0.01% CPU, 53 MB | **Blood is worse**: it goes on drawing, Rune stops |
| Blood's spinner slowed to 29 frames a second | 5.5% CPU, 213 MB | 9.8% CPU, 216 MB | Lower CPU, but needs a way round in our main loop |
| The spinner as a Core Animation layer | 0.03% CPU, 92 MB | not tried | The saving is Apple's, not Blood's. A layer over a Rune window should do the same |
| Scrolling the chat | 31.3% CPU, 222 MB | not measured | Nearly twice Blood's own board |
| Idle, visible | 0.03% CPU, about 86 MB once settled | not measured | |
| Idle, hidden | 0.03% CPU, 104 MB | 53 MB, with its spinner stopped | **Blood is worse** |

What these figures don't show:

- **The trials are far smaller than Clawban.** The whole Rust app holds 119 to 126 MB idle. A small screen under that is no saving, and
  the [board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#cpu-memory-and-start-time) goes over it while scrolling, while dragging and with a web page open.
- The screens on the two sides are alike, not the same, and GPU time and macOS's window server are in no figure
  ([board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#cpu-memory-and-start-time), [chat](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#cpu-memory-and-start-time)).
- The iPhone trial measured 25 MB and 0% CPU idle, [in the simulator only](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#cpu-and-memory), and has no Rust
  figure beside it.
- The one part that was clearly leaner has no window: the stdio bridge held [1.0 MB against 1.6 MB](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#measurements)
  and started in about half the time.

The plan's [checkpoint](../PLAN.md#the-checkpoint-and-what-counts-as-better) compares the same screens on both sides, with a margin for noise.

## The seven trials

| Trial | Verdict | Evidence |
| --- | --- | --- |
| [Storage](#storage) | **Yes** | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md), [#368](https://github.com/sidpremkumar/clawban/pull/368) |
| [Packaging and updates](#packaging-and-updates) | **Yes**, with about 350 lines of Objective-C | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md), [#369](https://github.com/sidpremkumar/clawban/pull/369) |
| [HTTPS](#https) | **Yes**, through Apple's networking | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md), [#371](https://github.com/sidpremkumar/clawban/pull/371) |
| [Board, right click and web view](#board-right-click-and-web-view) | **Yes**; right click and web view need native code | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md), [#372](https://github.com/sidpremkumar/clawban/pull/372) |
| [Chat screen](#chat-screen) | **Yes, with conditions**; text input only with a native composer | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md), [#374](https://github.com/sidpremkumar/clawban/pull/374) |
| [MCP server and bridge](#mcp-server-and-bridge) | Bridge **yes**; server **yes** for the three tools tried, **partly** for all of Clawban's | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md), [#375](https://github.com/sidpremkumar/clawban/pull/375) |
| [iPhone](#iphone) | **Yes, in the simulator and as an unsigned archive**, with our own UIKit view | [README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md), [#376](https://github.com/sidpremkumar/clawban/pull/376) |

### Storage

**Yes.** Blood reads the Rust app's `workspace.json`, changes it and writes it back, and the Rust store finds only the two intended edits. It
took no native code ([README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#each-part)).

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#gaps-and-the-smallest-way-round-each-without-patching-blood) | Way round |
| --- | --- |
| Wrong types inside nested parts (columns, agent links, mates) go unnoticed. The trial's choice, not Blood's limit | Records for those parts too |
| By default half a surrogate pair turns into U+FFFD without an error | `std.json.ParseOptions { surrogates: .Reject }`, found [in the review of #375](https://github.com/sidpremkumar/clawban/pull/375#discussion_r5026722815). It replaces the trial's own scanner |
| A derived record drops keys it doesn't know | Keep every key the record doesn't write back itself |
| `std.time` ends in 2262 and writes dates differently from Rust | Our own `time.blood` |
| `std.sys.AtomicFile` names temporary files its own way, so Rust wouldn't clear them | Our own `folder.blood`, from the same std calls |

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#not-tried):** a real power cut or full disk, other disks and Macs, saving on another thread and
telling the user when it fails, settings, secrets, canvases, migrations, the import from Swift, and T3 Code's real database.

### Packaging and updates

**Yes.** A Blood app was bundled, signed and updated through Sparkle, and bad updates were refused. The Rust app accepts it as its update
only if the Blood app installs itself when started with `--apply-update`; that is 33 lines of Blood and 51 of Objective-C
([README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#results)). [The lab update it found](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/proof/update-found.png).

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#gaps-and-the-smallest-way-round-each) | Way round |
| --- | --- |
| Blood has no updater, and can't link a framework from a folder | Load Sparkle when the app starts. A new Sparkle version needs a check |
| Sparkle installs an app signed by anyone if the Sparkle key is right | Our own certificate check before installing |
| That check doesn't run for silent updates, so in the trial the user must click | Not closed. [The plan](../PLAN.md#what-to-know-first) is to start the checked install ourselves, and to ask the user if that can't be made safe |
| If the app dies between Sparkle's unpacking and our check, Sparkle may still install (not tested) | Not closed. It takes a stolen Sparkle key and a crash at that moment; closing it means changing Sparkle's installer |
| No link handling, no bundling command, one program a package | An Apple event handler, a script, and a package for each helper |

**Not proven:** the whole Rust to Blood handover in one go with the real certificate, whether Sparkle still needs its entitlement then, the
real Sparkle key with the real feeds, and a signed iPhone archive. [Only Sid's Mac can show
these](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#what-only-sids-mac-can-prove). Going back after a new app that fails to start is [only tested in
part](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#the-handover-from-the-rust-app).

### HTTPS

**Yes**, through Apple's URLSession: requests, streaming, limits, cancelling, errors and T3 Code's WebSocket transport. Downloads that must
not reach this machine or its network use Network.framework and an HTTP reader of our own. No Blood TLS is involved
([README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#cases)).

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#gaps) | Way round |
| --- | --- |
| URLSession repeats a GET by itself when a server hangs up | Use GET only where a repeat is harmless |
| `text/plain` streams are held back until 512 bytes | None needed if the services stream JSON or event streams; not checked with them |
| A secret isn't sealed: any package can read its text | A check that only one file reads it |
| A wrong name and an untrusted issuer give the same error; both are refused | About 15 more lines of Objective-C |
| Several `Set-Cookie` headers arrive joined | None given |
| A followed redirect drops only `Authorization` | Drop other token headers too, or don't follow |
| The HTTP reader for guarded downloads is ours | Keep testing it with bad input |
| A cancelled name lookup finishes in the background | None; it can't be stopped |

**Grafana over plain http.** The trial allows plain http only to `127.0.0.1` and left the rest to the build
([measurements](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#plain-http)). The plan matches Rust for this Mac and the local network, and adds a warning in
Settings for a full name. A full name also needs App Transport Security lifted for the whole app, which leaves our own check as the only
guard.

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#not-tried):** the real GitHub, Linear, Grafana and T3 Code, proxies, sleep and changing networks,
IPv6, a notarized app, Intel Macs and the iPhone.

### Board, right click and web view

**Yes.** Dragging needs no native code. Right-click menus take 102 lines of it and the web view 127
([README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md)).

![A held card and the gap under it](https://github.com/sidpremkumar/clawban/raw/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/proof/drag.png)

The pass mark, p99 under 8.33 ms, is [met for the work a frame takes](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#frame-times). In a real window two of three
runs also had about 1% late frames, and the cause was not found.

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#gaps-and-the-smallest-way-around-each) | Way round |
| --- | --- |
| Right clicks never reach the app | `menu.m` posts them back to Blood. It [stays fragile](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#right-click): it uses event numbers and class names Blood doesn't promise |
| No web view | `page.m`, over a slot Blood leaves free |
| A hosted view trails by a frame while Blood scrolls it, because of the ready-made loop | Our own loop: lay out, place the view, present. Read in Blood's source here, and used [in the chat trial](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#gaps-and-how-each-was-closed) for its composer |
| The wheel over a hosted view stays there | The web view forwards it at the end of the page |
| No accessibility actions of one's own | A More button on each card opens the menu. Rust has four real actions |
| No scroll bar or bounce where the app scrolls its own columns | Draw them ourselves. Not built |

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#not-tried):** VoiceOver by ear, a real trackpad, dragging the window's edge by hand, full screen, a
second display, displays that aren't 2x, and more than one web view.

### Chat screen

**Yes, with conditions.** 2,000 messages scroll within the frame budget for CPU: p99 of
[4.0 to 5.2 ms without a window and 5.8 to 6.3 ms in one](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#pass-marks). With the wait for the GPU counted, a frame
without a window took 8.1 to 11.6 ms, which is over.

![The chat screen after sending a message](https://github.com/sidpremkumar/clawban/raw/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/proof/chat.png)

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#gaps-and-how-each-was-closed) | Way round |
| --- | --- |
| Blood's input of several lines can't be typed in | A native `NSTextView`. With only Blood the answer for text input is **no** |
| The ready-made loop draws before the app can move a native view | Our own loop, about 60 lines |
| Text with links, code or coloured emoji can be laid out, but not measured with real fonts or drawn | [About 120 lines of ours](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#rich-text) around Blood's `layout_rich` |
| A moving thing redraws the whole window at the display's rate, also when hidden | A Core Animation layer for each |
| `View.scroll` keeps its offset when the content shrinks | `ui.VList` with our own wheel handling. No scroll bar, bounce or drag to scroll |
| Grey emoji in text | Draw them as icons. The spacing is a little off |
| A click on something Blood drew takes the keyboard from the composer | Give it back. Tab still doesn't reach Blood's buttons |
| Increase Contrast isn't read | `look.m`. Reduce Motion is the same few lines, not done |
| Past messages can't be selected or copied | **Not closed.** The plan keeps selection, with Apple's text view or one of our own ([step 3](../PLAN.md#3-board-and-chat)) |

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#not-tried):** VoiceOver, a real input method, a real trackpad, the real Increase Contrast switch,
resizing by hand, wide code blocks, images, tables, Intel Macs and more than one window.

### MCP server and bridge

**Bridge: yes. Server: yes for the three tools tried, partly for all of Clawban's.** Of 186 tool calls, all 186 gave Rust's text, and 50 of 50
HTTP requests gave the same status, headers and body ([README](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#compared-with-rust)). Bad input
[stopped neither server](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#bad-input).

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#gaps-and-the-smallest-way-round-each-without-patching-blood) | Way round |
| --- | --- |
| **A trap ends the program**, also from a task of its own. Rust answers with an error and goes on | Run the server as a process of its own that the app starts again. The bridge copes with a restart; what was being asked is lost |
| One thread does everything, so a tool that waits minutes would hold up the others | A task for each such call, answering over a pipe. **Not tried** |
| Only a package's entry gets the system's services | A package for each program |
| No file can be built into a program | A script that makes the 55 tool definitions |
| `std.json` keeps the last of two equal keys | Our own check, 13 lines |
| The `jsonrpc` package is stricter than our bridge | `std.json` alone |
| A wrong C declaration isn't noticed until it runs | A test for each C function |

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#not-tried):** the other 52 tools, tokens for Rex panes, boards that sync with Linear against Rust, the
server beside the engine in an app, a real agent as the client, and a day's running.

### iPhone

**Yes, in the simulator and as an unsigned archive.** Blood's own iPhone view controller isn't enough, so Blood draws the screen and
[about 550 lines of ours](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md) add Apple's text field, scrolling and web view.

<img src="https://github.com/sidpremkumar/clawban/raw/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/proof/typing.png" alt="Typing a new card on the iPhone, with the keyboard open" width="300">

| [Gap](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#gaps-and-the-smallest-way-round-each) | Way round |
| --- | --- |
| No real text editing | Apple's `UITextField` on a slot Blood leaves free |
| No momentum when scrolling | A `UIScrollView` that draws nothing |
| No light mode or text size | Our view passes both in |
| A clickable card has no name for VoiceOver | A button as big as the card |
| **Blood calls two functions Apple doesn't publish** | `PublicWaits.c` replaced them with public ones, until Blood 0.0.24 called those itself |
| **The name `proc_pid_rusage` stays in the program** | None found. It is only looked up when `BLOOD_PROFILE_STATS_FD` is set, which iOS doesn't do. [Only an upload shows](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#private-apple-names) whether Apple minds |
| Text of several lines wasn't tried | Probably a `UITextView` in the same kind of slot |

**[Not proven](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#not-tried):** a real iPhone, a signed archive, a TestFlight upload, iPad, several lines of text, long
lists, crash reports, and Clawban's real screens. VoiceOver itself wasn't switched on.

## What the build takes from this

| Finding | Where it goes |
| --- | --- |
| Moving things are native layers, and nothing draws while hidden ([chat](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#cpu-memory-and-start-time)) | [Step 2](../PLAN.md#2-window) |
| Our own loop, menus, composer and web view; scroll bars and bounce; VoiceOver by ear; displays that aren't 2x ([board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#not-tried), [chat](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#not-tried)) | [Step 2](../PLAN.md#2-window) |
| One shared harness for the window tests, not a copy in each ([#374](https://github.com/sidpremkumar/clawban/pull/374#discussion_r5027136830)) | [Step 2](../PLAN.md#2-window) |
| Selecting text in past messages ([chat](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#gaps-and-how-each-was-closed)) | [Step 3](../PLAN.md#3-board-and-chat) |
| Traps, waiting tools, and the server as its own process ([MCP](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#gaps-and-the-smallest-way-round-each-without-patching-blood)); an iPhone archive ready to sign ([iPhone](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#not-tried)) | [Step 4](../PLAN.md#4-early-proofs) |
| One package each for time, the data folder and the HTTP reader, which the trials have twice ([MCP](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#gaps-and-the-smallest-way-round-each-without-patching-blood)) | [Step 5](../PLAN.md#5-interfaces-and-shared-layers) |
| Records for the nested parts, and refusing half surrogate pairs ([storage](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#gaps-and-the-smallest-way-round-each-without-patching-blood)) | [Steps 5](../PLAN.md#5-interfaces-and-shared-layers) and [6](../PLAN.md#6-data-rules-and-engine) |
| Automatic installs with our certificate check, and the arm64 line in the feed ([packaging](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#gaps-and-the-smallest-way-round-each)) | [Step 10](../PLAN.md#10-updates-and-signing) |

## Intel Macs

**A Blood build here is for Apple Silicon only, and no trial ran on an Intel Mac.** The
[packaging trial](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#keeping-an-apple-silicon-build-from-intel-macs) made arm64 programs only. Whether Blood can
build for Intel was not tried.

- **Nobody loses the app by this, as far as was checked.** The captain found the published Swift builds v0.1.430 and v0.1.509 to be arm64 only,
  so no Intel Mac should have an installed copy ([#369](https://github.com/sidpremkumar/clawban/pull/369#discussion_r5026417751)).
- **Sparkle doesn't look at the app itself.** Its feed needs `<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>`. The lab's
  feed has it. `scripts/rune/appcast.sh` didn't when the trial ran, and is to be fixed on `main` in a card of its own (same comment).
- **The Rust app's feed lists builds by processor**, so with only `darwin-aarch64` in it an Intel Mac is offered nothing. This and the
  Sparkle point come from reading the source, not from a test.

## Proposal: CI for Blood

> **The user and Sid must agree to it first.** `.github/workflows/ci.yml` has it in a simpler form: a PR that changes `blood/` runs both checks, in the
> job `build-and-test`, with a Blood that the run fetches for itself and removes. The rest of this section is the proposal as it was.

**Today** every PR runs the whole Rust check on Sid's Mac, also one that touches only `blood/`:
[#376](https://github.com/sidpremkumar/clawban/pull/376/checks) took 5 min 54 s for it, and nothing in CI checks Blood.

**1. A path filter for `blood/`, inside the job.**

- PRs that change `blood/` run `blood/scripts/check.sh`, once that script exists. PRs that change only `blood/` skip the Rust check. All others
  run it as today.
- The filter can't be a `paths:` line on the workflow in [ci.yml](https://github.com/sidpremkumar/clawban/blob/main/.github/workflows/ci.yml).
  `main` requires the check `build-and-test`, and a workflow that is filtered out never reports it, so the PR would wait for ever. The
  job has to start each time and decide by itself what to run.
- `blood/` stays out of what publishes the Mac app. Since [#370](https://github.com/sidpremkumar/clawban/pull/370) the release plan counts only
  `rust/`, so nothing has to change for that until the switch.
- As now, PRs from forks get no CI.

**2. What the build Mac needs.**

| Needed | Why |
| --- | --- |
| Blood 0.0.19, exactly, and its folder on the job's `PATH` | The trials use this version ([board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#run-it)). The runner doesn't read the shell profile, as [ci.yml](https://github.com/sidpremkumar/clawban/blob/main/.github/workflows/ci.yml) says of Cargo |
| Xcode with its Command Line Tools | Blood needs the tools, and the HTTPS tests use their Python and OpenSSL ([HTTPS](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#run-it)) |
| For the iPhone: Xcode 26.5, `xcodegen` and an iPhone simulator with iOS 26.5 | What the iPhone trial used ([iPhone](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#run-it)) |
| Rust, which is there already | Comparing with the Rust store and server ([storage](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#run-it), [MCP](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#run-it)) |

**3. What stays out of CI.** Measurements and scripted window runs: they need a quiet Mac, and
[a real pointer move or lost focus spoils them](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#checks). Signing, uploading and TestFlight aren't part of this proposal.

To settle with Sid: whether Blood may be installed on that Mac, whether it has disk space for a second set of builds, and whether Blood's
check may run beside a Rust release.

## Draft issues for the Blood repo

**None of these is filed, and this build files none.** There are 24, as the trials wrote them; the details are behind each link.

Storage's first draft is left out: `std.json.ParseOptions { surrogates: .Reject }` already refuses half a surrogate pair
([#375](https://github.com/sidpremkumar/clawban/pull/375#discussion_r5026882758)).

**[Storage](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/storage/README.md#draft-issues-for-blood-not-filed)**

1. A source file called `workspace.blood` fails with "unsupported word in this position: namespace". The error should say the name is a
   manifest's.
2. `std.sys.AtomicFile`: let the caller choose the temporary file's ending, so an app can clear its own leftovers.

**[Packaging](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/packaging/README.md#drafts-for-the-blood-repo-not-filed)**

3. `ld_flags` can't name a framework folder, so an app that ships a framework can't link it.
4. A second `main` outside the entry passes `blood check`, then `blood build` says only "unsupported generics".

**[HTTPS](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/https/README.md#drafts-for-the-blood-repository-not-filed)**

5. `view_escapes` on a cloned result: the result stays tied to the parameter's slice even after `.clone()`, and the hint is to clone.
6. A generic callback's failure can't be caught: inside `try` it is refused as `unsupported closure`.

**[Board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md#drafts-for-bloods-issue-list-not-filed)**

7. Right clicks don't reach `View.on_input` on macOS.
8. `ui.app.Runner` has no hook between layout and present, so a hosted native view is a frame late.
9. No custom accessibility actions, only press and focus.
10. `measure_text` on `Window.headless` answers 0 without an error.

**[Chat screen](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md#drafts-for-the-blood-repo-not-filed)**

11. `View.editor_in` can't be typed in on macOS.
12. No way to give a list or group a name for accessibility.
13. `View.icon` is not in the accessibility tree.
14. Let `layout_rich` measure with the real fonts, and give a view that draws what it returns.
15. Draw a small moving thing without the whole window, or slower, and draw nothing while hidden.
16. Expose macOS's Increase Contrast and Reduce Motion.

**[MCP](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/mcp/README.md#draft-issues-for-blood-not-filed)**

17. A second `main` in a package: the same fault as 4, which also asks for several entries in a package. One issue would do for both.
18. A way to contain a trap in a task, so a server can answer 500 and carry on.
19. `std.json.ParseOptions`: an option to refuse a key that is there twice.
20. Building a file's text into a program.

**[iPhone](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/ios/README.md#drafts-for-the-blood-repo-not-filed)**

21. A clickable `col` disappears from VoiceOver, because it is a button without a name.
22. The runtime imports `__ulock_wait` and `__ulock_wake`. From iOS 17.4, `os_sync_wait_on_address` does the same in public.
23. `BloodViewController` turns autocorrect off, hides the field, so there is no caret, selection or paste, and doesn't pass on light mode or
    the text size.
24. A tap on a button while the keyboard is open is lost; the second one works.
