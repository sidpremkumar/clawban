use std::collections::BTreeMap;

use crate::markdown::{LinkIndex, LinkedCard, LinkedPullRequest, auto_link};

const WEB: &str = "https://github.com/octo/web-app/pull/";
const CARD: &str = "clawban://card/11111111-2222-3333-4444-555555555555";

fn card(id: Option<&str>, prs: &[(u32, &str)]) -> LinkedCard {
    LinkedCard {
        link: CARD.to_owned(),
        issue: id.map(|id| (id.to_owned(), issue(id))),
        pull_requests: prs
            .iter()
            .map(|(number, repository)| LinkedPullRequest {
                number: *number,
                url: format!("https://github.com/octo/{repository}/pull/{number}"),
                repository: None,
            })
            .collect(),
    }
}

fn issue(id: &str) -> String {
    format!("https://linear.app/x/issue/{id}")
}

fn a() -> LinkedCard {
    card(Some("PLA-1868"), &[(26209, "web-app")])
}

fn index_of(cards: &[LinkedCard]) -> LinkIndex {
    LinkIndex::new(cards, BTreeMap::new())
}

fn index() -> LinkIndex {
    let b = card(
        Some("PLA-1900"),
        &[(5312, "internal-apps"), (5393, "web-app")],
    );
    let c = card(None, &[(5312, "web-app"), (12, "web-app")]);
    index_of(&[a(), b, c])
}

fn link(text: &str) -> String {
    auto_link(text, &index())
}

fn web(label: &str, number: u32) -> String {
    format!("[{label}]({WEB}{number})")
}

#[test]
fn an_issue_is_linked() {
    let (first, second) = (issue("PLA-1868"), issue("PLA-1900"));
    assert_eq!(
        link("Working on PLA-1868 now."),
        format!("Working on [PLA-1868]({first}) now.")
    );
    assert_eq!(link("see pla-1900."), format!("see [pla-1900]({second})."));
}

#[test]
fn an_issue_without_a_card_links_when_its_team_is_known() {
    let expected = format!("I left [PLA-9999]({}) open", issue("PLA-9999"));
    assert_eq!(link("I left PLA-9999 open"), expected);
    let teams = BTreeMap::from([("FRN".to_owned(), "acme".to_owned())]);
    let index = LinkIndex::new(&[a()], teams);
    assert_eq!(
        auto_link("FRN-8786", &index),
        "[FRN-8786](https://linear.app/acme/issue/FRN-8786)"
    );
}

#[test]
fn things_that_only_look_like_issues_are_untouched() {
    for text in [
        "ABC-12, UTF-8, SHA-256 and GPT-5",
        "pla-9999 isn't how Linear writes it",
    ] {
        assert_eq!(link(text), text);
    }
}

#[test]
fn an_issue_with_another_address_opens_the_card() {
    let mut odd = card(Some("ODD-1"), &[]);
    odd.issue = Some(("ODD-1".to_owned(), String::new()));
    assert_eq!(
        auto_link("ODD-1", &index_of(&[odd])),
        format!("[ODD-1]({CARD})")
    );
}

#[test]
fn a_plain_number_links_only_when_it_is_the_only_one() {
    assert_eq!(
        link("PR #26209 is up"),
        format!("PR {} is up", web("#26209", 26209))
    );
    assert_eq!(
        link("#5393 merged"),
        format!("{} merged", web("#5393", 5393))
    );
    // Two cards have a 5312.
    assert_eq!(link("#5312 is ambiguous"), "#5312 is ambiguous");
}

#[test]
fn short_numbers_need_the_word_pr() {
    assert_eq!(link("item #12 and #1"), "item #12 and #1");
    assert_eq!(link("PR #12 is up"), format!("PR {} is up", web("#12", 12)));
    assert_eq!(link("**PR #12**"), format!("**PR {}**", web("#12", 12)));
    assert_eq!(link("spr #12"), "spr #12");
}

#[test]
fn short_numbers_in_a_list_of_prs() {
    let one = index_of(&[a()]);
    let pr = |n: u32| web(&format!("#{n}"), n);
    assert_eq!(
        auto_link("PRs #36, #35 and #34 are up", &one),
        format!("PRs {}, {} and {} are up", pr(36), pr(35), pr(34))
    );
    assert_eq!(
        auto_link("PR #36 fixes item #3", &one),
        format!("PR {} fixes item #3", pr(36))
    );
}

#[test]
fn an_issue_followed_by_its_own_address_is_one_link() {
    let own = "https://linear.app/x/issue/PLA-1868/some-title";
    let text = format!("Linear issue: PLA-1868 ({own})\n");
    assert_eq!(link(&text), format!("Linear issue: [PLA-1868]({own})\n"));
    let expected = format!(
        "[PLA-1868]({}) ({})",
        issue("PLA-1868"),
        web("web-app#26209", 26209)
    );
    assert_eq!(link(&format!("PLA-1868 ({WEB}26209)")), expected);
}

#[test]
fn a_pr_without_a_card_links_only_in_a_board_with_one_repository() {
    assert_eq!(auto_link("#777", &index_of(&[a()])), web("#777", 777));
    assert_eq!(link("#777"), "#777", "two repositories: can't tell which");
    assert_eq!(link("web-app#777"), web("web-app#777", 777));
    assert_eq!(
        link("acme/api#7"),
        "[acme/api#7](https://github.com/acme/api/pull/7)"
    );
}

#[test]
fn bare_addresses_of_issues_and_prs_are_shortened() {
    let (pr, issue) = (
        format!("{WEB}26209"),
        "https://linear.app/x/issue/PLA-1868/some-title",
    );
    let short = web("web-app#26209", 26209);
    assert_eq!(
        auto_link(
            &format!("See {pr}. And ({issue}), **{pr}**"),
            &LinkIndex::default()
        ),
        format!("See {short}. And ([PLA-1868]({issue})), **{short}**")
    );
    let other = "https://github.com/octo/web-app/issues/1 and https://example.com/PLA-1868#26209.";
    assert_eq!(link(other), other);
}

#[test]
fn a_number_with_its_repository_links_the_right_pr() {
    let internal = "https://github.com/octo/internal-apps/pull/5312";
    assert_eq!(
        link("internal-apps#5312"),
        format!("[internal-apps#5312]({internal})")
    );
    assert_eq!(link("web-app#5312"), web("web-app#5312", 5312));
    assert_eq!(
        link("octo/internal-apps#5312."),
        format!("[octo/internal-apps#5312]({internal}).")
    );
    assert_eq!(link("other-repo#5312"), "other-repo#5312");
}

#[test]
fn fenced_code_is_untouched() {
    let code = "```\nPLA-1868 #26209\n```\n~~~sh\nPLA-1900\n~~~\n";
    assert_eq!(
        link(&format!("before PLA-1868\n{code}after #26209\n")),
        format!(
            "before [PLA-1868]({})\n{code}after {}\n",
            issue("PLA-1868"),
            web("#26209", 26209)
        )
    );
}

#[test]
fn code_links_and_addresses_are_untouched() {
    for text in [
        "run `PLA-1868` and `fix #26209`",
        "[PLA-1868](https://linear.app/x/issue/PLA-1868)",
        "[the PR #26209](https://example.com)",
        "![PLA-1868](/tmp/PLA-1868/shot.png)",
        r#"<img src="https://github.com/octo/web-app/pull/26209" alt="PLA-1868">"#,
        "<https://github.com/octo/web-app/pull/26209#issuecomment-123456>",
        &format!("[PLA-1868]({CARD})"),
    ] {
        assert_eq!(link(text), text);
    }
}

#[test]
fn text_with_nothing_to_link_is_the_same() {
    let text = "Nothing here — just words, a dash-ed thing and a # sign.\n\n- list\n";
    assert_eq!(link(text), text);
    assert_eq!(auto_link("PLA-1868", &LinkIndex::default()), "PLA-1868");
}

#[test]
fn bold_is_linked_inside() {
    let expected = format!("**[PLA-1868]({}):** done", issue("PLA-1868"));
    assert_eq!(link("**PLA-1868:** done"), expected);
}

#[test]
fn branch_names_and_entities_are_untouched() {
    let text = "branch feature/PLA-1868-fix and &#26209; and PLA-1868-fix";
    assert_eq!(link(text), text);
}

#[test]
fn several_mentions_in_tables_and_lists() {
    let text = "| Card | PR |\n|---|---|\n| PLA-1900 | #5393 |\n- PLA-1868 (#26209)";
    let expected = format!(
        "| Card | PR |\n|---|---|\n| [PLA-1900]({}) | {} |\n- [PLA-1868]({}) ({})",
        issue("PLA-1900"),
        web("#5393", 5393),
        issue("PLA-1868"),
        web("#26209", 26209)
    );
    assert_eq!(link(text), expected);
}

#[test]
fn bare_app_links_get_names() {
    let board = "clawban://board/11111111-2222-3333-4444-555555555555/inbox";
    let text = format!("I left it in your inbox ({board}). Also {CARD}.");
    let out = auto_link(&text, &LinkIndex::default());
    assert!(out.contains(&format!("([Open inbox]({board}))")), "{out}");
    assert!(out.contains(&format!("[Open card]({CARD}).")), "{out}");
}

#[test]
fn an_app_link_in_markdown_is_left_alone() {
    let text = format!("[Open in Clawban]({CARD})");
    assert_eq!(auto_link(&text, &LinkIndex::default()), text);
}

#[test]
fn an_address_with_brackets_is_left_whole() {
    let text = "https://x.example/PLA-1868_(PLA-1900).";
    assert_eq!(link(text), text);
}

#[test]
fn twenty_thousand_pull_requests_in_one_message_are_all_linked() {
    let text = format!("PRs {}", "#26209, ".repeat(20_000));
    let linked = web("#26209", 26209) + ", ";
    assert!(link(&text) == format!("PRs {}", linked.repeat(20_000)));
}

#[test]
fn two_hundred_thousand_marks_get_no_link() {
    for mark in ["<", "<a:", "[", "&", "a"] {
        let text = mark.repeat(200_000 / mark.len());
        assert!(link(&text) == text, "{mark} is left as it is");
    }
}
