# Releasing the Rune Mac app

The details behind `docs/releasing.md`: feeds, keys, the [cutover](#the-cutover-switch) from the Swift app, and withdrawing
a release. Why it is built this way: `spikes/updater.md`.

**Until the repository variable `CLAWBAN_RUNE_RELEASE` is `1`, nothing is published.**

| | Swift app, before | Rune app |
| --- | --- | --- |
| Workflow | `ci.yml`, job `release` (gone) | `rune-release.yml` |
| Build and publish a beta | `scripts/publish-update.sh` (gone) | `scripts/rune/publish-update.sh` |
| Release it to everyone | `scripts/promote-release.sh` (gone) | `scripts/rune/promote-release.sh` |
| Build or not, promote or not | `scripts/ci-release-plan.sh`, `ci-promote-plan.sh` | the same scripts, with `CLAWBAN_RUNE_RELEASE=1` |

The Swift app and its two scripts are gone from the repo. Reverting brings them back:
["Going back to the Swift app"](#going-back-to-the-swift-app).

## The two tracks

| Track | Who | Feed of Rune copies | Feed of Swift copies |
| --- | --- | --- | --- |
| Beta | copies with beta updates on | `releases/download/beta-feed/beta.json` | `releases/download/beta-feed/appcast.xml` |
| Stable | everyone else | `releases/latest/download/stable.json` | `releases/latest/download/appcast.xml` |

Every build is a prerelease `v0.1.<commit count>` with the zip, `appcast.xml`, `beta.json` and `stable.json`. The rolling
prerelease `beta-feed` has a copy of the newest build's `appcast.xml` and `beta.json`.

- `appcast.xml` is how a Swift copy updates into the Rune app. Keep publishing it for as long as a Swift copy may still
  be opened, and keep `SUPublicEDKey` in the bundle for as long: Sparkle refuses an update that drops the key.
- Both manifests are signed when the build is made. The channel is part of what is signed, so `beta.json` can't be reused.
  Nobody reads `stable.json` until the prerelease becomes GitHub's latest release, so **promoting needs no key**. It does
  rewrite the notes, which the signature doesn't cover, to list every commit since the last release.
- The manifests' sequence is the build number, the UTC time as `202612212130`. A copy refuses a number lower than one it
  has seen on that track.

## Leaving beta

Same as today: a copy whose beta updates are turned off keeps its build until a full release passes it. It is never moved
back to the older full release.

Rune's updater would move it back, so `apps/mac/src/update/leaving_beta.rs` decides. The app remembers the last build that
ran on the beta track (preference `ClawbanLastBetaBuild`):

| Copy | Feed offers | What happens |
| --- | --- | --- |
| Left beta on 1012 | 1004 | stays on 1012 |
| Left beta on 1012 | 1013 | installs 1013, and is an ordinary stable copy from then on |
| Always on stable, on 1010 | 1004, a [withdrawn release](#withdrawing-a-release) | goes back to 1004 |
| On beta, on 1012 | anything older | stays on 1012 |

## Files on the build Mac

In `~/.clawban-release/`, folder mode 700, files mode 600. None of them is ever committed.

| File | Signs | Its public half |
| --- | --- | --- |
| `sparkle-ed25519.key` | the zip, for Swift copies | `SUPublicEDKey` in `project.yml` |
| the same file | `beta.json` and `stable.json`, for Rune copies | `scripts/rune/manifest-key.pub`, and from there every bundle |

The app is signed with the same Apple Development identity as today, from the login keychain. It isn't notarised.

## The update key

**There is no new key to make.** The Sparkle key that the build Mac already has signs the manifests too.

- **How it is found**: `publish-update.sh` reads `~/.clawban-release/sparkle-ed25519.key`. `CLAWBAN_MANIFEST_KEY_FILE` names
  another file for the manifests, `CLAWBAN_SPARKLE_KEY_FILE` another one for the zip. Promoting needs no key.
- **How it is checked**: `scripts/rune/manifest-key.pub` has the same value as `SUPublicEDKey`, and a real run refuses any
  key that doesn't match it. To check by hand, from the repo's root on the build Mac:
  `scripts/rune/manifest-key.sh ~/.clawban-release/sparkle-ed25519.key` must print `release key SHA256:…`. It never prints the key.

Every run of `publish-update.sh`, dry runs included, says which key signed the manifests: `lab key`, or
`release key SHA256:…`. A dry run that says `lab key` proves nothing about a release. A real run refuses it.

**The trade-off**: one key now signs for both updaters, so losing or leaking it affects both.

- **Lost**: no installed copy can update any more, Swift or Rune. Each trusts only the key in its own bundle, so everyone
  would have to download the app by hand. Keep it backed up.
- **Leaked**: whoever has it can offer an update to both. The app's Apple signature is still checked separately, so a Rune
  copy refuses an app that our Apple certificate didn't sign.

It was already the key that updates depend on, and a second one would have been one more to lose.

### The older key form

A Sparkle key file is base64 of a 32-byte seed or, from older versions of Sparkle, of 96 bytes. Sparkle signs with both.
Manifests need the seed, which can't be worked out from the 96 bytes. If the build Mac has that form, `publish-update.sh`
stops before building, in a dry run too, and says so. Then the manifests need a key of their own: make one there with
`"$(rust/scripts/bundle-mac.sh --tool rune-update-sign)" keygen --out <file>`, put the `public_key_base64` it prints in
`scripts/rune/manifest-key.pub`, and set `CLAWBAN_MANIFEST_KEY_FILE` to the file (for CI, in the runner's
`.env`). Installed Rune copies trust only the key they were built with, so that is for before the first release.

## A dry run

```sh
scripts/rune/publish-update.sh --dry-run                 # into a new temporary folder
scripts/rune/publish-update.sh --dry-run --out <folder>  # into this one, which has to be empty
```

It does everything but the upload, then prints the `gh` commands it would have run. It needs no login. On a Mac without
the keys or the Apple identity it makes throwaway ones and says so. Actions → Rune release → Run workflow does the same on
the build Mac (GitHub shows that button once the workflow is on `main`).

`scripts/rune/promote-release.sh --dry-run` shows what would be promoted. It reads GitHub, so it needs a login, and it
stops while the newest build is a Swift one.

## The cutover switch

`rune-release.yml` runs on every push to `main`: the checks and the plan. It publishes only when the repository variable
`CLAWBAN_RUNE_RELEASE` is `1`. Only the board captain sets it, after the PR that makes the Sparkle key sign the manifests is
merged and a [dry run](#a-dry-run) on the build Mac has passed. Agents never set it.

[`swap-runbook.md`](swap-runbook.md) has the whole swap, step by step, with the way back from each. For the Mac app, in
this order:

1. Nothing to make: [the update key](#the-update-key) is the Sparkle key. The dry run below checks it.
2. Do the [lab run with the real identity](#the-lab-run-with-the-real-identity).
3. On the build Mac, on `main`: `scripts/rune/publish-update.sh --dry-run`. It must say
   `release key SHA256:…`, the Sparkle key in `project.yml` and the Apple Development identity. The app it writes has the
   installed app's id: don't open it on a Mac whose Clawban you use.
4. The board captain sets the variable: `gh variable set CLAWBAN_RUNE_RELEASE --body 1`. The cutover PR was merged without
   it, so nothing is published until it is set and `main` gets another push.
5. The first Rune build is a beta. Watch it reach a Swift copy on beta before labelling a PR `release`.

To stop publishing: `gh variable delete CLAWBAN_RUNE_RELEASE`. The next run still checks and plans.

The scripts read five values from `project.yml`: the Sparkle key and its two feeds (the setting group `sparkle`, which no target uses),
the team and the identity. Keep all five for as long as Swift copies may still update.

## Going back to the Swift app

Before the first Rune release is promoted, only copies on beta have it. `gh variable delete CLAWBAN_RUNE_RELEASE` stops
new builds, but the newest beta is still offered until its feed is put back:
[`swap-runbook.md`](swap-runbook.md#after-a-beta-is-out). A copy that has it goes back by hand, with the steps in `How to go back.txt` in its backup folder
(Help → Show Backup from Before This Version) and a Swift build from GitHub Releases.

To publish Swift builds again, first revert the removal: revert the cutover PR on `main`, which brings back the Swift sources,
their scripts and `ci.yml`'s `release` job in one. (Before the cutover, on `feat/rune-port`, revert the one commit that removed
them.) Nothing else on this page needs them. A Swift build made after that
has a higher version than the Rune ones, but a Rune copy doesn't read `appcast.xml`, so it isn't offered it.

## Withdrawing a release

Prefer shipping a fix: label its PR `release`, and every copy moves forward. Withdraw only when copies have to leave the
release now. It means publishing the older version again on the stable track with a higher sequence, so it needs
[the update key](#the-update-key), on the build Mac. From the root of an up-to-date `main`, with the good version in `OLD` and the bad one in
`BAD`:

```sh
OLD=0.1.1004 BAD=0.1.1010 REPO=sidpremkumar/clawban DIR=$(mktemp -d)
KEY=${CLAWBAN_MANIFEST_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}
scripts/rune/manifest-key.sh "$KEY"     # must say: release key SHA256:…
gh release download "v$OLD" --repo $REPO --pattern "Clawban-$OLD.zip" --dir "$DIR"
"$(rust/scripts/bundle-mac.sh --tool rune-update-sign)" manifest --app clawban --artifact mac --channel stable \
  --version "$OLD" --sequence "$(date -u +%Y%m%d%H%M)" --notes "- $BAD was withdrawn" \
  --target "darwin-aarch64=$DIR/Clawban-$OLD.zip@https://github.com/$REPO/releases/download/v$OLD/Clawban-$OLD.zip" \
  --key-file "$KEY" -o "$DIR/stable.json"
# The label that released BAD counts as done, or the next push would promote again.
gh release view "v$OLD" --repo $REPO --json body --jq .body |
  sed "s/^Promoted at .*/Promoted at \`$(git rev-parse --short HEAD)\`./" > "$DIR/body.md"
gh release upload "v$OLD" "$DIR/stable.json" --repo $REPO --clobber
gh release edit "v$OLD" --repo $REPO --latest --notes-file "$DIR/body.md"
gh release edit "v$BAD" --repo $REPO --prerelease
```

What each copy does then:

- **On the stable track all along**: goes back to `OLD` within 30 minutes. `OLD` has to be able to read the data `BAD`
  wrote. If it can't, don't withdraw.
- **Just left beta** (still on the build it had there): stays where it is, because it never moves back. If that build has
  the same bug, only a higher release helps it. This includes a copy that ran `BAD` itself as a beta.
- **On beta**: not affected. It gets the next build of `main`.
- **Swift copies**: Sparkle never goes back. They stay until a release passes them.

After that, release only a build made after the withdrawal. An earlier one has a lower sequence, so stable copies refuse
it, and until there is a new build the newest beta may be `BAD` itself. So merge the fix first, then label a PR `release`.

`OLD` must be a Rune build. There is nothing to go back to before the second Rune release.

## The lab run with the real identity

`rust/scripts/update-lab.sh` proves the updater on any Mac: beta to beta, leaving beta, a withdrawn release, refused
updates, and the handover from the Swift app's updater. Elsewhere it signs with throwaway certificates that name no team.
What only the build Mac can prove is an update between two builds signed by our Apple Development certificate. Sid or the
user runs it there, once, before the cutover:

1. Log in to the Mac's desktop, not over ssh: the lab opens the app, and codesign needs the login keychain.
2. Check out the branch, then:
   ```sh
   cd rust
   APPLE_SIGN_IDENTITY="$(sed -n 's/^ *CODE_SIGN_IDENTITY: "\(Apple Development: .*\)"$/\1/p' ../project.yml)" scripts/update-lab.sh
   ```
   Click **Always Allow** if a keychain dialog asks about codesign.
3. It must say `Signed … with the Apple identity of team TD6ZPWX7QD` and end `Lab passed.`

It uses the lab's own bundle id, preferences, data folder and `Applications` folder, and deletes them at the end. The installed Clawban
isn't touched. It publishes nothing. If it fails, run it again with `LAB_KEEP=1`, keep `target/update-lab/status.log`, and
don't cut over: `spikes/updater.md` has the way back to Sparkle ("If the build Mac run fails").
