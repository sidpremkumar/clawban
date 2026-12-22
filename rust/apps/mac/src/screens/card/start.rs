//! Starting an agent for a card that has none.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::CardId;
use clawban_engine::monitor::start::StartOptions;
use clawban_kit::effects::spinner;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Field};
use rune::{El, Tx, row};
use rune_kit::Checkbox;

use super::Shown;
use super::cta::PrimaryCta;
use super::found::reads;
use super::from_ticket::NOT_CONNECTED;
use super::parts::{key, note};
use super::state::Start;
use super::{model, place};
use crate::shell::state::AppState;

const NO_T3: &str = "T3 Code isn't installed (~/.t3/bin/t3).";

/// What the block is drawn from.
struct Block<'a> {
    shown: &'a Shown<'a>,
    start: &'a Start,
    is_rex: bool,
    has_place: bool,
    /// The ticket that is the prompt.
    ticket: Option<&'a str>,
    is_busy: bool,
}

pub fn view(shown: &Shown<'_>) -> Vec<El> {
    let (app, theme, id) = (shown.app, shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let workspace = &shown.detail.workspace;
    let untouched = Start::default();
    let start = app.card_panel(id).map_or(&untouched, |panel| &panel.start);
    let is_rex = shown.runtime == RuntimeKind::Rex;
    let issue = shown.detail.card.linear_issue();
    let is_starting = app.agents().is_some_and(|a| a.starting.contains(&id));
    let block = Block {
        shown,
        start,
        is_rex,
        has_place: if is_rex {
            workspace.rex.is_some()
        } else {
            workspace.t3.is_some()
        },
        ticket: issue
            .filter(|_| !start.skips_ticket)
            .map(|issue| issue.identifier.as_str()),
        is_busy: is_starting || start.is_fetching,
    };
    let mut blocks = vec![reads(shown)];
    let (_, asks) = place::runtime(app, id, workspace);
    blocks.extend(asks.then(|| place::runtimes(shown)));
    let has_t3 = start.found.as_ref().is_none_or(|found| found.has_t3);
    if !is_rex && !block.has_place && !has_t3 {
        blocks.push(theme.text(NO_T3, TypeRole::Meta, p.text_dim).wrap());
        return blocks;
    }
    if !block.has_place {
        blocks.push(if is_rex {
            place::repo_button(shown)
        } else {
            place::project_button(shown)
        });
    }
    if let Some(why) = start.repo_error.as_ref().filter(|_| is_rex) {
        blocks.push(
            theme
                .text(why, TypeRole::Meta, p.red_text)
                .wrap()
                .role("alert"),
        );
    }
    if block.is_busy {
        let says = match (issue, is_rex) {
            (Some(issue), _) if start.is_fetching => format!("Fetching {}…", issue.identifier),
            (_, true) => "Starting Rex pane…".to_owned(),
            (_, false) => "Starting thread…".to_owned(),
        };
        blocks.push(
            row()
                .role("status")
                .center_y()
                .gap(6.0)
                .child(spinner(p.indigo.color(), theme.t.scaled(11.0), 1.5))
                .child(theme.text(says, TypeRole::Meta, p.text_dim)),
        );
    } else {
        blocks.push(buttons(&block));
    }
    if start.options_open {
        blocks.extend(options(&block));
    }
    let failed = start.ticket_error.as_ref();
    blocks.extend(
        failed.map(|why| note(theme, &icons::WARNING_FILL, why, p.amber_text).role("alert")),
    );
    blocks
}

fn options(block: &Block<'_>) -> Vec<El> {
    let (shown, start) = (block.shown, block.start);
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let workspace = &shown.detail.workspace;
    let (base, own_folder) = match (block.is_rex, workspace.rex, workspace.t3) {
        (true, Some(rex), _) => (rex.base_branch.as_str(), rex.project_folder),
        (false, _, Some(t3)) => (t3.base_branch.as_str(), t3.project_folder),
        _ => ("main", false),
    };
    let is_on = start.worktree.unwrap_or(!own_folder);
    let can_start = block.can_start();
    let mut blocks = Vec::new();
    if !block.is_rex {
        blocks.extend(model::view(shown, start));
    }
    blocks.push(
        Field::new("Extra instructions", &start.extra)
            .key(key("extra", id))
            .placeholder("Extra instructions (optional)")
            .lines(1, 4)
            .on_edit(move |app: &mut AppState| &mut app.card_panel_mut(id).start.extra)
            .on_submit(move |app: &mut AppState, tx: &mut Tx| {
                if can_start {
                    app.start_from_panel(id, tx);
                }
            })
            .build(theme),
    );
    blocks.push(
        Checkbox::new(is_on)
            .label(format!("New worktree off {base}"))
            .on_toggle(move |app: &mut AppState| {
                app.card_panel_mut(id).start.worktree = Some(!is_on);
            })
            .build(&theme.kit)
            .key(key("worktree", id)),
    );
    if shown.detail.card.linear_issue().is_some() {
        blocks.push(
            Checkbox::new(!start.skips_ticket)
                .label("Linear ticket as the prompt")
                .on_toggle(move |app: &mut AppState| {
                    let start = &mut app.card_panel_mut(id).start;
                    if !start.is_fetching {
                        start.skips_ticket = !start.skips_ticket;
                    }
                })
                .build(&theme.kit)
                .key(key("ticket-prompt", id)),
        );
    }
    blocks
}

impl Block<'_> {
    /// The ticket is to be the prompt and can't be read. Until it is known, Start may be pressed and says so.
    fn lacks_linear(&self) -> bool {
        let found = self.start.found.as_ref();
        self.ticket.is_some() && found.is_some_and(|found| !found.has_linear)
    }

    fn can_start(&self) -> bool {
        self.has_place && !self.is_busy && !self.lacks_linear()
    }
}

fn buttons(block: &Block<'_>) -> El {
    let shown = block.shown;
    let (theme, id, is_rex) = (shown.theme, shown.detail.card.id, block.is_rex);
    let label = if is_rex {
        "Start in Rex"
    } else {
        "Start agent"
    };
    let help = match (is_rex, block.has_place, block.ticket.is_some()) {
        (true, false, _) => "Pick a local git repository first.",
        (false, false, _) => "Pick a T3 Code project first.",
        _ if block.lacks_linear() => NOT_CONNECTED,
        (true, true, true) => "Starts a Rex pane with the Linear ticket as the prompt.",
        (false, true, true) => "Starts a thread with the Linear ticket as the prompt.",
        (true, true, false) => "Starts a Rex pane with the card as the prompt.",
        (false, true, false) => "Starts a thread with the card as the prompt.",
    };
    let start = Button::primary(label)
        .leading(&icons::PLAY)
        .key(shown.button_key("start", PrimaryCta::Start(shown.runtime)))
        .help(help)
        .disabled(!block.can_start())
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.start_from_panel(id, tx));
    let start = start.build(theme).grow(1.0);
    let options = Button::icon(&icons::SLIDERS, "Start options")
        .key(key("start-options", id))
        .help("Start options")
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let start = &mut app.card_panel_mut(id).start;
            start.options_open = !start.options_open;
        });
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(if is_rex {
            start.label("Start agent in Rex")
        } else {
            start
        })
        .child(options.build(theme).expanded(block.start.options_open))
}

impl AppState {
    fn start_from_panel(&mut self, id: CardId, tx: &mut Tx) {
        // The agent is told what the card says.
        self.save_card_text(tx);
        let start = self.card_panel(id).map(|panel| &panel.start);
        let skips_ticket = start.is_some_and(|start| start.skips_ticket);
        let options = start.map_or_else(StartOptions::default, |start| StartOptions {
            extra: start.extra.text.to_string(),
            worktree: start.worktree,
            model: start.model.as_ref().map(|picked| picked.model.clone()),
            options: start
                .model
                .as_ref()
                .map_or_else(Vec::new, |picked| picked.options.clone()),
            ..StartOptions::default()
        });
        let view = self.view();
        let card = view.as_ref().and_then(|view| view.card(id));
        let has_ticket = card.is_some_and(|card| card.linear_issue().is_some());
        if has_ticket && !skips_ticket {
            self.start_from_ticket(id, options, tx);
        } else {
            self.start_agent(id, options, tx);
        }
    }
}
