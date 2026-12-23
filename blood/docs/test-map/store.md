# The files on disk

All tests of `clawban-store` but those of its secrets, which are in [keys.md](keys.md).

| Rust test | Blood |
| --- | --- |
| `clawban-store/src/atomic.rs` `a_crash_before_the_rename_leaves_the_old_file_valid` | `files/folder_tests.blood` "on a real disk, files are private from their first moment, and a killed save leaves the old one" |
| `clawban-store/src/atomic.rs` `a_failed_write_leaves_nothing_behind` | `files/folder_tests.blood` "on a real disk, a link is replaced and never followed, and a save that fails leaves nothing" |
| `clawban-store/src/atomic.rs` `a_panic_before_the_rename_leaves_the_old_file_and_nothing_else` | not covered: Blood can't catch a trap, so it is the killed save, which has a test |
| `clawban-store/src/atomic.rs` `files_are_private_and_links_are_not_followed` | `files/folder_tests.blood` "on a real disk, a link is replaced and never followed, and a save that fails leaves nothing" |
| `clawban-store/src/files.rs` `pages_and_icons_are_written_read_and_removed` | `store/store_tests.blood` "canvases and icons lie in folders of their own, and no name leads out" |
| `clawban-store/src/files.rs` `a_name_never_leads_out_of_its_folder` | `store/store_tests.blood` "canvases and icons lie in folders of their own, and no name leads out" |
| `clawban-store/src/lock.rs` `the_first_copy_takes_the_lock` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-store/src/lock.rs` `another_holder_blocks_the_lock` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-store/src/lock.rs` `within_a_process_only_the_holder_has_it` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-store/src/lock.rs` `an_unopenable_lock_refuses_rather_than_risks_two_writers` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-store/src/paths.rs` `the_shipped_apps_folder_is_refused_however_it_is_written` | `store/place_tests.blood` "the installed app's folder is refused however it is written" |
| `clawban-store/src/paths.rs` `a_dev_build_has_its_own_folder_unless_told_otherwise` | `store/place_tests.blood` "a development build has its own folder unless told otherwise, and only the installed app gets the installed one" |
| `clawban-store/src/workspace/tests.rs` `what_linear_agreed_on_is_saved_and_a_damaged_part_is_named` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/workspace/tests.rs` `saving_keeps_keys_this_build_does_not_know` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `kept_keys_survive_repeated_saves` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `the_store_still_reads_what_it_writes` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `nothing_unknown_leaves_the_encoding_untouched` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `a_known_key_is_never_overwritten` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `a_deleted_board_takes_its_unknown_keys_with_it` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along" |
| `clawban-store/src/workspace/tests.rs` `a_newer_major_is_refused_and_left_alone` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/workspace/tests.rs` `an_undecodable_file_is_copied_once_and_never_overwritten` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/workspace/tests.rs` `an_older_file_is_migrated_and_a_copy_stays` | not covered: Blood reads schema 3 only and refuses older boards |
| `clawban-store/src/workspace/tests.rs` `no_file_is_no_workspace` | `store/store_tests.blood` "opening a folder: each of the five cases, and only a new user's folder is made" |
| `clawban-store/src/workspace/tests.rs` `any_workspace_reads_back_as_it_was` | `store/store_tests.blood` "any text, number and date comes back as it was" |
| `clawban-store/src/workspace/tests.rs` `the_origin_is_saved_only_when_the_boards_are_real` | `store/store_tests.blood` "unknown keys at every level come back byte for byte, and a deleted board takes its own along", `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/workspace/cards_tests.rs` `a_change_copies_the_cards_of_its_board_only` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/workspace/cards_tests.rs` `a_change_that_changes_nothing_copies_nothing` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/workspace/cards_tests.rs` `places_find_cards_and_are_ordered_as_they_are` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/workspace/cards_tests.rs` `cards_are_kept_as_a_plain_list_keeps_them` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/store.rs` `a_change_is_saved_by_itself_after_the_delay` | later: step 6: `engine` says when boards are saved |
| `clawban-store/src/store.rs` `save_now_does_not_wait_and_dropping_saves_the_rest` | later: step 6: `engine` says when boards are saved |
| `clawban-store/src/store.rs` `a_snapshot_stays_as_it_was` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/store.rs` `an_update_copies_only_the_board_it_touches` | not covered: how Rust shares cards between copies. Blood's boards are plain values |
| `clawban-store/src/store.rs` `the_newest_change_wins_whoever_saves` | later: step 6: `engine` says when boards are saved |
| `clawban-store/src/store.rs` `a_failed_save_is_told_and_tried_again` | `store/store_tests.blood` "a save that fails says so, leaves the file, and can be tried again" |
| `clawban-store/src/store.rs` `a_save_that_panics_is_told_to_its_caller_and_the_next_one_reaches_the_disk` | later: step 6: `engine` says when boards are saved |
| `clawban-store/src/store.rs` `the_thread_that_saves_goes_on_after_a_panic` | later: step 6: `engine` says when boards are saved |
| `clawban-store/src/store.rs` `a_folder_whose_file_cannot_be_read_is_never_written` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/migrate/mod.rs` `the_steps_lead_from_the_first_schema_to_the_current_one` | not covered: Blood reads schema 3 only and refuses older boards |
| `clawban-store/src/migrate/mod.rs` `every_step_turns_its_before_fixture_into_its_after_fixture` | not covered: Blood reads schema 3 only and refuses older boards |
| `clawban-store/src/migrate/mod.rs` `a_schema_nothing_reads_is_refused` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `clawban-store/src/settings/tests.rs` `settings_read_back_as_they_were` | `store/prefs_tests.blood` "settings come back as they were, with a newer build's fields and number" |
| `clawban-store/src/settings/tests.rs` `a_newer_minors_fields_and_number_are_kept` | `store/prefs_tests.blood` "settings come back as they were, with a newer build's fields and number" |
| `clawban-store/src/settings/tests.rs` `a_newer_major_is_refused_and_left_alone` | `store/prefs_tests.blood` "a newer major is refused and left alone, and settings never come before the boards" |
| `clawban-store/src/settings/tests.rs` `a_value_that_does_not_read_falls_back_alone_and_a_copy_stays` | `store/prefs_tests.blood` "a value that doesn't read falls back alone, and a copy stays" |
| `clawban-store/src/settings/tests.rs` `ui_state_has_a_file_of_its_own` | `store/prefs_tests.blood` "the app keeps ui-state.json, a file of its own" |
| `clawban-store/src/settings/prefs_tests.rs` `every_preference_reaches_the_field_it_is_listed_with` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/prefs_tests.rs` `the_document_lists_every_preference_and_its_home` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/prefs_tests.rs` `values_keep_their_meaning` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/prefs_tests.rs` `no_preferences_are_the_defaults` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/prefs_tests.rs` `a_value_that_does_not_read_is_named_and_the_rest_comes_across` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/prefs_tests.rs` `preferences_are_imported_once` | not covered: Blood doesn't take over the Swift app's data. The Rust app brings the preferences over |
| `clawban-store/src/settings/panel_width.rs` `clamps_to_min_and_max` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `unmeasured_room_does_not_cap` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `saved_width_shrinks_to_fit_smaller_window` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `tiny_room_never_goes_below_min` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `non_finite_falls_back_to_ideal` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `dragging_leading_edge_left_widens` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `save_and_restore` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/panel_width.rs` `panel_kinds_use_distinct_keys` | later: step 8: how the windows were left is `ui-state.json`, whose record `mac` has |
| `clawban-store/src/settings/local_repos.rs` `persistence_symlink_deduplication_and_non_git_refusal` | later: step 6: `rules` checks a repository before it is kept |
| `clawban-store/src/takeover/tests.rs` `it_backs_up_and_imports_without_changing_a_file_of_the_swift_apps` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/takeover/tests.rs` `one_that_fails_changes_nothing_and_can_be_tried_again` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/takeover/tests.rs` `one_cut_short_before_the_boards_were_written_starts_over` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/takeover/tests.rs` `boards_that_cant_be_read_are_left_alone` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `a_v0_1_147_store_imports_as_t3_with_nothing_lost` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `an_edited_t3_store_stays_free_of_rex_and_the_old_file_stays_as_it_was` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `rex_fields_survive_import_save_and_load` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `every_part_of_a_v1_file_comes_across` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `what_swift_made_up_on_every_read_is_filled_in_once` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `what_cannot_be_read_costs_only_itself` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `a_cut_stage_leaves_the_others_and_their_dependencies` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `an_import_writes_nothing_into_the_shipped_apps_folder` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `an_import_runs_once` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `a_file_that_is_no_v1_store_says_why` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `a_link_in_the_new_folder_does_not_lead_the_copy_elsewhere` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `ids_are_matched_in_either_case` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `the_demo_boards_import_with_nothing_dropped` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
| `clawban-store/src/import_v1/tests.rs` `an_import_records_whether_the_boards_are_real` | not covered: Blood doesn't take over the Swift app's data. `store/store_tests.blood` "only the old Swift data: the folder stays as it was, byte for byte, and Clawban says what to do" |
