# Keys and tokens

| Rust test | Blood |
| --- | --- |
| `clawban-store/src/secrets.rs` `asking_a_thousand_times_reads_the_file_once` | not covered: Blood reads the small file each time and keeps nothing of it |
| `clawban-store/src/secrets.rs` `a_change_from_outside_counts_the_next_time` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-store/src/secrets.rs` `a_save_counts_at_once_and_keeps_what_was_added_by_hand` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-store/src/secrets.rs` `a_file_that_became_unreadable_is_an_error_again` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced" |
| `clawban-store/src/secrets.rs` `set_get_remove` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-store/src/secrets.rs` `only_the_user_can_read` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-store/src/secrets.rs` `a_malformed_file_is_an_error_and_never_replaced` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced" |
| `clawban-store/src/secrets.rs` `a_file_that_cannot_be_read_is_an_error_and_never_replaced` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced" |
| `clawban-store/src/secrets.rs` `the_names_are_the_swift_apps` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-integrations/src/rex/redact.rs` `secrets_keys_logins_and_terminal_codes_go` | `keys/redactor_tests.blood` "secrets, keys, logins and terminal codes go, and the name of a value stays" |
| `clawban-integrations/src/rex/redact.rs` `what_only_looks_like_a_secret_stays` | `keys/redactor_tests.blood` "what only looks like a secret stays" |
| `clawban-integrations/src/rex/redact.rs` `the_name_of_a_value_stays` | `keys/redactor_tests.blood` "secrets, keys, logins and terminal codes go, and the name of a value stays" |
| `clawban-integrations/src/rex/redact.rs` `a_source_is_asked_every_time` | `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-integrations/src/rex/redact.rs` `any_text_is_fine` | `keys/redactor_tests.blood` "any text is fine, and what stays of it is still text" |
