# GitHub and Grafana

The 107 tests of `rust/crates/clawban-integrations/src/github` and the 12 of `grafana`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/github/tests/batches.rs` `build_groups_by_repo_with_aliases` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `parse_batch_with_missing_pr_and_repo` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `intervals` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `select` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `pause_after_rate_limit` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `picker_refresh_is_not_stuck_behind_a_sweep` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_fetches_many_prs_in_batches_of_20` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_follows_the_schedule` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_reports_what_changed` | `monitor/watcher_tests.blood` "a pull request is said again once it changed, and not before" |
| `clawban-integrations/src/github/tests/batches.rs` `cache_pauses_when_the_rate_limit_is_low` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_pauses_on_a_rate_limit_error` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_backs_off_missing_prs` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_keeps_the_proof_section_of_the_body` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_never_holds_more_than_its_cap` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_forgets_what_nobody_asks_about` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/batches.rs` `cache_keeps_what_is_being_read` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_uses_signed_picture_addresses` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_keeps_addresses_when_counts_differ` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_cleans_html_and_comments` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_img_tag_without_markdown` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_keeps_what_only_looks_like_html_or_a_picture` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `body_gives_missions_their_proof` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `diff_numbers_and_anchors` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `diff_two_hunks_and_trailing_newline` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `excerpt` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `tree_collapses_single_folder_chains` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `lone_top_folder_merges_into_one_row` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `a_file_that_became_a_folder_shows_as_both` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `filter` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `action_outcome_reports_status_and_tail` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `an_action_gets_the_values_as_variables` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/bodies.rs` `values_round_trip_through_zsh_as_one_word_each` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_missing_gh_is_not_installed_and_holds_polling_back` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_gh_without_a_login_is_not_logged_in` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_login_that_works_again_ends_the_wait` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_missing_repo_is_not_found` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_used_up_rate_limit_says_until_when` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_pull_request_about_rate_limits_is_no_rate_limit` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `other_failures_keep_what_was_said` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `a_refused_part_of_a_mutation_is_a_failure` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/client.rs` `gh_never_prompts_and_text_to_post_stays_off_the_command_line` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/discovery.rs` `the_repo_is_read_from_the_origin_remote` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/discovery.rs` `branch_names_are_variables_only` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/discovery.rs` `reads_every_state_and_shares_the_pause` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/discovery.rs` `many_branches_take_several_calls_and_none_takes_none` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/discovery.rs` `a_failure_is_an_error_when_nothing_was_found` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `parse_sorts_by_name_and_skips_nameless_entries` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `result_from_gh_output` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `lists_run_gh_in_the_repo_folder_once_and_again_when_forced` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `a_gone_folder_fails_without_running_gh` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `missing_label_from_gh_error` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `outcome_of_adding_a_label` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `parses_pr_labels` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/labels.rs` `arguments` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/live.rs` `github_live_lists_open_prs` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_pull_request_is_named_with_its_repo` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_path_is_stable_for_each_picture_and_safe` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `markdown_and_what_is_added_to_a_description` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_placement_is_read_as_it_is_written` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `the_branch_is_made_the_picture_stored_and_the_comment_added` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_branch_that_is_there_is_left_alone` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_branch_somebody_else_just_made_is_fine` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_goes_at_the_end_of_the_description` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_second_picture_goes_under_the_first_ones_heading` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_that_isnt_stored_is_not_linked_to` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_over_the_limit_is_refused_before_any_call` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `a_picture_stored_before_is_not_an_error` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pictures.rs` `each_failure_says_what_failed_and_ends_it` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_fixture` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_rejects_garbage` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `check_rollup_states` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `parse_merge_queue_and_auto_merge` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `mergeability_and_words_github_adds_later` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_have_the_labels_and_their_colours` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_query_reads_the_body_and_head_ref_oid` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_take_the_proof_section_only` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `details_parse_head_ref_oid_into_head_sha` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `open_prs_are_read_to_the_last_page` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `a_list_that_never_ends_is_cut` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_open_prs_fixture_has_every_state_the_pane_shows` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `by_branch_passes_the_branch_as_a_variable` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/pull_requests.rs` `the_cache_takes_seeded_details_without_asking` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `detail_parsing` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `a_pr_that_is_gone_is_not_found` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `search_parsing` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `queue_sections` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `files_parsing` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `many_files_are_read_a_page_at_a_time_up_to_five` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `submit_review_sends_one_review_with_its_comments` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `an_approval_without_words_sends_none` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `single_line_comment_has_no_start_line` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `merge_arguments` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `reviewer_request_arguments` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `threads_and_workflow_runs` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `assignable_users` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `queue_normalizes_and_dedupes` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `pinned_prs_are_read_by_name` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `a_queue_with_something_to_show_carries_its_error` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `summary_reads_labels` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `reviewed_by_me_needs_a_review_and_no_open_request` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `open_threads_counts_only_unresolved_by_opener` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `a_refusal_next_to_an_empty_search_is_no_empty_queue` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `a_queue_says_when_a_pinned_pr_is_refused` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `reads_for_review_note_a_low_budget` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_parses_only_reviews` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_matches_a_title` | later: step 6: the package `github` |
| `clawban-integrations/src/github/tests/review.rs` `linear_link_resolves_through_a_search` | later: step 6: the package `github` |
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
