# Swapping the Swift app for the Rust one

The cutover PR (#354) is merged. It published no Mac build: a repository variable held that back, and step 6 removes it.

What to do, in order: what each step publishes, how to check it, and how to go back from there. Steps 1 to 5 change no
installed copy. The details behind them are in [`releasing-rune.md`](releasing-rune.md).

**Only the user merges the PR of step 6.** Steps 1 to 3 are for whoever has the build Mac. No agent does a step that needs a
key or a signing identity.

| Step | Publishes | Who gets it |
| --- | --- | --- |
| 1. The runner | nothing | |
| 2. The update key | nothing | |
| 3. The updater and a dry run | nothing | |
| 4. The iPhone app | nothing | |
| 5. The plans | nothing | |
| 6. The merge | a Mac beta | Mac copies on beta updates |
| 7. The first copies | nothing | |
| 8. The release | the newest beta, to everyone | every installed copy |

## 1. The runner takes jobs

On the build Mac: `cd ~/actions-runner-clawban && ./svc.sh status`. `docs/releasing.md` has how to start it or register it
again.

- **Check**: a PR's own checks leave the queue and pass.
- **Go back**: nothing to undo.

## 2. The update key

There is no new key to make: the Sparkle key on the build Mac signs the manifests too, and its public half is in the repo.
[What that means](releasing-rune.md#the-update-key) if it is lost or leaked. Make sure it is backed up.

- **Check**, on the build Mac: `scripts/rune/manifest-key.sh ~/.clawban-release/sparkle-ed25519.key` prints
  `release key SHA256:…`. If it says the key is in the older 96-byte form, see
  ["The older key form"](releasing-rune.md#the-older-key-form).
- **Go back**: nothing to undo. After step 6, installed copies trust only the key they were built with.

## 3. The updater with the real identity, and a dry run

On the build Mac, on `main`:

1. ["The lab run with the real identity"](releasing-rune.md#the-lab-run-with-the-real-identity).
2. `scripts/rune/publish-update.sh --dry-run`. Don't open the app it writes on a Mac whose Clawban you use: it has the
   installed app's id.

- **Check**: the lab ends with `Lab passed.`. The dry run says, before it builds, `release key SHA256:…`, not `lab key`, and which
  Apple Development certificate signs. After the build it says that Swift and Rune copies accept the signature.
- **Go back**: neither leaves anything behind. If the lab fails, don't go on.

## 4. The iPhone app

1. On the build Mac: `ARCHIVE_ONLY=1 ./scripts/testflight.sh` makes the signed archive and stops before the upload.
2. Run the app on a real iPhone.

- **Check**: the archive is made. On the iPhone, boards, a card, a chat and a canvas open, and the keyboard, scrolling and
  safe areas are right.
- **Go back**: nothing to undo.

The cutover PR uploaded the iPhone app to TestFlight already. Step 6 doesn't touch it, so it uploads nothing.

## 5. The plans

On the branch of step 6, with the [dry run](#3-the-updater-with-the-real-identity-and-a-dry-run) passed.

- **Check**: `scripts/ci-release-plan.sh -v` ends with `release` and `scripts/ci-promote-plan.sh -v` with `none`. If the second says
  `promote`, stop: the merge would go to everyone.
- **Go back**: nothing to undo.

## 6. The merge

The PR that removes the variable: **merging it is the push that ships the first Rust Mac beta to every beta install.** First note the
newest Swift build, for going back: `gh release list -L 3`. Then the user merges, **without the label `release`**. The Mac beta is
built and offered within the hour.

- **Check**:
  - `gh run list --workflow rune-release.yml -L 3` ends in success.
  - `gh release view beta-feed --json assets --jq '.assets[].name'` lists `appcast.xml` and `beta.json`.
  - `gh release view --json tagName` still names the last Swift release, so copies not on beta see nothing new.
- **Go back**: ["After a beta is out"](#after-a-beta-is-out).

## 7. The first copies

Let one Swift copy on beta update before the others. Quit and copy its data folder first if you want a second backup.
On its first start the new app backs up the old boards and preferences to `swift-backup-<time>/`, imports them and says what
came across.

- **Check**: the boards, cards, missions, canvases and settings are there. T3 Code, Linear, GitHub and Rex are connected.
  An agent starts, asks and finishes. Then use it for some days.
- **Go back, if the import fails**: nothing was changed. "Try Again" starts over.
- **Go back, on that Mac**: ["One Mac"](#one-mac).

## 8. The release to everyone

Label a later PR `release` before it is merged. A PR that only changes docs will do: it promotes the newest beta.

- **Check**: `gh release view --json tagName` names the Rust build, and a copy without beta updates is offered it.
- **Go back**: ["After the release"](#after-the-release).

# Going back

## After a beta is out

Do these in order. Each one helps without the next.

1. **Stop new builds**: `gh workflow disable rune-release.yml`. Then see that no run is still publishing:
   `gh run list --workflow rune-release.yml -L 3`. Reverting the PR of step 6 does it too, and for good: publishing then waits for the
   variable again, which isn't set. Merge that revert with the workflow enabled or disabled, it publishes nothing.
2. **Stop offering the beta that is out.** Step 1 doesn't do this: Swift copies on beta that haven't updated yet are
   still offered it. Put the last Swift build's feed back, with that build in `OLD`:

   ```sh
   OLD=0.1.509 REPO=sidpremkumar/clawban DIR=$(mktemp -d)
   gh release download "v$OLD" --repo $REPO --pattern appcast.xml --dir "$DIR"
   grep sparkle:shortVersionString "$DIR/appcast.xml"     # must be OLD
   gh release upload beta-feed "$DIR/appcast.xml" --repo $REPO --clobber
   ```

   Check it: `curl -sL https://github.com/sidpremkumar/clawban/releases/download/beta-feed/appcast.xml | grep shortVersion`.
3. **Take the copies back that have it**, one by one: ["One Mac"](#one-mac). Nothing moves them back by itself. They stay on
   the Rust app, and it keeps working.
4. **Only to publish Swift builds again**: revert the PR of step 6 first, so that the plan scripts know the Swift app's paths again.
   Then revert the removal of the Swift app. It is part of the cutover PR, so revert
   that (`git revert <commit>` after a squash, `git revert -m 1 <commit>` after a merge commit) in a PR of its own: the Swift
   sources and their release scripts come back with it. Steps 1 to 3 don't need them. Merging that publishes at once: `ci.yml` has its Swift release job
   back, which needs no variable, and the earlier iPhone app is uploaded to TestFlight. To stop those, put
   `[skip release]` and `[skip testflight]` in the message of the revert commit itself.

A fix is often the better way: merge it to `main`, and every copy on beta gets it within the hour.

## One Mac

1. In the Rust app: Help → Show Backup from Before This Version.
2. Follow `How to go back.txt` there in full. If `workspace.json` stays where it is, a later update opens those boards
   instead of importing again.
3. The Swift app is in its release: `gh release download v0.1.509 --pattern '*.zip'`, with the newest Swift build.
4. If the beta is still offered (step 2 above not done), turn off Settings → Updates → Beta updates, or it updates again.

What was changed in the Rust app since the update isn't in the backup. The files moved aside in step 2 have it.

## After the release

1. `gh workflow disable rune-release.yml`, so that nothing is promoted again.
2. Make the last Swift release the latest one again, with that release in `OLD` and the Rust one in `BAD`:

   ```sh
   gh release edit "v$OLD" --repo sidpremkumar/clawban --latest
   gh release edit "v$BAD" --repo sidpremkumar/clawban --prerelease
   ```

   `gh release view --json tagName` must then name `OLD`. Swift copies that haven't updated stay as they are. Rust copies
   find no feed and stay on the build they have: before the second Rust release there is none to go back to.
3. Do step 2 of ["After a beta is out"](#after-a-beta-is-out) too, for the copies on beta.
4. Copies that have the Rust app go back by hand: ["One Mac"](#one-mac).

From the second Rust release on, ["Withdrawing a release"](releasing-rune.md#withdrawing-a-release) takes copies back to the
one before.

The feed commands on this page were checked against how the feeds are built, but not run on the real ones.
