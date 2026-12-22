use std::collections::HashSet;
use std::slice;

use super::agents::*;
use super::fuzzy::score;
use super::sessions::*;
use super::settings::{SettingsAnswer, SettingsSection, ask_prompt};
use super::{agents, mentions};
use crate::board::Board;
use crate::board::column::ColumnRole;
use crate::board::fixtures::*;
use crate::board::link::DeepLink;
use crate::board::mission_facts::{MissionFacts, MissionStanding};
use crate::card::Card;
use crate::card::agent::AgentStatus;
use crate::coordinator::MissionMate;
use crate::pr::{PrState, PullRequestRef};
use crate::yard::AgentGroup;

// AgentSearchTests

struct World {
    boards: Vec<Board>,
    cards: Vec<Card>,
}

impl World {
    fn new() -> Self {
        Self {
            boards: vec![project_board("Platform")],
            cards: Vec::new(),
        }
    }

    fn add(&mut self, title: &str, change: impl FnOnce(&mut Card)) {
        let mut card = card_with(&self.boards[0], title, AgentStatus::Completed);
        change(&mut card);
        self.cards.push(card);
    }

    fn titles(&self, query: &str) -> Vec<&str> {
        let name = |id| {
            self.boards
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.name.as_str())
        };
        let order = default_order(Vec::new(), &self.cards);
        agents::results(query, order, name)
            .iter()
            .map(|c| c.title.as_str())
            .collect()
    }
}

fn plain(_: &mut Card) {}

fn linear(identifier: &str) -> impl FnOnce(&mut Card) {
    let link = issue(identifier);
    move |card| card.imported_from = Some(link)
}

fn prs(numbers: &[(u64, &str)]) -> impl FnOnce(&mut Card) {
    let link = |(number, repo): &(u64, &str)| PullRequestRef {
        number: *number,
        url: format!("https://github.com/{repo}/pull/{number}"),
        state: Some(PrState::Open),
        repository: None,
    };
    let all = numbers.iter().map(link).collect();
    move |card| edit(card, |a| a.pull_requests = all)
}

#[test]
fn ranking_tiers() {
    let of = |query, text| score(query, text).unwrap();
    let ranked = [
        of("login", "Login"),
        of("login", "Login page redesign"),
        of("login", "Fix login bug"),
        of("login", "Relogin flow"),
        of("bug login", "Fix login bug"),
        of("lgn", "Login page"),
    ];
    assert!(ranked.is_sorted_by(|a, b| a > b), "{ranked:?}");
    assert_eq!(score("xyz", "Login page"), None);
    assert_eq!(score("ngl", "Login"), None, "a subsequence keeps its order");
    assert!(score("LOGIN", "fix login").is_some());
}

#[test]
fn scattered_match_prefers_word_starts() {
    assert!(score("upr", "Update PR reviewers") > score("upr", "lukewarm soup broth"));
}

#[test]
fn fuzzy_results_ranked_and_no_agent_cards_excluded() {
    let mut w = World::new();
    w.add("Clean up old migrations", plain);
    w.add("Migrate billing to Stripe", plain);
    w.add("Make it great", plain);
    w.add("Migration notes", |c| c.agent = None);
    assert_eq!(
        w.titles("migrat"),
        [
            "Migrate billing to Stripe",
            "Clean up old migrations",
            "Make it great"
        ]
    );
    assert!(!w.titles("").contains(&"Migration notes"));
    assert!(w.titles("zzz").is_empty());
}

#[test]
fn linear_identifier_and_board_name() {
    let mut w = World::new();
    let infra = project_board("Infra");
    w.add("Rotate certificates", linear("PLA-1731"));
    w.add("Something else", linear("PLA-9"));
    w.add("Bump node", |c| c.board_id = infra.id);
    w.boards.push(infra);
    assert_eq!(w.titles("PLA-1731"), ["Rotate certificates"]);
    assert_eq!(w.titles("pla-1731"), ["Rotate certificates"]);
    assert_eq!(w.titles("1731").first(), Some(&"Rotate certificates"));
    assert_eq!(w.titles("infra"), ["Bump node"]);
}

#[test]
fn pr_query_parsing() {
    assert_eq!(PrQuery::parse("25296"), Some(PrQuery::Number(25296)));
    assert_eq!(PrQuery::parse(" #25296 "), Some(PrQuery::Number(25296)));
    let same = PrQuery::parse("https://github.com/acme/web/pull/25296").unwrap();
    assert!(!matches!(same, PrQuery::Number(_)));
    assert_eq!(
        PrQuery::parse("https://github.com/acme/web/pull/25296/files?w=1#diff"),
        Some(same)
    );
    assert_eq!(
        PrQuery::parse("github.com/acme/web/pull/7"),
        PrQuery::parse("https://github.com/acme/web/pull/7")
    );
    for other in ["login", "#", "https://github.com/acme/web/issues/3"] {
        assert_eq!(PrQuery::parse(other), None, "{other}");
    }
}

#[test]
fn pr_number_finds_card() {
    let mut w = World::new();
    w.add("Has the PR", prs(&[(25296, "acme/web"), (12, "acme/web")]));
    w.add("Other PR", prs(&[(25297, "acme/web")]));
    w.add("No PRs", plain);
    for query in ["25296", "#25296", "#12"] {
        assert_eq!(w.titles(query), ["Has the PR"], "{query}");
    }
}

#[test]
fn pr_number_ranks_above_title_digits() {
    let mut w = World::new();
    w.add("Fix 404 page", plain);
    w.add("Agent with PR", prs(&[(404, "acme/web")]));
    assert_eq!(w.titles("404"), ["Agent with PR", "Fix 404 page"]);
}

#[test]
fn linear_number_parsing() {
    assert_eq!(linear_number("PLA-1745"), Some(1745));
    assert_eq!(linear_number("ENG2-7"), Some(7));
    for bad in ["PLA-", "-12", "PLA1745", "PLA-17a"] {
        assert_eq!(linear_number(bad), None, "{bad}");
    }
}

#[test]
fn bare_number_matches_linear_identifier_number() {
    let mut w = World::new();
    w.add("Ticket card", linear("PLA-1745"));
    w.add("Other ticket", linear("PLA-17450"));
    w.add("Unrelated", plain);
    assert_eq!(w.titles("1745").first(), Some(&"Ticket card"));
    assert_eq!(w.titles("#1745").first(), Some(&"Ticket card"));
    assert!(!w.titles("1745").contains(&"Unrelated"));
}

#[test]
fn linear_number_ranks_with_pr_hits_above_fuzzy() {
    let mut w = World::new();
    w.add("Fix 1745 crash", plain);
    w.add("Ticket card", linear("PLA-1745"));
    w.add("Agent with PR", prs(&[(1745, "acme/web")]));
    let found = w.titles("1745");
    assert_eq!(
        found[..2].iter().collect::<HashSet<_>>(),
        HashSet::from([&"Ticket card", &"Agent with PR"])
    );
    assert_eq!(found.last(), Some(&"Fix 1745 crash"));
    w.add("Partial ticket", linear("PLA-990"));
    w.add("PR 99", prs(&[(99, "acme/web")]));
    assert_eq!(
        w.titles("99"),
        ["PR 99", "Partial ticket"],
        "a partial number is only a fuzzy match"
    );
}

#[test]
fn pr_url_matches_owner_and_repo() {
    let mut w = World::new();
    w.add("Web PR", prs(&[(25296, "acme/web")]));
    w.add("API PR", prs(&[(25296, "acme/api")]));
    assert_eq!(
        w.titles("https://github.com/acme/web/pull/25296"),
        ["Web PR"]
    );
    assert_eq!(
        w.titles("https://github.com/Acme/Web/pull/25296/files"),
        ["Web PR"]
    );
    assert_eq!(
        w.titles("https://github.com/acme/api/pull/25296/commits/abc"),
        ["API PR"]
    );
    assert!(
        w.titles("https://github.com/other/repo/pull/25296")
            .is_empty()
    );
    assert!(w.titles("https://github.com/acme/web/pull/1").is_empty());
}

#[test]
fn empty_query_lists_in_flight_first_then_recent() {
    let mut w = World::new();
    let settled = |seconds| {
        move |c: &mut Card| {
            edit(c, |a| {
                a.updated_at = Some(after(seconds));
                a.settled = true;
            });
        }
    };
    w.add("Older", settled(-3600));
    w.add("Running", |c| edit(c, |a| a.status = AgentStatus::Running));
    w.add("Newer", settled(-60));
    w.add("Asking", |c| {
        edit(c, |a| {
            a.status = AgentStatus::Waiting;
            a.pending_request_count = 1;
        })
    });
    w.add("Plain card", |c| c.agent = None);
    let on = w.boards[0].with(&[]);
    let in_flight = AgentGroup::ALL
        .into_iter()
        .flat_map(|group| {
            w.cards
                .iter()
                .filter(move |c| AgentGroup::of(c, on, T0) == Some(group))
        })
        .collect();
    let titles: Vec<_> = default_order(in_flight, &w.cards)
        .iter()
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["Asking", "Running", "Newer", "Older"],
        "needs input, then running, then the latest"
    );
}

#[test]
fn unattached_linear_references() {
    let mut w = World::new();
    w.add("Has ticket", linear("PLA-7"));
    let of = |text| unattached_linear_reference(text, &w.cards);
    assert_eq!(
        of("Fix PLA-1806 please").as_deref(),
        Some("PLA-1806"),
        "a bare id in the text"
    );
    assert_eq!(
        of("see https://linear.app/acme/issue/ENG-42/some-title").as_deref(),
        Some("ENG-42")
    );
    assert_eq!(of("pla-1806 is broken").as_deref(), Some("PLA-1806"));
    assert_eq!(of("Continue PLA-7"), None, "already on a card");
    assert_eq!(of("continue pla-7"), None, "in any case");
    assert_eq!(
        of("PLA-7 then PLA-8").as_deref(),
        Some("PLA-8"),
        "the first one nothing has"
    );
    assert_eq!(of("no ticket here"), None);
    assert_eq!(unattached_linear_reference("", &[]), None);
}

// Rules whose Swift tests aren't in this stage's list

#[test]
fn suggestions_are_the_named_tickets_then_similar_titles() {
    let mut w = World::new();
    w.add("Fix export of large files", plain);
    w.add("Rotate certificates", linear("PLA-7"));
    let cards: Vec<_> = w.cards.iter().collect();
    let kinds = |prompt| {
        suggestions(prompt, &cards)
            .iter()
            .map(|s| (s.card_id, s.kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds("continue pla-7"),
        [(w.cards[1].id, SuggestionKind::Ticket)]
    );
    assert_eq!(
        kinds("fix export of large files"),
        [(w.cards[0].id, SuggestionKind::Similar)]
    );
    assert!(kinds("hello").is_empty());
}

#[test]
fn mentions_find_the_token_and_replace_it() {
    let token = mentions::token("ask @fix ex", 11).unwrap();
    assert_eq!((token.range.clone(), token.query), (4..11, "fix ex"));
    assert_eq!(
        mentions::replace("ask @fix ex", token.range, "[x](y)"),
        ("ask [x](y) ".to_owned(), 11)
    );
    assert_eq!(
        mentions::token("me@example", 10),
        None,
        "an address isn't a mention"
    );
    assert_eq!(
        mentions::token("é@", 1),
        None,
        "a cursor inside a character finds nothing"
    );
    assert_eq!(
        mentions::insert("ab", Some(1), "X"),
        ("a X b".to_owned(), 4)
    );
}

#[test]
fn mentions_list_home_cards_first() {
    let (home, away) = (project_board("Home"), project_board("Away"));
    let cards = [
        card_in(&away, ColumnRole::Todo, "Fix export"),
        card_in(&home, ColumnRole::Done, "Fix export too"),
        card_in(&home, ColumnRole::Todo, "Other"),
    ];
    let boards = [home, away];
    let found = |query| {
        let hits = mentions::cards(&cards, &boards, query, Some(boards[0].id), |_| None, 10);
        hits.iter().map(|m| m.card.id).collect::<Vec<_>>()
    };
    assert_eq!(found("export"), [cards[1].id, cards[0].id]);
    assert_eq!(
        found(""),
        [cards[2].id, cards[1].id],
        "only home cards, Done last"
    );
}

#[test]
fn mentions_are_the_cards_and_boards_that_were_given_and_no_copies() {
    let (home, away) = (project_board("Home"), project_board("Export"));
    let id = home.id;
    let cards = [card_in(&home, ColumnRole::Todo, "Fix export")];
    let boards = [home, away];
    let hits = mentions::cards(&cards, &boards, "export", Some(id), |_| None, 10);
    assert!(std::ptr::eq(hits[0].card, &raw const cards[0]));
    let hits = mentions::boards(&boards, "export", Some(id), 5);
    let mentions::BoardMatch::Board(found) = hits[0] else {
        panic!("a board is found");
    };
    assert!(std::ptr::eq(found, &raw const boards[1]));
}

#[test]
fn mentions_find_other_boards_and_canvases() {
    let mut payments = project_board("Payments");
    let canvas =
        r#"{"id":"abc","title":"Ledger plan","version":1,"updatedAt":"2026-12-10T12:00:00Z"}"#;
    payments.canvases = vec![serde_json::from_str(canvas).unwrap()];
    let boards = [payments, project_board("Payroll review")];
    let found = |query| {
        let hits = mentions::boards(&boards, query, Some(boards[1].id), 5);
        hits.iter().map(|m| m.reference()).collect::<Vec<_>>()
    };
    let id = boards[0].id;
    let board = format!("[Board: Payments](clawban://board/{id})");
    assert_eq!(found("pay"), [board]);
    assert!(found("").is_empty(), "nothing until the user types");
    let link = format!("clawban://canvas/{id}/abc");
    assert_eq!(found("ledger"), [format!("[Canvas: Ledger plan]({link})")]);
    assert_eq!(
        DeepLink::parse(&link),
        Some(DeepLink::Board(id)),
        "opens the board"
    );
}

#[test]
fn mentions_find_captains_and_mates_by_their_handle() {
    let mut payments = project_board("Payments API");
    payments.captain = captain("captain");
    let mission = |title, mate: Option<&str>| {
        let mut facts = MissionFacts::new(mission_id(), title, "", MissionStanding::Underway);
        facts.mate = mate.map(|thread| MissionMate::new(thread, T0));
        facts
    };
    let missions = [
        mission("Offline mode", Some("mate")),
        mission("No mate yet", None),
    ];
    let (quiet, review) = (project_board("Quiet"), project_board("Reviews"));
    let all = [payments.with(&missions), quiet.with(&[]), review.with(&[])];
    let found = |query, home| {
        let hits = mentions::coordinators(&all, query, Some(home), 5);
        hits.iter()
            .map(|m| (m.handle(), m.reference()))
            .collect::<Vec<_>>()
    };
    let of_captain = (
        "captain-of-payments-api".to_owned(),
        format!(
            "[Captain: Payments API](clawban://board/{}/mate)",
            payments.id
        ),
    );
    let of_mate = (
        "mate-of-offline-mode".to_owned(),
        format!("[Mate: Offline mode](clawban://mission/{})", missions[0].id),
    );
    for query in ["captain-of-pay", "capt"] {
        assert_eq!(
            found(query, review.id),
            slice::from_ref(&of_captain),
            "{query}"
        );
    }
    for query in ["offline", "mate-of"] {
        assert_eq!(
            found(query, review.id),
            slice::from_ref(&of_mate),
            "{query}"
        );
    }
    assert!(found("", review.id).is_empty());
    assert!(
        found("capt", payments.id).is_empty(),
        "not the board itself"
    );
    assert!(found("quiet", review.id).is_empty(), "it has no captain");
    assert!(found("mate yet", review.id).is_empty(), "it has no mate");
}

#[test]
fn settings_are_found_by_words_and_by_claudes_answer() {
    for section in SettingsSection::ALL {
        assert!(
            SettingsSection::search(section.title()).contains(&section),
            "{section:?}"
        );
    }
    assert!(SettingsSection::search("  ").is_empty());
    let answer = SettingsAnswer::parse(
        "Sure:\n```json\n{\"sections\":[\"nope\"],\"note\":\" Try it. \"}\n```",
    )
    .unwrap();
    assert_eq!(
        (answer.sections, answer.note.as_str()),
        (Vec::new(), "Try it.")
    );
    assert_eq!(SettingsAnswer::parse("no json"), None);
}

#[test]
fn a_search_wants_every_word_and_puts_titles_first() {
    use SettingsSection::{Appearance, Grafana, Linear, Missions, Notifications, Reviews};
    let first = |words: &str| SettingsSection::search(words).first().copied();
    assert_eq!(first("grafana"), Some(Grafana));
    assert_eq!(first("theme"), Some(Appearance));
    assert_eq!(first("dark mode"), Some(Appearance));
    assert_eq!(first("api key"), Some(Linear));
    assert_eq!(first("stages in parallel"), Some(Missions));
    assert_eq!(first("squash"), Some(Reviews));
    assert_eq!(first("dock badge"), Some(Notifications));
    assert!(SettingsSection::search("bridge dock").contains(&Notifications));
    assert_eq!(first("zeppelin"), None);
    assert_eq!(first("theme zeppelin"), None);
    for section in SettingsSection::ALL {
        assert_eq!(first(section.title()), Some(section));
    }
}

#[test]
fn claudes_answer_is_read_even_wrapped_in_prose() {
    use SettingsSection::{Links, T3};
    let reply = "Sure!\n```json\n{\"sections\": [\"links\", \"nope\", \"links\", \"t3\"], \"note\": \" Change it in \
                 Links. \"}\n```";
    let answer = SettingsAnswer::parse(reply).unwrap();
    assert_eq!(answer.sections, [Links, T3]);
    assert_eq!(answer.note, "Change it in Links.");
    assert_eq!(SettingsAnswer::parse("} no {"), None);
    let nothing = SettingsAnswer::parse("{\"sections\": []}");
    assert_eq!(nothing, Some(SettingsAnswer::default()));
    let all = SettingsSection::ALL.map(|s| format!("\"{}\"", s.id()));
    let many = SettingsAnswer::parse(&format!("{{\"sections\": [{}]}}", all.join(",")));
    assert_eq!(many.unwrap().sections.len(), 3);
}

#[test]
fn claude_is_told_every_section_and_the_question() {
    let prompt = ask_prompt("where do PRs open?");
    assert!(prompt.contains("where do PRs open?"));
    for section in SettingsSection::ALL {
        let line = format!("- {}: {}", section.id(), section.title());
        assert!(prompt.contains(&line), "{section:?} is missing");
    }
}
