# GitHub and Grafana

The 107 tests of `rust/crates/clawban-integrations/src/github`, the 12 of `grafana`, and the 13 that say which part of a description is its proof.

A merge names the commit the user saw, and GitHub refuses it when there are newer ones. An approval, and a review with comments on
lines, is refused without the whole name of the commit that was read. A check is only run again when its address names the pull
request's own repository, since whatever service is behind a check wrote that address.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/github/tests/batches.rs` `build_groups_by_repo_with_aliases` | `github/reading_tests.blood` "many are looked at in batches, by name, and each keeps the address it was asked for with", `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-integrations/src/github/tests/batches.rs` `parse_batch_with_missing_pr_and_repo` | `github/reading_tests.blood` "what isn't there is left out, and what was refused is said when nothing else came" |
| `clawban-integrations/src/github/tests/batches.rs` `intervals` | `monitor/pace_tests.blood` "how long a pull request isn't read hangs on what moves" |
| `clawban-integrations/src/github/tests/batches.rs` `select` | `monitor/pace_tests.blood` "what is past half its wait goes along", `monitor/watcher_tests.blood` "a pull request that couldn't be read waits five minutes, and all wait while GitHub says so" |
| `clawban-integrations/src/github/tests/batches.rs` `pause_after_rate_limit` | `github/reading_tests.blood` "all that polls waits while little of the hour's limit is left, and the user doesn't" |
| `clawban-integrations/src/github/tests/batches.rs` `picker_refresh_is_not_stuck_behind_a_sweep` | not covered: there is no queue to be stuck in. Each call runs its own `gh`, and nothing is locked while it runs |
| `clawban-integrations/src/github/tests/batches.rs` `cache_fetches_many_prs_in_batches_of_20` | `github/reading_tests.blood` "many are looked at in batches, by name, and each keeps the address it was asked for with" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_follows_the_schedule` | `monitor/pace_tests.blood` "how long a pull request isn't read hangs on what moves", `monitor/watcher_tests.blood` "a pull request that couldn't be read waits five minutes, and all wait while GitHub says so" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_reports_what_changed` | later: step 6: `monitor`: a pull request that changed is said again. That one that didn't isn't, is in `monitor/watcher_tests.blood` "wake-ups in an hour are counted, and never more than Rust's" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_pauses_when_the_rate_limit_is_low` | `github/reading_tests.blood` "all that polls waits while little of the hour's limit is left, and the user doesn't" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_pauses_on_a_rate_limit_error` | `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help", `monitor/watcher_tests.blood` "a pull request that couldn't be read waits five minutes, and all wait while GitHub says so" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_backs_off_missing_prs` | `github/reading_tests.blood` "what isn't there is left out, and what was refused is said when nothing else came", `monitor/watcher_tests.blood` "a pull request that couldn't be read waits five minutes, and all wait while GitHub says so" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_keeps_the_proof_section_of_the_body` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_never_holds_more_than_its_cap` | not covered: nothing is kept here. `monitor` remembers only the pull requests that are on boards |
| `clawban-integrations/src/github/tests/batches.rs` `cache_forgets_what_nobody_asks_about` | not covered: nothing is kept here. `monitor` remembers only the pull requests that are on boards |
| `clawban-integrations/src/github/tests/batches.rs` `cache_keeps_what_is_being_read` | not covered: nothing is kept here. `monitor` remembers only the pull requests that are on boards |
| `clawban-integrations/src/github/tests/bodies.rs` `body_uses_signed_picture_addresses` | `github/reading_tests.blood` "a private repository's pictures get the addresses that open without signing in" |
| `clawban-integrations/src/github/tests/bodies.rs` `body_keeps_addresses_when_counts_differ` | `github/reading_tests.blood` "a private repository's pictures get the addresses that open without signing in" |
| `clawban-integrations/src/github/tests/bodies.rs` `body_cleans_html_and_comments` | later: step 8: the page of a pull request lays out its text |
| `clawban-integrations/src/github/tests/bodies.rs` `body_img_tag_without_markdown` | later: step 8: the page of a pull request lays out its text |
| `clawban-integrations/src/github/tests/bodies.rs` `body_keeps_what_only_looks_like_html_or_a_picture` | later: step 8: the page of a pull request lays out its text |
| `clawban-integrations/src/github/tests/bodies.rs` `body_gives_missions_their_proof` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-integrations/src/github/tests/bodies.rs` `diff_numbers_and_anchors` | later: step 8: the page of a pull request shows its diffs |
| `clawban-integrations/src/github/tests/bodies.rs` `diff_two_hunks_and_trailing_newline` | later: step 8: the page of a pull request shows its diffs |
| `clawban-integrations/src/github/tests/bodies.rs` `excerpt` | later: step 8: the page of a pull request shows its diffs |
| `clawban-integrations/src/github/tests/bodies.rs` `tree_collapses_single_folder_chains` | later: step 8: the page of a pull request shows its files as a tree |
| `clawban-integrations/src/github/tests/bodies.rs` `lone_top_folder_merges_into_one_row` | later: step 8: the page of a pull request shows its files as a tree |
| `clawban-integrations/src/github/tests/bodies.rs` `a_file_that_became_a_folder_shows_as_both` | later: step 8: the page of a pull request shows its files as a tree |
| `clawban-integrations/src/github/tests/bodies.rs` `filter` | later: step 8: the page of a pull request shows its files as a tree |
| `clawban-integrations/src/github/tests/bodies.rs` `action_outcome_reports_status_and_tail` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went" |
| `clawban-integrations/src/github/tests/bodies.rs` `an_action_gets_the_values_as_variables` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went" |
| `clawban-integrations/src/github/tests/bodies.rs` `values_round_trip_through_zsh_as_one_word_each` | `github/acts_tests.blood` "zsh gives every value back as one word, whatever quotes stand around it" |
| `clawban-integrations/src/github/tests/client.rs` `a_missing_gh_is_not_installed_and_holds_polling_back` | `github/reading_tests.blood` "a failure keeps what gh said, also when it is missing or too slow", `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-integrations/src/github/tests/client.rs` `a_gh_without_a_login_is_not_logged_in` | `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-integrations/src/github/tests/client.rs` `a_login_that_works_again_ends_the_wait` | `github/reading_tests.blood` "a failure keeps what gh said, also when it is missing or too slow" |
| `clawban-integrations/src/github/tests/client.rs` `a_missing_repo_is_not_found` | `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help", `github/reading_tests.blood` "a page has all a reviewer reads" |
| `clawban-integrations/src/github/tests/client.rs` `a_used_up_rate_limit_says_until_when` | `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-integrations/src/github/tests/client.rs` `a_pull_request_about_rate_limits_is_no_rate_limit` | `github/reading_tests.blood` "a failure keeps what gh said, also when it is missing or too slow" |
| `clawban-integrations/src/github/tests/client.rs` `other_failures_keep_what_was_said` | `github/reading_tests.blood` "a failure keeps what gh said, also when it is missing or too slow", `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-integrations/src/github/tests/client.rs` `a_refused_part_of_a_mutation_is_a_failure` | `github/acts_tests.blood` "what GitHub refuses comes back in its words, and nothing is sent a second time" |
| `clawban-integrations/src/github/tests/client.rs` `gh_never_prompts_and_text_to_post_stays_off_the_command_line` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-integrations/src/github/tests/discovery.rs` `the_repo_is_read_from_the_origin_remote` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question", `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/discovery.rs` `branch_names_are_variables_only` | `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/discovery.rs` `reads_every_state_and_shares_the_pause` | `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/discovery.rs` `many_branches_take_several_calls_and_none_takes_none` | `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/discovery.rs` `a_failure_is_an_error_when_nothing_was_found` | `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/labels.rs` `parse_sorts_by_name_and_skips_nameless_entries` | `github/reading_tests.blood` "labels and reviewers to choose from, also in a dry run" |
| `clawban-integrations/src/github/tests/labels.rs` `result_from_gh_output` | `github/reading_tests.blood` "labels and reviewers to choose from, also in a dry run" |
| `clawban-integrations/src/github/tests/labels.rs` `lists_run_gh_in_the_repo_folder_once_and_again_when_forced` | `github/reading_tests.blood` "labels and reviewers to choose from, also in a dry run". That a list is kept until it is asked for again is the page's, in step 8 |
| `clawban-integrations/src/github/tests/labels.rs` `a_gone_folder_fails_without_running_gh` | `work/programs_tests.blood` "a tool is found in its own folders, and one that is nowhere isn't installed" |
| `clawban-integrations/src/github/tests/labels.rs` `missing_label_from_gh_error` | `github/acts_tests.blood` "what GitHub refuses comes back in its words, and nothing is sent a second time" |
| `clawban-integrations/src/github/tests/labels.rs` `outcome_of_adding_a_label` | `github/acts_tests.blood` "what GitHub refuses comes back in its words, and nothing is sent a second time" |
| `clawban-integrations/src/github/tests/labels.rs` `parses_pr_labels` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/labels.rs` `arguments` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all", `github/reading_tests.blood` "labels and reviewers to choose from, also in a dry run" |
| `clawban-integrations/src/github/tests/live.rs` `github_live_lists_open_prs` | not covered: no test talks to the real GitHub |
| `clawban-integrations/src/github/tests/pictures.rs` `a_pull_request_is_named_with_its_repo` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_path_is_stable_for_each_picture_and_safe` | `github/acts_tests.blood` "a picture's place is its own, and its Markdown can't be broken" |
| `clawban-integrations/src/github/tests/pictures.rs` `markdown_and_what_is_added_to_a_description` | `github/acts_tests.blood` "a picture's place is its own, and its Markdown can't be broken" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_placement_is_read_as_it_is_written` | not covered: where it goes is a yes or no here, so there is no word to read. The tool's own words are the package `mcp`'s |
| `clawban-integrations/src/github/tests/pictures.rs` `the_branch_is_made_the_picture_stored_and_the_comment_added` | `github/acts_tests.blood` "a picture is stored and then shown, in a comment or in the description" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_branch_that_is_there_is_left_alone` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_branch_somebody_else_just_made_is_fine` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_goes_at_the_end_of_the_description` | `github/acts_tests.blood` "a picture is stored and then shown, in a comment or in the description" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_second_picture_goes_under_the_first_ones_heading` | `github/acts_tests.blood` "a picture's place is its own, and its Markdown can't be broken" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_that_isnt_stored_is_not_linked_to` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_over_the_limit_is_refused_before_any_call` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_stored_before_is_not_an_error` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pictures.rs` `each_failure_says_what_failed_and_ends_it` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_fixture` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_rejects_garbage` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing", `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `check_rollup_states` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_merge_queue_and_auto_merge` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `mergeability_and_words_github_adds_later` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_have_the_labels_and_their_colours` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_query_reads_the_body_and_head_ref_oid` | `github/reading_tests.blood` "many are looked at in batches, by name, and each keeps the address it was asked for with" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_take_the_proof_section_only` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level", `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_parse_head_ref_oid_into_head_sha` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `open_prs_are_read_to_the_last_page` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `a_list_that_never_ends_is_cut` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_open_prs_fixture_has_every_state_the_pane_shows` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `by_branch_passes_the_branch_as_a_variable` | `github/reading_tests.blood` "the pull requests of branches are found, whose names are variables only" |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_cache_takes_seeded_details_without_asking` | not covered: nothing is kept here. `monitor` remembers only the pull requests that are on boards |
| `clawban-integrations/src/github/tests/review.rs` `detail_parsing` | `github/reading_tests.blood` "a page has all a reviewer reads" |
| `clawban-integrations/src/github/tests/review.rs` `a_pr_that_is_gone_is_not_found` | `github/reading_tests.blood` "a page has all a reviewer reads" |
| `clawban-integrations/src/github/tests/review.rs` `search_parsing` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests", `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/review.rs` `queue_sections` | later: step 8: the review page puts what a search found into its sections |
| `clawban-integrations/src/github/tests/review.rs` `files_parsing` | `github/reading_tests.blood` "a page has all a reviewer reads" |
| `clawban-integrations/src/github/tests/review.rs` `many_files_are_read_a_page_at_a_time_up_to_five` | `github/reading_tests.blood` "a page has all a reviewer reads" |
| `clawban-integrations/src/github/tests/review.rs` `submit_review_sends_one_review_with_its_comments` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-integrations/src/github/tests/review.rs` `an_approval_without_words_sends_none` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-integrations/src/github/tests/review.rs` `single_line_comment_has_no_start_line` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-integrations/src/github/tests/review.rs` `merge_arguments` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-integrations/src/github/tests/review.rs` `reviewer_request_arguments` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all", `github/acts_tests.blood` "what names nobody, no commit or nothing of GitHub's sends nothing" |
| `clawban-integrations/src/github/tests/review.rs` `threads_and_workflow_runs` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all", `github/acts_tests.blood` "what names nobody, no commit or nothing of GitHub's sends nothing" |
| `clawban-integrations/src/github/tests/review.rs` `assignable_users` | `github/reading_tests.blood` "labels and reviewers to choose from, also in a dry run" |
| `clawban-integrations/src/github/tests/review.rs` `queue_normalizes_and_dedupes` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests". That two searches may find the same one is the review page's, in step 8 |
| `clawban-integrations/src/github/tests/review.rs` `pinned_prs_are_read_by_name` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests", `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-integrations/src/github/tests/review.rs` `a_queue_with_something_to_show_carries_its_error` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests" |
| `clawban-integrations/src/github/tests/review.rs` `summary_reads_labels` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/review.rs` `reviewed_by_me_needs_a_review_and_no_open_request` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/review.rs` `open_threads_counts_only_unresolved_by_opener` | `github/reading_tests.blood` "every word GitHub has for a pull request is read, and one it adds later loses nothing" |
| `clawban-integrations/src/github/tests/review.rs` `a_refusal_next_to_an_empty_search_is_no_empty_queue` | `github/reading_tests.blood` "a search goes on to the last page, and finds only pull requests" |
| `clawban-integrations/src/github/tests/review.rs` `a_queue_says_when_a_pinned_pr_is_refused` | `github/reading_tests.blood` "what isn't there is left out, and what was refused is said when nothing else came" |
| `clawban-integrations/src/github/tests/review.rs` `reads_for_review_note_a_low_budget` | `github/reading_tests.blood` "all that polls waits while little of the hour's limit is left, and the user doesn't" |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_parses_only_reviews` | `github/reading_tests.blood` "a review link of Linear's finds its pull request by the title" |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_matches_a_title` | `github/reading_tests.blood` "a review link of Linear's finds its pull request by the title" |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_resolves_through_a_search` | `github/reading_tests.blood` "a review link of Linear's finds its pull request by the title" |
| `clawban-integrations/src/grafana/tests.rs` `an_address_is_completed_and_a_range_is_read` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `series_share_one_time_line` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `a_page_gets_columns_rows_kind_and_series` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `a_table_keeps_its_cells_as_text_and_an_error_is_one` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `series_of_one_name_are_numbered_and_uneven_frames_are_skipped` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `the_token_is_sent_and_never_in_an_error` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `no_secret_is_ever_printed` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `a_prometheus_query_asks_for_a_range` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `a_clickhouse_query_sends_its_sql` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `a_query_that_cannot_run_says_why` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `the_check_names_the_organisation` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-integrations/src/grafana/tests.rs` `the_status_follows_the_connection` | later: step 6: `outside.Grafana` in the package `github` |
| `clawban-domain/src/mission/tests/pr_proof.rs` `every_heading_level_counts` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `heading_names_are_case_insensitive_and_bare` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `no_section_or_no_body` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `an_empty_section_is_no_proof` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `the_first_section_wins` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `a_section_ends_at_a_same_or_higher_heading_and_keeps_lower_ones` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `a_heading_inside_a_code_fence_is_ignored` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `html_comments_are_stripped` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `links_are_kept_as_written` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `windows_line_endings` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `long_proof_is_capped` | `github/reading_tests.blood` "the proof is the first section that says so, up to the next heading of its level" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `details_decode_with_and_without_proof_text` | not covered: what was read of a pull request isn't stored, only sent to whoever shows it |
| `clawban-domain/src/mission/tests/pr_proof.rs` `the_head_commit_survives_a_save` | not covered: what was read of a pull request isn't stored, only sent to whoever shows it |
