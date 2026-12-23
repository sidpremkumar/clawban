//! The panel's bar: the tabs and what can be done with the captain, or whose agent's chat is on show.

use clawban_domain::board::{Board, link::DeepLink};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::obligations::{self, ObligationKind as Owed};
use clawban_domain::ids::{CardId, ThreadId};
use clawban_domain::yard;
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::query::View;
use clawban_integrations::t3::transcript::RunState;
use clawban_kit::board::{Obligation, ObligationKind, Obligations};
use clawban_kit::effects::{pulse_dot, spinner};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Pill, rule, segmented, status_dot, workspace_header};
use clawban_store::settings::ui_state::PanelTab;
use rune::{El, HasPopup, Tx, col, el, row};

use super::chats::Chats;
use super::pressure;
use super::subject::{self, Subject, Who};
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::shell::{open, views};

/// The slim line under the bar.
const STATUS_LINE: f32 = 24.0;

/// Whether the slim line under the bar shows. A captain that is alone and well needs only the bar.
pub const fn shows_status_line(minion: bool, obligations: bool, context_warning: bool) -> bool {
    minion || obligations || context_warning
}

/// "Inbox · 3".
fn tab_label(tab: PanelTab, needs: usize) -> String {
    match tab {
        PanelTab::Chat => "Chat".to_owned(),
        PanelTab::Minion => "Minion".to_owned(),
        PanelTab::Inbox if needs > 0 => format!("Inbox · {needs}"),
        PanelTab::Inbox => "Inbox".to_owned(),
        PanelTab::Canvas => "Canvas".to_owned(),
    }
}

/// How an agent is, in a word: "needs you", "working". `None` when there is nothing to say.
fn state_word(run: &RunState) -> Option<&'static str> {
    match run {
        RunState::WaitingForInput => Some("needs you"),
        RunState::Running => Some("working"),
        RunState::Failed(_) => Some("failed"),
        RunState::Interrupted => Some("interrupted"),
        RunState::Done | RunState::Idle => None,
    }
}

fn state_help(run: &RunState, role: &str) -> String {
    state_word(run).map_or_else(|| format!("{role} ready"), |word| format!("{role}: {word}"))
}

fn state_dot(theme: &Theme, run: &RunState) -> El {
    let p = &theme.p;
    match run {
        RunState::WaitingForInput => pulse_dot(p.amber, 6.0),
        RunState::Running => spinner(p.blue.color(), theme.t.scaled(9.0), 1.5),
        RunState::Failed(_) | RunState::Interrupted => status_dot(p.red, 6.0),
        RunState::Done | RunState::Idle => status_dot(p.green.with_alpha(0.85), 6.0),
    }
}

/// What the panel's bar is drawn from.
pub struct Header<'a> {
    pub app: &'a AppState,
    pub view: &'a View,
    pub board: &'a Board,
    pub theme: &'a Theme,
}

impl Header<'_> {
    fn chats(&self) -> Option<&Chats> {
        self.app.chats()
    }

    fn run_of(&self, thread: &ThreadId) -> RunState {
        let chat = self.chats().and_then(|chats| chats.get(thread));
        chat.map_or(RunState::Idle, |chat| chat.facts.run.clone())
    }

    /// The bar over every tab of the panel.
    pub fn build(&self, layer: &mut Vec<El>) -> El {
        if let Some(card) = self.view.agent_chat_card(self.board.id, &self.panel())
            && let Some(agent) = &card.agent
        {
            return self.of_agent(card, agent);
        }
        if self.panel().shipping_yard {
            return self.in_yard(layer);
        }
        let Some(captain) = Subject::of(self.view, self.board, Who::Captain) else {
            let name = row()
                .center_y()
                .gap(6.0)
                .child(glyph(
                    self.theme,
                    &icons::SAILBOAT,
                    TypeRole::Body,
                    self.theme.p.text_dim,
                ))
                .child(self.switcher("Captain", TypeRole::Title));
            return workspace_header(self.theme, [name], [self.close()]);
        };
        let owed = self.obligations(layer);
        let gauge = self.gauge(layer);
        let run = self.run_of(captain.thread());
        if !shows_status_line(self.board.minion.is_some(), owed.is_some(), gauge.is_some()) {
            let dot = el()
                .role("img")
                .label(state_help(&run, "Captain"))
                .help(state_help(&run, "Captain"))
                .child(state_dot(self.theme, &run));
            let mut acts = self.acts(&captain);
            acts.push(self.close());
            return workspace_header(self.theme, [dot, self.tabs()], [tight(acts)]);
        }
        col()
            .w_full()
            .child(workspace_header(self.theme, [self.tabs()], [self.close()]))
            .child(self.status_line(&captain, &run, [owed, gauge]))
    }

    /// The Shipping Yard names the chat over it. This says what else there is to say of the captain.
    fn in_yard(&self, layer: &mut Vec<El>) -> El {
        let Some(captain) = Subject::of(self.view, self.board, Who::Captain) else {
            return col();
        };
        let (theme, p) = (self.theme, &self.theme.p);
        let run = self.run_of(captain.thread());
        let word = state_word(&run).unwrap_or("ready");
        let state = row()
            .role("img")
            .label(state_help(&run, "Captain"))
            .help(state_help(&run, "Captain"))
            .center_y()
            .gap(5.0)
            .child(state_dot(theme, &run))
            .child(theme.text(word, TypeRole::Meta, p.text_dim));
        let line = row()
            .w_full()
            .center_y()
            .gap(6.0)
            .px(12.0)
            .min_h(theme.t.scaled(STATUS_LINE))
            .fill(p.toolbar.color())
            .child(state)
            .children(self.obligations(layer))
            .children(self.gauge(layer))
            .child(el().grow(1.0).min_w(4.0))
            .child(self.open_in_app(&captain));
        col().w_full().child(line).child(rule(theme))
    }

    fn panel(&self) -> clawban_store::settings::ui_state::CaptainPanel {
        subject::panel(self.app, self.board.id)
    }

    fn tabs(&self) -> El {
        let mut tabs = vec![PanelTab::Chat, PanelTab::Inbox, PanelTab::Canvas];
        if self.board.minion.is_some() {
            tabs.insert(1, PanelTab::Minion);
        }
        let needs = self.needs();
        let labels: Vec<_> = tabs.iter().map(|tab| tab_label(*tab, needs)).collect();
        let labels: Vec<_> = labels.iter().map(String::as_str).collect();
        let on = subject::tab(&self.panel(), self.board);
        let selected = tabs.iter().position(|tab| *tab == on).unwrap_or(0);
        let board = self.board.id;
        segmented(
            self.theme,
            "Captain panel",
            &labels,
            selected,
            move |app: &mut AppState, at: usize, tx| {
                if let Some(tab) = tabs.get(at) {
                    let edit = PanelEdit::Tab(*tab);
                    app.apply(UiCommand::Panel { board, edit }, tx);
                }
            },
        )
    }

    /// Inbox items and agents that wait on the user.
    fn needs(&self) -> usize {
        let facts = self.view.facts(self.board, self.app.seen());
        let items = self.board.with(&facts).inbox_needs_user_count();
        let agents = self.view.cards_on(self.board.id);
        let agents = agents.filter_map(|card| card.agent.as_ref());
        items
            + agents
                .filter(|agent| agent.needs_input() && !agent.settled)
                .count()
    }

    /// The name of the chat on show. Pressing it lists the captain and the board's agents.
    fn switcher(&self, title: &str, role: TypeRole) -> El {
        let theme = self.theme;
        let name = theme
            .strong(title, role, theme.p.text)
            .max_lines(1)
            .truncate()
            .min_w(0.0)
            .shrink();
        if self
            .view
            .agent_groups_on(self.board.id, self.app.seen())
            .is_empty()
        {
            return name.role("heading");
        }
        let board = self.board.id;
        views::ring(theme, row())
            .key("chat-switcher")
            .role("button")
            .label(format!("{title}, switch chat"))
            .has_popup(HasPopup::Menu)
            .help("Switch to the captain or an agent's chat")
            .center_y()
            .gap(4.0)
            .min_w(0.0)
            .shrink()
            .child(name.a11y_hidden())
            .child(glyph(
                theme,
                &icons::CHEVRON_DOWN,
                TypeRole::Micro,
                theme.p.text_faint,
            ))
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.pick_chat(board, "chat-switcher", tx);
            })
    }

    /// Shipping Yard, open in its app, and the menu.
    fn acts(&self, captain: &Subject) -> Vec<El> {
        let board = self.board.id;
        let yard = Button::icon(views::icon("shippingbox.fill"), yard::TITLE)
            .key("open-yard")
            .help(format!("{}. Esc returns to the board", yard::HELP))
            .on_press(move |app: &mut AppState, tx| {
                let edit = PanelEdit::ShippingYard(true);
                app.apply(UiCommand::Panel { board, edit }, tx);
            });
        let menu = Button::icon(&icons::ELLIPSIS, "Captain options")
            .key("captain-options")
            .on_press(move |app: &mut AppState, tx| app.captain_menu(board, tx));
        vec![
            yard.build(self.theme),
            self.open_in_app(captain),
            menu.build(self.theme).has_popup(HasPopup::Menu),
        ]
    }

    fn open_in_app(&self, of: &Subject) -> El {
        let subject = of.clone();
        Button::icon(&icons::OPEN_OUT, open::label(of.runtime))
            .key("open-in-app")
            .disabled(!of.can_open())
            .on_press(move |app: &mut AppState, tx| app.open_in_runtime(&subject, tx))
            .build(self.theme)
    }

    fn close(&self) -> El {
        let board = self.board.id;
        Button::icon(&icons::XMARK, "Close")
            .key("close-panel")
            .on_press(move |app: &mut AppState, tx| app.leave_panel(board, tx))
            .build(self.theme)
    }

    fn status_line(&self, captain: &Subject, run: &RunState, health: [Option<El>; 2]) -> El {
        let (theme, p) = (self.theme, &self.theme.p);
        let name = row()
            .center_y()
            .gap(5.0)
            .help(state_help(run, "Captain"))
            .child(state_dot(theme, run).a11y_hidden())
            .child(self.switcher("Captain", TypeRole::Mono));
        let minion = self.board.minion.as_ref().map(|minion| {
            let run = self.run_of(&minion.thread.thread_id);
            let help = state_help(&run, "Minion");
            row()
                .role("img")
                .label(help.clone())
                .help(format!("{help} — runs the board day to day"))
                .center_y()
                .gap(4.0)
                .shrink_by(0.0)
                .child(theme.text("·", TypeRole::Mono, p.text_faint))
                .child(glyph(theme, &icons::ROBOT, TypeRole::Micro, p.text_dim))
                .child(theme.text("Minion", TypeRole::Mono, p.text_dim))
                .child(state_dot(theme, &run))
        });
        let line = row()
            .w_full()
            .center_y()
            .gap(6.0)
            .px(12.0)
            .min_h(theme.t.scaled(STATUS_LINE))
            .fill(p.toolbar.color())
            .child(name)
            .children(minion)
            .children(health.into_iter().flatten())
            .child(el().grow(1.0).min_w(4.0))
            .child(tight(self.acts(captain)));
        col().w_full().child(line).child(rule(theme))
    }

    fn obligations(&self, layer: &mut Vec<El>) -> Option<El> {
        let starts = self.chats().map(|chats| &chats.starts);
        let services = self
            .app
            .engine()
            .and_then(clawban_engine::engine::Engine::services);
        let owed = services.map_or_else(
            || {
                let facts = self.view.facts(self.board, self.app.seen());
                obligations::open(self.board.with(&facts), &[], None, self.app.now())
            },
            |desk| desk.triage.owed(self.board.id),
        );
        let rows = owed.iter().map(|owed| Obligation {
            kind: match owed.kind {
                Owed::DeadLetter { .. } => ObligationKind::DeadLetter,
                Owed::UntriagedInbox { .. } => ObligationKind::UntriagedInbox,
            },
            title: owed.title.as_str().into(),
            detail: owed.detail.as_str().into(),
        });
        let pill = Obligations {
            owed: rows.collect(),
            summary: obligations::summary(&owed).into(),
            open: starts.is_some_and(|starts| starts.owed_open),
            resending: starts.is_some_and(|starts| starts.resending),
            error: starts
                .and_then(|starts| starts.owed_error.as_deref())
                .map(Into::into),
        };
        let board = self.board.id;
        let press =
            move |app: &mut AppState, press, tx: &mut Tx| app.owed_pressed(board, press, tx);
        let pill = pill.build(self.theme, press, layer)?;
        // Its list goes with it, or a page on show elsewhere would stay covered.
        Some(pill.on_unmount(|app: &mut AppState, _| app.chats_mut().starts.owed_open = false))
    }

    /// How full the conversation is of the coordinator whose tab is on show; the captain's over the other tabs.
    fn gauge(&self, layer: &mut Vec<El>) -> Option<El> {
        let panel = self.panel();
        let who = match subject::tab(&panel, self.board) {
            PanelTab::Chat | PanelTab::Minion => subject::on_panel(self.view, self.board, &panel),
            PanelTab::Inbox | PanelTab::Canvas => Who::Captain,
        };
        let of = Subject::of(self.view, self.board, who)?;
        pressure::view(self.app, self.theme, &of, layer)
    }

    fn of_agent(&self, card: &Card, agent: &CardAgent) -> El {
        let (theme, board, id) = (self.theme, self.board.id, card.id);
        let back = self.board.captain.is_some().then(|| {
            Button::icon(&icons::CHEVRON_LEFT, "Back to the captain")
                .key("back-to-captain")
                .on_press(move |app: &mut AppState, tx| {
                    let edit = PanelEdit::ShowCaptain;
                    app.apply(UiCommand::Panel { board, edit }, tx);
                })
                .build(theme)
        });
        let leading = row()
            .center_y()
            .gap(6.0)
            .min_w(0.0)
            .shrink()
            .children(back)
            .child(self.switcher(&card.title, TypeRole::Title));
        let show = Button::icon(&icons::STACK, "Show the card")
            .key("show-card")
            .on_press(move |app: &mut AppState, tx| app.run(Command::OpenCard(id), tx));
        let mut trailing: Vec<El> = self.pull_requests(card, agent).into_iter().collect();
        trailing.push(self.agent_pill(card, agent));
        trailing.push(show.build(theme));
        trailing.extend(
            Subject::of(self.view, self.board, Who::Agent(id)).map(|of| self.open_in_app(&of)),
        );
        trailing.push(self.close());
        let trailing = row().center_y().gap(4.0).shrink_by(0.0).children(trailing);
        let bar = workspace_header(theme, [leading], [trailing]);
        col()
            .w_full()
            .child(bar)
            .children(self.stuck(card.id, agent))
    }

    fn agent_pill(&self, card: &Card, agent: &CardAgent) -> El {
        let p = &self.theme.p;
        let facts = self.view.facts(self.board, self.app.seen());
        let awaits = self.board.with(&facts).awaits_user(card, self.app.now());
        let is_running = agent.status.is_active() && !agent.needs_input();
        let tint = if agent.needs_input() || awaits {
            p.amber_text
        } else if agent.status.is_finished_badly() {
            p.red_text
        } else if is_running {
            p.blue
        } else {
            p.text_dim
        };
        let pill = Pill {
            text: agent.display_state(awaits),
            tint,
            icon: (!is_running).then(|| crate::shell::sidebar::symbol(agent, awaits)),
            help: String::new(),
        };
        pill.build(self.theme).shrink_by(0.0)
    }

    /// "#482", or "2 PRs" with a menu of them.
    fn pull_requests(&self, card: &Card, agent: &CardAgent) -> Option<El> {
        let pulls = clawban_domain::pr::list::deduplicated(agent.pull_requests.clone());
        let (label, help) = match pulls.as_slice() {
            [] => return None,
            [one] => (
                format!("#{}", one.number),
                format!("Open PR #{}\n{}", one.number, one.url),
            ),
            many => (
                format!("{} PRs", many.len()),
                format!("Browse all {} pull requests", many.len()),
            ),
        };
        let id = card.id;
        let button = Button::secondary(label)
            .leading(&icons::PULL_REQUEST)
            .help(help)
            .key("agent-prs")
            .on_press(move |app: &mut AppState, tx| app.open_agent_pulls(id, tx));
        Some(button.build(self.theme))
    }

    /// Why Clawban stopped steering the agent, and the button that starts it again.
    fn stuck(&self, card: CardId, agent: &CardAgent) -> Option<El> {
        let stuck = agent
            .loop_state
            .as_ref()
            .filter(|stuck| stuck.shows_badge())?;
        let (theme, p) = (self.theme, &self.theme.p);
        let (tint, ink) = if stuck.is_paused() {
            (p.red, p.red_text)
        } else {
            (p.amber, p.amber_text)
        };
        let badge = Pill {
            text: stuck.badge_label(),
            tint: ink,
            icon: Some(&icons::WARNING_FILL),
            help: stuck.help_text(),
        };
        let summary = stuck.summary.iter().filter(|summary| !summary.is_empty());
        let summary = summary.map(|summary| {
            theme
                .text(summary, TypeRole::Meta, p.text_dim)
                .max_lines(1)
                .truncate()
                .min_w(0.0)
                .shrink()
        });
        let reset = Button::primary("Reset Loop & Resume")
            .tint(tint)
            .key("reset-loop")
            .on_press(move |app: &mut AppState, tx| app.reset_loop(card, tx));
        let line = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .px(12.0)
            .py(7.0)
            .fill(tint.faded(0.08))
            .child(badge.build(theme).shrink_by(0.0))
            .children(summary)
            .child(el().grow(1.0).min_w(4.0))
            .child(reset.build(theme));
        let edge = el().w_full().h(1.0).fill(tint.faded(0.25));
        Some(col().w_full().child(line).child(edge))
    }
}

fn tight(acts: Vec<El>) -> El {
    row().center_y().gap(2.0).shrink_by(0.0).children(acts)
}

/// A link to the board, for "Copy Board Link".
pub fn board_link(board: &Board) -> String {
    DeepLink::Board(board.id).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_shows_only_when_there_is_more_than_a_healthy_captain() {
        assert!(!shows_status_line(false, false, false));
        assert!(shows_status_line(true, false, false));
        assert!(shows_status_line(false, true, false));
        assert!(shows_status_line(false, false, true));
    }

    #[test]
    fn the_inbox_tab_counts_what_waits() {
        assert_eq!(tab_label(PanelTab::Inbox, 0), "Inbox");
        assert_eq!(tab_label(PanelTab::Inbox, 3), "Inbox · 3");
        assert_eq!(tab_label(PanelTab::Chat, 3), "Chat");
    }
}
