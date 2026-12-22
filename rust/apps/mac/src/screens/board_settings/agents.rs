//! Which agents take the board's cards, in which repo, and how the cards follow them.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_engine::command::SettingsCommand;
use clawban_integrations::clove::{DOCS_URL, INSTALL_COMMAND, Layout};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, Field, segmented};
use clawban_store::settings::local_repos::LocalRepo;
use rune::{El, FileDialogOptions, TextEdit, Tx, col, el, row};

use super::draft::{self, Agents, settle_label};
use super::{Sheet, divider, labels, state, worktrees};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::state::AppState;

const RUNTIMES: [RuntimeKind; 2] = [RuntimeKind::T3, RuntimeKind::Rex];

fn agents(app: &mut AppState) -> &mut Agents {
    &mut state(app).draft.agents
}

/// Turns one of the switches over.
fn flip(which: fn(&mut Agents) -> &mut bool) -> impl Fn(&mut AppState, &mut Tx) {
    move |app: &mut AppState, _: &mut Tx| {
        let on = which(agents(app));
        *on = !*on;
    }
}

pub(super) fn card(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> El {
    let (theme, agents) = (sheet.theme, &sheet.state.draft.agents);
    let shows_rex = sheet.shows_rex;
    let (title, label, words) = if shows_rex {
        (
            "Agents",
            "Hand cards to coding agents",
            "Lets a card start a coding agent in T3 Code or Rex. Each agent works on its own branch of the repo you \
             pick here.",
        )
    } else {
        (
            "Agents (T3 Code)",
            "Hand cards to T3 Code agents",
            "Lets a card start a coding agent in T3 Code. Each agent works on its own branch of the repo you pick here.",
        )
    };
    let turn = |app: &mut AppState, tx: &mut Tx| {
        flip(|a| &mut a.on)(app, tx);
        labels::load(app, false, tx);
    };
    let mut rows = vec![
        form::toggle(theme, "hand-to-agents", label, agents.on, turn),
        form::note(theme, words),
    ];
    if agents.on {
        rows.push(divider(theme));
        if shows_rex {
            rows.push(runtime(sheet));
            rows.extend(sheet.state.switch.map(|to| switch(sheet, to)));
        }
        rows.extend(match agents.runtime {
            RuntimeKind::Rex => rex(sheet, layer),
            RuntimeKind::T3 => t3(sheet, layer),
        });
    }
    let is_rex = agents.runtime == RuntimeKind::Rex && shows_rex;
    let (words, help) = if is_rex {
        (
            "Once its agent stops. Skips dirty worktrees or panes with multiple tabs unless confirmed.",
            "Closes a card's Rex pane once the card is in a Done column and its agent has stopped. Never touches the \
             board's captain pane.",
        )
    } else {
        (
            "Once its agent stops. Moving a card back out of Done doesn't unsettle its thread.",
            "Files a card's T3 thread away as done once the card is in a Done column and its agent has stopped. \
             Moving the card out of Done doesn't unsettle it. Never touches the board's captain thread.",
        )
    };
    let settles = settle_label(agents.runtime, shows_rex);
    let settle = flip(|a| &mut a.settles);
    rows.extend([
        divider(theme),
        form::toggle(theme, "settle-on-done", settles, agents.settles, settle).help(help),
        form::note(theme, words),
    ]);
    form::card(theme, title, None, rows)
}

fn runtime(sheet: &Sheet<'_>) -> El {
    let theme = sheet.theme;
    let shown = sheet.state.draft.agents.runtime;
    let pick =
        |app: &mut AppState, index: usize, tx: &mut Tx| choose_runtime(app, RUNTIMES[index], tx);
    let names = ["T3 Code", "Rex"];
    let selected = usize::from(shown == RuntimeKind::Rex);
    let control = segmented(theme, "Agent runtime", &names, selected, pick);
    form::labelled(theme, "Runtime", control)
}

fn choose_runtime(app: &mut AppState, to: RuntimeKind, tx: &mut Tx) {
    let view = app.view();
    let state = state(app);
    if state.draft.agents.runtime == to {
        state.switch = None;
        return;
    }
    let board = view
        .as_ref()
        .and_then(|view| super::saved(Some(view), state));
    let is_live = board.is_some_and(|board| {
        let cards = view.iter().flat_map(|view| view.cards_on(board.id));
        draft::has_live_agents(board, cards)
    });
    if is_live {
        state.switch = Some(to);
    } else {
        switch_to(app, to, tx);
    }
}

fn switch_to(app: &mut AppState, to: RuntimeKind, tx: &mut Tx) {
    let state = state(app);
    state.switch = None;
    state.draft.agents.runtime = to;
    look_at_repo(app, false, tx);
    labels::load(app, false, tx);
    worktrees::scan(app, tx);
}

/// Asks before another runtime, as agents that run now stay with the one they have.
fn switch(sheet: &Sheet<'_>, to: RuntimeKind) -> El {
    let theme = sheet.theme;
    let now = sheet.board.map(|board| board.effective_runtime());
    let now = match now.unwrap_or(sheet.state.draft.agents.runtime) {
        RuntimeKind::Rex => "Rex",
        RuntimeKind::T3 => "T3 Code",
    };
    let words = format!(
        "This board has active agents or a captain on {now}. Switching runtimes affects new agents only; existing \
         ones stay where they started until settled."
    );
    let cancel = Button::secondary("Cancel")
        .key("keep-runtime")
        .on_press(|app: &mut AppState, _| state(app).switch = None);
    let switch = Button::secondary("Switch Runtime")
        .key("switch-runtime")
        .tint(theme.p.red_text)
        .on_press(move |app: &mut AppState, tx| switch_to(app, to, tx));
    let title = "Switch agent runtime?";
    col()
        .role("alert")
        .label(title)
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(radius::MD)
        .border(1.0, theme.p.amber_text.faded(0.5))
        .child(theme.strong(title, TypeRole::Body, theme.p.text))
        .child(form::note(theme, words))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(cancel.build(theme))
                .child(switch.build(theme)),
        )
}

// The repo.

/// Reads the chosen repo's branches and Clove's layout. `is_chosen` is for a repo the user just picked: its default
/// branch becomes the base branch.
pub(super) fn look_at_repo(app: &mut AppState, is_chosen: bool, tx: &mut Tx) {
    let outside = Outside::of(app);
    let settings = state(app);
    settings.draft.agents.t3_clove = None;
    let Some(folder) = settings.draft.agents.folder().map(str::to_owned) else {
        settings.repo = None;
        return;
    };
    settings.repo = Some((folder.clone(), None));
    let asked = settings.ask();
    let of = folder.clone();
    app.in_background(
        move || outside.repo_facts(&folder),
        move |app, facts, _| {
            let state = state(app);
            let is_shown = state.repo.as_ref().is_some_and(|(folder, _)| *folder == of);
            if !state.is_current(asked) || !is_shown {
                return;
            }
            if let Some(branch) = facts.default_branch.as_ref().filter(|_| is_chosen) {
                state.draft.agents.base = TextEdit::new(branch);
            }
            state.repo = Some((of, Some(facts)));
        },
        tx,
    );
}

fn repo_chosen(app: &mut AppState, tx: &mut Tx) {
    state(app).repo_error = None;
    look_at_repo(app, true, tx);
    labels::load(app, false, tx);
    worktrees::scan(app, tx);
}

/// `~/code/trailhead` for a folder in the user's home.
fn short(path: &str) -> String {
    let mut parts = path.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("Users"), Some(_), Some(rest)) => format!("~/{rest}"),
        _ => path.to_owned(),
    }
}

fn t3(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, state) = (sheet.theme, sheet.state);
    let agents = &state.draft.agents;
    let found = state.workspaces.as_ref();
    let mut projects = found.map_or(Vec::new(), |found| found.projects.clone());
    // The board's own project shows although T3 no longer lists it, or saving would drop it unseen.
    let own = agents.project.as_ref();
    if let Some(own) = own.filter(|own| projects.iter().all(|p| p.id != own.id)) {
        projects.insert(0, own.clone());
    }
    let missing = match found {
        None => Some(form::note(theme, "Looking for T3 Code projects…")),
        Some(found) if !found.is_installed => Some(form::note(
            theme,
            "T3 Code's CLI isn't installed (~/.t3/bin/t3).",
        )),
        Some(found) => match &found.error {
            Some(why) => Some(form::trouble(theme, why)),
            None => found.projects.is_empty().then(|| {
                form::note(
                    theme,
                    "No T3 Code projects found. Add the repo in T3 Code first.",
                )
            }),
        },
    };
    let mut rows = Vec::from_iter(missing);
    if projects.is_empty() {
        return rows;
    }
    let mut options = vec![(String::new(), "Choose…".to_owned())];
    options.extend(projects.iter().map(|p| {
        let name = format!("{} — {}", p.title, short(&p.workspace_root));
        (p.id.to_string(), name)
    }));
    let menu = form::Menu {
        key: "t3-project",
        label: "Repo",
        options,
        current: own.map_or("", |own| own.id.as_str()),
        width: 320.0,
        enabled: true,
    };
    let choose = move |app: &mut AppState, id: &str, tx: &mut Tx| {
        let project = projects.iter().find(|p| p.id.as_str() == id);
        self::agents(app).project = project.cloned();
        repo_chosen(app, tx);
    };
    let menu = menu.build(sheet.app, theme, layer, choose);
    rows.push(form::labelled(theme, "Repo", menu));
    rows.extend(not_a_repo(sheet));
    let words = if agents.worktrees {
        "Agents work on a new branch in a new worktree off the base branch."
    } else {
        "Agents work in the project folder itself, one after another, with no new branch or worktree. Folders that \
         aren't git repos always work this way."
    };
    rows.extend(own_worktree(sheet, words, layer));
    if own.is_some() {
        rows.extend(clove(sheet));
    }
    rows.extend(moves(theme, agents));
    rows
}

fn not_a_repo(sheet: &Sheet<'_>) -> Option<El> {
    let facts = sheet.state.facts()?;
    let words = "This folder isn't a git repository, so agents work in the folder itself, with no branch or worktree of \
                 their own.";
    (!facts.is_repo).then(|| form::trouble(sheet.theme, words))
}

/// The switch for worktrees, and the branch they start from.
fn own_worktree(sheet: &Sheet<'_>, words: &str, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, agents) = (sheet.theme, &sheet.state.draft.agents);
    let label = "Give each agent its own worktree";
    let turn = flip(|a| &mut a.worktrees);
    let mut rows = vec![
        form::toggle(theme, "own-worktree", label, agents.worktrees, turn),
        form::note(theme, words),
    ];
    if agents.worktrees {
        rows.push(form::labelled(theme, "Base branch", branch(sheet, layer)));
    }
    rows
}

/// One of the repo's branches, or a typed one while they aren't known.
fn branch(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> El {
    let (theme, base) = (sheet.theme, &sheet.state.draft.agents.base);
    let branches = sheet.state.facts().map_or(&[][..], |facts| &facts.branches);
    if branches.is_empty() {
        let field = Field::new("Base branch", base)
            .placeholder("main")
            .role(TypeRole::Mono)
            .padding(8.0, 4.0)
            .key("base-branch")
            .on_edit(|app: &mut AppState| &mut agents(app).base);
        return el().w(theme.t.scaled(180.0)).child(field.build(theme));
    }
    let current = base.text.trim();
    let own = (!branches.iter().any(|b| b == current)).then(|| current.to_owned());
    let all = own.into_iter().chain(branches.iter().cloned());
    let menu = form::Menu {
        key: "base-branch",
        label: "Base branch",
        options: all.map(|branch| (branch.clone(), branch)).collect(),
        current,
        width: 220.0,
        enabled: true,
    };
    menu.build(sheet.app, theme, layer, |app, branch, _| {
        agents(app).base = TextEdit::new(branch);
    })
}

/// How cards follow their agents.
fn moves(theme: &Theme, agents: &Agents) -> Vec<El> {
    let label = "Move cards as agents progress";
    let turn = flip(|a| &mut a.moves_cards);
    let mut rows = vec![
        form::toggle(theme, "move-cards", label, agents.moves_cards, turn),
        form::note(
            theme,
            "Running → In Progress, PR opened → In Review, PR merged → Done. Cards only move forward.",
        ),
    ];
    if agents.moves_cards {
        let label = "Move to In Review when finished without a PR";
        let turn = flip(|a| &mut a.moves_to_review);
        rows.extend([
            form::toggle(theme, "move-to-review", label, agents.moves_to_review, turn),
            form::note(
                theme,
                "For review, triage and research boards whose agents don't open PRs.",
            ),
        ]);
    }
    rows
}

/// Whether T3 makes the repo's worktrees with Clove. That is written in the repo, when the board is saved.
fn clove(sheet: &Sheet<'_>) -> Vec<El> {
    let theme = sheet.theme;
    let Some(facts) = sheet.state.facts().filter(|facts| facts.is_repo) else {
        return Vec::new();
    };
    let is_on = facts.layout == Layout::Clove;
    let on = sheet.state.draft.agents.t3_clove.unwrap_or(is_on);
    let can_change = is_on || (facts.layout == Layout::None && facts.has_clove);
    let turn = move |app: &mut AppState, _: &mut Tx| {
        // Back to how the repo has it is no change.
        self::agents(app).t3_clove = (on == is_on).then_some(!on);
    };
    let label = "Create worktrees with Clove";
    let words = match facts.layout {
        Layout::Other => {
            "This repo's t3.json already lays out worktrees with its own command, so Clawban leaves it alone."
        }
        Layout::Invalid => "This repo's t3.json can't be read as JSON, so Clawban can't change it.",
        Layout::None if !facts.has_clove => {
            "Clove makes each agent's worktree as a copy-on-write clone with dependencies and build caches already \
             warm. Install it first:"
        }
        Layout::None | Layout::Clove => {
            "Saves a worktreeLayout to t3.json in the repo, so T3 Code makes every worktree thread there with `clove \
             new`. Commit it to share it. Run `clove init` in the repo once, and approve the two commands in T3 Code \
             (the project's settings, Worktree layout)."
        }
    };
    let mut rows = vec![
        form::toggle_if(theme, ("t3-clove", label), on, can_change, turn),
        form::note(theme, words),
    ];
    if facts.layout == Layout::None && !facts.has_clove {
        let command = theme.text(INSTALL_COMMAND, TypeRole::Mono, theme.p.text);
        let docs = Button::secondary("clove.fast").key("clove-docs").on_press(
            |app: &mut AppState, tx: &mut Tx| {
                if let Err(why) = tx.open_url(DOCS_URL) {
                    app.warn(why.to_string(), tx);
                }
            },
        );
        rows.push(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(command.selectable(true).shrink().min_w(0.0).truncate())
                .child(el().grow(1.0))
                .child(docs.build(theme)),
        );
    }
    rows
}

// Rex.

fn rex(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let theme = sheet.theme;
    let agents = &sheet.state.draft.agents;
    let settings = sheet.app.settings();
    let repos = &settings.rex.local_repos;
    let known = |path: &str| repos.iter().find(|repo| repo.path == path);
    let own = agents.repo.as_deref().filter(|own| known(own).is_none());
    let own = own.map(|path| {
        let kept = sheet.board.and_then(|board| board.rex.as_ref());
        let kept = kept.filter(|rex| rex.repo_path == path);
        let folder = path.rsplit('/').find(|part| !part.is_empty());
        let title = kept.map_or(folder.unwrap_or(path), |rex| &rex.repo_title);
        (path.to_owned(), format!("{title} — {}", short(path)))
    });
    let mut options = vec![(String::new(), "Choose…".to_owned())];
    options.extend(own);
    options.extend(
        repos
            .iter()
            .map(|r| (r.path.clone(), format!("{} — {}", r.title, short(&r.path)))),
    );
    let menu = form::Menu {
        key: "rex-repo",
        label: "Rex repository",
        options,
        current: agents.repo.as_deref().unwrap_or_default(),
        width: 280.0,
        enabled: true,
    };
    let choose = |app: &mut AppState, path: &str, tx: &mut Tx| {
        self::agents(app).repo = (!path.is_empty()).then(|| path.to_owned());
        repo_chosen(app, tx);
    };
    let menu = menu.build(sheet.app, theme, layer, choose);
    let add = Button::secondary("Add…")
        .key("add-repo")
        .help("Add local git repository")
        .on_press(|_: &mut AppState, tx| pick_repo(tx));
    let repo = row()
        .center_y()
        .gap(6.0)
        .child(menu)
        .child(add.build(theme));
    let mut rows = vec![form::labelled(theme, "Repo", repo)];
    let error = sheet.state.repo_error.as_deref();
    rows.extend(error.map(|why| form::trouble(theme, why)));
    rows.extend(agents.repo.is_some().then(|| not_a_repo(sheet)).flatten());
    let words = if agents.worktrees {
        "Agents work on a new branch in a new worktree off the base branch."
    } else {
        "Agents work in the repository folder itself without creating a worktree."
    };
    rows.extend(own_worktree(sheet, words, layer));
    if agents.worktrees {
        let uses_clove = agents.repo.as_deref().and_then(known);
        let uses_clove = uses_clove.is_some_and(|repo| repo.uses_clove);
        rows.extend(rex_worktrees(theme, agents, uses_clove));
    }
    rows.extend(moves(theme, agents));
    rows
}

fn rex_worktrees(theme: &Theme, agents: &Agents, uses_clove: bool) -> Vec<El> {
    let label = "Create worktrees with Clove";
    let turn = flip(|a| &mut a.rex_clove);
    let words = if uses_clove {
        "Uses `clove new` directly for fast copy-on-write clones; falls back to `git worktree` if Clove is unavailable."
    } else {
        "Runs `clove new` when the repo is initialized with Clove, otherwise falls back to `git worktree`."
    };
    let mut rows = vec![
        form::toggle(theme, "rex-clove", label, agents.rex_clove, turn),
        form::note(theme, words),
    ];
    if agents.rex_clove {
        let label = "Run repo Clove setup/teardown hooks";
        let turn = flip(|a| &mut a.approves_steps);
        rows.extend([
            form::toggle(theme, "clove-steps", label, agents.approves_steps, turn),
            form::note(
                theme,
                "Off by default (--no-setup/--no-teardown). Turn on only for repos whose clove.toml hooks you trust.",
            ),
        ]);
    }
    let label = "Auto-remove clean worktrees when cards move to Done";
    let turn = flip(|a| &mut a.removes_clean);
    rows.extend([
        form::toggle(theme, "remove-clean", label, agents.removes_clean, turn),
        form::note(
            theme,
            "Off by default. Enforces the 7-rule safety guard (strictly merged PR, clean tree, no live processes, \
             unlocked) and skips multi-pane windows.",
        ),
    ]);
    rows
}

fn pick_repo(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Choose Repository".to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_folder(options, |app: &mut AppState, answer, tx| match answer {
        Ok(Some(folder)) => {
            let outside = Outside::of(app);
            state(app).repo_error = None;
            let asked = state(app).ask();
            app.in_background(
                move || outside.local_repo(&folder),
                move |app, repo, tx| add_repo(app, asked, repo, tx),
                tx,
            );
        }
        Ok(None) => {}
        Err(why) => state(app).repo_error = Some(why.to_string()),
    });
}

/// Remembers the repo for every board and chooses it for this one.
pub(super) fn add_repo(
    app: &mut AppState,
    asked: u64,
    repo: Result<LocalRepo, Refused>,
    tx: &mut Tx,
) {
    if !state(app).is_current(asked) {
        return;
    }
    let repo = match repo {
        Ok(repo) => repo,
        Err(Refused::Because(why)) => {
            state(app).repo_error = Some(why);
            return;
        }
        Err(Refused::DryRun(_)) => return,
    };
    let path = repo.path.clone();
    let mut rex = app.settings().rex.clone();
    rex.local_repos.retain(|known| known.path != repo.path);
    rex.local_repos.push(repo);
    rex.local_repos
        .sort_by_key(|repo| repo.title.to_lowercase());
    app.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    agents(app).repo = Some(path);
    repo_chosen(app, tx);
}
