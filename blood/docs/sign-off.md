# Sign-off: what was proven, and what wasn't

The app in `blood/` took the place of the one in Rust with release 0.1.4734, for everybody, on 25 December 2026
([#813](https://github.com/sidpremkumar/clawban/pull/813)). This page closes [step 12 of the plan](../PLAN.md#12-qa). It is read at
[617d59128](https://github.com/sidpremkumar/clawban/commit/617d59128e52bc174308618057650d81fad909b1) of `main`,
but where a later date or pull request stands beside a line. Everything in the lab was tried on made-up data.

## What is still to do

As of 27 December 2026, at [0642d6dc2](https://github.com/sidpremkumar/clawban/commit/0642d6dc21) of `main`. Each line says who or what it waits for.

1. **The whole app's memory,** which [missed](#figures): partly done. In the lab a window's lists take about 11 MB less with a board and a chat open, and the
   MCP server 13 less after many calls. The older app's level isn't reached: most of what is left are the window's pictures and what macOS's graphics driver
   counts against the app while frames come.
2. **A trial by hand on a Mac:** the ten lines of [features.md](features.md) that ask for one, such as a real Clove, the way into T3 Code and Rex, and the top bar with a real mouse.
3. **Sid:** live data on the iPhone, signing, and the app's tests back in the release job.
4. **A real iPhone, and Xcode 27.1:** the app was never tried on one, nor looked at under the clock there.
5. **The build Mac:** the whole trial of `scripts/update/check.sh`. Automatic installs stay off until it has passed there.
6. **Tests that nobody has written:** 39 rows of the [test map](test-map/README.md), of which one is shown in part.
7. **Blood itself:** a field for a secret that macOS and VoiceOver know as one.
8. **A recording or a new macOS:** a canvas drawn by a Codex agent, and web playlists named `.mov`.
9. **Somebody to take it:** Hex's entry to copy, the mark of a pull request's state in a chat, an Inbox item's question said once on the iPhone, and Clawban opened again while it ends.

## What was covered

| What | Shown by | What is missing |
| --- | --- | --- |
| The tests | 3,382 pass, plain and with the address and the undefined behaviour sanitizer ([#826](https://github.com/sidpremkumar/clawban/pull/826)). The check of [#828](https://github.com/sidpremkumar/clawban/pull/828), the last change, is green | One run of `shell` with the address sanitizer had a failure whose cause wasn't seen. Ten runs in a row afterwards had none (#828) |
| What the older app's tests checked | The [test map](test-map/README.md) has 3,654 rows, as `scripts/facts.py map` counts them on 27 December 2026: 3,291 name a Blood test, 324 a reason why there is none. The 385 that still said "later" were gone through on 25 December 2026, by reading, not by running the tests again; those that only compare a picture were taken by group | **39 wait for a test.** A fortieth, a reason that goes with a declined approval, was missing here and came with [#882](https://github.com/sidpremkumar/clawban/pull/882). One is shown in part: a request for a secret can be declined, but no test names the button that opens the page where one gets the secret. 38 are not shown: no Blood test was found for them. [They are named below](#the-38-rows-that-are-not-shown). For seven of those the row names the code that does it. The older app's pictures count as a reason, as no test here compares one |
| Fixes to the older app | [carry-over.md](carry-over.md): 21 commits, none open | For three it names the code, as no test does |
| Features | [features.md](features.md) | 22 lines are not done, and each says what it waits for |
| Pictures | `scripts/scenes` draws the board, the sidebar, the chat, the captain's panel, missions, the Bridge, canvases, worktrees and both kinds of settings, and its tests go through them. Window cases are in `scripts/drive/cases`, some of their pictures in `docs/proof` | Given up: a list of the differences from the older app's 313 pictures was never made. That app went with [#814](https://github.com/sidpremkumar/clawban/pull/814), and the look here has changed since ([#854](https://github.com/sidpremkumar/clawban/pull/854)) |
| The 55 tools | `tables/tools_tests.blood`: names, arguments and who may use each are as recorded from the older server. `scripts/mcp/tools.py` calls every one through the real programs | The answers of three tools were compared with the older server's, 186 calls with the same text ([#375](https://github.com/sidpremkumar/clawban/pull/375)). The other 52 never were, and that is given up: the older server went with #814 |
| Boards from Rust to Blood | `scripts/store/check.sh` reads and writes boards as the older app's store wrote them. An engine was killed before each of 39 changes of a first start, and the older store read every board each time ([#749](https://github.com/sidpremkumar/clawban/pull/749)) | |
| And back | After a day's made-up work the older app's store read the boards and saved them, with all 3,455 values (#749, [#755](https://github.com/sidpremkumar/clawban/pull/755)). That ran until `rust/` went | Four things are lost once the older app saves: who resolved an Inbox item, whether it resolved by itself, who answered a mission's decision, and who continued a stage. The captain accepted that, as the older app is gone. Only the older store's code ran, not its window |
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

**The mends of the last pull request, 25 December 2026.** Built and tested: 1,736 tests of the packages that it touches, none failed. The check, lint, the
workflows' tests, `hands`, the Mac programs and the iPhone app's build for the simulator are green.
The whole check, with everything and both sanitizers, ran on its final head,
[2631645c0](https://github.com/sidpremkumar/clawban/commit/2631645c06cec0272eda2d5d7e5c4cffa2a770cf): 3,404 tests, none failed. The pull request is
[#829](https://github.com/sidpremkumar/clawban/pull/829).

- Long questions are shown whole in the sidebar.
- An answer in numbered pieces that an agent passes on is refused whole, so none lands at the wrong question.
- Disabled controls look so in both themes.
- Words that were typed for a question that is gone are in the message box again after the answer is refused, and never those for a secret. Its test was shown to
  fail without the guards for that.
- A request that was answered is hidden for up to 60 seconds, and a second answer to it is refused meanwhile. The form is gone in that time, but "needs you" and the
  counts stay until T3 Code itself stops listing the request. That was seen in a throwaway test. How long T3 Code lists one wasn't measured.
- A request for a secret can be declined. On a narrow card the buttons stand under the field, so that it has the whole width
  ([#833](https://github.com/sidpremkumar/clawban/pull/833)).

**The last round, 26 December 2026.** Two sweeps, by reading, of `main` at
[9b950a1be](https://github.com/sidpremkumar/clawban/commit/9b950a1be), with the 243 commits since the round before. Nothing was built or measured for it.

- Performance: nothing serious. Eight small points went onto cards, and [#862](https://github.com/sidpremkumar/clawban/pull/862) mended or measured them: three costs of the Blood and Hemo effects, moving board icons that redraw the whole window, a
  log thread that wakes twice a second, the memory of chats and of canvases, and the engine's with 5,000 cards.
- Bugs: nothing serious. Four small points went onto a card: how long the MCP server waits for calls when the engine ends ([#911](https://github.com/sidpremkumar/clawban/pull/911)), a line over 16 MiB
  to the bridge ([#910](https://github.com/sidpremkumar/clawban/pull/910)), a message that may name a backup which a later one replaces, and a line of [features.md](features.md) that was out of date.

What came into `main` after that commit isn't covered by this round.

## Figures

Every memory figure says which of two it is: the footprint, which is what macOS counts against an app, or the resident memory (RSS). Where both were taken they
stand side by side. The whole older app was measured in RSS only, so a footprint of the whole app has no figure of the older one beside it.

- **Against the older app: not measured.** Three scenes of a small build with two of its screens were taken on 22 December 2026, on a busy Mac, three or four runs
  each, without the count of window pictures that the rule asks for. They are in [the plan](../PLAN.md#the-margins) as "partly measured"; their memory is footprint. No conclusion is drawn from them.
- **Memory and CPU of the whole app on a real Mac: CPU met, memory missed.** The captain took the reading on 27 December 2026, after 3.5 hours with a beta. It is
  the captain's own, and no test or pull request holds it. The miss waits for work on it.

  | | This app | The older app |
  | --- | --- | --- |
  | CPU on average, % of one core | 4.3 | 5.0 |
  | Memory, RSS of all parts, MB | about 330 | about 195, taken after 30 minutes and on another day |

- **The early proof's cases `quick`, `extra` and `idle`:** dropped, not measured.

### What was measured in the lab

All of what follows was taken on 25 December 2026 at 617d59128: a release build, in the lab, on made-up data. Memory is in MB of 2^20 bytes, footprint / RSS. The
middle run is given, with the range beside it. No figure of the older app stands beside any of it: that app was never measured for these, or only in a trial
that can't be compared.

The app in the lab is the real one, but its windows are on no screen, and an engine that plays made-up answers stands in for the real one. Keys go straight to the
app, not through macOS's text input. The engine's own figures come from the real engine, with nothing outside it.

**The engine, against the limits set beforehand.** Three rounds of each size, in turn. Footprint only; RSS wasn't taken. The Mac was busier than our
rule allows, our own work included. The rule is 150% of a core on average and 200% at most, without our own work.

| | 300 cards, 10 boards | Limit | 5,000 cards, 50 boards | Limit |
| --- | --- | --- | --- | --- |
| Start until it answers, ms | 31 and 47. The first start of a new copy, 370, isn't counted | 300 | 138 (133 to 140) | 1,000 |
| Memory at the start | 12.2 (12.1 to 12.8) | 25 | 100.8 (98.3 to 101.0) | 130 |
| Memory 22 s after 20 changes | 17.5 (16.3 to 17.7) | 35 | 111.5 (108.3 to **291.3**) | 190 |
| Memory at its peak | 17.5 (16.3 to 17.7) | 50 | **243.2 (240.1 to 291.3)** | 230 |
| A change until its answer, ms | 9.1 (8.0 to 10.0) | 50 | 35.4 (34.9 to 35.9) | 250 |
| CPU of a change, ms | 3 | 12 | 33 | 140 |
| The list of boards, and one board, ms | 0.35 and 0.17 | 20 | 5.2 and 0.47 | 100 |
| A search, ms | 0.84 | 20 | 10.0 | 50 |
| CPU at rest, % of a core | 0.05 at most | 0.2 | 0.05 at most | 0.5 |

**Missed: the engine's memory with 5,000 cards.** The footprint in each of the three rounds:

| | Round 1 | Round 2 | Round 3 | Limit |
| --- | --- | --- | --- | --- |
| At its peak | 240.1 | 243.2 | 291.3 | 230 |
| After 20 changes, and still 22 s later | 108.3 | 111.5 | 291.3 | 190 |

The peak is over its limit in all three. In the third the memory didn't come down in the 22 seconds that were looked at. By reading,
each change holds a second copy of all boards and the whole file twice as text for a moment, so that a failed save leaves nothing half done. How the peak splits up
wasn't measured, and why one round didn't come down isn't known. With 300 cards every row here is within its limit.

It stays a known miss. [#862](https://github.com/sidpremkumar/clawban/pull/862), in `main` with [#882](https://github.com/sidpremkumar/clawban/pull/882), has the engine give memory back
sooner: its own five rounds had a peak of 104 to 116, against 193 to 225 before. The rounds above weren't taken again after it, so the miss isn't called mended.

**The helpers**

- The MCP server, one run of five bursts of 690 calls each: footprint 6.5 at the start, 48.7 at its peak and 26.2 five minutes after; RSS 55.9, which didn't come
  down. The limit is 25 after 1,000 calls. This run had more calls, and other ones, so the limit is neither met nor missed.
- The guard: 1.7 to 1.8 / 9.3, with a limit of 10. In 40 seconds it used no CPU that could be seen.

**The app**

| | Result | Rounds | The Mac |
| --- | --- | --- | --- |
| Start until the boards are on screen, ms | 235 (218 to 237) | 9 starts, the first not counted | calm by our rule |
| CPU of a key, ms, in a chat of 5 entries; of 5,000 with 100 loaded; with all loaded | 13.8 to 14.1; 12.9 to 13.9; 10.8 to 14.3 | 2 of 60 keys each | calm at the start of each, then moments that weren't |
| From a key to its frame, ms, in the same three | 14.6 to 14.8; 13.8 to 15.1; 11.5 to 15.2. The slowest key took 32 | the same | the same |
| CPU at rest, in view and hidden, % of a core | 0.08 and 0.08 | 1 of 40 s | not looked at |
| CPU while agents write into 4 chats, in view and hidden, % of a core | 2.3 and 1.0 | 1 of 40 s | not looked at |

- Every key had one frame. A third round of typing was thrown away, as other work ran beside it. On a busy Mac a key took about a third of that CPU, 4 to 6 ms; the
  likely reason is that macOS runs an idle processor slower.
- The played engine was ready after about 160 ms of the start, so with the real one the start may be shorter.
- The fade of a newly opened board has 38 to 41 frames, 8 to 11 ms apart, and no pause, in three runs. A pause that was seen before was a fault of the lab.

**A hidden window.** Three clean runs each.

| Window, points | In view | Hidden | In view again |
| --- | --- | --- | --- |
| 1440 x 900 | 118.5 / 153.8 | 78.3 / 153.8 | 98.4 / about 154 |
| 2056 x 1290 | 165.4 / 153.7 | 82.2 / 153.7 | 123.7 / about 154 |

What goes is the window's own pictures, which RSS doesn't show. At its peak the app had a footprint of 312 in the small window and 378 in the large one. Most of that
is the graphics driver's while it draws, and is gone within about 15 seconds.

**Memory that grows with use.** Mostly one run each, in a window of 2056 x 1290. In the footprint no endless growth was found.

| | Before | After 200 rounds | After a minute's rest |
| --- | --- | --- | --- |
| Boards | 180.0 / 165.8 | 181.7 / 173.6 | 181.5 / 173.6 |
| Canvases | 170.3 / 163.0 | 180.3 / 189.5 | 180.1 / 189.4 |
| Pull requests | 183.3 / 168.6 | 186.4 / 179.4 | 186.1 / 179.3 |
| 100 chats | 179.0 / 164.8 | 207.6 / 360.6 | 207.7 / 360.6 |
| Everything mixed | 176.6 / 168.9 | 211.7 / 371.6 | 211.6 / 371.6 |
| 40 minutes, nobody uses it | 173.0 / 165.3 | 180.0 / 165.7 | |
| 40 minutes while agents write | 289.1 / 164.1 | 303.0 / 171.8 | |

Three longer runs, one each, apart from those above:

| | Before | On the way | At the end |
| --- | --- | --- | --- |
| Chats, 400 rounds | 171.4 / 171.6 | after 100: 206.3 / 364.4; after 200: 206.5 / 364.7 | 206.5 / 364.9 |
| Canvases, 300 rounds | 171.0 / 171.1 | after 50: 180.0 / 180.0; after 150: 181.7 / 190.1 | 182.1 / 203.2 |
| Pull requests, 300 rounds | 175.5 / 175.1 | after 50: 183.6 / 178.7; after 150: 184.0 / 180.2 | 185.5 / 182.5 |

- **Chats:** the footprint grows with each different chat that is opened, by about 0.16 MB in small blocks, and that stays until the app quits. There is no limit of
  ours. Opening the same ones again adds nothing. It is part of a card.
- **Pictures in chats** make up most of the RSS. macOS keeps the last 32 that were drawn, up to about 170 MB, and may take them back. They hardly count in the
  footprint. It is part of the same card, with a change tried in a small test program and never in the app. After 60 screenshots that program had 3.3 / 172.4 more than
  at its start as it is, and 10.7 / 13.8 with the change. A screenshot took 24.1 ms and 13.4 with it, a photo of 12 megapixels 30.3 and 39.3.
- **Text that agents write** adds about 7 MB of footprint, for about 4,096 laid-out lines, and stops. That was seen at 20 times the usual pace.
- **Boards** add almost nothing. **Canvases and pull requests** add 6 to 8 KB of footprint in small blocks for each opening; the rest of their rise came with the first
  ones. The RSS of canvases was still rising when the longer run ended, and the cause isn't known.
- **The engine,** 36 minutes beside a made-up database of T3 Code with news all the time: footprint 29.4 after the first minute, 40.5 at its peak and 22.3 at the end;
  RSS 60. It levels off.

**Never measured**

- The engine and its helpers: loading and saving 5,000 cards, rounds of syncing, taking secrets out and the list of them, the number on the Dock, tool calls beside slow
  ones, the bridge `clawban-mcp`, Rex's hook, waiting for a program, and a look at T3 Code's theme.
- The app: waiting for the frame before, showing pictures and selecting text in a chat, scrolling a list, the web view of canvases, a table while it is written, the
  last step of a drag, and opening, reading and searching the boards as [the list of what was to be measured](measure-at-the-end.md) describes it.
- What the lab can't show: frames on a real screen, the memory of a real window's pictures, of which macOS may hold one more, macOS's own text input, and the app and
  the real engine together on real boards.

## Never proven

- Anything in the lines of [features.md](features.md) that aren't done. For daily use these matter most: a real Clove, the way into T3 Code and Rex by a
  press, the top bar with a real mouse, a covered window that gets news, and a real iPhone.
- VoiceOver by ear, a real input method, a second display, and a display that isn't 2x, for the whole app.
- A click on a real notification, a `clawban://` link from outside, a pick from the menu bar, and one from the tray.
- Moving a card with VoiceOver on the iPhone.
- A real power cut, and a file that iCloud really takes away. Both are played in tests.
- Memory given back by a window that is really hidden, or while a real display sleeps (#828). The hidden window of the figures is a played one.
- Memory over a whole day of real work. In the lab it was followed for up to 40 minutes, and for up to 400 rounds with chats, 300 with
  canvases and pull requests, and 200 with boards and with everything mixed.
- An Intel Mac. The app is for Apple silicon only.

## The 38 rows that are not shown

These are rows of the [test map](test-map/README.md) for which no Blood test was found. That says nothing about whether the app does it. Each row there names the
older app's file, and the code here where it was read.

| Area | The older app's test | What it checks |
| --- | --- | --- |
| [board-settings](test-map/board-settings.md) | `the_sheet_opens_within_its_budget` | A board's settings open within 100 ms |
| [board](test-map/board.md) | `a_tap_opens_a_card` | On the iPhone, a tap opens a card and moves none |
| [board](test-map/board.md) | `a_column_without_controls_has_no_buttons` | A column without controls offers no colour, no new card and no way to fold it |
| [board](test-map/board.md) | `the_iphones_board_rests_on_a_column_and_the_macs_wherever_it_stops` | After a swipe the iPhone's board comes to rest on a column, and the Mac's wherever it stops |
| [board](test-map/board.md) | `a_screen_that_times_nothing_costs_nothing` | No screen but the board asks for a frame while nothing happens |
| [chat](test-map/chat.md) | `sizes_of_files` | A file's size is written as "812 bytes", "69 KB", "6.9 MB" or "1.25 GB" |
| [chat](test-map/chat.md) | `only_the_users_own_words_count_as_sent` | Only the user's own messages count as sent, not the agent's and not Clawban's notes |
| [chat](test-map/chat.md) | `a_picture_is_read_again_only_when_its_file_changed` | A picture in a chat is read again when its file has changed, and only then |
| [chat](test-map/chat.md) | `a_path_under_the_users_folder_is_made_whole` | A picture's path that begins with `~/` is found in the user's folder |
| [chat](test-map/chat.md) | `only_the_files_of_the_chat_that_opens_are_looked_at_again` | When a chat opens, only its own pictures are looked at again |
| [chat](test-map/chat.md) | `an_at_sign_finds_a_card_by_its_pull_requests_title` | An @ in a message finds a card by the title of its pull request |
| [chat](test-map/chat.md) | `a_window_that_cannot_be_seen_reads_nothing_and_once_when_it_can` | A hidden window reads no chat, and reads it once when it can be seen again |
| [chat](test-map/chat.md) | `a_chat_that_comes_on_show_in_a_hidden_window_is_read_once_it_can_be_seen` | A chat that is opened while the window is hidden is read once the window can be seen |
| [engine](test-map/engine.md) | `editing_a_card_copies_no_other_board` | A change to a card copies no other board |
| [engine](test-map/engine.md) | `a_redraw_looks_at_no_more_boards_when_there_are_more` | Twenty more boards don't make a redraw look at more of them |
| [missions](test-map/missions.md) | `a_lens_saved_twice_counts_once_and_the_last_wins` | What a mission's scoping covered counts once for each lens, and the last word counts |
| [missions](test-map/missions.md) | `board_filter_only_names_an_open_mission` | A board is narrowed only to a mission that is open |
| [missions](test-map/missions.md) | `mates_are_told_about_mission_links` | A captain is told how to link to a mission |
| [monitor](test-map/monitor.md) | `a_finished_boards_missions_are_not_polled` | The missions of a completed board aren't looked after any more |
| [review](test-map/review.md) | `tab_reaches_every_control` | Tab reaches every control on a pull request's page, in every state |
| [rules-boards](test-map/rules-boards.md) | `orphaned_column_cards_stay_visible_in_open_group` | A card whose column is gone is still in the list of open cards |
| [rules-boards](test-map/rules-boards.md) | `visit_keeps_stable_slot_order` | Boards that stay built keep their order when one is visited again |
| [rules-boards](test-map/rules-boards.md) | `evicts_least_recently_visited_past_capacity` | When too many stay built, the one not visited for the longest time goes |
| [rules-boards](test-map/rules-boards.md) | `capacity_one_keeps_only_selected` | With room for one, only the board on show stays built |
| [rules-boards](test-map/rules-boards.md) | `prune_drops_deleted_boards` | A deleted board doesn't stay built |
| [rules-boards](test-map/rules-boards.md) | `rendered_includes_selected_before_it_is_recorded` | The board on show is drawn before its visit is noted |
| [rules-boards](test-map/rules-boards.md) | `a_mission_that_ends_no_longer_narrows_its_board` | When a mission ends, its board shows all its cards again |
| [rules-cards](test-map/rules-cards.md) | `details_line` | A card's line of details has its priority and its first two labels |
| [rules-cards](test-map/rules-cards.md) | `key_and_thread_reference` | A thread is found by its id or by the address of its page |
| [rules-inbox](test-map/rules-inbox.md) | `inbox_chat_note` | What is brought to a chat from the Inbox is shown as a note from there, without Clawban's hint to the captain |
| [settings](test-map/settings.md) | `the_snippets_are_what_the_clients_read` | What Settings gives to copy for the MCP server can be read by the programs it is for |
| [settings](test-map/settings.md) | `a_dialog_that_fails_says_so_only_in_the_window_that_asked` | A folder dialog that fails says so only in the Settings window that asked for it |
| [settings](test-map/settings.md) | `what_macos_draws_goes_with_the_theme` | What macOS itself draws is light or dark as the theme is |
| [settings](test-map/settings.md) | `neither_opening_nor_a_new_theme_blocks_the_window` | Opening Settings and changing the theme never hold the window up for 2 seconds |
| [t3](test-map/t3.md) | `summary_leads_with_clawbans_note` | The line over folded work begins with Clawban's own note |
| [theme](test-map/theme.md) | `charts_have_their_own_colours_in_each_theme` | A chart's lines have other colours in the light theme than in the dark one |
| [webview](test-map/webview.md) | `holding_command_outlines_what_a_click_would_pick` | In a canvas, holding ⌘ outlines what a click would pick |
| [webview](test-map/webview.md) | `a_short_page_has_no_blank_space_under_it` | The picture of a short canvas has nothing empty under it |

## The lines that were left on the build's lists

While the app was built, what could wait went onto two lists that aren't in the repo. The captain gave each line that was left one word. A card is named
here by its subject.

| Word | Lines |
| --- | --- |
| Became a card, and still waits | Copying a chat message on the iPhone, for live data |
| Became a card, and is proven | Two tests on macOS 27, copying out of a canvas and one picture case: the step `box` passed there with `copying` and `most` in the check of [#905](https://github.com/sidpremkumar/clawban/pull/905) on 27 December 2026 ([log](https://github.com/sidpremkumar/clawban/actions/runs/52193168451/job/161400790578)) |
| Became a card, and came with [#882](https://github.com/sidpremkumar/clawban/pull/882) | Say why when you decline an agent's approval: `mac/chats_tests.blood` "why the user declines goes to the agent with the choice". Pull request titles on links in a chat: `kit/text/inline_tests.blood` "a pull request that is named by its number has its title behind it, cut to fit in a sentence". A buddy's emoji that is made of several parts was cut in two: a65e519fd. Less memory for chats, and for the engine with very many cards: [#862](https://github.com/sidpremkumar/clawban/pull/862) |
| Mended in the last pull request | Long questions were cut off in the sidebar. Numbered answers could land at the wrong question. Disabled controls were faint in the light theme. Typed words were lost after a late answer was refused; that didn't need a card. A question whose T3 Code session has closed could still look open after its answer: it is hidden, and shows again after 60 seconds if T3 Code still lists it. A request for a secret couldn't be declined. The line in `ci.yml` that cleared away old databases is gone. More under [The last rounds](#the-last-rounds) |
| Dropped | Tidying up Clove's clones. Saying why an update is refused on a full disk. A second opening after a forced end. A quicker look at a coordinator in Rex. The settings of a model in one step. All remaining ideas for checks and test speed. Saying why an app was refused by its own engine. A file that git ignores and that appears after the last look goes with a removed worktree. Two more tests for canvas pages. Two time limits in tests that a busy build machine can go over. How much room `ci.yml` asks for |
| Waits for Sid | Live data on the iPhone, and signing. The app's tests back in the release job |
| For the next official release's notes | Updates wait for "Restart to Update" |
| Known, for Blood itself | 25 MB of footprint for the frame buffers of a scene; no RSS was taken for them alone. Nothing is filed |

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

## S5 V1 Graduation Sign-Off (Controlled Board Opt-In & Schema-2 Cutover)

Measured on 30 December 2026 on Apple silicon (Blood `0.0.28`) comparing `--release` `clawban-engine` binaries at BASE `079b38260666d06a2db71cb4842600fc6bc35bf7` (`origin/main`) vs S5 HEAD on an identical deterministic 5,000-card workspace (50 boards, 5 columns/board, 5,000 cards; `clawban.bdb` = 11,371,744 bytes). Memory is measured via macOS `proc_pid_rusage(RUSAGE_INFO_V4)` (`phys_footprint` and RSS).

### Matched 3x BASE vs HEAD 5,000-card `--release` engine runs

| Run | Side | Startup (`<=1,000 ms`) | Start FP | Peak FP (`<=230 MB`) | +22s FP (`<=190 MB`) | +22s RSS | Change Med (`<=250 ms`) | Idle CPU (`<=0.5%`) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | BASE (`079b3826`) | 111.2 ms | 75.0 MB | 128.6 MB | 128.6 MB | 164.1 MB | 39.2 ms | 0.014% |
| 1 | HEAD (S5) | 675.7 ms | 75.3 MB | 125.0 MB | 116.0 MB | 149.8 MB | 34.0 ms | 0.023% |
| 2 | BASE (`079b3826`) | 312.1 ms | 75.4 MB | 125.0 MB | 111.6 MB | 145.6 MB | 34.0 ms | 0.014% |
| 2 | HEAD (S5) | 333.0 ms | 75.8 MB | 127.2 MB | 119.8 MB | 155.5 MB | 40.2 ms | 0.017% |
| 3 | BASE (`079b3826`) | 300.2 ms | 75.4 MB | 125.5 MB | 114.9 MB | 149.8 MB | 33.4 ms | 0.018% |
| 3 | HEAD (S5) | 322.3 ms | 75.4 MB | 125.5 MB | 112.5 MB | 146.8 MB | 35.1 ms | 0.015% |

All 3 HEAD runs pass every V1 graduation ceiling: peak `phys_footprint` 125.0–127.2 MB (`<=230 MB`), +22s `phys_footprint` 112.5–119.8 MB (`<=190 MB`), startup 322.3–675.7 ms (`<=1,000 ms`), median change latency 34.0–40.2 ms (`<=250 ms`), and idle CPU 0.015–0.023% (`<=0.5%`).

### Schema-2 Cutover & Recovery Procedure

1. **Opt-in (`.Legacy -> .Shadow -> .Durable`)**: Enable `.Shadow` first in Board Settings (zero live `wf:` writes, zero external effects, redacted parity diffs logged in memory). When ready for `.Durable`, drain any active Legacy starts, sends, outbox letters, ambiguous receipts, or unresolved merge intents; Board Settings confirms via `kit.question` and the engine writes and verifies `clawban.pre-schema2.backup.bdb` at Schema 1 before atomically upgrading `About.schema` from `1` to `2` (`owner_epoch` rotated, `wf:meta` persisted).
2. **Emergency Stop (including disk-full)**: Pressing **Stop Durable Workflows** in Board Settings (or calling `WorkflowCommand.StopDurable`) immediately adds the board to `Owner.wf.stopped_boards` before touching disk so new durable and legacy dispatches are fenced even under `ENOSPC`, then persists `stopped = true` and rotated `owner_epoch` using reserved workflow quota.
3. **Backup Restore Hold & Rearm**: Restoring any backup strips `wf:`, suspends all `.Durable` boards with zero auto-starts, and displays the amber recovery-hold banner (`mac/banners.blood`) with **Review & Rearm…** (`kit.sheet` showing reconciled active threads, worktrees, outbox, PRs, and Workshop ops + inline error reporting if rearm commit fails) and **Keep Paused** (dismisses banner while boards remain suspended; per-board rearm stays available under Settings → `From Before`).
4. **Rollback (`.Durable -> .Legacy`)**: Rolling back cancels open `wf:run:` and `wf:gate:` rows, clears pending `wf:due:` rows, retains `wf:exit:` and `wf:proof:` receipts, rotates `owner_epoch`, and stops durable scheduling while **`clawban.bdb` remains at `About.schema = 2`**. To reopen the folder with a pre-Schema-2 binary, restore `clawban.pre-schema2.backup.bdb` (taken automatically before the first Schema-2 upgrade) or run a drained export.

### Graduation Matrix Summary

- **100-kill + 16-seed cut matrix**: `scripts/engine/check.sh` (`kill 100`, `wf-kill 100`, `wf-trial`, `wf-cutover` across all 16 fixed seeds & boundary cuts `pre_rename`, `rename_before_sync`, `sync_before_reopen`, `after_commit_before_reply`, plus `trial/check.py`) and `engine/graduation_tests.blood` pass with zero lost letters, zero unmarked duplicate deliveries, and zero Schema-2 regressions.
- **Prior binary compatibility**: Real `origin/main` (`079b382606`) binary opens untouched Legacy copies on Schema 1 and refuses post-rollback Schema-2 copies with exit code `1` (`NoDb.Newer`) and `0` bytes mutated (`sha256` identical before and after).
- **Test map & static invariants**: `scripts/facts.py deps` and `scripts/facts.py map` report 3,661 mapped rows with 0 dangling rows; `scripts/check.sh --base origin/main` and `scripts/check.sh --all` (including ASan/UBSan) pass with 0 lint warnings.
