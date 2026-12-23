# Fixes to the Rust app to carry over

Each commit on `main` that touches `rust/` and isn't on `feat/blood-port`, newest first. The last column gets the Blood change that
carries it over, or the reason it isn't needed. An empty one is an open row, and [step 12](../PLAN.md#12-qa) can't end with one.

```sh
git log --oneline origin/feat/blood-port..origin/main -- rust
```

A PR that brings `main` into `feat/blood-port` empties that list, so it adds the new commits here first. Rows stay when that happens.

Listed on 2026-12-22, with `main` at 7fe5eac0 and `feat/blood-port` at 96c89f21.

| Commit | What it changes | Blood change |
| --- | --- | --- |
| [7fe5eac0](https://github.com/sidpremkumar/clawban/commit/7fe5eac0) | **No way back to the Swift app: the app, the scripts and the docs no longer offer one** ([#373](https://github.com/sidpremkumar/clawban/pull/373)). The menu item and button that show the backup from before this version are gone, and so are the words about it on the first start. The backup is still made before the import, silently and without "How to go back.txt". A first start that is cut short still starts over. With tests and one picture | |
| [8c26a66e](https://github.com/sidpremkumar/clawban/commit/8c26a66e) | **Rune release: main ships the Rust app without a switch, and one certificate signs it** ([#370](https://github.com/sidpremkumar/clawban/pull/370)). A push to `main` that changes what the app is built from publishes a beta, with no repository variable to hold it back. `signing-identity.py` picks the signing certificate by name and team, and checks that installed copies accept the signed app. In `rust/`: release scripts, their tests and docs; no app code | |
| [5bcc64c4](https://github.com/sidpremkumar/clawban/commit/5bcc64c4) | **iPhone: a mission mate's messages are headed "Mission mate", not "Captain"** ([#367](https://github.com/sidpremkumar/clawban/pull/367)). The heading over a mission mate's messages in the iPhone chat, which VoiceOver reads too. The board captain's messages keep "Captain". One picture and one test | |
| [f6ed0c74](https://github.com/sidpremkumar/clawban/commit/f6ed0c74) | **Rune release: sign the update manifests with the existing Sparkle key** ([#366](https://github.com/sidpremkumar/clawban/pull/366)). The Sparkle key signs the update manifests too, so there is no second key. Publishing stops before building on Sparkle's older 96-byte key form. In `rust/`: release scripts, their tests and docs; no app code | |
| [586f2f3c](https://github.com/sidpremkumar/clawban/commit/586f2f3c) | **Mac app: a keystroke or a redraw goes through no boards** ([#365](https://github.com/sidpremkumar/clawban/pull/365)). The lists behind the sidebar, inbox, Bridge, import, card threads, PR review files and yard are kept until a board or card changes, not made again on each redraw. Lists that depend on the clock are also made again once a minute. With tests that count the passes over the boards | |
