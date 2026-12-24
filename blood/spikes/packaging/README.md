# Blood trial: a Mac app bundle, signing and updates

Can a Mac app written in [Blood](https://github.com/anomalyco/blood) 0.0.19 be bundled, signed and updated safely?

**Yes, with about 350 lines of Objective-C beside it.** Blood itself has no updater, link handling or bundling. Sparkle and
Apple's `codesign` do the checking, and Blood stays unpatched.

**Does an installed Rust app accept the Blood app as its update? Yes, but only if the Blood app installs itself.** The Rust
app's updater, unchanged, accepts the Blood bundle. It then starts the *new* app with `--apply-update` and quits, and the new
app has to put itself in place. A Blood app without that step passes every check and is never installed. Here the step is
33 lines of Blood and 51 of Objective-C, and with it the update goes through.

All of this was proven with throwaway, self-signed certificates. [Only Sid's Mac](#what-only-sids-mac-can-prove) can prove the
rest.

## Run it

```sh
cd blood/spikes/packaging
scripts/lab.sh
```

It builds, signs, updates, runs every refusal and the handover, and cleans up: about 3 minutes once the Rust app is built.
`--no-rust` leaves out the handover. `LAB_PAUSE=1` waits with 0.1.1001 open for you to update it by hand,
`LAB_SHOTS=<folder>` saves pictures, and `CARGO_TARGET_DIR` says where the Rust app is built. Sparkle, the Rust signing tool and
the Rust bundle stay in `rust/target`, which Git ignores. Some checks press Sparkle's buttons themselves, so windows come and go.

## Results

| Part | Answer | What was seen |
|---|---|---|
| Bundle | Yes | `Clawban.app` with icon, link scheme, macOS 15 as the lowest version, two helpers and Sparkle.framework |
| Signing | Yes | Signed from the inside out; `codesign --verify --deep --strict` passes |
| Hardened runtime | Yes, for Blood | The Blood window needs no entitlement. Sparkle doesn't load without `com.apple.security.cs.disable-library-validation` when self-signed |
| Sparkle from Blood | Yes | "Check for Updates…", update found, install and relaunch |
| 0.1.1001 to 0.1.1002 | Yes | Same files as the build, valid signature, data file unchanged |
| One byte of the zip changed | Refused | By Sparkle |
| Zip signed with another Sparkle key | Refused | By Sparkle |
| Feed signed with another key, or not at all | Refused | By Sparkle, when the app sets `SURequireSignedFeed` |
| Older version | Not offered | "Up to date" |
| Older version that the feed calls newer | Refused | By Sparkle's installer |
| App signed by another certificate | Refused | **By our own check. Sparkle alone installs it** |
| Handover from the Rust app | Yes, with `--apply-update` | Then the Blood app updated itself with Sparkle |
| Link in the lab scheme | Yes | Reaches the running app, and starts a closed one. No second copy |
| Quit or killed during the download | No harm | Still 0.1.1001, and it opens |
| Quit at "Ready to Install" | No harm | 0.1.1002 is installed whole, and isn't reopened |
| Guard | Works | Accepts the lab id and scheme; refuses nine others, including the real id, which it won't sign either |

After each refusal the installed app had the same files and a valid signature. That was checked again after quitting, because
that is when Sparkle installs what it put off. The same updates with nothing wrong did install.

The tests pass plain, with `--asan` and with `--ubsan` (12 each). A test made to fail was reported as failing, and removed.

### Measurements

| | |
|---|---|
| `Clawban.app` | 5.9 MB, of which Sparkle is 3.0 MB |
| Zip | 2.8 MB |
| The Blood program | 1.5 MB, arm64 only; each helper 149 KB |
| Start to open window | 150 to 220 ms; 370 to 770 ms the first time after installing |
| Linked libraries | Only macOS's own: AppKit, Foundation, Security, Metal, QuartzCore, CoreText, CoreGraphics, ImageIO, UniformTypeIdentifiers, Carbon, CoreVideo, IOSurface, CoreFoundation, libSystem, libobjc |
| Code | 348 lines of Blood, 16 for the helpers, 115 of tests; 345 of Objective-C; 650 of lab scripts |
| Time taken | About one hour, by an AI agent, including reading Sparkle's and the Rust updater's source |

This is a tiny window, so its size and start time say little about a whole Clawban.

## The handover from the Rust app

Two runs show it, because macOS won't start a self-signed app that names a team, and the Rust app wants an update that does:

1. A Rust copy that checks the team and the certificate got to "Update ready" with the right Blood bundle, and refused one
   signed by another certificate.
2. A Rust copy that takes any valid signature installed the Blood app. The boards were unchanged.

Nobody has yet seen both in one go; a real certificate allows that. A Blood release that takes over from the Rust app needs:

- the same bundle id, a version equal to the feed's, and a program called `Contents/MacOS/clawban`
- the same Apple Development certificate and team, and an entry in the Rust app's signed feed
- to exit with 0 at once when started with `--stage-warm`. A Blood app that opens its window instead held the update up by
  about 20 seconds
- to handle `--apply-update`: wait for the old app to quit, swap the two bundles in one step, and open the new one. If it
  doesn't start, it swaps them back. That path back is only tested in part (the swap itself), not with a real app that
  fails to start
- `SUPublicEDKey` in Info.plist: Sparkle refuses an update that drops it

## Keeping an Apple Silicon build from Intel Macs

Blood builds were arm64 only here. Neither point could be tested on this Mac; both come from the source.

- **Sparkle:** the feed item needs `<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>`. Sparkle doesn't look at
  the app itself. The lab's feed has the line; `scripts/rune/appcast.sh` doesn't yet, so it would have to be added.
- **The Rust app's feed:** it lists builds by processor. With only `darwin-aarch64` in it, there is nothing for an Intel Mac.

## Gaps, and the smallest way round each

| Gap | Way round, with Blood unpatched |
|---|---|
| Blood has no updater | Sparkle, started from `native/sparkle.m` |
| `blood check` refuses the `-F` linker flag, so Sparkle can't be linked | Load it when the app starts, with `NSBundle`. The few Sparkle names used are declared by hand, so a new Sparkle version needs a check |
| Sparkle installs an app signed by anyone if the Sparkle key is right | Check the unpacked app against a requirement in Info.plist before installing (`wrong_signer` in `native/sparkle.m`) |
| That check doesn't run for silent updates | `SUAllowsAutomaticUpdates` is off, so updates always ask. The Swift app installed silently |
| If the app dies between Sparkle unpacking an update and our check, Sparkle may still install it. Not tested | Needs a stolen Sparkle key and a crash at that moment. Closing it means changing Sparkle's installer |
| The check looks in Sparkle's cache folder, which isn't a documented place | If it finds no app, or more than one, it refuses |
| Blood's window code has no link handling | An Apple event handler in `native/app.m` |
| Only a package's entry may use the machine, so one package can't build three programs | A package per helper, in `helpers/` |
| No bundling command | `bundle` and `sign` in `scripts/lab.sh` |

Sparkle's release notes stay blank while its window is behind other apps, and appear when it comes to the front. That is
WebKit saving work, not Blood.

### Drafts for the Blood repo (not filed)

- **`ld_flags` can't name a framework folder.** `ld_flags: ["-Fvendor"]` with `frameworks: ["Sparkle"]` is refused, though the
  folder is inside the package. Apps that ship a framework can't link it.
- **A second `main` builds only as far as "unsupported generics".** `pub fn main() -> u8 needs { std.sys.Stdio }` in a namespace
  other than the entry passes `blood check`, and `blood build packaging.mcp.main` fails with that message. It should say that
  only the entry may do this, or build it.

## What only Sid's Mac can prove

- **The real certificate.** The requirement would be `anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.12]
  and certificate leaf[subject.OU] = <team>`. With it: the whole handover in one go, and whether Sparkle still needs the
  entitlement when both are signed by the same team.
- **The real Sparkle key,** with the feeds that installed copies read.
- **A signed iPhone archive.** Nothing about the iPhone was tried here.

## Files

- `src/`: the app. `take_over.blood` is the Rust handover; `args.blood` reads what the Rust updater passes
- `native/`: events and links (`app.m`), Sparkle and the certificate check (`sparkle.m`), the swap (`handover.m`)
- `helpers/`: stand-ins for `clawban-mcp` and `clawban-rex-hook`
- `scripts/`: `lab.sh`, its guard and handover, a small server, and a Swift tool for quitting apps and taking pictures
- `proof/`: pictures of the update
