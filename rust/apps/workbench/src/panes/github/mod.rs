//! GitHub: a repo's open pull requests with their checks and reviews, and one's changed files and Proof section.
//! Live asks GitHub through `gh` with the user's own login; Sample answers from fixtures.

mod sample;

use std::sync::Arc;

use clawban_domain::pr::{PrChecks, PrDetails, PrReview};
use clawban_domain::time::SystemClock;
use clawban_integrations::github::pr::{self, Listed};
use clawban_integrations::github::review::{self, ChangedFile};
use clawban_integrations::github::{Client, GhError, PrId, RepoId};
use clawban_integrations::process::SystemRunner;
use rune::{Cx, El, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, Kit, ListRow, SegmentedControl, TextInput};

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};
use sample::Failure;

pub const PANE: Pane = Pane {
    id: "github",
    title: "GitHub",
    init: |states| states.insert(GithubPane::live()),
    view,
    scenes: &[
        ("github", |w| w.open("github")),
        ("github/list", |w| show(w, sample::client(), None)),
        ("github/pull-request", |w| {
            show(w, sample::client(), Some(0));
        }),
        ("github/not-installed", |w| fail(w, Failure::NotInstalled)),
        ("github/not-logged-in", |w| fail(w, Failure::NotLoggedIn)),
        ("github/rate-limited", |w| fail(w, Failure::RateLimited)),
        ("github/not-found", |w| fail(w, Failure::NotFound)),
        ("github/offline", |w| fail(w, Failure::Offline)),
    ],
    commands: &[Command {
        name: "github",
        about: "github <owner/repo>: its open pull requests, live through gh",
        run: print_open_prs,
    }],
};

const HINT: &str = "Write it as owner/repo.";

/// What was asked of GitHub.
enum Load<T> {
    Idle,
    Loading,
    Done(Result<T, GhError>),
}

struct GithubPane {
    field: TextEdit,
    is_live: bool,
    client: Arc<Client>,
    /// The repo the list is of.
    repo: Option<RepoId>,
    /// What was typed isn't a repo.
    is_invalid: bool,
    list: Load<Listed<PrDetails>>,
    selected: Option<PrDetails>,
    files: Load<Listed<ChangedFile>>,
    /// Counts what was asked, so an answer to an earlier question is dropped.
    asked: u64,
}

impl GithubPane {
    fn new(client: Client, repo: &str) -> Self {
        Self {
            field: TextEdit::new(repo),
            is_live: false,
            client: Arc::new(client),
            repo: None,
            is_invalid: false,
            list: Load::Idle,
            selected: None,
            files: Load::Idle,
            asked: 0,
        }
    }

    fn live() -> Self {
        Self {
            is_live: true,
            ..Self::new(live_client(), "")
        }
    }
}

fn live_client() -> Client {
    Client::new(Arc::new(SystemRunner::new()), Arc::new(SystemClock))
}

/// Opens the pane at the sample repo as this client answers, with its `selected`th pull request open.
fn show(w: &mut Workbench, client: Client, selected: Option<usize>) {
    w.open("github");
    w.states.insert(GithubPane::new(client, sample::REPO));
    load_list(w);
    if let Some(i) = selected {
        select(w, i);
    }
}

fn fail(w: &mut Workbench, failure: Failure) {
    show(w, sample::failing(failure), None);
}

/// Asks on a background thread when live, where `gh` takes a while. The sample answers at once.
fn ask<T: Send + 'static>(
    w: &mut Workbench,
    question: impl FnOnce(&Client) -> Result<T, GhError> + Send + 'static,
    answered: impl FnOnce(&mut GithubPane, Result<T, GhError>) + Send + 'static,
) {
    let handle = w.handle.clone();
    let Some(pane) = w.states.get_mut::<GithubPane>() else {
        return;
    };
    pane.asked += 1;
    let (asked, client) = (pane.asked, pane.client.clone());
    let Some(handle) = handle.filter(|_| pane.is_live) else {
        answered(pane, question(&client));
        return;
    };
    let work = move || {
        let answer = question(&client);
        handle.update(move |w, _| {
            let pane = w.states.get_mut::<GithubPane>();
            if let Some(pane) = pane.filter(|pane| pane.asked == asked) {
                answered(pane, answer);
            }
        });
    };
    if let Err(error) = rune::task::spawn("github", work) {
        pane.list = Load::Done(Err(GhError::Failed(error.to_string())));
    }
}

/// Reads the open pull requests of the repo in the field.
fn load_list(w: &mut Workbench) {
    let Some(pane) = w.states.get_mut::<GithubPane>() else {
        return;
    };
    let typed = pane.field.text.trim();
    let repo = RepoId::parse(typed).or_else(|| RepoId::from_remote(typed));
    pane.is_invalid = repo.is_none();
    let Some(repo) = repo else {
        return;
    };
    pane.repo = Some(repo.clone());
    pane.selected = None;
    pane.files = Load::Idle;
    pane.list = Load::Loading;
    ask(
        w,
        move |client| pr::open_prs(client, &repo),
        |pane, list| pane.list = Load::Done(list),
    );
}

/// Opens the list's `i`th pull request and reads which files it changes.
fn select(w: &mut Workbench, i: usize) {
    let Some(pane) = w.states.get_mut::<GithubPane>() else {
        return;
    };
    let Load::Done(Ok(list)) = &pane.list else {
        return;
    };
    let Some(pr) = list.items.get(i) else {
        return;
    };
    let id = PrId::parse(&pr.url);
    pane.selected = Some(pr.clone());
    pane.files = Load::Loading;
    ask(
        w,
        move |client| review::files(client, &id.ok_or(GhError::NotFound)?),
        |pane, files| pane.files = Load::Done(files),
    );
}

fn switch(w: &mut Workbench, is_live: bool) {
    let same = w.states.get::<GithubPane>();
    if same.is_none_or(|pane| pane.is_live == is_live) {
        return;
    }
    if is_live {
        w.states.insert(GithubPane::live());
    } else {
        show(w, sample::client(), None);
    }
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(pane) = w.states.get::<GithubPane>() else {
        return empty_state(k, "Nothing to show", "The pane has no state.", None);
    };
    let body = match &pane.list {
        Load::Idle => empty_state(
            k,
            "Which repository?",
            "Type one above, such as sidpremkumar/clawban.",
            None,
        ),
        Load::Loading => empty_state(k, "Loading", "Asking GitHub for its pull requests.", None),
        Load::Done(Err(error)) => failure(error, retry(k, load_list), k),
        Load::Done(Ok(list)) if list.items.is_empty() => {
            let repo = pane.repo.as_ref().map(ToString::to_string);
            let why = format!("{} has none.", repo.unwrap_or_default());
            empty_state(k, "No open pull requests", why, None)
        }
        Load::Done(Ok(list)) => row()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(20.0)
            .child(open_prs(list, pane.selected.as_ref(), k))
            .child(detail(pane, k)),
    };
    col()
        .key("github-pane")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(14.0)
        .child(asking(pane, k))
        .child(body)
}

/// The field, its button, and the Live and Sample switch.
fn asking(pane: &GithubPane, k: &Kit) -> El {
    let field = TextInput::new(&pane.field)
        .label("Repository")
        .placeholder("owner/repo")
        .invalid(pane.is_invalid)
        .on_edit_opt(|w: &mut Workbench| {
            let pane = w.states.get_mut::<GithubPane>();
            pane.map(|pane| &mut pane.field)
        })
        .on_submit(|w: &mut Workbench, _: &mut Tx| load_list(w))
        .build(k)
        .key("repo");
    let open = Button::new("Show")
        .on_press(|w: &mut Workbench, _: &mut Tx| load_list(w))
        .build(k)
        .key("show");
    let mode = SegmentedControl::new(&["Live", "Sample"], Some(usize::from(!pane.is_live)))
        .segment_key(0, "live")
        .segment_key(1, "sample")
        .label("Source")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| switch(w, i == 0))
        .build(k);
    let hint = pane.is_invalid.then(|| faint(HINT, k).key("hint"));
    row()
        .key("asking")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(field)
        .child(open)
        .child(mode)
        .children(hint)
}

fn open_prs(list: &Listed<PrDetails>, selected: Option<&PrDetails>, k: &Kit) -> El {
    let rows = list.items.iter().enumerate().map(|(i, pr)| {
        let is_selected = selected.is_some_and(|s| s.number == pr.number);
        ListRow::new(format!("#{} {}", pr.number, pr.title))
            .key(format!("pr-{}", pr.number))
            .description(states(pr).join(" · "))
            .leading(checks_badge(pr.checks, k))
            .selected(is_selected)
            .on_press(move |w: &mut Workbench| select(w, i))
            .build(k)
    });
    let count = if list.is_cut {
        format!("The first {} open pull requests", list.items.len())
    } else {
        format!("{} open", list.items.len())
    };
    scrolling("prs")
        .w(330.0)
        .gap(4.0)
        .child(faint(count, k).key("count"))
        .children(rows)
}

fn checks_badge(checks: PrChecks, k: &Kit) -> El {
    let variant = match checks {
        PrChecks::None => BadgeVariant::Subtle,
        PrChecks::Pending => BadgeVariant::Warning,
        PrChecks::Passing => BadgeVariant::Success,
        PrChecks::Failing => BadgeVariant::Danger,
    };
    let badge = Badge::new(checks_label(checks)).variant(variant).build(k);
    row().w(82.0).child(badge.key("checks"))
}

const fn checks_label(checks: PrChecks) -> &'static str {
    match checks {
        PrChecks::None => "No checks",
        PrChecks::Pending => "Running",
        PrChecks::Passing => "Passing",
        PrChecks::Failing => "Failing",
    }
}

/// Its review, and whatever else decides when it merges.
fn states(pr: &PrDetails) -> Vec<String> {
    let review = match pr.review {
        PrReview::None => "No review",
        PrReview::ReviewRequired => "Review required",
        PrReview::Approved => "Approved",
        PrReview::ChangesRequested => "Changes requested",
    };
    let mut states = vec![review.to_owned()];
    if pr.is_draft {
        states.insert(0, "Draft".to_owned());
    }
    if pr.in_merge_queue {
        states.push("In merge queue".to_owned());
    } else if pr.auto_merge {
        states.push("Merges when ready".to_owned());
    }
    states
}

/// The selected pull request: its Proof section, then its files.
fn detail(pane: &GithubPane, k: &Kit) -> El {
    let Some(pr) = &pane.selected else {
        return empty_state(k, "No pull request selected", "Pick one on the left.", None);
    };
    let title = text(format!("#{} {}", pr.number, pr.title))
        .key("detail-title")
        .role("heading")
        .font(k.ty.body_medium)
        .color(k.c.text_base)
        .wrap();
    let branch = pr.head_ref_name.as_deref().unwrap_or("unknown branch");
    let size = format!(
        "{branch} · +{} −{}",
        pr.additions.unwrap_or(0),
        pr.deletions.unwrap_or(0)
    );
    let proof = match &pr.proof_text {
        Some(proof) => text(proof.as_str())
            .font(k.ty.ui)
            .color(k.c.text_base)
            .wrap(),
        None => faint("Its description has no Proof section.", k),
    };
    let files = match &pane.files {
        Load::Idle | Load::Loading => vec![faint("Loading…", k).key("files-loading")],
        Load::Done(Err(error)) => {
            let selected = pr.number;
            let again = retry(k, move |w| reselect(w, selected));
            vec![failure(error, again, k)]
        }
        Load::Done(Ok(files)) => files_list(files, k),
    };
    scrolling("detail")
        .grow(1.0)
        .min_w(0.0)
        .gap(14.0)
        .child(col().w_full().gap(2.0).child(title).child(faint(size, k)))
        .child(section("Proof", [proof.key("proof")], k))
        .child(section("Files changed", files, k))
}

fn reselect(w: &mut Workbench, number: u64) {
    let pane = w.states.get::<GithubPane>();
    let index = pane.and_then(|pane| match &pane.list {
        Load::Done(Ok(list)) => list.items.iter().position(|pr| pr.number == number),
        _ => None,
    });
    if let Some(i) = index {
        select(w, i);
    }
}

fn files_list(files: &Listed<ChangedFile>, k: &Kit) -> Vec<El> {
    let mut rows: Vec<El> = files
        .items
        .iter()
        .map(|file| {
            let part = |words: String| text(words).font(k.ty.small).color(k.c.text_muted);
            row()
                .key(file.path.clone())
                .role("listitem")
                .w_full()
                .gap(8.0)
                .child(part(file.status.letter().to_string()).w(12.0))
                .child(
                    part(file.path.clone())
                        .color(k.c.text_base)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(part(format!("+{} −{}", file.additions, file.deletions)))
        })
        .collect();
    if rows.is_empty() {
        rows.push(faint("None.", k).key("no-files"));
    }
    if files.is_cut {
        rows.push(faint("And more, which GitHub lists.", k).key("more-files"));
    }
    rows
}

fn section(title: &'static str, rows: impl IntoIterator<Item = El>, k: &Kit) -> El {
    let heading = text(title)
        .key("heading")
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted);
    col()
        .key(title)
        .w_full()
        .gap(6.0)
        .child(heading)
        .children(rows)
}

fn retry(k: &Kit, again: impl Fn(&mut Workbench) + 'static) -> El {
    Button::new("Try again")
        .on_press(move |w: &mut Workbench, _: &mut Tx| again(w))
        .build(k)
        .key("retry")
}

fn failure(error: &GhError, retry: El, k: &Kit) -> El {
    let (title, next) = explain(error);
    empty_state(k, title, next, Some(retry))
}

/// What went wrong, and what to do next.
fn explain(error: &GhError) -> (&'static str, String) {
    let (title, next) = match error {
        GhError::NotInstalled => (
            "The GitHub CLI isn't installed",
            "Run `brew install gh`, then `gh auth login`.",
        ),
        GhError::NotLoggedIn => (
            "The GitHub CLI isn't signed in",
            "Run `gh auth login` in a terminal.",
        ),
        GhError::RateLimited { until } => {
            let until = until.to_string();
            let time = until.get(11..16).unwrap_or(&until);
            let next = format!("Try again after {time} UTC.");
            return ("GitHub's rate limit is used up", next);
        }
        GhError::NotFound => (
            "No such repository",
            "Check its name. A private one needs a login that can see it.",
        ),
        GhError::TimedOut => ("GitHub took too long", "Check your connection."),
        GhError::Unreadable => (
            "GitHub's answer can't be read",
            "An update of gh may help: `brew upgrade gh`.",
        ),
        GhError::Failed(said) => {
            // One line, which the pane has room for.
            let said = said.lines().next().unwrap_or_default();
            return ("GitHub couldn't answer", said.chars().take(90).collect());
        }
    };
    (title, next.to_owned())
}

fn faint(words: impl Into<String>, k: &Kit) -> El {
    text(words.into()).font(k.ty.small).color(k.c.text_faint)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
}

fn print_open_prs(args: &[String]) -> Outcome {
    let repo = args.first().and_then(|arg| RepoId::parse(arg));
    let repo = repo.ok_or("which repository? github <owner/repo>")?;
    let list = pr::open_prs(&live_client(), &repo).map_err(|error| {
        let (title, next) = explain(&error);
        format!("{title}. {next}")
    })?;
    for pr in &list.items {
        let checks = checks_label(pr.checks);
        let states = states(pr).join(" · ");
        println!("#{}\t{}\t{checks}\t{states}", pr.number, pr.title);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
