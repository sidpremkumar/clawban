//! ReviewActionExpandTests, and the placeholder tests of PRReviewTests and ReviewWorkflowTests.

use crate::pr::action::{Context, expand, preview};
use crate::pr::ids::PrId;

fn context(title: &str, head: &str, base: &str) -> Context {
    Context {
        pr: PrId::parse("o/r#7").unwrap(),
        head: head.to_owned(),
        base: base.to_owned(),
        title: title.to_owned(),
    }
}

/// The same text as title and both branches.
fn everywhere(value: &str) -> Context {
    context(value, value, value)
}

fn expanded(template: &str) -> String {
    expand(template, &everywhere("")).text().to_owned()
}

fn reference(name: &str) -> String {
    format!("\"${{CLAWBAN_{name}}}\"")
}

const PLACEHOLDER_TEXTS: [&str; 10] = [
    "{url}",
    "$REPO",
    "${PR_NUMBER}",
    "{title}",
    "$PR_TITLE",
    "{head}",
    "$BASE_BRANCH",
    "a {url} b $REPO_NAME c",
    "{title}{title}",
    "${CLAWBAN_PR_URL}",
];

#[test]
fn every_spelling_becomes_a_quoted_reference() {
    let want = [
        "PR_URL",
        "PR_NUMBER",
        "REPO",
        "OWNER",
        "REPO_NAME",
        "HEAD_BRANCH",
        "BASE_BRANCH",
        "PR_TITLE",
    ]
    .map(reference)
    .join(" ");
    for template in [
        "{url} {number} {repo} {owner} {name} {head} {base} {title}",
        "$PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE",
        "${PR_URL} ${PR_NUMBER} ${REPO} ${OWNER} ${REPO_NAME} ${HEAD_BRANCH} ${BASE_BRANCH} ${PR_TITLE}",
    ] {
        assert_eq!(expanded(template), want);
    }
}

#[test]
fn preview_writes_each_value_single_quoted() {
    let template = "{url} $PR_NUMBER ${REPO} {owner} {name} {head} {base} {title}";
    assert_eq!(
        preview(template, &context("T", "h", "b")),
        "'https://github.com/o/r/pull/7' '7' 'o/r' 'o' 'r' 'h' 'b' 'T'"
    );
}

#[test]
fn variables_carry_the_values_on_one_line() {
    let command = expand("x", &context("a\nb\0c", "h", "b"));
    let variables: Vec<_> = command
        .variables()
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    assert_eq!(
        variables,
        [
            ("CLAWBAN_PR_URL", "https://github.com/o/r/pull/7"),
            ("CLAWBAN_PR_NUMBER", "7"),
            ("CLAWBAN_REPO", "o/r"),
            ("CLAWBAN_OWNER", "o"),
            ("CLAWBAN_REPO_NAME", "r"),
            ("CLAWBAN_HEAD_BRANCH", "h"),
            ("CLAWBAN_BASE_BRANCH", "b"),
            ("CLAWBAN_PR_TITLE", "a bc"),
        ]
    );
}

#[test]
fn values_never_appear_in_the_command() {
    let awkward = ["it's", "a\"b", "`x`", "$(x)", "a; b"];
    for value in PLACEHOLDER_TEXTS.into_iter().chain(awkward) {
        let command = expand(
            "x {title} $HEAD_BRANCH ${BASE_BRANCH} y",
            &everywhere(value),
        );
        let want = ["PR_TITLE", "HEAD_BRANCH", "BASE_BRANCH"].map(reference);
        assert_eq!(command.text(), format!("x {} y", want.join(" ")), "{value}");
    }
}

#[test]
fn preview_of_placeholder_text_stays_literal() {
    for value in PLACEHOLDER_TEXTS {
        let shown = preview("{title} $PR_TITLE {head} $BASE_BRANCH", &everywhere(value));
        assert_eq!(shown, vec![format!("'{value}'"); 4].join(" "), "{value}");
    }
}

#[test]
fn a_reference_suits_the_quotes_around_it() {
    for (template, want) in [
        (r#"echo "$PR_TITLE""#, r#"echo "${CLAWBAN_PR_TITLE}""#),
        (
            r#"echo "title: {title}!""#,
            r#"echo "title: ${CLAWBAN_PR_TITLE}!""#,
        ),
        ("echo '{title}'", r#"echo ''"${CLAWBAN_PR_TITLE}"''"#),
        (
            r#"echo "a \" {title}""#,
            r#"echo "a \" ${CLAWBAN_PR_TITLE}""#,
        ),
        (
            r"echo \$PR_TITLE {title}",
            r#"echo \$PR_TITLE "${CLAWBAN_PR_TITLE}""#,
        ),
        (
            r#"echo "it's" {title}"#,
            r#"echo "it's" "${CLAWBAN_PR_TITLE}""#,
        ),
        (r"echo '\' {title}", r#"echo '\' "${CLAWBAN_PR_TITLE}""#),
    ] {
        assert_eq!(expanded(template), want);
    }
}

#[test]
fn quoting_keeps_awkward_values_one_word_on_one_line() {
    for (value, want) in [
        ("it's", r"'it'\''s'"),
        ("a \"b\" `c` $(d); e", "'a \"b\" `c` $(d); e'"),
        ("one\ntwo\r\nthree\rfour", "'one two  three four'"),
        ("nul\0here", "'nulhere'"),
    ] {
        assert_eq!(preview("{title}", &everywhere(value)), want);
    }
}

#[test]
fn the_longest_dollar_name_wins() {
    assert_eq!(expanded("$REPO_NAME"), reference("REPO_NAME"));
    assert_eq!(
        expanded("$REPO/$REPO_NAME"),
        format!("{}/{}", reference("REPO"), reference("REPO_NAME"))
    );
}

#[test]
fn a_bare_dollar_name_needs_a_word_boundary() {
    let other_names = "$REPOSITORY $PR_URLS $REPO_X $PR_TITLE2";
    assert_eq!(expanded(other_names), other_names);
    let repo = reference("REPO");
    assert_eq!(expanded("$REPO. $REPO-y"), format!("{repo}. {repo}-y"));
    assert_eq!(
        expanded("${REPO}SITORY {repo}SITORY"),
        format!("{repo}SITORY {repo}SITORY")
    );
}

#[test]
fn unknown_placeholders_are_left_alone() {
    for template in [
        "{nope} $NOPE ${NOPE} $ { }",
        "$HOME ${1:-x} {PR_URL} é$",
        "\\",
    ] {
        assert_eq!(expanded(template), template);
    }
}

#[test]
fn review_action_quotes_placeholders() {
    let template = "echo {repo} {number} {url}";
    assert_eq!(
        preview(template, &everywhere("")),
        "echo 'o/r' '7' 'https://github.com/o/r/pull/7'"
    );
    assert_eq!(
        expanded(template),
        r#"echo "${CLAWBAN_REPO}" "${CLAWBAN_PR_NUMBER}" "${CLAWBAN_PR_URL}""#
    );
}

#[test]
fn action_placeholders_both_styles() {
    let template = "a {repo} $REPO_NAME ${PR_NUMBER} {head} $BASE_BRANCH {title} {owner}";
    let context = context("it's", "feat/x", "main");
    assert_eq!(
        preview(template, &context),
        r"a 'o/r' 'r' '7' 'feat/x' 'main' 'it'\''s' 'o'"
    );
    let want = [
        "REPO",
        "REPO_NAME",
        "PR_NUMBER",
        "HEAD_BRANCH",
        "BASE_BRANCH",
        "PR_TITLE",
        "OWNER",
    ]
    .map(reference);
    assert_eq!(
        expand(template, &context).text(),
        format!("a {}", want.join(" "))
    );
}
