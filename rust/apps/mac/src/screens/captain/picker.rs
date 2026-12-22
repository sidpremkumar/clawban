//! "Choose a Captain Thread" and "Choose a Rex Captain Pane": one of the user's own threads becomes the board's captain.

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeKind, WorktreeKind};
use clawban_domain::board::workspace::T3Project;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::{Captain, CoordinatorThread};
use clawban_domain::ids::{AgentId, BoardId, ThreadId};
use clawban_engine::command::CoordinatorCommand;
use clawban_integrations::rex::import::{Pane, board_with};
use clawban_integrations::t3::cli::{ThreadListing, ThreadSummary};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, ErrorState, LoadingState, SheetChrome, icons, mono_badge};
use clawban_store::seed::Seed;
use rune::{El, ScrollSpec, Tx, col, el, row};

use crate::shell::state::AppState;
use crate::shell::views;

/// What can be picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Threads(Vec<ThreadSummary>),
    Panes(Vec<Pane>),
}

impl Found {
    fn len(&self) -> usize {
        match self {
            Self::Threads(threads) => threads.len(),
            Self::Panes(panes) => panes.len(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Loading,
    Failed(String),
    Ready(Found),
}

/// The picker while it is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadPicker {
    pub board: BoardId,
    /// Rex's panes rather than T3's threads.
    in_rex: bool,
    /// " in trailhead".
    place: String,
    state: State,
    selected: usize,
}

/// One line of the list.
struct Line {
    title: String,
    detail: String,
    badge: String,
    is_active: bool,
    /// The board that has it already.
    taken: Option<String>,
}

impl ThreadPicker {
    fn lines(&self, app: &AppState) -> Vec<Line> {
        let State::Ready(found) = &self.state else {
            return Vec::new();
        };
        match found {
            Found::Threads(threads) => {
                let now = app.now();
                let line = |thread: &ThreadSummary| Line {
                    title: thread.title.clone(),
                    detail: thread
                        .updated_at
                        .map_or_else(String::new, |at| now.since(at).ago()),
                    badge: thread.status.as_str().to_owned(),
                    is_active: thread.status.is_active(),
                    taken: None,
                };
                threads.iter().map(line).collect()
            }
            Found::Panes(panes) => {
                let view = app.view();
                let work = view.as_ref().map(|view| view.workspace());
                let boards = work.iter().flat_map(|work| work.boards.iter());
                let boards: Vec<_> = boards.cloned().collect();
                let cards = work.iter().flat_map(|work| work.cards.iter());
                let cards: Vec<_> = cards.cloned().collect();
                let line = |pane: &Pane| Line {
                    title: pane.title().to_owned(),
                    detail: format!("{} · {}", pane.session_label, pane.cli.display_name()),
                    badge: pane.block.to_string(),
                    is_active: false,
                    taken: board_with(&pane.session, &pane.block, &boards, &cards)
                        .map(|board| board.name.clone()),
                };
                panes.iter().map(line).collect()
            }
        }
    }

    pub fn view(&self, app: &AppState, theme: &Theme) -> El {
        let p = &theme.p;
        let lines = self.lines(app);
        let can_pick = lines
            .get(self.selected)
            .is_some_and(|line| line.taken.is_none());
        let (title, subtitle, use_it) = if self.in_rex {
            (
                "Choose a Rex Captain Pane",
                format!(
                    "Attach one of your live Rex panes{} as this board's captain.",
                    self.place
                ),
                "Attach Pane",
            )
        } else {
            (
                "Choose a Captain Thread",
                format!(
                    "Make one of your T3 threads{} this board's captain. Newest first.",
                    self.place
                ),
                "Use Thread",
            )
        };
        let primary = Button::primary(use_it)
            .key("use-thread")
            .disabled(!can_pick)
            .on_press(|app: &mut AppState, tx| app.use_picked_thread(tx));
        let cancel = Button::secondary("Cancel")
            .key("cancel-thread")
            .on_press(|app: &mut AppState, _| app.chats_mut().picker = None);
        let body = match &self.state {
            State::Loading => LoadingState::Spinner(
                if self.in_rex {
                    "Inspecting Rex panes…"
                } else {
                    "Loading threads…"
                }
                .into(),
            )
            .build(theme),
            State::Failed(why) => {
                let board = self.board;
                let retry = Button::secondary("Retry")
                    .key("retry-threads")
                    .on_press(move |app: &mut AppState, tx| app.open_thread_picker(board, tx));
                ErrorState::new(why.as_str()).retry(retry).build(theme)
            }
            State::Ready(found) if found.len() == 0 => {
                let words = if self.in_rex {
                    "No active Rex panes found. Start a session in Rex.app first."
                } else {
                    "No threads in this project yet."
                };
                let words = theme.text(words, TypeRole::Body, p.text_dim).wrap();
                el().w_full().h_full().center().padding(16.0).child(words)
            }
            State::Ready(_) => list(theme, &lines, self.selected),
        };
        let sheet = SheetChrome::new(title, primary)
            .icon(&icons::SAILBOAT)
            .subtitle(subtitle)
            .cancel(cancel)
            .build(theme, body);
        let panel = col()
            .key("thread-picker")
            .w_full()
            .max_w(460.0)
            .h(theme.t.scaled(420.0))
            .radius(radius::LG)
            .border(1.0, p.hairline_strong.color())
            .modal(false, |app: &mut AppState| app.chats_mut().picker = None)
            .child(sheet);
        views::over(el().w_full().px(12.0).center().child(panel)).key("thread-picker-over")
    }
}

fn list(theme: &Theme, lines: &[Line], selected: usize) -> El {
    let p = &theme.p;
    let rows = lines.iter().enumerate().map(|(at, line)| {
        let is_on = at == selected && line.taken.is_none();
        let badge = match &line.taken {
            Some(board) => mono_badge(theme, format!("In use · {board}"), Some(p.text_dim)),
            None => mono_badge(theme, line.badge.clone(), line.is_active.then_some(p.blue)),
        };
        let words = col()
            .gap(2.0)
            .min_w(0.0)
            .shrink()
            .child(
                theme
                    .strong(&line.title, TypeRole::Body, p.text)
                    .max_lines(1)
                    .truncate(),
            )
            .child(
                theme
                    .text(&line.detail, TypeRole::Meta, p.text_faint)
                    .max_lines(1),
            );
        let face = views::ring(theme, row())
            .key(format!("thread-{at}"))
            .role("option")
            .label(format!("{}, {}", line.title, line.badge))
            .a11y_selected(is_on)
            .w_full()
            .center_y()
            .gap(8.0)
            .px(10.0)
            .py(7.0)
            .radius(radius::MD)
            .fill(if is_on { p.selection_fill } else { p.card }.color())
            .border(
                1.0,
                if is_on {
                    p.selection_border
                } else {
                    p.hairline
                }
                .color(),
            )
            .child(words)
            .child(el().grow(1.0).min_w(6.0))
            .child(badge.shrink_by(0.0));
        if line.taken.is_some() {
            return face.disabled(true).opacity(0.55);
        }
        face.focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                if let Some(picker) = &mut app.chats_mut().picker {
                    picker.selected = at;
                }
            })
    });
    let rows = col()
        .role("listbox")
        .label("Threads")
        .w_full()
        .gap(4.0)
        .padding(12.0)
        .children(rows);
    el().w_full()
        .h_full()
        .key("threads")
        .scroll(ScrollSpec::default())
        .child(rows)
}

impl AppState {
    /// Lists the threads that can be the board's captain.
    pub fn open_thread_picker(&mut self, board: BoardId, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(on) = view.board(board) else { return };
        let captain = on
            .captain
            .as_ref()
            .map(|captain| captain.thread.effective_runtime());
        let in_rex = on.rex.is_some() || captain == Some(RuntimeKind::Rex);
        let project = on.t3.as_ref().map(|t3| T3Project {
            id: t3.project_id.clone(),
            title: t3.project_title.clone(),
            workspace_root: t3.workspace_root.clone(),
        });
        let place = if in_rex {
            on.rex.as_ref().map(|rex| &rex.repo_title)
        } else {
            on.t3.as_ref().map(|t3| &t3.project_title)
        };
        let mut picker = ThreadPicker {
            board,
            in_rex,
            place: place.map_or_else(String::new, |place| format!(" in {place}")),
            state: State::Loading,
            selected: 0,
        };
        if !in_rex && project.is_none() {
            picker.state = State::Failed("Link the board to a T3 Code project first.".to_owned());
        }
        let is_loading = picker.state == State::Loading;
        self.chats_mut().picker = Some(picker);
        if !is_loading {
            return;
        }
        let Some(lookups) = self.lookups() else {
            return;
        };
        let find = move || match project.filter(|_| !in_rex) {
            Some(project) => listed(lookups.t3_threads(&[project])).map(Found::Threads),
            None => {
                let panes = lookups.rex_panes().map(Found::Panes);
                panes.map_err(|why| why.to_string())
            }
        };
        let found = move |app: &mut Self, found, _: &mut Tx| app.found_threads(board, found);
        self.in_background(find, found, tx);
    }

    fn found_threads(&mut self, board: BoardId, found: Result<Found, String>) {
        let on_other = |picker: &&mut ThreadPicker| picker.board == board;
        let Some(picker) = self.chats_mut().picker.as_mut().filter(on_other) else {
            return;
        };
        picker.state = found.map_or_else(State::Failed, State::Ready);
        let Some(picker) = self.chats().and_then(|chats| chats.picker.clone()) else {
            return;
        };
        let free = picker
            .lines(self)
            .iter()
            .position(|line| line.taken.is_none());
        if let Some(picker) = &mut self.chats_mut().picker {
            picker.selected = free.unwrap_or(0);
        }
    }

    /// The picked thread is the board's captain now. What was being written goes along.
    pub fn use_picked_thread(&mut self, tx: &mut Tx) {
        let Some(picker) = self.chats_mut().picker.take() else {
            return;
        };
        let State::Ready(found) = &picker.state else {
            return;
        };
        let now = self.now();
        let thread = match found {
            Found::Threads(threads) => threads
                .get(picker.selected)
                .map(|thread| CoordinatorThread::new(thread.id.clone(), now)),
            Found::Panes(panes) => panes.get(picker.selected).and_then(|pane| {
                Some(CoordinatorThread {
                    runtime: Some(RuntimeKind::Rex),
                    rex: Some(in_pane(pane)?),
                    ..CoordinatorThread::new(ThreadId::new(format!("rex:{}", pane.block)), now)
                })
            }),
        };
        let Some(thread) = thread else { return };
        let view = self.view();
        let board = view.as_ref().and_then(|view| view.board(picker.board));
        let old = board.and_then(|board| Some(board.captain.as_ref()?.thread.thread_id.clone()));
        if let Some(old) = old.filter(|old| *old != thread.thread_id) {
            self.chats_mut().hand_over(&old, &thread.thread_id);
        }
        let captain = Some(Box::new(Captain { thread }));
        self.apply(CoordinatorCommand::SetCaptain(picker.board, captain), tx);
    }
}

/// A pane as a captain's. `None` when the system has no randomness for its id.
fn in_pane(pane: &Pane) -> Option<RexAgentRef> {
    let id = u128::from_be_bytes(Seed::random().ok()?.bytes());
    Some(RexAgentRef {
        agent_id: AgentId::new(format!("cb_{id:032x}")),
        session_id: pane.session.clone(),
        window_id: pane.window.clone(),
        block_id: pane.block.clone(),
        cli: pane.cli,
        model: None,
        worktree_kind: WorktreeKind::None,
        pane_count: None,
    })
}

/// A project's threads that aren't filed away, or why T3 didn't list them.
fn listed(found: ThreadListing) -> Result<Vec<ThreadSummary>, String> {
    if let Some((_, why)) = found.errors.first() {
        return Err(why.to_string());
    }
    let is_open = |thread: &ThreadSummary| thread.status != AgentStatus::Missing;
    Ok(found.threads.into_iter().filter(is_open).collect())
}

#[cfg(test)]
mod tests {
    use clawban_integrations::t3::cli::CliError;

    use super::*;

    #[test]
    fn a_project_t3_cant_list_says_why() {
        let error = CliError::Failed("No such project.".to_owned());
        let found = ThreadListing {
            threads: Vec::new(),
            errors: vec![("trailhead".to_owned(), error)],
        };
        assert_eq!(listed(found), Err("No such project.".to_owned()));
    }
}
