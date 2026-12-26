# Sign-off: what was proven, and what wasn't

The app in `blood/` took the place of the one in Rust with release 0.1.4734, for everybody, on 25 December 2026
([#813](https://github.com/sidpremkumar/clawban/pull/813)). This page closes [step 12 of the plan](../PLAN.md#12-qa). It is read at
[617d59128](https://github.com/sidpremkumar/clawban/commit/617d59128e52bc174308618057650d81fad909b1) of `main`. Everything here was tried on made-up data.

## What was covered

| What | Shown by | What is missing |
| --- | --- | --- |
| The tests | 3,382 pass, plain and with the address and the undefined behaviour sanitizer ([#826](https://github.com/sidpremkumar/clawban/pull/826)). The check of [#828](https://github.com/sidpremkumar/clawban/pull/828), the last change, is green | One run of `shell` with the address sanitizer had a failure whose cause wasn't seen. Ten runs in a row afterwards had none (#828) |
| What the older app's tests checked | The [test map](test-map/README.md) has 3,665 rows: 3,303 name a Blood test, 321 a reason why there is none. The 385 that still said "later" were gone through on 25 December 2026, by reading, not by running the tests again; those that only compare a picture were taken by group | **41 are open.** Three are things that the older app did and this one doesn't: it hid a request that was answered until T3 Code has taken the answer, so that a second press sent no second one; it had a button to decline a request for a secret; and a field for a note with a declined approval, which is a card now. 38 are not shown: no Blood test was found for them. For seven of those the row names the code that does it. The older app's pictures count as a reason, as no test here compares one |
| Fixes to the older app | [carry-over.md](carry-over.md): 21 commits, none open | For three it names the code, as no test does |
| Features | [features.md](features.md) | 22 lines are open |
| Pictures | `scripts/scenes` draws the board, the sidebar, the chat, the captain's panel, missions, the Bridge, canvases, worktrees and both kinds of settings, and its tests go through them. Window cases are in `scripts/drive/cases`, some of their pictures in `docs/proof` | There is no list of the differences from the older app's 313 pictures |
| The 55 tools | `tables/tools_tests.blood`: names, arguments and who may use each are as recorded from the older server. `scripts/mcp/tools.py` calls every one through the real programs | The answers of three tools were compared with the older server's, 186 calls with the same text ([#375](https://github.com/sidpremkumar/clawban/pull/375)). The other 52 weren't |
| Boards from Rust to Blood | `scripts/store/check.sh` reads and writes boards as the older app's store wrote them. An engine was killed before each of 39 changes of a first start, and the older store read every board each time ([#749](https://github.com/sidpremkumar/clawban/pull/749)) | |
| And back | After a day's made-up work the older app's store read the boards and saved them, with all 3,455 values (#749, [#755](https://github.com/sidpremkumar/clawban/pull/755)). That ran until `rust/` went | Four things are lost once the older app saves: who resolved an Inbox item, whether it resolved by itself, who answered a mission's decision, and who continued a stage. Only the older store's code ran, not its window |
| Updates | The whole trial of `scripts/update/check.sh`, once, on 24 December 2026. All its steps passed. Its own verdict was STOP, for two lines it didn't know, which the captain read and judged | It hasn't run on the build Mac |
| Whom a release's engine listens to | The release job tries it with the real certificate before each beta, and uploads nothing when it fails | |
| The iPhone | The app's tests in a simulator, and an archive with only names that are in Apple's headers ([#820](https://github.com/sidpremkumar/clawban/pull/820)). Build 1.0.11 (4816) went to App Store Connect ([run](https://github.com/sidpremkumar/clawban/actions/runs/51859643711)) | It was never seen on a real iPhone. It shows made-up boards |

## The last rounds

**Round 2 of the sweeps, 24 December 2026.** By reading, by somebody who had neither written nor swept the part, and only for lost data, something sent
twice, a leaked secret, and the update. It found three things to mend. All three are mended:

- What was dictated was dropped when a question took the place of the box. Now it is in the draft: `mac/voice_tests.blood` "a question of the agent's ends
  the recording, and what was said until then is in the draft".
- Two ways in which a network goes away were told as a refusal. Now nobody claims to know whether it was done: `github/acts_tests.blood` "after an answer that
  was lost nobody knows, and what never got out wasn't sent".
- A request that had left the Mac could count as not sent. The mend is in `web/native/web.m`. It has no test, as none can take the network away.

**The closing sweeps, 25 December 2026.** What came of them is in [#818](https://github.com/sidpremkumar/clawban/pull/818) and
[#823](https://github.com/sidpremkumar/clawban/pull/823), with a test for each:

- An answer that couldn't be completed was reported as failed. Now it says what was done, for every tool: `mcp/tools/run_tests.blood`.
- A new card could go into a To Do column that is hidden.
- Boards that another Mac had saved meanwhile were kept, and the window didn't say so.
- A burst of refused calls wasn't written to the log whole.

No further round was made after these mends.

## Figures

- **Against the older app: not measured.** Three scenes of a small build with two of its screens were taken on 22 December 2026, on a busy Mac, three or four runs
  each, without the count of window pictures that the rule asks for. They are in [the plan](../PLAN.md#the-margins) as "partly measured". No conclusion is drawn from them.
- **Memory and CPU of the whole app on a real Mac: open.** The captain takes that reading. It isn't a miss, and it isn't met.
- **The engine and its helpers, against the limits set beforehand:** *to come, with date and conditions.*
- **The early proof's cases `quick`, `extra` and `idle`:** dropped, not measured.

## Never proven

- Anything in the lines of [features.md](features.md) that are still open. For daily use these matter most: a real Clove, the way into T3 Code and Rex by a
  press, the top bar with a real mouse, a covered window that gets news, and a real iPhone.
- VoiceOver by ear, a real input method, a second display, and a display that isn't 2x, for the whole app.
- A real power cut, and a file that iCloud really takes away. Both are played in tests.
- Memory given back by a window that is really hidden, or while a real display sleeps (#828).
- Hours of work in one go, for memory that grows.
- An Intel Mac. The app is for Apple silicon only.

## The open lines of the build's lists

While the app was built, what could wait went onto two lists that aren't in the repo. The captain gave each line that was still open one word. A card is named
here by its subject.

| Word | Lines |
| --- | --- |
| Became a card | Say why when you decline an agent's approval. Pull request titles on links in a chat. Copying a chat message on the iPhone, which waits for live data. Two tests that were never proven on macOS 27: copying out of a canvas, and one picture case |
| Goes with the last pull request, where it is still so | Long questions are cut off in the sidebar. Numbered answers can land at the wrong question. Disabled controls are faint in the light theme. Typed words are lost after a late answer is refused; this one becomes a card if it takes more than a few lines. *What came of the four is to come* |
| Being measured | The fade of a newly opened board, typing, the start, a very full engine, a hidden window. *To come, under Figures* |
| Dropped | Tidying up Clove's clones. Saying why an update is refused on a full disk. A second opening after a forced end. A quicker look at a coordinator in Rex. The settings of a model in one step. All remaining ideas for checks and test speed |
| Waits for Sid | Live data on the iPhone, and signing |

Done, and where it shows:

| Line | Shown by |
| --- | --- |
| The older app goes, and `blood/` stands without it | [#814](https://github.com/sidpremkumar/clawban/pull/814); the last trial scripts of the change from it, [#826](https://github.com/sidpremkumar/clawban/pull/826) |
| The clean-up, the savings, and the budget's rows | [#824](https://github.com/sidpremkumar/clawban/pull/824), #826 |
| The first official release | [#813](https://github.com/sidpremkumar/clawban/pull/813) |
| Only a build of this app can be released to everybody | `pack/promote.sh` stops at any other |
| The script that installed the older app | Gone with #814. The README names the download |
| Blood's check on pull requests | `.github/workflows/ci.yml`, since [#799](https://github.com/sidpremkumar/clawban/pull/799) |
| Canvas pages stay offline, and open links only on a click | #799 |
| VoiceOver says a new answer | `chat/chat_tests.blood` "a message is announced once, when it is whole". Not heard by ear |
| A new card goes into the To Do that is on show | #823: `screens/board/page_tests.blood` "new work goes into To Do, else Backlog, else the first column in sight" |
| What was done is told as done | #818: `mcp/tools/run_tests.blood` |
| Rows in the test map for the older app's 26 newest tests | [The test map](test-map/README.md), with #814 |

## What went

`blood/spikes` and `blood/proofs`, the trials and the early proofs, went with this step.
[617d59128](https://github.com/sidpremkumar/clawban/tree/617d59128e52bc174308618057650d81fad909b1/blood) of `main` still has both. What the trials found is in
[go-no-go.md](go-no-go.md), and why the engine talks over a socket is in [interfaces.md](interfaces.md).
