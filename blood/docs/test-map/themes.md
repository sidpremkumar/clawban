# T3 Code's theme

The tests of `clawban-integrations/src/theme_sync/` and of `clawban-engine/src/theme.rs`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/theme_sync/tests.rs` `snappy_unpacks_literals_and_back_references` | `themes/themes_tests.blood` "Snappy's literals and back references are unpacked, and a broken one isn't" |
| `clawban-integrations/src/theme_sync/tests.rs` `chromiums_keys_and_values_are_decoded` | `themes/themes_tests.blood` "keys and values are read in each way a Chromium app writes them" |
| `clawban-integrations/src/theme_sync/tests.rs` `the_newest_write_wins_and_deletions_count` | `themes/themes_tests.blood` "the newest write wins, deletions count, and a long write is put together" |
| `clawban-integrations/src/theme_sync/tests.rs` `a_write_longer_than_a_log_block_is_put_together` | `themes/themes_tests.blood` "the newest write wins, deletions count, and a long write is put together" |
| `clawban-integrations/src/theme_sync/tests.rs` `a_theme_for_each_appearance_and_the_users_own_themes_are_read` | `themes/themes_tests.blood` "the theme, one for each appearance and the user's own are read, and only colours get through" |
| `clawban-integrations/src/theme_sync/tests.rs` `a_newer_default_in_the_settings_counts_until_the_app_takes_it_over` | `themes/themes_tests.blood` "a newer default in the settings counts until the app takes it over" |
| `clawban-integrations/src/theme_sync/tests.rs` `without_t3_code_there_is_no_theme` | `themes/themes_tests.blood` "the theme, one for each appearance and the user's own are read, and only colours get through", its last line |
| `clawban-integrations/src/theme_sync/tests.rs` `reading_leaves_the_database_as_it_is_and_never_takes_its_lock` | `themes/themes_tests.blood` "a database that moves is read again, and only its data files are ever read": the fake refuses `LOCK` and every other file, and `save`. Files are read only through `outside.Others`, whose `part` and `list` open nothing for writing |
| `clawban-integrations/src/theme_sync/tests.rs` `a_folder_that_cant_be_written_to_can_be_read` | not covered: nothing is copied or written, so whether the folder can be written to plays no part |
| `clawban-integrations/src/theme_sync/tests.rs` `a_change_is_noticed_once` | `themes/themes_tests.blood` "a change is told once, while T3's theme or one made there is shown" |
| `clawban-integrations/src/theme_sync/tests.rs` `broken_files_never_panic` | `themes/themes_tests.blood` "broken files give what can be read and never stop the program": every byte of three files is changed to four values, and each file is cut at every place |
| `clawban-engine/src/theme.rs` `a_theme_picked_in_t3_is_announced_once_while_it_is_followed` | `themes/themes_tests.blood` "a change is told once, while T3's theme or one made there is shown" |
| `clawban-engine/src/theme.rs` `a_theme_the_user_made_is_there_from_the_start_and_kept_up_to_date` | `themes/themes_tests.blood` "a change is told once, while T3's theme or one made there is shown" |
