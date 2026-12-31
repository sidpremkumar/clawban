# Connecting the iPhone app to your Mac

**Status, 31 December 2026: a paired iPhone shows the Mac's real boards and keeps a copy of them. It only looks: nothing can be answered or changed from it yet.** Tried with a
trial engine, a relay on the same Mac and the iPhone app in the simulator. Not tried: a real iPhone, cellular, and a punch through two real routers. Paths are from the top of the
repo. "BetterRDP" is Sid's private repo, whose way of connecting this takes over.

## What is built, and where

| Part | Where |
| --- | --- |
| The link: encryption, pairing, relay, hole punch, reliable messages | `blood/link/Sources/ClawbanLink`, Swift |
| `clawban-gate`, the Mac's end, beside the engine | `blood/link/Sources/{GateCore,clawban-gate}`; the engine's side is `blood/engine/gate.blood` and `blood/data/phones.blood` |
| The Mac's Settings → iPhone: relays, pairing, phones | `blood/screens/settings/phones.blood` |
| The phone's copy of the boards, and what it asks the Mac for | `blood/ios/far.blood` |
| The phone's end of the link, and its Settings | `blood/ios/app/MacConnection.swift`, `blood/ios/mac.blood` |
| The relay, and how to put it on EC2 | `blood/link/relay`, [relay.md](relay.md) |
| A bare iPhone app that only measures the link | `blood/link/trial-app` |

**How it differs from the sketch below:**

- **The gate is a pipe.** The phone sends the engine's own lines with a number before each, `7 {"v":1,"call":{"Read":{"0":"Boards"}}}`, and gets the engine's line back with the same
  number. The gate lets only `Read` and `News` through, 16 at once for a phone, and the engine looks again at which pages a phone may read. Number 0 is the gate's own word: `0 {"relays":[…]}`.
- **The phone follows the news itself.** It asks for the pages on screen, waits for `News`, and asks again for those that changed. There are no hashes and no kept set: the copy has
  what was on screen before, 400 pages at most. A chat on screen is asked for every 4 seconds, as the engine has no news of each word in it.
- **The phones are in `phones.json`** in Clawban's data folder, readable by the user alone, with the Mac's private key. The iPhone's key is in a file that iOS encrypts while the phone is locked.
- **No camera in the app.** The code is a `clawban://link` link, so iOS's own camera opens it. It can be pasted too.
- **The relays are a setting on the Mac**, `iphone.relays`, sent to the phones when it changes. The iPhone has a field for them as well, for when it finds the Mac no more.
- **There is no version number of its own yet.** A page that the phone can't read says that Clawban here needs an update.

### Trying it

```sh
blood/link/check.sh             # engine, gate, relay and a stand-in for the phone, as programs on this Mac. A minute
blood/link/check.sh --hold      # leaves them running and says how to pair the simulator
swift test --package-path blood/link      # the link alone. blood/scripts/check.sh runs it after a change in blood/link
```

## In short

- **The Mac is the host.** It has the only true state. The phone has a copy, and asks the Mac to change anything.
- **The phone keeps its copy on disk.** It opens at once with what it last had, also without a connection, and then catches up.
- **Relay first, then direct.** The phone connects through the nearest relay, which nearly always works, and moves to a direct path if a hole punch succeeds and
  that path is about as fast or faster.
- **The relay can read nothing.** Phone and Mac encrypt between themselves with keys exchanged by a QR code.

```
iPhone                         Relay (EC2)                    Mac
------                         -----------                    ---
screens                                                       Clawban app
   |                                                              |
far engine <-> copy on disk                                    engine (the state)
   |                                                              | engine.sock
 link  ------- 1. sealed ----->  forwards  <----- sealed ------ clawban-gate
   |                             blindly                          |
   +<------------------ 2. direct, if the punch works ----------->+
```

## What BetterRDP gives us

| Part | Take it over? |
| --- | --- |
| The relay, `deploy/relay/relay.py`: pairs two sides by a 16-byte token and forwards | **Yes, unchanged.** Clawban makes its own tokens, so the two apps don't meet |
| Encryption: Noise IK, sealed datagrams, replay check (`NoiseHandshake`, `SecureSession`) | **Yes.** Its extra post-quantum part needs iOS 26, and Clawban supports iOS 18, so that part is left out at first |
| Pairing by QR code, relay tokens, "is the Mac online?" (`PairingOffer`, `RelayToken`, `RelayPresence`) | **Yes** |
| Finding a direct path: STUN, the punch, timing both paths first (`STUNMessage`, `PathChoice`, parts of `TransportServer` and `TransportClient`) | **Yes, but cut out by hand.** It is woven into the video code |
| Reliable messages (`ControlChannel`) | **No.** It resends a whole message when one piece is lost, and drops the oldest when many wait. Its own notes record a 512 KB message that never got through. Chats and canvases can be large |

The new piece is therefore a **reliable stream** (`blood/link/Sources/ClawbanLink/Lanes.swift`): numbered pieces, only lost ones sent again, and a sending rate that adapts. Small messages go ahead of large pages.

### Checked on 31 December 2026

- The relay in `us-east-1` is up: 13 to 17 ms from Sid's Mac, six of six answered.
- It is the **only** one. The Paris relay is gone from Terraform, and the app removes its address from old settings.
- The Mac's network at that moment gives one socket the same public port towards three servers, so a punch can work from that side. On another network in September it was the
  opposite, and only the relay worked.
- BetterRDP's notes confirm the move from relay to direct on the same Wi-Fi. Punches from a hotel failed on 23 December, and the search for ports on harder networks never worked in
  three tries. **Expect the relay to be used often on cellular.** Clawban sends little, so that should be fine.

## The two new programs

- **`clawban-gate`** on the Mac: the only part that talks to the network, and only once a phone is paired. It asks the engine over `engine.sock`, as the MCP server does, as a third
  helper program known by its signature (`data.Program` in `blood/data/peer.blood`). The engine enforces what it may ask, even if the gate has a bug.
- **The far engine** on the phone: answers `data.Engine` (`act`, `read`, `news`), so the screens stay as they are. It reads from the copy and never waits for the network.

Both use one small Swift package for the link, since BetterRDP's code and Apple's cryptography are Swift. The rest stays in Blood. It would be the first Swift in both builds.

## The copy on the phone

The unit is a **page**, as the engine gives it today: the Inbox, a board's missions, a chat. The phone doesn't copy the Mac's database or replay its changes.

1. The phone says which pages it wants, the **kept set**: the boards, everything that waits on the user, all missions, the captains' chats and the Shipping Yard. Then whatever is opened.
2. For each it says a hash of what it has. The gate sends only the pages that differ, compressed.
3. While connected, the gate follows the engine's `News` and sends a page again when it changed, at most once a second each.
4. The phone writes each page to disk whole, then shows it. A page that can't be read is thrown away and asked for again.

- **Reconnecting is step 2 again.** It doesn't matter how long the phone was gone or whether the engine started anew.
- **It always says how old it is:** "Live", or "From 10:42" once the connection is gone.
- **On disk:** encrypted by iOS while the phone is locked, not in backups, limited in size with the least used chats going first. No keys or settings are ever sent.
- Whole pages come first because they are simple and can't drift apart. If the measurements in step 0 show that long chats cost too much, chats get "only the new entries".

### Changes made on the phone

Each has a name of its own (a UUID). The engine already gives the first answer again when it gets the same name twice, so a change can be **sent again safely** after a broken connection, while the
engine still remembers it: it keeps the last 200.

| | Connected | Not connected |
| --- | --- | --- |
| A message to a captain or agent | Sent, shown as sending until the Mac confirms | Kept, shown as "Waiting for your Mac", sent on reconnecting. Can be taken back until then |
| An answer, an approval, moving a card | Same | Not possible, and the button says why. By the time it arrives the question may be another |

## Connecting

1. The gate keeps a line open to every relay in the list, from the moment a phone is paired.
2. The phone asks all relays at once and takes the one that answers first and knows the Mac. Counting the Mac's own way to it too can come with the second relay.
3. They shake hands through it. From here on the app works.
4. Both tell each other their addresses, at home and in public. They try the home network first, then punch: the phone sends first, the Mac just after.
5. A direct path that answers is timed three times, and used if it is about as fast or faster.
6. If it goes quiet, the phone goes back to the relay within the same session. The same happens between Wi-Fi and cellular.

iOS asks for permission to use the local network in step 4. If the user says no, the relay still works.

**More relays:** [relay.md](relay.md). The list comes with the pairing code, and a paired phone hears of a change over the connection.

## Pairing

1. In the Mac's Settings, under **iPhone**, the user presses **Pair an iPhone…**. For two minutes a QR code shows the Mac's name, its public key, the relays and a secret that works once.
2. The phone scans it, connects through a relay and proves that it has the secret. This works from any network.
3. The Mac shows the phone's name, and the user presses **Allow**.

- Each phone has its own token, so two phones can be connected at once.
- **Remove** in Settings cuts a phone off at once. If the phone is connected just then, it hears of it and deletes its copy. Otherwise it only finds that
  nobody answers any more, and keeps what it had.
- Agents run as the same macOS user, so one that changes Clawban's own files could add a phone. The app shows a notice whenever a phone is added.

## What the phone may ask

Each is listed by name, so a new command is refused until somebody adds it.

| | First version (read only) | Second | Not from the phone for now |
| --- | --- | --- | --- |
| **Reads** | `Boards`, `Board`, `Card`, `Missions`, `Bridge`, `NeedsYou`, `Inbox`, `Chat`, `Canvas` | `Query`, for canvases with Grafana | `Settings`, `Debug`, `Sources`, searches of all threads |
| **Cards** | – | `Move`, `MarkRead`, `Edit` of the title, `DismissTurn` | `Delete` |
| **Agents and crew** | – | `Send`, `Answer`, `Tell` | `Start`, `Stop`, `Settle` |
| **Inbox** | – | `Answer`, `Dismiss`, `Discuss` | – |
| **Missions** | – | `Answer`, `Approve`, `SendBack`, `Continue`, `ResolveAmendment`, `Rerun`, `ShowLive` | `Cancel`, `FinishAnyway`, `SetAutonomy`, `Reopen` |
| **Pull requests, app** | – | – | `Merge` and all other acts, `SetSecret`, all settings, `Quit` |

The phone's commands count as the user's. Its screens come from the Mac's packages and offer some of the last column too, so those buttons have to be
hidden on the phone, not just refused.

## What has to change first

These work with made-up boards and would go wrong with real ones.

1. **Command ids start over.** `Phone.turn` names its commands `phone-1`, `phone-2` and so on, from 1 at every launch. The engine remembers the last 200
   ids of all callers. After a restart, `phone-1` with another command would be refused, and with the same one would get the old answer while nothing
   happens. Each needs a new UUID.
2. **"Approve & merge" doesn't merge.** On a card, the button only moves the card to Done (`In.Approve` in `blood/ios/phone.blood`). With real
   boards the user would think that the pull request is in. It should say **Move to Done** until the phone can merge.
3. **The phone waits for its engine while it draws.** `Phone.turn` calls `read` and `act` on the main thread and expects the answer at once. Over a
   network that would freeze the screen. It has to ask, go on, and take the answer when it comes, as `blood/mac/link.blood` does for the Mac.
4. **A page that hasn't come yet looks like a refusal.** `data.Pages` knows only "there", "refused" and "nobody answers". It needs "on its way", so that a
   chat shows that it is loading instead of an error with Try Again.
5. **The engine knows one app.** `WatchChats` replaces the whole list of chats it watches live, so the phone would end what the Mac's window watches. The engine
   has to keep a list for each. Agents' questions are also only filled in for the app (`Owner.with_requests`), and the phone needs them too.
   A phone must not count as the app that keeps the engine running, or that gets its `Wished` events.

## Different versions

The Mac app and its engine always have the same build. The phone won't: it updates through TestFlight at most once a day, and the Mac on its own. The shared
types change often: 59 commits touched four of their files between 26 and 30 December. One new enum case, such as `Waits.Seat` in
[#972](https://github.com/sidpremkumar/clawban/pull/972), may be enough for an older phone to fail to read a whole page.

- The phone and the gate have a **version number of their own**, apart from `data.WIRE`. Both say it first.
- **The gate serves the current and the previous version.** From a page for an older phone it leaves out the rows that phone can't read, and says how many:
  "1 more. Update Clawban on your iPhone to see it." It never hides them silently.
- Any older, the app says which side to update, and shows nothing else.
- **A test keeps this true:** each TestFlight upload leaves sample pages behind, and `check.sh` fails when a change breaks reading them without a new
  version number.

## When something is wrong

| What | The phone |
| --- | --- |
| The Mac sleeps, is off, or Clawban isn't open | Shows its copy with its age, and tries again by itself |
| The relay is down | At home it still connects directly, by the address that worked last. Elsewhere, as above |
| The phone was removed while connected | Deletes its copy and offers to scan again |

## Notifications

Without them the phone knows that something waits only while it is open. Sending to Apple's push service directly needs a secret key that can't ship inside
the Mac app. The way without a server of ours is **CloudKit**: the Mac writes a small record to the user's own iCloud, and iCloud notifies the phone. The
record would say only that something waits, with no text of the user's.

Apple lists CloudKit for apps signed with a Developer ID, and it needs an entitlement and a provisioning profile. Clawban is signed with an **Apple Development**
certificate today, and installed copies check the certificate's name when they update. So this starts with a change of certificate, which is
risky and needs a plan of its own.

## Steps

| | What | Done when |
| --- | --- | --- |
| **0**, built; not yet tried on an iPhone | **A trial of the link**, without Clawban's screens: the Swift package, a small Mac program and a bare iPhone app over the real relay | Messages and a 5 MB page arrive on Wi-Fi, on cellular and while changing between them. We know how often it is direct, and how large real pages are |
| **1**, done but for points 1 and 2, which only matter for answering | **The phone can wait**: points 1 to 4 of "What has to change first", and the copy on disk, still with made-up boards | It opens from disk in flight mode, and answers that take 3 seconds never stall the screen |
| **2**, done but for the version number and point 5 | **The gate**: `Program.Phone`, its list, point 5, the version number | Each call outside the list is refused, and the Mac's live chats go on beside a phone |
| **3**, done with a trial engine and the simulator | **Pairing and reading** | A real iPhone shows the real captain, missions and Shipping Yard |
| **4** | **Answering**: messages, answers, approvals | Each arrives once, also when the connection breaks in the middle |
| **5** | Later: notifications, more relays, merging | |

Steps 0 and 1 don't need each other. The made-up boards stay, for tests and as a demo before pairing.

## Decided

- **The code is copied into this repo**, which is public (Sid, 31 December 2026).

Assumed until Sid says otherwise:

- **The relay is a setting, empty for everyone else.** It holds 64 pairs at most and is paid for by Sid. Its address isn't in the code: each user types their own in Settings.
- **A paired Mac may sleep.** A switch to keep it awake while plugged in can come later.

## Tried so far

Both programs on Sid's Mac, over the relay in `us-east-1`, 31 December 2026:

| | Through the relay | Direct, same network |
| --- | --- | --- |
| Connecting, already paired | 0.65 s | 0.01 s |
| A 5 MB page | 0.5 s | 0.1 s |
| A small message and its answer, while pages load | 28 to 30 ms | 1 ms |

The tests in `blood/link/` add lost, doubled and late datagrams, another network, a relay that goes away, a Mac that starts anew, and recorded traffic sent again.

**With the apps' own programs,** 31 December 2026: `blood/link/check.sh` passes, and the iPhone app in the simulator was paired with a trial engine, showed a card two seconds after it
was added on the Mac, and opened from its copy with the Mac gone.

**Not tried:** a real iPhone, cellular, and a punch through two real routers.

## Not known yet

- How often a punch works from the networks Sid uses.
- Through a VPN's default route the way to the relay may be long. BetterRDP goes around it, and `blood/link/` doesn't yet.
- How large the real pages are, and how often a busy board changes them.
- Whether App Store Connect wants more than a "no" to its encryption question once the app encrypts by itself.
- Whether the engine's list of 200 remembered changes is enough on a busy day for a message that waited to be confirmed.
- How an older phone reads a page with an unknown enum case.
