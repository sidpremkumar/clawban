//! A pane that runs in Rex already, as a hands-off card. Before Rex is turned on, the sheet offers that first.

use std::collections::BTreeMap;
use std::sync::Arc;

use clawban_domain::agent_runtime::{RexAgentRef, WorktreeKind};
use clawban_domain::board::Board;
use clawban_domain::ids::{AgentId, RexBlockId, RexSessionId};
use clawban_engine::command::{RexSession, SessionCommand, SessionOptions, SettingsCommand};
use clawban_engine::query::View;
use clawban_integrations::rex::cli_name;
use clawban_integrations::rex::import::{Pane, board_with};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{
    Button, Chip, ErrorState, Field, LoadingState, SheetChrome, icons, mono_badge,
};
use rune::{El, TextEdit, Tx, col, el, row};

use super::{change, footnote, list, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::kept::{Kept, Same};
use crate::shell::route::ImportSource;
use crate::shell::state::AppState;

#[derive(Default)]
pub enum Found {
    #[default]
    Loading,
    Failed(Refused),
    Panes(Arc<Vec<Pane>>),
}

type PaneId = (RexSessionId, RexBlockId);

/// The boards and cards, and what Rex listed.
type TakenFrom = (Same<View>, Same<Vec<Pane>>);

#[derive(Default)]
pub struct Panes {
    pub query: TextEdit,
    pub found: Found,
    pub highlighted: Option<PaneId>,
    pub error: Option<String>,
    pub ticket: Option<bool>,
    /// Rex was off when the sheet opened, so it's about turning it on as well.
    pub onboarding: bool,
    /// Which of all the panes are on a board, by the boards and cards and what Rex listed.
    taken: Kept<TakenFrom, BTreeMap<PaneId, String>>,
}

fn id(pane: &Pane) -> PaneId {
    (pane.session.clone(), pane.block.clone())
}

fn panes(app: &mut AppState) -> &mut Panes {
    &mut state(app).rex
}

pub fn load(app: &mut AppState, tx: &mut Tx) {
    let is_off = !app.settings().rex.enabled;
    panes(app).onboarding = is_off;
    refresh(app, tx);
}

fn refresh(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let asked = state(app).ask();
    panes(app).found = Found::Loading;
    app.in_background(
        move || outside.panes(),
        move |app, found, _| {
            if state(app).is_current(asked) {
                panes(app).found = match found {
                    Ok(found) => Found::Panes(Arc::new(found)),
                    Err(why) => Found::Failed(why),
                };
            }
        },
        tx,
    );
}

impl Panes {
    const fn listed(&self) -> Option<&Arc<Vec<Pane>>> {
        match &self.found {
            Found::Panes(found) => Some(found),
            _ => None,
        }
    }

    /// How often it was worked out which are on a board.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.taken.count()
    }

    fn shown(&self) -> Vec<&Pane> {
        let Some(found) = self.listed() else {
            return Vec::new();
        };
        let query = &self.query.text;
        found.iter().filter(|pane| pane.matches(query)).collect()
    }

    fn current(&self, shown: &[&Pane]) -> Option<usize> {
        let highlighted = self.highlighted.as_ref();
        let at = shown.iter().position(|p| Some(&id(p)) == highlighted);
        at.or((!shown.is_empty()).then_some(0))
    }
}

/// Those of the panes that are on a board already, as a card's agent or a coordinator, with the board's name.
fn taken<'a>(view: &View, panes: impl IntoIterator<Item = &'a Pane>) -> BTreeMap<PaneId, String> {
    let boards = view.boards();
    let cards: Vec<_> = view.all_cards().iter().collect();
    let on_a_board = panes.into_iter().filter_map(|pane| {
        let (boards, cards) = (boards.iter().copied(), cards.iter().copied());
        let board = board_with(&pane.session, &pane.block, boards, cards)?;
        Some((id(pane), board.name.clone()))
    });
    on_a_board.collect()
}

fn step(app: &mut AppState, step: isize, tx: &mut Tx) {
    let panes = panes(app);
    let shown = panes.shown();
    let Some(to) = list::moved(shown.len(), panes.current(&shown), step) else {
        return;
    };
    let to = id(shown[to]);
    tx.scroll_into_view(row_key(&to));
    panes.highlighted = Some(to);
}

fn pick_current(app: &mut AppState, tx: &mut Tx) {
    let panes = panes(app);
    let shown = panes.shown();
    let current = panes.current(&shown).map(|at| shown[at].clone());
    if let Some(pane) = current {
        import(app, pane, tx);
    }
}

/// Turns Rex on, leaving its other settings alone.
fn enable(app: &mut AppState, tx: &mut Tx) {
    let mut rex = app.settings().rex.clone();
    if !rex.enabled {
        rex.enabled = true;
        app.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    }
}

fn import(app: &mut AppState, pane: Pane, tx: &mut Tx) {
    if app
        .view()
        .is_none_or(|view| !taken(&view, [&pane]).is_empty())
    {
        return;
    }
    // A sheet that isn't about a board on show uses "Rex Sessions".
    let board = super::board(app).filter(|_| !panes(app).onboarding);
    let ticket = panes(app).ticket;
    enable(app, tx);
    let session = RexSession {
        title: pane.title().to_owned(),
        pane: RexAgentRef {
            // The engine makes one up.
            agent_id: AgentId::new(String::new()),
            session_id: pane.session,
            window_id: pane.window,
            block_id: pane.block,
            cli: pane.cli,
            model: None,
            worktree_kind: WorktreeKind::None,
            pane_count: None,
        },
        repo_path: pane.cwd,
        board,
        options: SessionOptions {
            column: super::column(app),
            create_ticket: ticket,
        },
    };
    let import = SessionCommand::ImportRex(Box::new(session));
    let remember = board.and_then(|board| super::remember_ticket(board, ticket));
    let done = change(app, import.into(), tx).and_then(|_| match remember {
        Some(remember) => change(app, remember, tx).map(|_| ()),
        None => Ok(()),
    });
    match done {
        Ok(()) => app.sheet = None,
        Err(why) => panes(app).error = Some(why),
    }
}

fn row_key((session, block): &PaneId) -> String {
    format!("pane-{session}-{block}")
}

pub fn view(app: &AppState, theme: &Theme, panes: &Panes, board: Option<&Board>) -> El {
    let shown = panes.shown();
    let current = panes.current(&shown);
    let taken = app.view().zip(panes.listed()).map(|(view, all)| {
        let from = (Same::of(&view), Same::of(all));
        panes.taken.get(from, |_| taken(&view, all.iter()))
    });
    let none = BTreeMap::new();
    let taken = taken.as_deref().unwrap_or(&none);
    let is_free = current.is_some_and(|at| !taken.contains_key(&id(shown[at])));
    let primary = Button::primary("Import Pane")
        .key("import")
        .disabled(!is_free)
        .on_press(pick_current);
    let (title, subtitle) = if panes.onboarding {
        (
            "Use Rex Runtime",
            "Enable Rex Runtime to launch and track Claude Code, Codex, and Antigravity panes. Import any active \
             Rex panes below as hands-off cards.",
        )
    } else {
        (
            "Import Rex Session",
            "Import an active Rex pane as a hands-off card so you can track its status and PRs on this board.",
        )
    };
    let cancel = if panes.onboarding { "Done" } else { "Cancel" };
    let cancel = Button::secondary(cancel)
        .key("close-sheet")
        .on_press(|app: &mut AppState, _| app.sheet = None);
    let chrome = SheetChrome::new(title, primary)
        .icon(&icons::TERMINAL)
        .subtitle(subtitle)
        .footer(footnote(theme, "↑/↓ select · ↩ import · esc close"))
        .cancel(cancel);
    let chrome = match super::sources(app, theme, ImportSource::Rex) {
        Some(sources) if !panes.onboarding => chrome.accessory(sources),
        _ => chrome,
    };
    let toggle = super::ticket_toggle(
        theme,
        board.filter(|_| !panes.onboarding),
        panes.ticket,
        |state, on| state.rex.ticket = Some(on),
    );
    let offer = panes.onboarding && !app.settings().rex.enabled;
    let body = col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .children(offer.then(|| turn_on(theme)))
        .child(filter(theme, panes))
        .child(form::on_new(&panes.query.text, |app, _| {
            start_at_the_top(app)
        }))
        .child(content(theme, panes, taken, (&shown, current)))
        .children(toggle)
        .children(panes.error.as_ref().map(|why| {
            form::marked(
                theme,
                icons::named("exclamationmark.octagon.fill"),
                why,
                theme.p.red_text,
            )
            .role("alert")
        }))
        .on_key_preview(|app: &mut AppState, event, tx| {
            let by = list::step(event);
            if let Some(by) = by {
                step(app, by, tx);
            }
            by.is_some()
        });
    chrome.build(theme, body)
}

fn turn_on(theme: &Theme) -> El {
    let words = "Enabling Rex Runtime keeps all T3 boards untouched and lets you link boards to local git repos.";
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(theme.p.column.color())
        .border(1.0, theme.p.hairline_strong.color())
        .child(icons::glyph(
            theme,
            icons::named("sparkles"),
            TypeRole::Body,
            theme.p.accent,
        ))
        .child(form::note(theme, words).shrink())
        .child(
            Button::secondary("Enable Rex Runtime")
                .key("enable-rex")
                .tint(theme.p.accent)
                .on_press(enable)
                .build(theme)
                .shrink_by(0.0),
        )
}

fn filter(theme: &Theme, panes: &Panes) -> El {
    let field = Field::new("Filter Rex sessions", &panes.query)
        .placeholder("Filter Rex sessions, panes, CLI, or folder…")
        .key("import-query")
        .autofocus()
        .on_edit(|app: &mut AppState| &mut state(app).rex.query)
        .on_submit(pick_current)
        .build(theme);
    let again = Button::icon(icons::named("arrow.clockwise"), "Refresh Rex sessions")
        .key("refresh")
        .disabled(matches!(panes.found, Found::Loading))
        .on_press(refresh);
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(el().grow(1.0).min_w(0.0).child(field))
        .child(again.build(theme))
}

/// Typing starts at the first match again.
fn start_at_the_top(app: &mut AppState) {
    panes(app).highlighted = None;
}

fn content(
    theme: &Theme,
    panes: &Panes,
    taken: &BTreeMap<PaneId, String>,
    (shown, current): (&[&Pane], Option<usize>),
) -> El {
    let middle = |words: &str| {
        let words = theme
            .text(words, TypeRole::Meta, theme.p.text_dim)
            .wrap()
            .role("status");
        col().w_full().grow(1.0).center().child(words)
    };
    match &panes.found {
        Found::Loading => {
            LoadingState::Spinner("Inspecting active Rex sessions…".to_owned()).build(theme)
        }
        Found::Failed(why) => {
            let retry = Button::secondary("Retry").key("retry").on_press(refresh);
            ErrorState::new("Rex didn't list its sessions")
                .reason(why.words())
                .retry(retry)
                .build(theme)
        }
        Found::Panes(all) if all.is_empty() => {
            middle("No active Rex panes found. Start a session in Rex.app and click Refresh.")
        }
        Found::Panes(_) if shown.is_empty() => {
            middle(&format!("No Rex panes match \"{}\".", panes.query.text))
        }
        Found::Panes(_) => {
            let row = |(at, pane): (usize, &&Pane)| {
                let on = taken.get(&id(pane)).map(String::as_str);
                pane_row(theme, pane, on, current == Some(at))
            };
            list::choices(shown.iter().enumerate().map(row))
        }
    }
}

fn pane_row(theme: &Theme, pane: &Pane, on: Option<&str>, is_highlighted: bool) -> El {
    let p = &theme.p;
    let weight = if is_highlighted { 600.0 } else { 500.0 };
    let ink = if on.is_none() { p.text } else { p.text_dim };
    let style = theme.t.font_weight(TypeRole::Body, weight);
    let name = theme.styled(pane.title(), style, ink).truncate().shrink();
    let folder = pane.cwd.as_deref().filter(|c| !c.is_empty());
    let place = match folder {
        Some(folder) => format!("{} · {folder}", pane.session_label),
        None => pane.session_label.clone(),
    };
    let words = col()
        .gap(2.0)
        .min_w(0.0)
        .shrink()
        .child(
            row()
                .gap(6.0)
                .center_y()
                .min_w(0.0)
                .child(name)
                .child(mono_badge(theme, cli_name(pane.cli), None)),
        )
        .child(
            theme
                .text(place, TypeRole::Meta, p.text_faint)
                .truncate_middle(),
        );
    // Its first characters tell it apart; the whole of it is in the tooltip.
    let block: String = pane.block.as_str().chars().take(14).collect();
    let mark = match &on {
        Some(on) => Chip::new(format!("On {on}")).tint(p.text_dim).build(theme),
        None => mono_badge(theme, block, None).help(pane.block.as_str()),
    };
    let (title, session) = (pane.title(), &pane.session_label);
    let value = match &on {
        Some(on) => format!("On {on}"),
        None => "Available to import".to_owned(),
    };
    let label = format!(
        "{title}, {}, session {session}, {value}",
        pane.cli.display_name()
    );
    let parts = [
        icons::glyph(theme, &icons::TERMINAL, TypeRole::Body, p.text_dim),
        words,
        el().grow(1.0).min_w(4.0),
        mark.shrink_by(0.0),
    ];
    let pane_ = pane.clone();
    let is_free = on.is_none();
    let press = move |app: &mut AppState, tx: &mut Tx| {
        let highlighted = panes(app).highlighted.as_ref() == Some(&id(&pane_));
        if is_free && (highlighted || tx.press_point().is_none()) {
            import(app, pane_.clone(), tx);
        } else {
            panes(app).highlighted = Some(id(&pane_));
        }
    };
    list::choice_of(theme, row_key(&id(pane)), is_highlighted, parts)
        .label(label)
        .on_press(press)
}
