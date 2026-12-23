# Swapping the Swift app for the Rust one

The cutover PR (#354) is merged. It published no Mac build: a repository variable held that back, and step 6 removes it.

What to do, in order: what each step publishes, and how to check it. Steps 1 to 5 change no installed copy. The
details behind them are in [`releasing-rune.md`](releasing-rune.md). If a build that is out turns out bad:
["A bad release"](../../docs/releasing.md#a-bad-release).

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

## 2. The update key

There is no new key to make: the Sparkle key on the build Mac signs the manifests too, and its public half is in the repo.
[What that means](releasing-rune.md#the-update-key) if it is lost or leaked. Make sure it is backed up.

- **Check**, on the build Mac: `scripts/rune/manifest-key.sh ~/.clawban-release/sparkle-ed25519.key` prints
  `release key SHA256:…`. If it says the key is in the older 96-byte form, see
  ["The older key form"](releasing-rune.md#the-older-key-form).
- After step 6, installed copies trust only the key they were built with.

## 3. The updater with the real identity, and a dry run

On the build Mac, on `main`:

1. ["The lab run with the real identity"](releasing-rune.md#the-lab-run-with-the-real-identity).
2. `scripts/rune/publish-update.sh --dry-run`. Don't open the app it writes on a Mac whose Clawban you use: it has the
   installed app's id.

- **Check**: the lab ends with `Lab passed.`. The dry run says, before it builds, `release key SHA256:…`, not `lab key`, and which
  Apple Development certificate signs. After the build it says that Swift and Rune copies accept the signature.
- **If one fails**: don't go on. Neither leaves anything behind.

## 4. The iPhone app

1. On the build Mac: `ARCHIVE_ONLY=1 ./scripts/testflight.sh` makes the signed archive and stops before the upload.
2. Run the app on a real iPhone.

- **Check**: the archive is made. On the iPhone, boards, a card, a chat and a canvas open, and the keyboard, scrolling and
  safe areas are right.

The cutover PR uploaded the iPhone app to TestFlight already. Step 6 doesn't touch it, so it uploads nothing.

## 5. The plans

On the branch of step 6, with the [dry run](#3-the-updater-with-the-real-identity-and-a-dry-run) passed.

- **Check**: `scripts/ci-release-plan.sh -v` ends with `release` and `scripts/ci-promote-plan.sh -v` with `none`. If the second says
  `promote`, stop: the merge would go to everyone.

## 6. The merge

The PR that removes the variable: **merging it is the push that ships the first Rust Mac beta to every beta install.** The user
merges it **without the label `release`**. The Mac beta is built and offered within the hour.

- **Check**:
  - `gh run list --workflow rune-release.yml -L 3` ends in success.
  - `gh release view beta-feed --json assets --jq '.assets[].name'` lists `appcast.xml` and `beta.json`.
  - `gh release view --json tagName` still names the last Swift release, so copies not on beta see nothing new.

## 7. The first copies

Let one Swift copy on beta update before the others. Quit and copy its data folder first if you want a second backup.
On its first start the new app backs up the old boards and preferences to `swift-backup-<time>/`, imports them and says what
came across.

- **Check**: the boards, cards, missions, canvases and settings are there. T3 Code, Linear, GitHub and Rex are connected.
  An agent starts, asks and finishes. Then use it for some days.
- **If the import fails**: the old boards weren't changed. "Try Again" starts over.

## 8. The release to everyone

Label a later PR `release` before it is merged. A PR that only changes docs will do: it promotes the newest beta.

- **Check**: `gh release view --json tagName` names the Rust build, and a copy without beta updates is offered it.
