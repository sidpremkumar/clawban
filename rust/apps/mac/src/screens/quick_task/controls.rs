//! Where the agent works and how: the project or repo, the model, and the switches under them.

use std::rc::Rc;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::RexWorkspace;
use clawban_domain::pr::labels;
use clawban_integrations::process::SystemRunner;
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, Field, PopoverTrigger, icons, mono_badge, popover, rule, segmented};
use rune::{El, Icon, ScrollSpec, Tx, col, el, row};

use super::model;
use super::sources::abbreviated;
use super::state::{NewSession, Picker, Projects};
use crate::shell::state::AppState;
use crate::shell::views::ring;

const LONGEST_LIST: f32 = 260.0;

type OnPick = Rc<dyn Fn(&mut AppState, &mut Tx)>;

/// One line of a [`menu`].
pub struct Choice {
    label: String,
    is_on: bool,
    on_pick: OnPick,
    heading: Option<String>,
}

impl Choice {
    pub fn new(
        label: impl Into<String>,
        is_on: bool,
        on_pick: impl Fn(&mut AppState, &mut Tx) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            is_on,
            on_pick: Rc::new(on_pick),
            heading: None,
        }
    }

    /// The first of a group, which `heading` names.
    pub fn under(mut self, heading: Option<String>) -> Self {
        self.heading = heading;
        self
    }
}

/// A button that shows what is picked and opens the rest.
pub struct Menu<'a> {
    pub picker: Picker,
    /// What VoiceOver calls it; the value follows.
    pub name: &'a str,
    pub icon: Option<&'static Icon>,
    pub value: String,
    /// Nothing is picked, and something has to be.
    pub is_missing: bool,
    pub help: String,
    pub choices: Vec<Choice>,
}

pub fn menu(theme: &Theme, new: &NewSession, menu: Menu<'_>, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let picker = menu.picker;
    let key = format!("pick-{picker:?}").to_lowercase();
    let ink = if menu.is_missing {
        p.amber_text
    } else {
        p.text
    };
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let button = ring(theme, row())
        .key(format!("{key}-button"))
        .role("button")
        .label(format!("{}: {}", menu.name, menu.value))
        .help(menu.help)
        .expanded(new.open == Some(picker))
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| app.toggle_picker(picker))
        .center_y()
        .gap(5.0)
        .px(8.0)
        .py(5.0)
        .max_w(320.0)
        .radius(radius::MD)
        .fill(p.text.faded(0.04))
        .hover_fill(p.text.faded(0.08))
        .border(1.0, p.hairline_strong.color())
        .children(
            menu.icon
                .map(|icon| glyph(theme, icon, TypeRole::Meta, p.text_dim)),
        )
        .child(theme.styled(menu.value, style, ink).truncate())
        .child(glyph(
            theme,
            &icons::CHEVRON_UP_DOWN,
            TypeRole::Micro,
            p.text_faint,
        ));
    let trigger = PopoverTrigger {
        key: &key,
        label: menu.name,
        open: new.open == Some(picker),
        button,
    };
    let choices = menu.choices;
    let list = || {
        let rows = choices.into_iter().enumerate().flat_map(|(at, choice)| {
            let heading = choice.heading.as_ref().map(|heading| {
                theme
                    .text(heading.clone(), TypeRole::Micro, p.text_faint)
                    .key(format!("{key}-heading-{at}"))
                    .role("heading")
                    .px(8.0)
                    .pt(6.0)
                    .pb(2.0)
            });
            [heading, Some(line(theme, &key, at, choice))]
        });
        let rows = col().w_full().padding(4.0).children(rows.flatten());
        col()
            .min_w(180.0)
            .max_w(420.0)
            .max_h(LONGEST_LIST)
            .scroll(ScrollSpec::default())
            .child(rows)
    };
    let close = |app: &mut AppState, _: &mut Tx| app.close_picker();
    popover(theme, trigger, list, close, layer)
}

fn line(theme: &Theme, key: &str, at: usize, choice: Choice) -> El {
    let p = &theme.p;
    let on_pick = choice.on_pick;
    let mark = el().w(12.0).shrink_by(0.0).children(
        choice
            .is_on
            .then(|| glyph(theme, &icons::CHECKMARK, TypeRole::Micro, p.text)),
    );
    ring(theme, row())
        .key(format!("{key}-{at}"))
        .role("menuitemradio")
        .label(choice.label.clone())
        .checked(choice.is_on)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| on_pick(app, tx))
        .w_full()
        .center_y()
        .gap(6.0)
        .px(8.0)
        .py(5.0)
        .radius(radius::SM)
        .hover_fill(p.card_hover.color())
        .child(mark)
        .child(theme.text(choice.label, TypeRole::Body, p.text).truncate())
}

pub fn toggle(
    theme: &Theme,
    key: &str,
    label: String,
    is_on: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let words = theme.text(label.clone(), TypeRole::Body, theme.p.text);
    checkbox(theme, key, (label, words), is_on, on_press)
        .self_start()
        .max_w_full()
}

/// A box to check: what it is called, and the words beside it.
pub fn checkbox(
    theme: &Theme,
    key: &str,
    (label, words): (String, El),
    is_on: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let p = &theme.p;
    let icon = if is_on {
        glyph(theme, &icons::CHECK_SQUARE_FILL, TypeRole::Body, p.accent)
    } else {
        glyph(theme, &icons::SQUARE, TypeRole::Body, p.text_dim)
    };
    ring(theme, row())
        .key(key)
        .role("checkbox")
        .label(label)
        .checked(is_on)
        .focusable(true)
        .on_press(on_press)
        .center_y()
        .gap(6.0)
        .radius(radius::SM)
        .child(icon)
        .child(words.truncate())
}

fn labelled(theme: &Theme, label: &str, controls: Vec<El>) -> El {
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            theme
                .text(label, TypeRole::Meta, theme.p.text_dim)
                .w(theme.t.scaled(44.0))
                .shrink_by(0.0),
        )
        .children(controls)
}

/// T3 or Rex, where the user has both and the board doesn't say.
pub fn runtime(app: &AppState, theme: &Theme, new: &NewSession) -> Option<El> {
    let view = app.view()?;
    let board = view.board(new.board?)?;
    let has_both = app.settings().rex.enabled && new.projects != Projects::NoT3;
    let is_open = board.t3.is_none() && board.rex.is_none();
    (has_both && is_open).then(|| {
        let at = usize::from(new.runtime == RuntimeKind::Rex);
        let pick = |app: &mut AppState, at, tx: &mut Tx| {
            let runtime = if at == 1 {
                RuntimeKind::Rex
            } else {
                RuntimeKind::T3
            };
            app.pick_runtime(runtime, tx);
        };
        row().child(segmented(
            theme,
            "Session runtime",
            &["T3 Code", "Rex"],
            at,
            pick,
        ))
    })
}

/// What the session will be, and what changes it.
pub fn panel(app: &AppState, theme: &Theme, new: &NewSession, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let is_rex = new.runtime == RuntimeKind::Rex;
    let place = if is_rex {
        new.rex.as_ref().map(|rex| rex.repo_title.clone())
    } else {
        new.t3.as_ref().map(|t3| t3.project_title.clone())
    };
    let tint = place.is_none().then_some(p.amber_text);
    let nowhere = if is_rex { "no repo" } else { "no project" };
    let base = new.base_branch();
    let folder = if new.worktree {
        format!("worktree:{base}")
    } else {
        "in-place".to_owned()
    };
    let captain = if new.hands_off {
        "hands-off"
    } else {
        "captain-managed"
    };
    let skills = new.skills.len();
    let rail = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(mono_badge(
            theme,
            place.unwrap_or_else(|| nowhere.to_owned()),
            tint,
        ))
        .child(mono_badge(theme, folder, None))
        .child(mono_badge(theme, captain, None))
        .child(el().grow(1.0))
        .children(
            (skills > 0)
                .then(|| theme.text(format!("/ · {skills} skills"), TypeRole::Mono, p.text_faint)),
        );
    let place = if is_rex {
        rex(app, theme, new, layer)
    } else {
        t3(app, theme, new, layer)
    };
    let view = app.view();
    let board = new.board.and_then(|id| view.as_ref()?.board(id));
    let ticket = board.filter(|board| board.linear.is_some()).map(|board| {
        let is_on = new.ticket.unwrap_or(board.create_ticket_for_sessions);
        toggle(
            theme,
            "session-ticket",
            "Create Linear ticket".to_owned(),
            is_on,
            move |app: &mut AppState, _| app.new_session_mut().ticket = Some(!is_on),
        )
        .help(if is_on {
            "The card becomes a Linear issue on the next sync"
        } else {
            "The card stays on this board and never syncs to Linear (you can create the ticket later)"
        })
    });
    let switches = col()
        .w_full()
        .gap(6.0)
        .child(toggle(
            theme,
            "session-worktree",
            format!("Work in a new worktree off {base}"),
            new.worktree,
            |app: &mut AppState, _| {
                let new = app.new_session_mut();
                new.worktree = !new.worktree;
            },
        ))
        .child(toggle(
            theme,
            "session-hands-off",
            "Captain hands-off — the board's captain leaves this card alone".to_owned(),
            new.hands_off,
            |app: &mut AppState, _| {
                let new = app.new_session_mut();
                new.hands_off = !new.hands_off;
            },
        ))
        .children(ticket);
    col()
        .w_full()
        .shrink_by(0.0)
        .gap(10.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.hairline.color())
        .child(rail)
        .child(rule(theme))
        .child(place)
        .child(rule(theme))
        .child(switches)
}

fn t3(app: &AppState, theme: &Theme, new: &NewSession, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let home = SystemRunner::new().home().to_owned();
    let picked = new.t3.as_ref();
    let choices = new.projects.all().iter().map(|project| {
        let says = format!(
            "{} — {}",
            project.title,
            abbreviated(&project.workspace_root, &home)
        );
        let is_on = picked.is_some_and(|t3| t3.project_id == project.id);
        let project = project.clone();
        Choice::new(says, is_on, move |app: &mut AppState, tx| {
            app.pick_project(&project, tx);
        })
    });
    let project = Menu {
        picker: Picker::Project,
        name: "T3 project",
        icon: Some(&icons::CODE),
        value: picked
            .map_or("Choose a project…", |t3| &t3.project_title)
            .to_owned(),
        is_missing: picked.is_none(),
        help: "The T3 Code project the agent works in".to_owned(),
        choices: choices.collect(),
    };
    let view = app.view();
    let board = new.board.and_then(|id| view.as_ref()?.board(id));
    let prefix = board.map(|board| {
        mono_badge(theme, format!("[{}]", board.name), None)
            .help("New threads are titled with the board so they stand out in T3 Code")
    });
    let trouble = match &new.projects {
        Projects::Loading => {
            return row()
                .role("status")
                .center_y()
                .gap(7.0)
                .py(6.0)
                .child(spinner(p.text_dim.color(), theme.t.scaled(11.0), 1.5))
                .child(theme.text("Reading T3 Code's projects…", TypeRole::Body, p.text_dim));
        }
        Projects::Found(projects) if projects.is_empty() => {
            Some("No T3 Code projects found. Add the repo in T3 Code first.".to_owned())
        }
        Projects::Found(_) => None,
        Projects::NoT3 => Some(
            "T3 Code's CLI isn't installed (~/.t3/bin/t3). Open T3 Code once to install it."
                .to_owned(),
        ),
        Projects::Failed(why) => Some(format!("Couldn't read T3 Code's projects: {why}")),
    };
    let mut line = vec![menu(theme, new, project, layer), el().grow(1.0)];
    line.extend(prefix);
    let models = model::controls(theme, new, layer);
    col()
        .w_full()
        .gap(8.0)
        .child(labelled(theme, "Project", line))
        .children(models.map(|models| labelled(theme, "Model", models)))
        .children(trouble.map(|says| {
            theme
                .text(says, TypeRole::Meta, p.amber_text)
                .role("status")
                .wrap()
        }))
}

fn rex(app: &AppState, theme: &Theme, new: &NewSession, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let home = SystemRunner::new().home().to_owned();
    let picked = new.rex.as_ref();
    let settings = app.settings();
    let choices = settings.rex.local_repos.iter().map(|repo| {
        let says = format!("{} — {}", repo.title, abbreviated(&repo.path, &home));
        let is_on = picked.is_some_and(|rex| rex.repo_path == repo.path);
        let repo = RexWorkspace {
            repo_title: repo.title.clone(),
            base_branch: repo.default_branch.clone(),
            use_clove: repo.uses_clove,
            ..RexWorkspace::new(repo.path.clone())
        };
        Choice::new(says, is_on, move |app: &mut AppState, tx| {
            app.pick_repo(repo.clone(), tx);
        })
    });
    let repo = Menu {
        picker: Picker::Repo,
        name: "Rex repository",
        icon: Some(&icons::TERMINAL),
        value: picked
            .map_or("Choose a repo…", |rex| &rex.repo_title)
            .to_owned(),
        is_missing: picked.is_none(),
        help: "The repo the agent works in".to_owned(),
        choices: choices.collect(),
    };
    let choose = Button::secondary("Choose folder…")
        .key("session-folder")
        .on_press(|app: &mut AppState, tx| app.choose_repo_folder(tx))
        .build(theme);
    let clis = [RexCli::Claude, RexCli::Codex, RexCli::Agy];
    let at = clis.iter().position(|cli| *cli == new.cli).unwrap_or(0);
    let cli = segmented(
        theme,
        "Rex CLI provider",
        &clis.map(RexCli::display_name),
        at,
        move |app: &mut AppState, at, _| app.new_session_mut().cli = clis[at],
    );
    let is_good = new.has_good_rex_model();
    let slug = Field::new("Optional Rex model slug", &new.rex_model)
        .placeholder("Model slug (optional)")
        .key("session-rex-model")
        .invalid(!is_good)
        .on_edit(|app: &mut AppState| &mut app.new_session_mut().rex_model)
        .build(theme);
    let bad = "Invalid model slug. Allowed: letters, digits, ., _, :, /, - (max 80 chars).";
    let error = |says: String| {
        theme
            .text(says, TypeRole::Meta, p.red_text)
            .role("alert")
            .wrap()
    };
    col()
        .w_full()
        .gap(8.0)
        .child(labelled(
            theme,
            "Repo",
            vec![menu(theme, new, repo, layer), choose],
        ))
        .children(new.rex_error.clone().map(error))
        .child(labelled(theme, "CLI", vec![cli]))
        .child(labelled(
            theme,
            "Model",
            vec![el().grow(1.0).min_w(0.0).child(slug)],
        ))
        .children((!is_good).then(|| error(bad.to_owned())))
}

/// "PR labels": what the agent's pull requests get. The board's, unless changed here.
pub fn labels(app: &AppState, theme: &Theme, new: &NewSession) -> El {
    let p = &theme.p;
    let view = app.view();
    let board = new.board.and_then(|id| view.as_ref()?.board(id));
    let of_board = board.map(|b| b.pr_labels.clone()).unwrap_or_default();
    let names = new.labels.clone().unwrap_or_else(|| of_board.clone());
    let title = if new.labels.is_some() {
        "PR labels · for this session"
    } else {
        "PR labels"
    };
    let summary = match names.is_empty() {
        true if new.labels.is_some() => Some("none".to_owned()),
        true => None,
        false => Some(names.join(", ")),
    };
    let chevron = if new.shows_labels {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let head = ring(theme, row())
        .key("session-labels")
        .role("button")
        .label(title)
        .expanded(new.shows_labels)
        .focusable(true)
        .press_on_return()
        .on_press(|app: &mut AppState, _: &mut Tx| {
            let new = app.new_session_mut();
            new.shows_labels = !new.shows_labels;
        })
        .self_start()
        .max_w_full()
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .child(glyph(theme, chevron, TypeRole::Micro, p.text_dim))
        .child(theme.text(title, TypeRole::Meta, p.text_dim))
        .children(
            summary
                .filter(|_| !new.shows_labels)
                .map(|says| theme.text(says, TypeRole::Meta, p.text_faint).truncate()),
        );
    let column = col().w_full().shrink_by(0.0).gap(6.0).child(head);
    if !new.shows_labels {
        return column;
    }
    let all = labels::normalize(of_board.iter().chain(&names));
    let switches = all.iter().enumerate().map(|(at, name)| {
        let is_on = labels::is_picked(name, &names);
        let next = labels::override_for(&labels::with(&names, name, !is_on), &of_board);
        toggle(
            theme,
            &format!("session-label-{at}"),
            name.clone(),
            is_on,
            move |app: &mut AppState, _| app.new_session_mut().labels.clone_from(&next),
        )
    });
    let (before, board_labels) = (names.clone(), of_board.clone());
    let field = Field::new("Add a PR label", &new.label_name)
        .placeholder("Add a label")
        .key("session-label-name")
        .on_edit(|app: &mut AppState| &mut app.new_session_mut().label_name)
        .on_submit(move |app: &mut AppState, _| {
            let new = app.new_session_mut();
            let name = std::mem::take(&mut new.label_name.text);
            if !name.trim().is_empty() {
                let next = labels::with(&before, name.trim(), true);
                new.labels = labels::override_for(&next, &board_labels);
            }
        })
        .build(theme);
    column.children(switches).child(field)
}
