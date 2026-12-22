//! What opens outside Clawban: pull requests, agents and pasted links.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{
    AgentRuntime, AgentSnapshot, Capability, ReadRequest, RexAgentRef, RexCli, RuntimeError,
    RuntimeKind, RuntimeRegistry, SendRequest, SettleRequest, StartRequest, Started, ThreadMessage,
    WorktreeKind,
};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::{Card, LinearIssueLink};
use clawban_domain::ids::{
    AgentId, BoardId, CardId, ColumnId, RexBlockId, RexSessionId, RexWindowId,
};
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::search::agents::{PastedReference, results};
use clawban_domain::time::Timestamp;
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::Openable;
use clawban_engine::ports::fakes::FakeOpener;
use clawban_integrations::linear::urls::Target;
use clawban_kit::ui::ToastCenter;
use clawban_store::settings::{LinearTarget, PrTarget, SessionTarget};
use rune::Tx;

use super::command::{Command, PrSite};
use super::open;
use super::paste::{Pasted, action};
use super::state::AppState;
use crate::screens::bridge::outside::rig_and_notifier;
use crate::testing::Rig;

const PR: &str = "https://github.com/acme/widgets/pull/42";
const T0: Timestamp = Timestamp::from_unix(1_000);
const THREAD: &str = "https://app.t3.codes/threads/e/t";

const fn yes(_: &str) -> bool {
    true
}

const fn no(_: &str) -> bool {
    false
}

fn opened(url: &str, target: PrTarget) -> String {
    open::pull_request(url, target, "", &yes)
}

// Pull requests

#[test]
fn the_browser_gets_the_github_link() {
    assert_eq!(opened(PR, PrTarget::Browser), PR);
}

#[test]
fn linears_app_gets_its_review_link() {
    let expected = "linear://linear.app/review/acme/widgets/pull/42";
    for url in [PR.to_owned(), format!("{PR}/files?x=1#y")] {
        assert_eq!(opened(&url, PrTarget::LinearApp), expected, "{url}");
    }
    assert_eq!(open::pull_request(PR, PrTarget::LinearApp, "", &no), PR);
    let elsewhere = "https://gitlab.com/a/b/pull/1";
    assert_eq!(opened(elsewhere, PrTarget::LinearApp), elsewhere);
}

#[test]
fn linears_app_is_the_default_when_it_is_installed() {
    assert_eq!(open::default_pr_target(true), PrTarget::LinearApp);
    assert_eq!(open::default_pr_target(false), PrTarget::Browser);
}

#[test]
fn donzo_code_gets_a_link_of_its_own_however_the_url_ends() {
    for end in [
        "",
        "/files",
        "?diff=split",
        "#issuecomment-1",
        "/files?x=1#y",
    ] {
        let url = format!("{PR}{end}");
        assert_eq!(
            opened(&url, PrTarget::DonzoCode),
            "donzo-code://pr/acme/widgets/42",
            "{url}"
        );
    }
}

#[test]
fn what_is_no_github_pull_request_stays_as_it_is() {
    for url in [
        "https://gitlab.com/a/b/pull/1",
        "https://github.com/a/b/issues/1",
        "https://github.com/a/b/pull/x",
    ] {
        assert_eq!(opened(url, PrTarget::DonzoCode), url);
    }
}

#[test]
fn without_an_app_for_the_link_the_browser_gets_it() {
    assert_eq!(open::pull_request(PR, PrTarget::DonzoCode, "", &no), PR);
}

#[test]
fn a_custom_template_is_filled_in() {
    let template = "myapp://open?o={owner}&r={repo}&n={number}&u={url}";
    let link = open::pull_request(PR, PrTarget::Custom, template, &yes);
    assert_eq!(
        link,
        "myapp://open?o=acme&r=widgets&n=42&u=https%3A%2F%2Fgithub%2Ecom%2Facme%2Fwidgets%2Fpull%2F42"
    );
}

#[test]
fn an_empty_template_leaves_the_browser() {
    assert_eq!(open::pull_request(PR, PrTarget::Custom, "  ", &yes), PR);
}

#[test]
fn a_pull_request_has_a_review_page_in_linear() {
    for url in [PR.to_owned(), format!("{PR}/files?x=1#y")] {
        let review = open::linear_review(&url);
        assert_eq!(
            review.as_deref(),
            Some("https://linear.review/acme/widgets/pull/42")
        );
    }
    assert_eq!(open::linear_review("https://gitlab.com/a/b/pull/1"), None);
}

#[test]
fn open_in_linear_uses_the_app_unless_the_user_chose_the_browser() {
    let (app, web) = (
        "linear://linear.app/review/acme/widgets/pull/42",
        "https://linear.review/acme/widgets/pull/42",
    );
    let to = open::pull_request_in_linear;
    assert_eq!(to(PR, Target::LinearApp, &yes), app);
    assert_eq!(to(PR, Target::Donzo, &yes), app);
    assert_eq!(to(PR, Target::LinearApp, &no), web);
    assert_eq!(to(PR, Target::Browser, &yes), web);
    let elsewhere = "https://gitlab.com/a/b/pull/1";
    assert_eq!(to(elsewhere, Target::LinearApp, &yes), elsewhere);
}

// Agents

/// A Rex that only shows panes and warns that it can be controlled from afar.
#[derive(Default)]
pub(super) struct FakeRex(Mutex<Vec<(RexSessionId, RexBlockId)>>);

const WARNING: &str = "Rex Remote Control is on";

fn nothing<T>() -> Result<T, RuntimeError> {
    Err(RuntimeError::Unavailable(RuntimeKind::Rex))
}

impl AgentRuntime for FakeRex {
    fn kind(&self) -> RuntimeKind {
        RuntimeKind::Rex
    }
    fn capabilities(&self) -> BTreeSet<Capability> {
        BTreeSet::new()
    }
    fn is_installed(&self) -> bool {
        true
    }
    fn start(&self, _: &StartRequest) -> Result<Started, RuntimeError> {
        nothing()
    }
    fn send(&self, _: &CardAgent, _: &SendRequest) -> Result<(), RuntimeError> {
        nothing()
    }
    fn read(&self, _: &CardAgent, _: ReadRequest) -> Result<Vec<ThreadMessage>, RuntimeError> {
        nothing()
    }
    fn status(&self, _: &CardAgent) -> Result<AgentSnapshot, RuntimeError> {
        nothing()
    }
    fn focus(&self, agent: &CardAgent) -> Result<Option<String>, RuntimeError> {
        let pane = agent.rex.as_ref().unwrap();
        let mut shown = self.0.lock().unwrap();
        shown.push((pane.session_id.clone(), pane.block_id.clone()));
        Ok(Some(WARNING.to_owned()))
    }
    fn settle(&self, _: &CardAgent, _: SettleRequest) -> Result<(), RuntimeError> {
        nothing()
    }
}

fn pane(session: &str, block: &str) -> RexAgentRef {
    RexAgentRef {
        agent_id: AgentId::new("cb_0123456789abcdef0123456789abcdef"),
        session_id: RexSessionId::new(session),
        window_id: RexWindowId::new("window:1111"),
        block_id: RexBlockId::new(block),
        cli: RexCli::Claude,
        model: None,
        worktree_kind: WorktreeKind::Git,
        pane_count: None,
    }
}

fn in_rex(session: &str, block: &str) -> CardAgent {
    CardAgent {
        runtime: Some(RuntimeKind::Rex),
        rex: Some(pane(session, block)),
        ..CardAgent::new(format!("rex:{block}").as_str(), AgentStatus::Completed, T0)
    }
}

fn in_t3() -> CardAgent {
    CardAgent {
        link: Some(THREAD.to_owned()),
        ..CardAgent::new("t3-1", AgentStatus::Completed, T0)
    }
}

#[test]
fn an_agent_opens_in_the_app_it_runs_in() {
    let rex = Arc::new(FakeRex::default());
    let mut runtimes = RuntimeRegistry::default();
    runtimes.register(rex.clone());
    let (opener, pane) = (FakeOpener::default(), pane("session:beef", "block:9999"));

    assert_eq!(open::agent(&in_t3(), &runtimes, &opener), None);
    assert_eq!(opener.opened(), [Openable::Url(THREAD.to_owned())]);

    let agent = in_rex("session:abcd", "block:1a2b");
    let off = open::agent(&agent, &runtimes, &opener);
    assert_eq!(off.as_deref(), Some("Rex runtime is not enabled."));
    runtimes.rex_enabled = true;
    let said = open::agent(&agent, &runtimes, &opener);
    assert_eq!(said.as_deref(), Some(WARNING));

    // A captain's pane stands on its board.
    let said = open::coordinator(RuntimeKind::Rex, None, Some(&pane), &runtimes, &opener);
    assert_eq!(said.as_deref(), Some(WARNING));
    let shown = rex.0.lock().unwrap();
    let shown: Vec<_> = shown
        .iter()
        .map(|(s, b)| (s.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("session:abcd", "block:1a2b"),
            ("session:beef", "block:9999")
        ]
    );
    assert_eq!(opener.opened().len(), 1, "Rex opens no link");
}

#[test]
fn t3s_own_app_gets_the_thread_when_it_is_installed() {
    let mut opener = FakeOpener::default();
    opener.apps.push("com.t3tools.t3code".to_owned());
    open::agent(&in_t3(), &RuntimeRegistry::default(), &opener);
    let expected = Openable::App {
        bundle_id: "com.t3tools.t3code".to_owned(),
        url: Some(THREAD.to_owned()),
    };
    assert_eq!(opener.opened(), [expected]);
}

// Pasted links

fn pr(number: u64) -> PullRequestRef {
    PullRequestRef {
        number,
        url: format!("https://github.com/acme/web-app/pull/{number}"),
        state: Some(PrState::Open),
        repository: None,
    }
}

fn card(n: u8, agent: CardAgent, prs: &[u64]) -> Card {
    let ids = (
        CardId::from_bytes([n; 16]),
        BoardId::from_bytes([1; 16]),
        ColumnId::from_bytes([2; 16]),
    );
    let mut card = Card::new(ids.0, ids.1, ids.2, format!("Card {n}"), T0);
    card.agent = Some(CardAgent {
        pull_requests: prs.iter().map(|n| pr(*n)).collect(),
        ..agent
    });
    card
}

fn with_issue(n: u8, identifier: &str) -> Card {
    let mut card = card(n, in_t3(), &[]);
    let url = format!("https://linear.app/x/issue/{identifier}");
    card.linear = Some(LinearIssueLink::new("i", identifier, url));
    card
}

#[test]
fn pull_request_and_linear_links_are_read() {
    let parse = PastedReference::parse;
    for (text, pr_path) in [
        (
            "https://github.com/acme/web-app/pull/25699",
            "acme/web-app/25699",
        ),
        ("  https://github.com/o/r/pull/7/files\n", "o/r/7"),
    ] {
        let Some(PastedReference::PullRequest(link)) = parse(text) else {
            panic!("{text} is a pull request");
        };
        assert_eq!(
            format!("{}/{}/{}", link.owner, link.repo, link.number),
            pr_path
        );
    }
    let issue = Some(PastedReference::Linear("PLA-1745".to_owned()));
    assert_eq!(
        parse("https://linear.app/acme/issue/PLA-1745/some-slug"),
        issue
    );
    assert_eq!(parse("pla-1745"), issue);
}

#[test]
fn ordinary_text_is_no_link() {
    for text in [
        "1745",
        "#1745",
        "hello world",
        "https://example.com/x",
        "see https://github.com/o/r/pull/7",
        "PLA-1745 and more",
        "line one\nPLA-1",
        "https://github.com/o/r/issues/7",
        "",
    ] {
        assert_eq!(PastedReference::parse(text), None, "{text}");
        assert_eq!(action(text, [], SessionTarget::AgentApp), None, "{text}");
    }
}

fn paste(text: &str, cards: &[Card]) -> Option<Pasted> {
    action(text, cards, SessionTarget::AgentApp)
}

#[test]
fn the_one_session_with_it_opens() {
    let cards = [card(1, in_t3(), &[25699]), card(2, in_t3(), &[11])];
    let expected = Some(Pasted::Agent(cards[0].id));
    assert_eq!(
        paste("https://github.com/acme/web-app/pull/25699", &cards),
        expected
    );

    let cards = [with_issue(1, "PLA-1745"), with_issue(2, "PLA-9")];
    assert_eq!(
        paste("https://linear.app/v/issue/PLA-1745/x", &cards),
        expected
    );

    let in_rex = [card(1, in_rex("session:1234", "block:cafe"), &[42])];
    assert_eq!(
        paste("https://github.com/acme/web-app/pull/42", &in_rex),
        expected
    );
}

#[test]
fn its_chat_opens_instead_when_the_user_wants_clawban() {
    let cards = [card(1, in_t3(), &[25699]), card(2, in_t3(), &[11])];
    let url = "https://github.com/acme/web-app/pull/25699";
    let paste = |text, cards: &[Card]| action(text, cards, SessionTarget::Clawban);
    assert_eq!(paste(url, &cards), Some(Pasted::Chat(cards[0].id)));
    assert_eq!(paste(url, &[]), Some(Pasted::Search(url.to_owned())));

    assert_eq!(SessionTarget::default(), SessionTarget::Clawban);
    let gone = CardAgent::new("t3-9", AgentStatus::Missing, T0);
    let gone = [card(3, gone, &[5])];
    let url = "https://github.com/acme/web-app/pull/5";
    assert_eq!(paste(url, &gone), Some(Pasted::Card(gone[0].id)));
}

#[test]
fn a_session_with_nowhere_to_open_shows_its_card() {
    let agent = CardAgent::new("t3-9", AgentStatus::Completed, T0);
    let cards = [card(1, agent, &[5])];
    let pasted = action(
        "https://github.com/acme/web-app/pull/5",
        &cards,
        SessionTarget::AgentApp,
    );
    assert_eq!(pasted, Some(Pasted::Card(cards[0].id)));
}

#[test]
fn none_or_several_are_searched_for() {
    let url = "https://github.com/acme/web-app/pull/25699";
    let search = |url: &str| Some(Pasted::Search(url.to_owned()));
    let both = [card(1, in_t3(), &[25699]), card(2, in_t3(), &[25699])];
    assert_eq!(paste(&format!(" {url} "), &[]), search(url));
    assert_eq!(paste(url, &both), search(url));
    // The same number in another repo is another pull request.
    let other = "https://github.com/other/repo/pull/25699";
    assert_eq!(paste(other, &both[..1]), search(other));
}

#[test]
fn a_search_for_a_linear_link_finds_its_card() {
    let cards = [with_issue(1, "PLA-1745"), with_issue(2, "PLA-9")];
    let query = "https://linear.app/v/issue/PLA-1745/x";
    let found = results(query, &cards, |_| None);
    let titles: Vec<_> = found.iter().map(|card| card.title.as_str()).collect();
    assert_eq!(titles, ["Card 1"]);
}

// Links from outside text

/// What `link` opens from a chat or an inbox item, with the links kept in `target`.
fn named(link: &str, target: LinearTarget) -> Openable {
    let [chat, item] = [AppState::open_chat_link, AppState::open_named_link]
        .map(|open| handed_over(link, target, open));
    assert_eq!(chat, item, "{link}");
    item
}

fn handed_over(
    link: &str,
    target: LinearTarget,
    open: fn(&mut AppState, &str, &mut Tx),
) -> Openable {
    let mut rig = Rig::new();
    rig.update(|app, tx| {
        let mut links = app.settings().links.clone();
        links.linear = Some(target);
        app.apply(SettingsCommand::Links(Box::new(links)), tx)
            .unwrap();
        open(app, link, tx);
    });
    let mut opened = rig.fakes().opener.opened();
    assert_eq!(opened.len(), 1, "{link}");
    opened.remove(0)
}

#[test]
fn a_ticket_in_a_message_opens_where_the_user_has_them_open() {
    let ticket = |number: u8| format!("https://linear.app/acme/issue/TRL-{number}/a-title");
    for (number, target, to) in [
        (7, LinearTarget::Donzo, "donzo://task/tsk:7"),
        (
            8,
            LinearTarget::Donzo,
            "linear://linear.app/acme/issue/TRL-8/a-title",
        ),
        (
            7,
            LinearTarget::LinearApp,
            "linear://linear.app/acme/issue/TRL-7/a-title",
        ),
        (
            7,
            LinearTarget::Browser,
            "https://linear.app/acme/issue/TRL-7/a-title",
        ),
    ] {
        let opened = named(&ticket(number), target);
        assert_eq!(opened, Openable::Url(to.to_owned()), "{target:?}");
    }
}

#[test]
fn a_page_of_t3_in_a_message_is_told_from_others() {
    assert!(open::is_t3(THREAD) && open::is_t3("https://t3.codes/x"));
    for other in [
        "https://github.com/x/y/pull/1",
        "https://evilt3.codes/x",
        "https://t3.codes.example.com/x",
        "clawban://card/1",
    ] {
        assert!(!open::is_t3(other), "{other}");
    }
    // Without T3's app it is a page like any other.
    let opened = named(THREAD, LinearTarget::Browser);
    assert_eq!(opened, Openable::Url(THREAD.to_owned()));
}

/// Each way a link in what an agent, a ticket or a pull request says is opened.
type Way = (&'static str, fn(&mut AppState, &str, &mut Tx));

const WAYS: [Way; 7] = [
    ("a message", |app, link, tx| app.open_named_link(link, tx)),
    ("a chat", |app, link, tx| app.open_chat_link(link, tx)),
    ("PR Review's chat", |app, link, tx| {
        app.open_review_link(link, tx);
    }),
    ("a pull request", |app, link, tx| {
        app.open_pull_request_by_settings(link, tx);
    }),
    ("a pull request in Linear", |app, link, tx| {
        let (url, on) = (link.to_owned(), PrSite::Linear);
        app.run(Command::OpenPullRequest { url, on }, tx);
    }),
    ("a ticket", |app, link, tx| {
        app.open_in_linear(Some("TRL-1"), link, tx);
    }),
    ("a menu", |app, link, tx| app.open_link_outside(link, tx)),
];

#[test]
fn a_link_from_outside_text_opens_only_when_it_is_a_web_address() {
    let mut rig = Rig::new();
    let opened = |rig: &Rig| rig.fakes().opener.opened();
    for (way, open) in WAYS {
        for link in [
            "file:///etc/passwd",
            "FILE:///Applications/Notes.app",
            "javascript:alert(1)",
            "x-apple.systempreferences:com.apple.preference.security",
            "ssh://host",
            "linear://linear.app/acme",
            "clawban://nothing",
            "https:",
            "/etc/passwd",
            "",
        ] {
            rig.update(|app, tx| open(app, link, tx));
            assert_eq!(opened(&rig), [], "{way}: {link}");
            assert!(rig.says(open::NOT_WEB), "{way}: {link}");
            rig.update(|app, _| app.toasts = ToastCenter::default());
        }
    }
    for (at, (way, open)) in WAYS.into_iter().enumerate() {
        rig.update(|app, tx| open(app, "HTTPS://example.com/a", tx));
        assert_eq!(opened(&rig).len(), at + 1, "{way}");
        assert_eq!(rig.app().toasts.ids().len(), 0, "{way}");
    }
}

#[test]
fn an_agents_thread_opens_only_at_a_web_address() {
    let opener = FakeOpener::default();
    let agent = CardAgent {
        link: Some("file:///etc/passwd".to_owned()),
        ..in_t3()
    };
    let said = open::agent(&agent, &RuntimeRegistry::default(), &opener);
    assert_eq!(said.as_deref(), Some(open::NOT_WEB));
    assert_eq!(opener.opened(), []);
}

#[test]
fn the_icon_says_what_the_bridge_lists_as_soon_as_it_changes() {
    let (mut rig, notifier) = rig_and_notifier();
    let listed = |rig: &Rig| rig.app().view().unwrap().bridge(rig.app().seen()).len();
    let shows = |rig: &mut Rig, on: bool| {
        let mut app = rig.app().settings().app.clone();
        app.dock_badge = on;
        rig.update(move |state, tx| {
            state.apply(SettingsCommand::App(Box::new(app)), tx);
        });
    };
    shows(&mut rig, false);
    assert_eq!(notifier.badge(), 0);
    shows(&mut rig, true);
    assert!(listed(&rig) > 0);
    assert_eq!(notifier.badge(), listed(&rig));
}
