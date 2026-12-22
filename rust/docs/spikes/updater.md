# Spike: bundling, Rune's updater and the Sparkle handover

**Verdict: go on D4.** A Swift lab build updated itself through Sparkle into the Rune app, and Rune's updater then moved
that same copy on to the next version. There is one hard condition: the Rune bundle must keep the Swift app's
`SUPublicEDKey`, or Sparkle refuses it.

This is what the spike found. What ships, and how: [`../releasing-rune.md`](../releasing-rune.md). Two things changed since:
leaving beta no longer moves a copy back, and `update-lab.sh` now runs the handover too.

**Not proven here:** an update between two builds signed by the real Apple Development identity. The Mac this ran on has
no Apple certificate. Run the lab once on the build Mac before cutover:

```sh
cd rust
APPLE_SIGN_IDENTITY="Apple Development: …" scripts/update-lab.sh
```

That mode is written but has never been run.

## What was run

| Check | Result |
| --- | --- |
| `scripts/bundle-mac.sh` makes an app that passes `codesign --verify --deep --strict` | yes, both helpers included |
| Beta: 0.1.1001 finds 0.1.1002, installs it and relaunches | yes |
| Beta to stable: 0.1.1002 goes back to 0.1.1001 | yes |
| Archive with one byte changed | refused: checksum mismatch |
| Manifest signed with another key | refused: Ed25519 signature verification failed |
| Archive signed by another team | refused: failed the code requirement |
| Sequence 9 after 14 | refused: sequence rollback |
| Installed app after each refusal | same files, signature still valid |
| Swift 0.1.900 updates through Sparkle to Rune 0.1.1001 | yes, once the bundle had `SUPublicEDKey` |
| Rune's updater then takes that copy to 0.1.1002 | yes, on the beta track the Swift app had saved |

`scripts/update-lab.sh` repeats everything but the two Sparkle rows, in about 35 seconds once built. The Sparkle rows
were run by hand; see [Repeating the handover](#repeating-the-handover).

Signing was self-signed with throwaway certificates. macOS kills a self-signed app that names a team, so on such a Mac
the lab proves the team check in two halves: installs run between builds that name no team, and a copy that requires
team A reaches "Update ready" for an archive signed by A and refuses one signed by B. Separately, the published
Clawban 0.1.499 passes the exact `codesign` requirement Rune uses for "Apple Development, team TD6ZPWX7QD", and fails it
for another team.

## Working configuration

- **Identity**: `apps/mac/rune.toml` holds the bundle id and URL scheme; `bundle-mac.sh` gives a lab build others. The app reads everything else
  about itself from its own Info.plist (`src/identity.rs`).
- **Bundling**: `scripts/bundle-mac.sh` wraps `rune bundle`, which has no field for extra executables, extra
  Info.plist keys, or a display name that differs from the file name. It adds those and signs again, helpers first.
- **Trust** (`src/update/config.rs`): a manifest signature is required, sequence numbers must rise, and the archive must
  be signed with an Apple Development certificate of our team. A build missing any update setting has no updater.
- **Feeds**: a `StaticJsonFeed` per track. The channel is named outright, because Rune's default feed for a beta build is
  called `dev`.
- **Track**: read from `ClawbanBetaUpdates`, the key the Swift app uses. The build can't know its track, since
  promotion ships the same archive to both.
- **Start of `main`**: `Handoff::new().init()`, then the check for `--apply-update`, before anything else.
- **Quit**: the updater asks through `request_quit_then`. Screens with unsaved work can answer `Defer`.

## Proposed layout on GitHub Releases

Same shape as today, with JSON manifests in place of appcasts:

| Release | Assets |
| --- | --- |
| `v0.1.<n>` (prerelease until promoted) | `Clawban-0.1.<n>.zip`, `beta.json`, `stable.json` |
| `beta-feed` (rolling prerelease) | `beta.json`, a copy of the newest build's |

| Track | Feed |
| --- | --- |
| Beta | `releases/download/beta-feed/beta.json` |
| Stable | `releases/latest/download/stable.json` |

Both URLs redirect. Rune follows up to five redirects and only to HTTPS. Reading a feed from GitHub itself was not
tested.

A manifest is made with `rune-update-sign manifest`: app `clawban`, artifact `mac`, target `darwin-aarch64`, with the
archive's absolute URL. It signs the channel, version, sequence, size and SHA-256.

**Sequence**: use the UTC build number (`202601010001`). It rises with every build. Each track keeps its own highest
number.

**Promotion without a rebuild**: the channel is part of what is signed, so a beta manifest can't be reused for stable.
Sign both manifests when the build is made. `stable.json` stays unread until the prerelease becomes GitHub's latest
release, which is what `promote-release.sh` already does. Promotion then needs no signing key.

**Withdrawing a stable release**: publish the older version again with a higher sequence. Stable follows its feed to an
older version; beta doesn't.

This changes one thing for users. Today, turning beta off keeps the current build until a release passes it. With
Rune, turning beta off moves the copy to the current stable build, which can be older. If the store's format changed in
between, the older build has to be able to read it.

## What the handover needs from the Rune bundle

1. **`SUPublicEDKey`, the same value as in `project.yml`.** Pass it as `SPARKLE_PUBLIC_KEY` to `bundle-mac.sh`. Keep it
   in every build that a Swift copy might still update to, not only the first.
2. **A higher `CFBundleVersion`**: the UTC timestamp, as today. Sparkle compares this one.
3. **Version `0.1.<n>`**, continuing the commit count. Rune compares `CFBundleShortVersionString`.
4. **The same bundle id**, so preferences and the track carry over.
5. **The same team and Apple Development certificate**, so Rune's next update passes its own check.
6. **The file name `Clawban.app`**, zipped with `ditto -c -k --keepParent` and signed with the existing Sparkle key.
7. **A helper at `Contents/MacOS/clawban-mcp`.** Agents' MCP settings point there today; the Rust helper is called
   `clawban-mcp-bridge`. Ship it under the old name too, or those agents lose Clawban's tools. Not done in this spike.

After the handover, both appcasts have to stay up and keep offering a Rune build, for copies that were not opened in
the meantime.

## What changes at cutover

- `rune.toml` has the real bundle id and scheme, and `CLAWBAN_SHIPPED=1` makes the build that keeps them, called Clawban.
  Any other build is "Clawban Lab" with an id of its own, so `update-lab.sh` keeps working.
- The real feeds, a new Ed25519 key for manifests, the team id and `APPLE_SIGN_IDENTITY`, all through
  `bundle-mac.sh`'s environment. Keep the private key beside the Sparkle key on the build Mac.
- `CLAWBAN_UPDATE_REQUIREMENT` stays unset. Release builds ignore it.

## Failures found

| What failed | Cause | What to do |
| --- | --- | --- |
| Sparkle: "The update is improperly signed" | The Rune bundle had no `SUPublicEDKey`. Sparkle allows a key to change, not to go | Item 1 above |
| Release builds can't read the lab's feed | Rune allows `http://127.0.0.1` in debug builds only | The lab bundles a debug build |
| Self-signed app naming a team is killed at launch | macOS wants an Apple certificate behind a team id | Prove the team check in two halves, or set `APPLE_SIGN_IDENTITY` |
| `codesign --keychain` can't find the lab certificate | It looks only in the keychain search list | The lab runs it with its own `HOME`, so the real list never changes |
| Channel switch needs a feed handed to it | `StaticJsonFeed` can't make one for another channel | `Updates::switch` passes one |
| Swift lab app quit when Sparkle's prompt closed | It quits with its last window, and the board had not opened | Open the board first. Lab only |
| Sparkle: "An error occurred while launching the installer" | The lab ran the Swift app under `sandbox-exec` | Isolate the build in its source instead. Lab only |
| Staged copies stay registered with macOS | The updater unpacks under `~/Library/Caches/<id>/Updates` | The lab unregisters them. In the real app, they share the real bundle id: check that `clawban://` links still open the installed copy |

## If the build Mac run fails

Keep Sparkle for the Rune app: it already accepts our signing, and the handover shows it can install a Rune bundle. That
means calling Sparkle's framework from `apps/mac/src/platform` and bundling it with `bundle-mac.sh`.

## Repeating the handover

1. Export the Swift app at `b0cd3ab` outside the repo with `git archive`. Never commit these overrides: bundle id
   `com.sidpremkumar.clawban.runelab`, scheme `clawban-runelab`, both feeds on `http://127.0.0.1`, a throwaway
   `SUPublicEDKey`, `isDemo` always true, and a data folder and keychain service of its own.
2. Build it in Release as 0.1.900, build `202601010000`.
3. Run `LAB_KEEP=1 scripts/update-lab.sh`. It leaves the signed Rune builds and lab certificate in `target/update-lab`.
4. Sign the Swift app with that certificate, Sparkle's nested code first. Add the throwaway `SUPublicEDKey` to the Rune
   0.1.1001 build, sign it again, zip it, and sign the zip with Sparkle's `sign_update --ed-key-file`.
5. Serve an appcast with that zip, and the Rune feeds on the port baked into the Rune build.
6. Open the Swift app with `-demo`, open its board, choose Check for Updates…, then Install Update.
7. Afterwards, delete the lab's preferences and caches, and unregister its apps with `lsregister -u`.
