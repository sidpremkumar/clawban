use super::agent::*;
use super::automation::AutomationAction;
use super::loop_guard::*;
use super::needs_you::{NeedsYou, failure_summary};
use super::title::*;
use super::*;
use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::column::ColumnRole;
use crate::board::fixtures::*;
use crate::coordinator::nudge;
use crate::inbox::InboxKind;
use crate::pr::{PrChecks, PrDetails, PrReview, PrState};
use crate::time::Span;

// ThreadTitleTests

#[test]
fn prefix_any_board_name() {
    assert_eq!(prefixed("Fix login", "Work"), "[🦞 Work] Fix login");
    assert_eq!(
        prefixed("Fix login", "  My   🚀 board\n"),
        "[🦞 My 🚀 board] Fix login"
    );
    assert_eq!(
        prefixed("Fix login", "[Eng] team"),
        "[🦞 (Eng) team] Fix login"
    );
    assert_eq!(prefixed("Fix login", "a]b"), "[🦞 a)b] Fix login");
    assert_eq!(prefixed("Fix login", "   "), "[🦞 Clawban] Fix login");
    for board in ["Work", "[Eng] team", "a]b", "🦞", "x [🦞 y]"] {
        let title = prefixed("Fix [it] now", board);
        assert!(is_prefixed(&title), "{title}");
        assert_eq!(stripped(&title), "Fix [it] now", "{title}");
    }
}

#[test]
fn prefix_is_idempotent_and_replaces_other_marks() {
    let once = prefixed("Ship it", "[Eng]");
    assert_eq!(prefixed(&once, "[Eng]"), once);
    assert_eq!(prefixed("[🦞 Old] Ship it", "New"), "[🦞 New] Ship it");
    assert_eq!(stripped("[🦞 A] [🦞 B] Ship it"), "Ship it");
}

#[test]
fn strip_unprefixed_is_no_op() {
    for title in ["Ship it", "[WIP] Ship it", "🦞 Ship it"] {
        assert_eq!(stripped(title), title);
    }
    assert!(!is_prefixed("[WIP] Ship it"));
}

#[test]
fn strip_drops_markdown_heading() {
    assert_eq!(stripped("# Fix login"), "Fix login");
    assert_eq!(stripped("[🦞 Misc] ## Fix login"), "Fix login");
    assert_eq!(prefixed("# Fix login", "Misc"), "[🦞 Misc] Fix login");
    assert_eq!(stripped("#123 crash"), "#123 crash");
}

#[test]
fn old_card_agent_json_decodes() {
    let json = r#"{"threadID":"t-1","status":"running","pendingRequestCount":0,"pullRequests":[],
        "startedAt":"2001-01-01T00:00:00Z","threadTitle":"Old"}"#;
    let agent: CardAgent = serde_json::from_str(json).unwrap();
    assert_eq!(agent.thread_id, "t-1".into());
    let again = serde_json::to_string(&agent).unwrap();
    assert!(
        !again.contains("titleBaseline"),
        "nothing was made up for the missing fields: {again}"
    );
}

#[test]
fn followed_title_ignores_mark() {
    let follow = |card, last, thread| followed_title(card, last, Some(thread));
    let marked = "[🦞 Work] Fix login";
    assert_eq!(
        follow("Fix login", Some("Fix login"), marked),
        None,
        "adding the mark isn't a rename"
    );
    assert_eq!(follow("Fix login", Some(marked), marked), None);
    let renamed = follow("Fix login", Some(marked), "[🦞 Work] Fix login redirect");
    assert_eq!(
        renamed.as_deref(),
        Some("Fix login redirect"),
        "the card follows, without the mark"
    );
    assert_eq!(
        follow("fix it", None, "[🦞 Work] Fix it properly").as_deref(),
        Some("Fix it properly")
    );
    assert_eq!(
        follow("Mine", Some(marked), "[🦞 Work] Other"),
        None,
        "a card the user renamed stops following"
    );
}

#[test]
fn captain_titles_replace_older_marks() {
    let marked = |title| captain_title_for(Some(title), "Eng");
    for old in ["[⚓ mate]: Platform", "👑 Platform", "[🦞 Eng] Platform"] {
        assert_eq!(
            marked(old).as_deref(),
            Some("[⚓ captain]: Platform"),
            "{old}"
        );
    }
    for empty in ["👑 ", "  "] {
        assert_eq!(marked(empty).as_deref(), Some("[⚓ captain]: Eng"));
    }
    assert_eq!(
        captain_title_for(None, "Eng").as_deref(),
        Some("[⚓ captain]: Eng")
    );
    assert_eq!(
        marked("Platform").as_deref(),
        Some("[⚓ captain]: Platform")
    );
    assert_eq!(marked("  [⚓ captain] anything"), None);
    assert_eq!(marked("[⚓ captain]: Platform"), None);
}

// CardLoopGuardTests

#[test]
fn failure_classifier_detects_environmental_and_loop_kinds() {
    use LoopKind::{AuthExpired, BadArgs, CiLoop, MissingExe, SteerLoop};
    let cases = [
        (
            "Please run `gh auth login` to refresh",
            SteerLoop,
            AuthExpired,
        ),
        ("HTTP 401 Unauthorized from GitHub API", CiLoop, AuthExpired),
        ("OAuth token expired for workspace", SteerLoop, AuthExpired),
        ("zsh: xcodegen: command not found", SteerLoop, MissingExe),
        (
            "env: node: No such file or directory",
            SteerLoop,
            MissingExe,
        ),
        ("Error: unknown flag: --foo", SteerLoop, BadArgs),
        ("git: invalid option -- 'Z'", SteerLoop, BadArgs),
        ("ios-tests failed on line 14012", CiLoop, CiLoop),
        ("Unit test assertion failed", SteerLoop, SteerLoop),
    ];
    for (text, fallback, kind) in cases {
        assert_eq!(LoopKind::classify(Some(text), fallback), kind, "{text}");
    }
    assert_eq!(LoopKind::classify(None, CiLoop), CiLoop);
}

fn failure<'a>(attempt: &'a str, text: &'a str) -> Failure<'a> {
    Failure {
        attempt,
        text: Some(text),
        fallback: LoopKind::CiLoop,
        summary: None,
    }
}

#[test]
fn signature_normalization_collapses_volatile_tokens() {
    let signature = |text| {
        LoopState::after(None, failure("r", text), T0)
            .state
            .last_failure_signature
            .unwrap()
    };
    let a = signature(
        "2026-12-20T18:10:01Z Failed commit a1b2c3d4 in 4m12s for 12345678-1234-1234-1234-1234567890ab",
    );
    let b = signature(
        "2026-12-20T19:45:59Z   Failed   commit f9e8d7c6 in 12.4s for abcdefab-cdef-abcd-efab-cdefabcdefab",
    );
    assert_eq!(a, b);
    assert!(a.contains("failed commit"), "{a}");
}

#[test]
fn nudger_suppressed_while_loop_paused() {
    let mut board = project_board("Trailhead");
    board.captain = captain("captain-thread-1");
    let mut card = finished(&board, "Fix search filters", -1800);
    card.column_id = board.column_for(ColumnRole::Review).unwrap().id;
    assert!(nudge::coordinator_has_it(&card, board.with(&[]), T0));
    assert!(nudge::due(&card, &board, T0).is_some());
    let paused = LoopState {
        kind: LoopKind::SteerLoop,
        bounce_count: 3,
        seen_attempt_keys: ["r1|e", "r2|e", "r3|e"].map(str::to_owned).to_vec(),
        last_failure_signature: Some("e".into()),
        paused_at: Some(T0),
        inbox_item_id: None,
        summary: Some("3 distinct failures".into()),
    };
    edit(&mut card, |a| a.loop_state = Some(paused));
    assert!(!nudge::coordinator_has_it(&card, board.with(&[]), T0));
    assert_eq!(nudge::due(&card, &board, T0), None);
}

#[test]
fn backward_compatible_card_agent_decoding_without_loop_state() {
    let json = r#"{"threadID":"legacy-thread","status":"completed","pendingRequestCount":0,"pullRequests":[],
        "startedAt":"2001-01-01T00:00:00Z"}"#;
    let agent: CardAgent = serde_json::from_str(json).unwrap();
    assert_eq!(agent.loop_state, None);
    assert!(!agent.is_loop_paused());
}

/// The rule behind the store's three-bounce tests.
#[test]
fn three_distinct_failures_trip_the_breaker_once() {
    let one = LoopState::after(None, failure("aaa1111", "ci failed"), T0);
    let again = LoopState::after(Some(&one.state), failure("aaa1111", "ci failed"), after(1));
    assert_eq!(
        (again.incremented, again.state.bounce_count),
        (false, 1),
        "the same attempt counts once"
    );
    let two = LoopState::after(Some(&one.state), failure("bbb2222", "ci failed"), after(2));
    assert!(!two.state.is_paused());
    let three = LoopState::after(Some(&two.state), failure("ccc3333", "ci failed"), after(3));
    assert!(three.just_paused);
    assert_eq!(three.state.badge_label(), "Loop paused · 3x CI");
    let four = LoopState::after(
        Some(&three.state),
        failure("ddd4444", "ci failed"),
        after(4),
    );
    assert!(!four.just_paused);
    assert_eq!(four.state.paused_at, Some(after(3)));

    let board = project_board("Trailhead");
    let card = card_with(&board, "Fix search filters", AgentStatus::Completed);
    let filed = three
        .state
        .inbox_item(item(InboxKind::Fyi, "", T0).id, &card, after(3));
    assert_eq!(filed.kind, InboxKind::Action);
    let inbox = [filed];
    assert_eq!(
        four.state.open_inbox_item(&card, &inbox),
        Some(&inbox[0]),
        "it isn't filed twice"
    );
}

// QuietCardTests

#[test]
fn needs_you_matches_the_boards_own_rule() {
    let board = project_board("B");
    let mut asking = card_with(&board, "T", AgentStatus::Waiting);
    edit(&mut asking, |a| a.pending_request_count = 1);
    let mut done = card_with(&board, "T", AgentStatus::Failed);
    done.column_id = board.column_for(ColumnRole::Done).unwrap().id;
    let cards = [
        card_in(&board, ColumnRole::InProgress, "T"),
        card_with(&board, "T", AgentStatus::Running),
        asking,
        card_with(&board, "T", AgentStatus::Failed),
        card_with(&board, "T", AgentStatus::Completed),
        done,
    ];
    let on = board.with(&[]);
    let shown = cards.each_ref().map(|c| NeedsYou::of(c, on, T0).is_some());
    assert_eq!(shown, cards.each_ref().map(|c| on.needs_user(c, T0)));
    assert_eq!(shown, [false, false, true, true, true, false]);
}

#[test]
fn needs_you_says_what_the_agent_asked() {
    let board = project_board("B");
    let mut asking = card_with(&board, "T", AgentStatus::Waiting);
    edit(&mut asking, |a| {
        a.pending_request_count = 1;
        a.waiting_kind = Some(RequestKind::Secret);
        a.waiting_request = Some("MAPBOX_TOKEN".into());
    });
    let asked = NeedsYou::of(&asking, board.with(&[]), T0).unwrap();
    assert_eq!(
        (asked.headline.as_str(), asked.detail.as_deref()),
        ("Needs a secret from you", Some("MAPBOX_TOKEN"))
    );
    let failed = NeedsYou::of(
        &card_with(&board, "T", AgentStatus::Failed),
        board.with(&[]),
        T0,
    )
    .unwrap();
    assert_eq!(
        (failed.headline.as_str(), failed.detail),
        ("Agent failed", None),
        "said once, not twice"
    );
    assert_eq!(failure_summary(None), None);
}

#[test]
fn details_line() {
    let mut card = card_in(&project_board("B"), ColumnRole::InProgress, "T");
    assert_eq!(card.details_line(None), "");
    card.priority = Priority::High;
    card.labels = ["feature", "large", "third"].map(str::to_owned).to_vec();
    assert_eq!(card.details_line(None), "High · feature · large");
}

// RecentlyFinishedTests

#[test]
fn unread_finish_rules() {
    let unread = |change: fn(&mut CardAgent)| {
        let mut a = agent("t", AgentStatus::Completed);
        a.last_finished_at = Some(after(-600));
        change(&mut a);
        a.has_unread_finish(T0)
    };
    assert!(!unread(|a| a.last_finished_at = None), "never finished");
    assert!(unread(|_| {}), "never visited");
    assert!(
        unread(|a| a.last_visited_at = Some(after(-1200))),
        "visited before it finished"
    );
    assert!(
        unread(|a| a.last_visited_at = a.last_finished_at),
        "T3 stamps a visit at the finish itself"
    );
    assert!(
        unread(|a| a.last_visited_at = Some(after(-598))),
        "still T3's own stamp"
    );
    assert!(
        !unread(|a| a.last_visited_at = Some(after(-60))),
        "opened in T3 since"
    );
    assert!(
        !unread(|a| a.finish_acked_at = Some(after(-60))),
        "marked read in Clawban"
    );
    assert!(
        !unread(|a| a.last_finished_at = Some(after(-13 * 3600))),
        "older than 12 hours"
    );
    assert!(
        !unread(|a| a.status = AgentStatus::Running),
        "running again"
    );
}

// AssigneeTests

#[test]
fn old_store_files_decode() {
    let link: LinearIssueLink =
        serde_json::from_str(r#"{"issueID":"i","identifier":"ENG-1","url":"u"}"#).unwrap();
    assert_eq!(link.assignee, None);
}

// ActivationRefreshTests

fn with_prs(board: &Board, status: AgentStatus, prs: &[(u64, Option<PrState>)]) -> Card {
    let mut card = card_with(board, "t", status);
    edit(&mut card, |a| {
        a.pull_requests = prs.iter().map(|(n, state)| pr(*n, *state)).collect()
    });
    card
}

#[test]
fn debounce() {
    use super::refresh::should_run;
    assert!(should_run(T0, None, false));
    assert!(!should_run(T0, None, true));
    assert!(!should_run(T0, Some(after(-9)), false));
    assert!(should_run(T0, Some(after(-10)), false));
}

#[test]
fn agent_targets() {
    let board = project_board("B");
    let cards = [
        card_with(&board, "a", AgentStatus::Completed),
        card_in(&board, ColumnRole::InProgress, "b"),
        card_with(&board, "c", AgentStatus::Missing),
        card_with(&board, "d", AgentStatus::Running),
    ];
    assert_eq!(
        super::refresh::agent_targets(&cards),
        [cards[0].id, cards[3].id]
    );
}

#[test]
fn pr_targets_skip_finished_and_duplicates() {
    use super::refresh::pr_targets;
    let board = project_board("B");
    let open = Some(PrState::Open);
    let cards = [
        with_prs(
            &board,
            AgentStatus::Completed,
            &[(1, open), (2, Some(PrState::Merged))],
        ),
        with_prs(
            &board,
            AgentStatus::Running,
            &[(1, open), (3, None), (4, Some(PrState::Closed))],
        ),
    ];
    assert_eq!(
        pr_targets(&cards, |_| None),
        [pr(1, open).url, pr(3, None).url]
    );
    let mut merged = PrDetails::open(1, pr(1, open).url, "");
    merged.state = PrState::Merged;
    merged.review = PrReview::Approved;
    merged.checks = PrChecks::Passing;
    let fetched = |url: &str| (url == merged.url).then_some(&merged);
    assert_eq!(
        pr_targets(&cards, fetched),
        [pr(3, None).url],
        "fetched details win over the ref's stale state"
    );
}

#[test]
fn chunks_cap() {
    let sizes = |n| {
        vec![0; n]
            .chunks(super::refresh::MAX_CONCURRENT)
            .map(<[_]>::len)
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes(9), [4, 4, 1]);
    assert!(sizes(0).is_empty());
}

// Not in Swift's listed files

#[test]
fn hands_off_cards_allow_no_automation() {
    let mut card = card_with(&project_board("B"), "t", AgentStatus::Completed);
    assert!(AutomationAction::Nudge.is_allowed_on(Some(&card)));
    card.hands_off = true;
    assert!(!AutomationAction::Nudge.is_allowed_on(Some(&card)));
}

#[test]
fn a_full_card_round_trips_through_json() {
    let board = project_board("B");
    let mut card = with_prs(
        &board,
        AgentStatus::Waiting,
        &[(1, Some(PrState::Open)), (2, None)],
    );
    card.priority = Priority::Urgent;
    card.linear = Some(issue("PLA-1"));
    card.hands_off = true;
    card.due_date = Some(T0 + Span::days(2));
    edit(&mut card, |a| {
        a.loop_state = Some(LoopState::after(None, failure("r", "boom"), T0).state)
    });
    let json = serde_json::to_string(&card).unwrap();
    assert_eq!(serde_json::from_str::<Card>(&json).unwrap(), card);
}

// CardPRLabelTests

fn labels(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

/// A board and a card with one open pull request, where `own` replaces the board's labels and `extra` adds to them.
fn labelled(board: &[&str], own: Option<&[&str]>, extra: &[&str]) -> (Board, Card) {
    let mut on = project_board("Trailhead");
    on.pr_labels = labels(board);
    let mut card = card_with(&on, "Offline", AgentStatus::Completed);
    edit(&mut card, |a| {
        a.pull_requests = vec![pr(1, Some(PrState::Open))];
    });
    card.pr_label_override = own.map(labels);
    card.pr_labels = labels(extra);
    (on, card)
}

#[test]
fn a_cards_labels_replace_the_boards_and_old_extras_add_to_them() {
    let of = |board: &[&str], own: Option<&[&str]>, extra: &[&str]| {
        let (board, card) = labelled(board, own, extra);
        card.agent_pr_labels(&board)
    };
    let board = ["ai-generated", "Security"];
    assert_eq!(of(&board, None, &[]), board);
    assert_eq!(
        of(&board, None, &["security", "bug", " Bug "]),
        ["ai-generated", "Security", "bug"],
        "the board's first, each once"
    );
    assert_eq!(of(&[], None, &["bug"]), ["bug"]);
    assert_eq!(of(&board, Some(&["bug", " Bug"]), &[]), ["bug"]);
    assert!(of(&board, Some(&[]), &["bug"]).is_empty());
    assert!(of(&[], None, &[]).is_empty());
}

#[test]
fn a_cards_labels_decide_which_pull_requests_get_any() {
    let count = |board: &[&str], own: Option<&[&str]>, extra: &[&str], done: bool| {
        let (board, mut card) = labelled(board, own, extra);
        if done {
            card.labelled_prs = vec![pr(1, None).url];
        }
        crate::pr::labels::prs_to_label(&card, &board, None, |_| None).len()
    };
    assert_eq!(count(&[], None, &["bug"], false), 1);
    assert_eq!(count(&[], None, &[], false), 0);
    assert_eq!(count(&["a"], Some(&[]), &[], false), 0);
    assert_eq!(count(&[], Some(&["bug"]), &[], false), 1);
    assert_eq!(count(&["a"], None, &[], false), 1);
    assert_eq!(count(&["a"], None, &["bug"], true), 0, "once is enough");
}

#[test]
fn picked_labels_are_the_cards_own_only_when_they_differ() {
    let own = |picked: &[&str], board: &[&str]| {
        crate::pr::labels::override_for(&labels(picked), &labels(board))
    };
    assert_eq!(
        own(&["Security", "ai-generated"], &["ai-generated", "security"]),
        None
    );
    assert_eq!(own(&[], &[]), None);
    assert_eq!(own(&[], &["a"]), Some(vec![]));
    assert_eq!(own(&["a", "bug"], &["a"]), Some(labels(&["a", "bug"])));
    assert_eq!(own(&["bug"], &[]), Some(labels(&["bug"])));
}

#[test]
fn a_missing_label_says_when_only_the_card_asked_for_it() {
    let url = "https://github.com/demo/trailhead/pull/1";
    let message =
        |card: &[&str]| crate::pr::labels::missing_message(&labels(&["x"]), url, &labels(card));
    assert!(!message(&[]).contains("card's own"));
    assert!(message(&["x"]).contains("\"x\" comes from a card's own"));
}

// DismissTurnTests

#[test]
fn a_dismissed_turn_is_not_the_users_and_is_saved() {
    let mut a = agent("t-1", AgentStatus::Completed);
    assert!(a.finished_awaiting_user());
    a.turn_dismissed = true;
    assert!(!a.finished_awaiting_user());
    let saved: CardAgent = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert!(saved.turn_dismissed);
}

// BackgroundWorkTests and PendingRequestTests

#[test]
fn the_display_state_shows_background_work() {
    let mut a = agent("t", AgentStatus::Completed);
    a.pull_requests = vec![pr(7, Some(PrState::Open))];
    assert_eq!(a.display_state(false), "PR open");
    a.background_work = Some("Watching PR #7".to_owned());
    assert!(a.is_background_working() && a.is_working());
    assert_eq!(a.display_state(false), "Watching PR #7");
    a.waiting_request = Some("Approve?".to_owned());
    assert_eq!(a.display_state(false), "Needs input");
    a.waiting_request = None;
    a.status = AgentStatus::Running;
    assert!(!a.is_background_working());
    assert_eq!(a.display_state(false), "Running");
}

// MCPToolsTests: idle watching agents vs real questions

#[test]
fn an_agent_watching_its_pr_works_and_does_not_wait_on_the_user() {
    let board = project_board("B");
    let mut card = with_prs(&board, AgentStatus::Waiting, &[(236, Some(PrState::Open))]);
    let a = card.agent.as_mut().unwrap();
    assert!(!a.awaits_user() && !a.needs_input());
    assert!(a.is_waiting_on_work() && a.is_background_working() && a.is_working());
    assert!(a.is_live(), "a second start would compete with it");
    assert_eq!(a.display_state(false), "PR open");
    a.background_work = Some("Watching PR #236".to_owned());
    assert_eq!(a.display_state(false), "Watching PR #236");
    let on = board.with(&[]);
    assert!(!on.needs_user(&card, T0));
    assert_eq!(NeedsYou::of(&card, on, T0), None);

    let mut bare = agent("t", AgentStatus::Waiting);
    assert_eq!(bare.display_state(false), "Waiting");
    bare.status = AgentStatus::Completed;
    assert!(!bare.is_waiting_on_work() && !bare.is_working());
}

#[test]
fn an_agent_with_an_open_request_waits_on_the_user() {
    let board = project_board("B");
    let asks: [fn(&mut CardAgent); 2] = [
        |a| a.pending_request_count = 1,
        |a| a.waiting_request = Some("Apply now?".to_owned()),
    ];
    for ask in asks {
        let mut card = card_with(&board, "T", AgentStatus::Waiting);
        edit(&mut card, ask);
        let a = card.agent.as_ref().unwrap();
        assert!(a.awaits_user() && a.needs_input() && a.is_live());
        assert!(!a.is_waiting_on_work() && !a.is_working());
        assert_eq!(a.display_state(false), "Needs input");
        assert!(board.with(&[]).needs_user(&card, T0));
    }
}

#[test]
fn waiting_in_rex_still_awaits_the_user() {
    let board = project_board("B");
    let mut card = card_with(&board, "T", AgentStatus::Waiting);
    edit(&mut card, |a| a.runtime = Some(RuntimeKind::Rex));
    let a = card.agent.as_ref().unwrap();
    assert!(a.awaits_user() && a.needs_input());
    assert!(!a.is_waiting_on_work() && !a.is_working());
    assert!(board.with(&[]).needs_user(&card, T0));
}

#[test]
fn an_agent_saved_before_background_work_and_request_kinds_decodes() {
    let json = r#"{"threadID":"t-1","status":"completed","pendingRequestCount":0,"pullRequests":[],
        "startedAt":"2001-01-01T00:00:00Z"}"#;
    let old: CardAgent = serde_json::from_str(json).unwrap();
    assert!(old.background_work.is_none() && !old.is_background_working());
    assert_eq!(old.display_state(false), "Finished");
    let json = r#"{"threadID":"t","status":"running","pendingRequestCount":0,"waitingRequest":"Which?",
        "pullRequests":[],"startedAt":"2001-01-01T00:00:00Z"}"#;
    let old: CardAgent = serde_json::from_str(json).unwrap();
    assert_eq!(old.waiting_request.as_deref(), Some("Which?"));
    assert_eq!(old.waiting_kind, None);
}

// MCPToolsTests

/// `value` as a store from before `key` was there has it.
fn saved_without<T: serde::Serialize>(value: &T, key: &str) -> serde_json::Value {
    let mut json = serde_json::to_value(value).unwrap();
    assert!(json.as_object_mut().unwrap().remove(key).is_some(), "{key}");
    json
}

#[test]
fn a_board_and_a_card_from_before_captains_decode() {
    let mut board = project_board("Old");
    board.captain = captain("x");
    let mut card = card_with(&board, "Old", AgentStatus::Running);
    card.hands_off = true;
    let old: Board = serde_json::from_value(saved_without(&board, "captain")).unwrap();
    assert_eq!(old.name, "Old");
    assert!(old.captain.is_none());
    let old: Card = serde_json::from_value(saved_without(&card, "handsOff")).unwrap();
    assert!(!old.hands_off);
}
