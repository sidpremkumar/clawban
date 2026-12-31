# Programs, git, worktrees and Clove

The 29 tests of `rust/crates/clawban-integrations/src/process`, the 5 of `git`, the 22 of `worktree` and the 13 of `clove`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/process/tests.rs` `accepts_root_owned_git_and_a_trusted_link` | `work/programs_tests.blood` "a program is trusted only where nobody else could have put or changed it" |
| `clawban-integrations/src/process/tests.rs` `rejects_a_relative_path_and_a_writable_file_or_folder` | `work/programs_tests.blood` "a program is trusted only where nobody else could have put or changed it" |
| `clawban-integrations/src/process/tests.rs` `rejects_a_file_someone_else_owns` | `work/programs_tests.blood` "a program is trusted only where nobody else could have put or changed it" |
| `clawban-integrations/src/process/tests.rs` `reads_versions_and_enforces_the_minimum` | `rex/lacks_tests.blood` "the first thing that keeps Clawban from Rex is said, with what mends it"; `work/needs_tests.blood` "a Clove that is new enough says its version, and any other what mends it" |
| `clawban-integrations/src/process/tests.rs` `rex_is_found_in_its_app_when_it_is_not_linked` | `work/programs_tests.blood` "a tool is found in its own folders, and one that is nowhere isn't installed" |
| `clawban-integrations/src/process/tests.rs` `runs_with_its_arguments_folder_stdin_and_status` | `work/programs_tests.blood` "a program gets its words, folder and input, and no shell reads them" |
| `clawban-integrations/src/process/tests.rs` `the_environment_is_the_allow_list_and_what_the_call_adds` | `work/programs_tests.blood` "a program finds only the variables it may, with ours over them, and no token of ours" |
| `clawban-integrations/src/process/tests.rs` `a_tool_that_is_nowhere_is_not_installed` | `work/programs_tests.blood` "a tool is found in its own folders, and one that is nowhere isn't installed" |
| `clawban-integrations/src/process/tests.rs` `a_hung_process_is_ended_at_its_timeout` | `work/programs_tests.blood` "at its limit a program ends with all it started, and its last line is in the failure" |
| `clawban-integrations/src/process/tests.rs` `a_process_that_ignores_sigterm_is_killed` | `work/programs_tests.blood` "a program that ignores being asked is ended, and one that has closed its streams has its full time" |
| `clawban-integrations/src/process/tests.rs` `a_timeout_ends_everything_the_process_started` | `work/programs_tests.blood` "at its limit a program ends with all it started, and its last line is in the failure" |
| `clawban-integrations/src/process/tests.rs` `what_the_process_started_gets_the_grace_too` | `work/programs_tests.blood` "what a program started gets time to tidy up too" |
| `clawban-integrations/src/process/tests.rs` `a_failed_wait_ends_in_a_timeout` | `work/programs_tests.blood` "a program that ignores being asked is ended, and one that has closed its streams has its full time". The wait itself can't be made to fail here: a look that fails says "not yet", so the limit decides |
| `clawban-integrations/src/process/tests.rs` `an_interrupted_wait_is_made_again` | not covered: nothing waits for a process in a thread of its own; the look at it goes round again after `EINTR`, which no test can cause at will |
| `clawban-integrations/src/process/tests.rs` `a_child_left_behind_does_not_hold_up_the_result` | `work/programs_tests.blood` "a child that is left behind doesn't hold up the result, and goes on" |
| `clawban-integrations/src/process/tests.rs` `a_flood_of_output_is_refused_and_a_large_one_is_not` | `work/programs_tests.blood` "a flood is refused, much isn't, and input that nobody reads is no failure" |
| `clawban-integrations/src/process/tests.rs` `stdin_nobody_reads_is_no_failure` | `work/programs_tests.blood` "a flood is refused, much isn't, and input that nobody reads is no failure" |
| `clawban-integrations/src/process/tests.rs` `the_fake_records_its_calls` | `outside/dry_run_tests.blood` "in a dry run only a program that reads is run or started" |
| `clawban-integrations/src/process/tests.rs` `lines_arrive_whole_and_the_long_ones_are_dropped` | `work/programs_tests.blood` "lines come whole and in turn, those that are too long are dropped, and the last needs no newline" |
| `clawban-integrations/src/process/tests.rs` `a_last_line_without_a_newline_is_handed_over` | `work/programs_tests.blood` "lines come whole and in turn, those that are too long are dropped, and the last needs no newline" |
| `clawban-integrations/src/process/tests.rs` `a_last_line_that_is_too_long_is_dropped` | `work/programs_tests.blood` "lines come whole and in turn, those that are too long are dropped, and the last needs no newline" |
| `clawban-integrations/src/process/tests.rs` `cancelling_a_stream_ends_everything_the_process_started` | `work/programs_tests.blood` "stopping a program that is followed ends all it started, also when it has exited or ignores it" |
| `clawban-integrations/src/process/tests.rs` `cancelling_a_stream_ends_the_process` | `work/programs_tests.blood` "stopping a program that is followed ends all it started, also when it has exited or ignores it" |
| `clawban-integrations/src/process/tests.rs` `a_stream_ends_with_its_process_even_when_a_child_holds_it` | `work/programs_tests.blood` "lines come whole and in turn, those that are too long are dropped, and the last needs no newline" |
| `clawban-integrations/src/process/tests.rs` `a_stream_that_closes_takes_what_the_process_started_along` | `work/programs_tests.blood` "lines come whole and in turn, those that are too long are dropped, and the last needs no newline", "the end of a program is noticed at once, however short it is" |
| `clawban-integrations/src/process/tests.rs` `cancelling_a_stream_ends_a_child_that_outlived_the_process` | `work/programs_tests.blood` "stopping a program that is followed ends all it started, also when it has exited or ignores it" |
| `clawban-integrations/src/process/tests.rs` `a_cancel_right_after_the_exit_was_seen_ends_the_child_too` | `work/programs_tests.blood` "stopping a program that is followed ends all it started, also when it has exited or ignores it" |
| `clawban-integrations/src/process/tests.rs` `a_failed_look_ends_everything_and_is_the_error` | not covered: a look that fails is no error here, it counts as "still running", and `stop` ends everything whatever the looks said |
| `clawban-integrations/src/process/tests.rs` `a_panic_over_a_line_ends_everything` | not covered: lines are asked for and not handed to a callback, and a trap ends the whole engine |
| `clawban-integrations/src/git/tests.rs` `asks_in_its_folder_without_prompting` | `work/repos_tests.blood` "a repository's branches, files and default branch are git's". That git never prompts is in `git` alone, which every call goes through |
| `clawban-integrations/src/git/tests.rs` `branches_and_the_one_to_start_from` | `work/repos_tests.blood` "a repository's branches, files and default branch are git's" |
| `clawban-integrations/src/git/tests.rs` `the_tree_lists_every_tracked_file` | `work/repos_tests.blood` "a repository's branches, files and default branch are git's" |
| `clawban-integrations/src/git/tests.rs` `failures_say_what_went_wrong` | `work/repos_tests.blood` "a repository's branches, files and default branch are git's", "a worktree is made by git or by Clove, with another name when the first is taken", "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed" |
| `clawban-integrations/src/git/tests.rs` `branch_names_that_could_mean_something_else_are_refused` | `base/ids_tests.blood` "names that git could read as something else are no branches" |
| `clawban-integrations/src/worktree/occupants.rs` `open_files_and_folders_are_read` | `work/repos_tests.blood` "what git and lsof list is read" |
| `clawban-integrations/src/worktree/parse.rs` `git_lists_worktrees_with_spaces_and_locks` | `work/repos_tests.blood` "what git and lsof list is read" |
| `clawban-integrations/src/worktree/parse.rs` `clove_lists_clones_in_every_shape` | `work/clove_tests.blood` "what Clove lists is read in every shape"; `work/repos_tests.blood` "a worktree is made by git or by Clove, with another name when the first is taken" |
| `clawban-integrations/src/worktree/parse.rs` `sizes_are_in_bytes` | `work/repos_tests.blood` "a repository's worktrees are listed in order with their size, and why each has to stay" |
| `clawban-integrations/src/worktree/parse.rs` `git_lists_changed_and_ignored_files` | `work/repos_tests.blood` "what git and lsof list is read" |
| `clawban-integrations/src/worktree/paths.rs` `only_a_repos_own_folders_count` | `work/repos_tests.blood` "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed", "a worktree is made by git or by Clove, with another name when the first is taken" |
| `clawban-integrations/src/worktree/paths.rs` `a_tilde_is_home` | `work/repos_tests.blood` "a repository's branches, files and default branch are git's", "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed" |
| `clawban-integrations/src/worktree/state.rs` `nothing_is_deleted_without_a_confirmation_and_a_check` | not covered: there are no states and events; `remove_worktree` is the only code that removes, and its first line makes every check. `work/repos_tests.blood` "a worktree with work that is only there stays, and so does one that is in use" and "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed" see that nothing runs after a refusal |
| `clawban-integrations/src/worktree/state.rs` `a_taken_name_is_tried_once_more` | `work/repos_tests.blood` "a worktree is made by git or by Clove, with another name when the first is taken" |
| `clawban-integrations/src/worktree/state.rs` `a_refused_removal_leaves_the_worktree_as_it_was` | `work/repos_tests.blood` "a worktree with work that is only there stays, and so does one that is in use" |
| `clawban-integrations/src/worktree/tests.rs` `clove_tries_a_second_name_and_reports_forks` | `work/repos_tests.blood` "a worktree is made by git or by Clove, with another name when the first is taken", "a repository's worktrees are listed in order with their size, and why each has to stay" |
| `clawban-integrations/src/worktree/tests.rs` `git_is_used_when_clove_is_missing` | `work/repos_tests.blood` "a worktree is made by git or by Clove, with another name when the first is taken" |
| `clawban-integrations/src/worktree/tests.rs` `the_real_lsof_sees_what_this_test_has_open` | not covered: ignored in the Rust app too, and it would read what every program of this Mac has open |
| `clawban-integrations/src/worktree/tests.rs` `real_git_makes_worktrees_and_keeps_those_with_work_in_them` | `work/repos_tests.blood` "a worktree with work that is only there stays, and so does one that is in use", "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed", "a worktree is made by git or by Clove, with another name when the first is taken" |
| `clawban-integrations/src/worktree/tests.rs` `nothing_is_removed_without_a_confirmation_for_that_path` | not covered: a removal takes one path, so there is no second one that could differ |
| `clawban-integrations/src/worktree/tests.rs` `a_squashed_pull_request_covers_its_commits` | `work/repos_tests.blood` "a sweep goes by a pull request that was merged with exactly the commit the worktree is at" |
| `clawban-integrations/src/worktree/tests.rs` `a_pull_request_has_to_be_merged_with_the_same_commit` | `work/repos_tests.blood` "a sweep goes by a pull request that was merged with exactly the commit the worktree is at" |
| `clawban-integrations/src/worktree/tests.rs` `uncommitted_and_unpushed_work_is_counted` | `work/repos_tests.blood` "a worktree with work that is only there stays, and so does one that is in use" |
| `clawban-integrations/src/worktree/tests.rs` `a_program_in_the_worktree_keeps_it` | `work/repos_tests.blood` "a worktree with work that is only there stays, and so does one that is in use" |
| `clawban-integrations/src/worktree/tests.rs` `nothing_gets_past_where_it_is_and_who_is_in_it` | `work/repos_tests.blood` "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed", "a worktree with work that is only there stays, and so does one that is in use" |
| `clawban-integrations/src/worktree/tests.rs` `a_file_changed_after_the_merge_keeps_it` | `work/repos_tests.blood` "a sweep goes by a pull request that was merged with exactly the commit the worktree is at" |
| `clawban-integrations/src/worktree/tests.rs` `a_sweep_takes_only_what_is_merged_and_still_free` | `work/repos_tests.blood` "a repository's worktrees are listed in order with their size, and why each has to stay", "a worktree with work that is only there stays, and so does one that is in use". Which are picked and which belong to a card is for `engine` |
| `clawban-integrations/src/worktree/tests.rs` `worktrees_are_checked_four_at_a_time_and_listed_in_order` | `work/repos_tests.blood` "a repository's worktrees are listed in order with their size, and why each has to stay". How many at once is the limit of Blood's own `scope` |
| `clawban-integrations/src/clove/tests.rs` `layouts` | `work/clove_tests.blood` "a t3.json says who lays out the worktrees" |
| `clawban-integrations/src/clove/tests.rs` `enabling_makes_a_new_file` | `work/clove_tests.blood` "turning Clove on and off again leaves each byte of a t3.json as it was" |
| `clawban-integrations/src/clove/tests.rs` `only_the_layout_changes` | `work/clove_tests.blood` "turning Clove on and off again leaves each byte of a t3.json as it was" |
| `clawban-integrations/src/clove/tests.rs` `indentation_follows_the_file` | `work/clove_tests.blood` "turning Clove on and off again leaves each byte of a t3.json as it was" |
| `clawban-integrations/src/clove/tests.rs` `empty_objects_and_one_line_files` | `work/clove_tests.blood` "turning Clove on and off again leaves each byte of a t3.json as it was" |
| `clawban-integrations/src/clove/tests.rs` `disabling_a_first_member_takes_the_comma_after_it` | `work/clove_tests.blood` "turning Clove on and off again leaves each byte of a t3.json as it was" |
| `clawban-integrations/src/clove/tests.rs` `other_layouts_and_broken_files_are_refused` | `work/clove_tests.blood` "a layout of the user's own and a broken t3.json are left alone" |
| `clawban-integrations/src/clove/tests.rs` `switching_writes_and_removes_the_file` | `work/repos_tests.blood` "Clove is turned on and off in a repository's t3.json"; that a file keeps its mode: `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link" |
| `clawban-integrations/src/clove/tests.rs` `the_file_is_synced_before_the_rename_and_its_folder_after` | `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link", "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
| `clawban-integrations/src/clove/tests.rs` `a_file_that_cannot_be_synced_leaves_the_old_one_and_nothing_else` | `work/others_tests.blood` "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
| `clawban-integrations/src/clove/tests.rs` `a_folder_that_cannot_be_synced_is_no_failed_change` | `work/others_tests.blood` "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
| `clawban-integrations/src/clove/tests.rs` `clove_repos_in_every_shape` | `work/clove_tests.blood` "what Clove lists is read in every shape"; `work/repos_tests.blood` "a repository's branches, files and default branch are git's" |
| `clawban-integrations/src/clove/tests.rs` `a_failed_layout_says_what_to_do` | `mcp/tools/boards_tests.blood` "what to do about a failure goes by what it says" |

Different from the Rust app, and meant to be:

- A program that is ended at its limit, or for printing too much, has its last line in the failure. If the call was to change
  something, the failure says that Clawban doesn't know whether it happened.
- Which program may be started is one table of names; any other is refused.
- macOS tells of an exit a moment before it can be seen. The Rust app waits in a thread and so never meets that; here
  "the end of a program is noticed at once, however short it is" does.
- What would be lost with a worktree keeps it: `work/repos_tests.blood` "what git ignores keeps a worktree, unless a tool or a build makes it again", "a folder is made again
  only when git ignores all of it, and tracks nothing in it", "a worktree stays when more is ignored in it than there are files or time to look at", "a clone stays for a stash,
  a branch or a commit that neither the remote nor the project has", "what the project still has may go with a clone, and is asked for again right before the removal". By the
  user's own command: `engine/main/settling_tests.blood` "settling a card with its worktree keeps the worktree and its agent while anything in it would be lost (timed)".
- Each reason why a worktree stays is given; that a dry run holds everything back: "in a dry run no worktree is made or removed, and no t3.json is changed".
- Post-restore recovery-hold reconciliation (`BeforePage.holds`) surfaces per-board active worktree counts alongside active threads, outbox, PRs, and Workshop ops before Durable rearm: `engine/cutover_tests.blood` "StopDurable fences immediately even on disk-full, restore holds with reconciled counts + Keep Paused + Rearm error/success, and RollbackDurable keeps Schema 2 and receipts".
