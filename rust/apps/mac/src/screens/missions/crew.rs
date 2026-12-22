//! The message board: what the mission mates and the board's captain tell each other, oldest first. The user can write to
//! any of them.

use clawban_domain::agent_runtime::SendRequest;
use clawban_domain::board::Board;
use clawban_domain::coordinator::{CoordinatorThread, CrewMember, CrewMessage};
use clawban_domain::ids::{BoardId, MessageId, MissionId};
use clawban_domain::mission::mates::{Recipient, recipients, short_name};
use clawban_engine::command::{CoordinatorCommand, PanelEdit, UiCommand};
use clawban_engine::query::View;
use clawban_engine::services::Desk as Tools;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Field, rule};
use clawban_store::seed::Seed;
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, row};

use super::parts::pressable;
use crate::screens::board::words::Now;
use crate::screens::bridge::act::Sent;
use crate::screens::settings::form;
use crate::shell::state::AppState;

/// The list's scroll viewport, and the box to write in.
const LIST: &str = "crew-messages";
pub const FIELD: &str = "crew-field";
/// How many of the newest messages show, and how many more "Show earlier messages" adds.
const STEP: usize = 80;
/// How wide a message gets.
const READABLE: f32 = 860.0;
/// The menu's id of the captain. A mission's mate has its mission's.
const CAPTAIN: &str = "captain";

/// What the user does on a board's message board.
#[derive(Debug)]
pub struct Desk {
    pub draft: TextEdit,
    /// The mission whose mate it is for, else the captain.
    to: Option<MissionId>,
    is_sending: bool,
    shown: usize,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            draft: TextEdit::default(),
            to: None,
            is_sending: false,
            shown: STEP,
        }
    }
}

/// Whom the message is for: who was picked, else the first there is.
fn chosen(all: &[Recipient], to: Option<MissionId>) -> Option<&Recipient> {
    all.iter()
        .find(|each| each.mission == to)
        .or_else(|| all.first())
}

/// How many of the oldest messages are hidden while `shown` of the newest are asked for.
const fn hidden(all: usize, shown: usize) -> usize {
    all.saturating_sub(shown)
}

fn placeholder(to: Option<&Recipient>) -> String {
    match to {
        None => "No one to write to".to_owned(),
        Some(to) if to.mission.is_none() => "Write to the board's captain…".to_owned(),
        Some(to) => format!("Write to the mate of \"{}\"…", to.label),
    }
}

pub fn view(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    width: f32,
    layer: &mut Vec<El>,
) -> El {
    let blank = Desk::default();
    let desk = app.missions().and_then(|m| m.crew.get(&board.id));
    let desk = desk.unwrap_or(&blank);
    let messages = &board.crew_messages;
    let hidden = hidden(messages.len(), desk.shown);
    let id = board.id;
    let p = &theme.p;
    let empty = messages.is_empty().then(|| {
        let words = "Nothing on the message board yet. Each mission's mate posts here when the board's captain should \
                     know something, and the board's captain writes back to them here.";
        theme.text(words, TypeRole::Body, p.text_faint).wrap()
    });
    let earlier = (hidden > 0).then(|| {
        let words = format!("Show earlier messages ({hidden} hidden)");
        let button = pressable(
            theme,
            "crew-earlier".to_owned(),
            words.clone(),
            move |app, _| {
                app.crew_desk(id).shown += STEP;
            },
        );
        button
            .w_full()
            .center()
            .gap(5.0)
            .py(5.0)
            .child(glyph(
                theme,
                &icons::CHEVRON_UP,
                TypeRole::Micro,
                p.text_dim,
            ))
            .child(theme.text(words, TypeRole::Mono, p.text_dim))
    });
    let missions = view.missions_on(id);
    let rows = messages[hidden..].iter().map(|message| {
        let about = message.mission_id;
        let about = about.and_then(|about| missions.iter().find(|m| m.id == about));
        line(app, theme, message, about.map(|m| m.title.as_str()))
    });
    let inner = width.min(READABLE);
    let list = col()
        .key(LIST)
        .role("region")
        .label("Message board")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec::stick_bottom())
        .scroll_anchor()
        .child(
            col()
                .w(inner)
                .gap(10.0)
                .padding(12.0)
                .children(empty)
                .children(earlier)
                .children(rows),
        );
    let all = recipients(board, missions);
    col()
        .key(format!("crew-{id}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(list)
        .child(rule(theme))
        .child(
            row()
                .w_full()
                .justify_center()
                .shrink_by(0.0)
                .child(write(app, theme, id, desk, &all, layer).w(inner)),
        )
}

/// One message: who to whom, the mission it is about, when, and what it says.
fn line(app: &AppState, theme: &Theme, of: &CrewMessage, about: Option<&str>) -> El {
    let p = &theme.p;
    let name = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let is_tagged = about.is_some();
    let from = short_name(Some(&of.from), is_tagged);
    let to = short_name(of.to.as_ref(), is_tagged);
    let ink = if of.from == CrewMember::User {
        p.accent
    } else {
        p.text
    };
    let when = Now::of(app).ago(of.created_at);
    let spoken = match about {
        Some(about) => format!("{from} to {to}, about {about}, {when}: {}", of.text),
        None => format!("{from} to {to}, {when}: {}", of.text),
    };
    // Beside a mission's tag the names are short, and the tag gives way.
    let gives_way = if is_tagged { 0.0 } else { 1.0 };
    let named = |who: String, ink| {
        let text = theme.styled(who, name, ink);
        text.truncate().shrink_by(gives_way)
    };
    let heading = row()
        .w_full()
        .center_y()
        .gap(5.0)
        .child(named(from, ink))
        .child(glyph(
            theme,
            &icons::ARROW_RIGHT,
            TypeRole::Micro,
            p.text_faint,
        ))
        .child(named(to, p.text_dim))
        .children(about.map(|about| {
            row()
                .min_w(0.0)
                .shrink_by(1.0)
                .px(5.0)
                .py(1.0)
                .radius(radius::SM)
                .fill(p.card_hover.color())
                .child(
                    theme
                        .text(about, TypeRole::Micro, p.text_dim)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
        }))
        .child(el().grow(1.0).min_w(4.0))
        .child(
            theme
                .text(when, TypeRole::Mono, p.text_faint)
                .shrink_by(0.0),
        );
    let text = theme.text(&of.text, TypeRole::Body, p.text);
    col()
        .key(format!("crew-message-{}", of.id))
        .role("group")
        .label(spoken)
        .w_full()
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline.color())
        .child(heading)
        .child(text.wrap().selectable(true))
}

fn write(
    app: &AppState,
    theme: &Theme,
    board: BoardId,
    desk: &Desk,
    all: &[Recipient],
    layer: &mut Vec<El>,
) -> El {
    let to = chosen(all, desk.to);
    let id_of = |to: &Recipient| {
        to.mission
            .map_or_else(|| CAPTAIN.to_owned(), |id| id.to_string())
    };
    let options = all.iter().map(|each| {
        let label = match each.mission {
            None => each.label.clone(),
            Some(_) => format!("Mission: {}", each.label),
        };
        (id_of(each), label)
    });
    let current = to.map(id_of).unwrap_or_default();
    let missions: Vec<_> = all.iter().filter_map(|each| each.mission).collect();
    let menu = form::Menu {
        key: "crew-to",
        label: "To",
        options: options.collect(),
        current: &current,
        width: 220.0,
        enabled: !all.is_empty(),
    };
    let menu = menu.build(app, theme, layer, move |app, picked, _| {
        let to = missions.iter().find(|id| id.to_string() == picked);
        app.crew_desk(board).to = to.copied();
    });
    let field = Field::new("Message", &desk.draft)
        .placeholder(placeholder(to))
        .key(FIELD)
        .lines(1, 5)
        .fill(theme.p.card)
        .disabled(to.is_none())
        .on_edit(move |app: &mut AppState| &mut app.crew_desk(board).draft)
        .on_submit(move |app: &mut AppState, tx| app.write_to_crew(board, tx))
        .build(theme);
    let send = Button::primary("Send")
        .key("crew-send")
        .busy(desk.is_sending)
        .disabled(desk.is_sending || to.is_none() || desk.draft.text.trim().is_empty())
        .on_press(move |app: &mut AppState, tx| app.write_to_crew(board, tx));
    col()
        .gap(6.0)
        .px(12.0)
        .py(9.0)
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(
                    theme
                        .text("To", TypeRole::Meta, theme.p.text_faint)
                        .a11y_hidden(),
                )
                .child(menu),
        )
        .child(
            row()
                .w_full()
                .items_end()
                .gap(6.0)
                .child(el().grow(1.0).min_w(0.0).child(field))
                .child(send.build(theme)),
        )
}

impl AppState {
    fn crew_desk(&mut self, board: BoardId) -> &mut Desk {
        self.missions_mut().crew.entry(board).or_default()
    }

    pub fn show_message_board(&mut self, board: BoardId, tx: &mut Tx) {
        let edit = PanelEdit::ShowCrew(true);
        self.apply(UiCommand::Panel { board, edit }, tx);
    }

    /// Puts the user's message on the board and sends it to whom it is for. It stays on the board when it couldn't be
    /// sent, and the words come back to the box.
    fn write_to_crew(&mut self, id: BoardId, tx: &mut Tx) {
        let view = self.view();
        let Some((view, board)) = view.as_ref().and_then(|view| Some((view, view.board(id)?)))
        else {
            return;
        };
        let now = self.now();
        let desk = self.crew_desk(id);
        if desk.is_sending {
            return;
        }
        let all = recipients(board, view.missions_on(id));
        let Some(to) = chosen(&all, desk.to).cloned() else {
            return;
        };
        let Some(thread) = thread_of(view, board, &to) else {
            return;
        };
        let text = desk.draft.text.clone();
        let Ok(mut seed) = Seed::random() else {
            self.warn("Clawban couldn't make an id for the message.", tx);
            return;
        };
        let message = to.message(&text, MessageId::random_from(seed.bytes()), now);
        let Some(message) = message else { return };
        let request = to.delivered(&message.text);
        if self
            .apply(CoordinatorCommand::Post(id, Box::new(message)), tx)
            .is_none()
        {
            return;
        }
        tx.scroll_to_bottom_instant(LIST);
        let desk = self.crew_desk(id);
        desk.draft = TextEdit::default();
        desk.is_sending = true;
        let done = move |app: &mut Self, outcome: Sent<()>, tx: &mut Tx| {
            app.crew_sent(id, (&to, text), outcome, tx);
        };
        let request = SendRequest {
            message: request,
            automated: false,
        };
        let send = move |desk: &Tools| desk.tools.out.send_to_coordinator(&thread, &request);
        self.reach_outside(send, done, tx);
    }

    /// What became of `text`, which is on the board either way.
    pub(super) fn crew_sent(
        &mut self,
        id: BoardId,
        (to, text): (&Recipient, String),
        outcome: Sent<()>,
        tx: &mut Tx,
    ) {
        let desk = self.crew_desk(id);
        desk.is_sending = false;
        match outcome {
            Sent::Done(()) => {}
            Sent::DryRun => {
                let whom = match to.mission {
                    None => "the board's captain".to_owned(),
                    Some(_) => format!("the mate of “{}”", to.label),
                };
                self.say_withheld(format!("send your message to {whom}"), tx);
            }
            Sent::Failed(why) => {
                if desk.draft.text.is_empty() {
                    desk.draft = TextEdit::new(text);
                }
                self.warn(to.couldnt_reach(&why), tx);
            }
        }
    }
}

fn thread_of(view: &View, board: &Board, to: &Recipient) -> Option<CoordinatorThread> {
    match to.mission {
        None => board.captain.as_ref().map(|captain| captain.thread.clone()),
        Some(id) => view
            .mission(id)?
            .1
            .live_mate()
            .map(|mate| mate.thread.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_board_shows_its_newest_messages_and_earlier_ones_on_request() {
        let start = |presses: usize| hidden(200, STEP + presses * STEP);
        assert_eq!([start(0), start(1), start(2)], [120, 40, 0]);
        assert_eq!(hidden(3, STEP), 0);
    }
}
