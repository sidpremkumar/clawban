# A Blood app for TestFlight

A small iPhone app written in [Blood](https://github.com/anomalyco/blood) 0.0.20: one list and one text field. It exists to learn
early whether Apple accepts an app made with Blood. Only an upload can tell.

**Ready: an unsigned archive that passes the offline checks. Left for you: the yes, an app record, and a signing key.**

**Nothing here has been signed, sent to Apple or run on a real iPhone.** `upload.sh` has only been run without its flag, so the
part that signs and uploads is untested.

```sh
./archive.sh          # makes build/BloodTrial.xcarchive, not signed
./check-archive.sh    # checks it against Apple's rules, without the network
./upload.sh           # prints what an upload would do, and does nothing
```

Needs Blood 0.0.20, Xcode 26 or later, `xcodegen` and `jq`.

## What you do, in order

1. **Choose the Apple developer team.** You need the Account Holder, Admin or App Manager role there to make the app record.
2. **Decide on the bundle id.** It is `dev.clawban.blood.trial`, set once in `project.yml`. After the first upload it can't be
   changed. It has nothing to do with today's app, `com.sidpremkumar.clawban.ios`, or its testers.
3. **Register that id** at developer.apple.com → Certificates, Identifiers & Profiles → Identifiers → App IDs. No capabilities.
4. **Make the app record:** App Store Connect → Apps → + → New App. Platform iOS, bundle id as above, any SKU, and a name that is
   free, such as "Blood Trial". Don't use "Clawban": the name belongs to the record.
5. **Make an API key:** Users and Access → Integrations → App Store Connect API. Give it the Admin role, so that Xcode can make
   the certificate and profile itself. Apple lets you download the `.p8` file once. Keep it outside the repo.
6. **Make a test group:** in the new app, TestFlight → Internal Testing → +, and add yourself.
7. **Say yes, and run this yourself,** with your own values:

   ```sh
   export ASC_KEY_ID=… ASC_ISSUER_ID=… ASC_KEY_PATH=… APPLE_TEAM_ID=…
   export BUILD_NUMBER=1    # one higher every time
   ./upload.sh --the-user-said-yes
   ```

8. **Wait for Apple's email.** If the build shows up in TestFlight, install it, type a job, press Done and scroll.
9. **Delete the API key** if you made it only for this.

## What an upload can't take back

- **The bundle id is used up.** It can't be changed after an upload, and can't be used again even if the app is removed.
- **The SKU can't be used again** in the same organization, and removing the app gives up its name.
- **The build number is used up.** You can expire a build, which stops testing. I found no way to delete one.
- **Apple has the file,** under the team that signed it.

`upload.sh` marks the build as internal only. It can't go to outside testers or to the App Store, so it needs no beta review.

## If Apple refuses

| When | What it would mean |
|---|---|
| Signing fails in step 2 of `upload.sh` | A role, agreement or bundle id is missing, or see "Signing" below. It says nothing about Blood, and nothing was uploaded |
| Validation fails in step 3 | Apple objects to the file. Nothing was uploaded, so the build number is still free |
| An email with an `ITMS-` code after the upload | Apple's scan objects. The build number is used up |
| The code is about **non-public API** and names `proc_pid_rusage` | A Blood app needs a change in Blood itself, or a patched copy. This is the real risk for the port |
| It names something else | Probably ours to fix: compare it with `check-archive.sh`, and add the check that was missing |

**A build that gets through doesn't prove an App Store release would.** Internal builds get Apple's automatic checks, but no person
reviews them. Guideline 2.5.1 allows public APIs only, and a reviewer can still apply it.

## Signing

`upload.sh` lets Xcode sign automatically with the API key. **That may not work:** `scripts/ios-signing.py`, which signs today's iPhone
app, says Xcode can't make a profile for a new bundle id that way. Step 3 above registers the id first; whether that is enough is
untested.

If signing fails for want of a profile, do what `scripts/testflight.sh` does: make an App Store profile for the bundle id through
Apple's API, and export with `signingStyle` `manual`, that profile and the "Apple Distribution" certificate. `ios-signing.py` has
today's bundle id and profile name written into it, so it can't be used here as it is. **Step 10 should start from those two scripts.**

## `proc_pid_rusage`

**The linker can't strip it without patching Blood.** The name is in the program as text, not as an import.

- **Where it comes from:** the profiler in Blood's runtime (`std/rt/buf.blood`). `rt_prof_init_retain_with` looks the name up
  with `dlsym`, to read processor counters for `blood profile`.
- **Whether it runs:** only when the environment has `BLOOD_PROFILE_STATS_FD`, which iOS doesn't set. I read this in the source and
  didn't trace it on a phone.
- **Why it stays:** Blood's memory code can start the profiler, so the linker sees it as used. `ld -why_live` gives the chain:
  `phone_close` → freeing a string → `cache_give` → `__blood_arena_thread_attach` → `buf_flush` → `rt_prof_try_late_init` → the lookup.
- **What I tried:** linking with dead code stripped (the default), and with Blood's `--lto thin` and `--lto full`. The name was in
  all three programs.
- **What would work:** Blood leaving its profiler out of iOS builds. A draft for its repo is in the pull request.

## The private wait functions

Blood's runtime also calls `__ulock_wait` and `__ulock_wake`, which Apple doesn't publish. `ios/app/PublicWaits.c` provides both on
top of Apple's public functions. They are hidden, so neither name is left in the program, as import or as text.

This only holds for the Blood it was written for, so the build stops when that changes:

- `ios/app/build.sh` names the exact version, commit and standard library of Blood 0.0.20, and `build-lib.sh` wants the same.
- `ios/app/waits.sh` reads every wait call in the compiled library, 21 today, and works out which operation it asks for. An unknown
  operation, one it can't work out, no calls at all, or a wait function looked up by name each stop the build.

## The checks and their sources

| Check | Apple's rule |
|---|---|
| iOS 26 SDK or later | [Upcoming requirements](https://developer.apple.com/news/upcoming-requirements/), since April 28, 2026 |
| Version of three numbers, build number | [`CFBundleShortVersionString`](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleshortversionstring), [`CFBundleVersion`](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleversion) |
| Required device features are listed | [`UIRequiredDeviceCapabilities`](https://developer.apple.com/documentation/bundleresources/information-property-list/uirequireddevicecapabilities) |
| A 1024-pixel icon | [Configuring your app icon](https://developer.apple.com/documentation/xcode/configuring-your-app-icon) |
| Launch screen | [`UILaunchScreen`](https://developer.apple.com/documentation/bundleresources/information-property-list/uilaunchscreen) |
| Public APIs only | [App Review Guidelines, 2.5.1](https://developer.apple.com/app-store/review/guidelines/#software-requirements) |
| The privacy manifest names what is used | [Required reason API](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api) |
| Encryption answer | [Export compliance](https://developer.apple.com/documentation/security/complying-with-encryption-export-regulations) |

iOS 18, iPhone only, arm64 only and no simulator parts are our own choices, checked the same way. That the icon has no
transparency is a rule I know from Xcode's own errors; I didn't find it on the page above.

- **Privacy:** Blood reads the time since start-up (`mach_absolute_time`) to time frames and waits, declared as `35F9.1`. Nothing is
  collected.
- **Encryption: none.** The app doesn't use the network or encrypt anything. Look at this answer again before adding either.

The consequences of an upload come from Apple's help pages on
[app information](https://developer.apple.com/help/app-store-connect/reference/app-information/app-information/) and
[removing an app](https://developer.apple.com/help/app-store-connect/create-an-app-record/remove-an-app/).

## The app

Blood draws the title and the list. UIKit has the text field, the scrolling and what VoiceOver reads, as in
`blood/spikes/ios`. The list is made up and starts anew each time. iPad and landscape weren't tried.

- `src/`: the screen, the C functions UIKit calls, and 3 tests
- `app/`: the UIKit view and the icon. `PublicWaits.c`, `waits.sh` and the privacy manifest are in `ios/app`, as the iPhone app has them too
- `tests/proof.sh`: types and scrolls in a simulator, and takes the pictures in `proof/`
