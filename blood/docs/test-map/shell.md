# What the Rust tests of the shell check, and where Blood checks it

Paths are from `rust/apps/mac/src/` and `blood/`. "Played" is a case under `scripts/drive/cases/`, run by hand with
`play.sh`.

| Rust test | Blood |
| --- | --- |
| `shell/tests.rs` `the_menus_have_every_command_with_its_shortcut` | `mac/menus_tests.blood` "the menus have every command with its shortcut, and no shortcut twice". The menu "Screens" is the Rust demo's, one item a screen; it comes with the first screens |
| `the_text_grows_until_its_menu_item_is_off` | "items are off when they can't do anything, and some come and go"; the steps and ends of the zoom are in `kit/theme/theme_tests.blood`; played in `mac/menus` |
| `a_theme_from_the_menu_colours_the_window` | "the theme menu checks what is chosen, and hides the side while T3 Code picks it"; the colours are played in `mac/menus`. Other themes than Classic come with the settings |
| `menu_items_open_their_screens` | Not yet: there are no screens. Each card that makes one answers its `mac.Command` and tests that |
| `shell/takeover/tests.rs` the item "Show Backup from Before This Version" | "items are off when they can't do anything, and some come and go". When there is a backup is the takeover's card |
| `shell/visible_tests.rs` `a_covered_window_is_hidden_until_it_shows_or_is_in_front` | The rule is AppKit's own state, read in `shell/native/app.m`; played in `mac/menus` (`cover on`, `cover off`) |
| `an_hour_hidden_asks_no_service_and_showing_asks_them_once`, `a_hidden_window_still_has_its_agents_watched_and_the_user_notified` | Not here: the loop only says `Event.Seen`, and runs timers either way. What polls and what goes on is the engine's card |
| The rest of `shell/tests.rs` (links, history, drafts, sidebar, first launch) and of `takeover/tests.rs` | Not the window's: the cards of those screens |
| `platform/tray.rs`, `notify.rs`, `links.rs`, `preferences.rs`, `main_thread.rs`, `update/**` | Other cards: the menu bar item, notifications, links, preferences, the watchdog and updates |
| `clawban-kit` `effects` `what_moves_for_hours_is_drawn_calmly` | Core Animation gets 30 frames a second in `shell/native/moving.m`, and Blood draws none; the PR has the measured CPU |

New here, without a Rust test because Rune does it: `shell/loop_tests.blood` (how long the loop waits; played in `mac/frames`),
`shell/press_tests.blood` (a press outlives a repeated frame and a resize; played in `mac/press`) and
`shell/menu_tests.blood` (menus as text for AppKit).
