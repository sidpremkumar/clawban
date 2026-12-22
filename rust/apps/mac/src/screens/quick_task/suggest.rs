//! Sessions under way that the prompt seems to be about, to go to instead of starting another.

#[cfg(test)]
use std::cell::Cell;
use std::rc::Rc;

use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_domain::search::sessions::{Suggestion, SuggestionKind};
use clawban_engine::query::{Seen, View};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, icons};
use rune::{El, Tx, col, el, memo, row};

use crate::screens::bridge::forms::panel;
use crate::shell::command::Command;
use crate::shell::kept::{Kept, Made, Same};
use crate::shell::state::AppState;

/// What was found last for the prompt.
#[derive(Default)]
pub struct Found {
    last: Kept<Asked, Suggested>,
    /// How many rows were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

impl Found {
    /// How often something was looked for.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

/// What the sessions are looked for with.
#[derive(PartialEq)]
struct Asked {
    prompt: String,
    /// The boards and cards as they were.
    view: Same<View>,
    /// Whose turn it is depends on the time. The board goes by the minute too.
    minute: i64,
}

struct Suggested {
    sessions: Vec<Session>,
    /// The card that has the pull request whose link is all there is in the prompt.
    pasted: Option<CardId>,
}

/// A session with what its row says.
struct Session {
    key: Rc<str>,
    id: CardId,
    kind: SuggestionKind,
    title: String,
    ticket: Option<String>,
    detail: String,
}

impl AppState {
    fn suggested_sessions(&self) -> Option<Made<Suggested>> {
        let (new, view) = self.new_session().zip(self.view())?;
        let prompt = new.draft.markdown();
        if prompt.trim().is_empty() {
            return None;
        }
        let seen = self.seen();
        let asked = Asked {
            prompt,
            view: Same::of(&view),
            minute: seen.now.unix_millis() / 60_000,
        };
        Some(new.suggested.last.get(asked, |asked| {
            let found = view.existing_sessions(&asked.prompt, seen).into_iter();
            let pasted = view.session_for_pasted_pr(&asked.prompt, seen);
            let session = |each: Suggestion| {
                let card = view.card(each.card_id)?;
                Some(Session::of(&view, card, each.kind, seen))
            };
            Suggested {
                sessions: found.filter_map(session).collect(),
                pasted: pasted.map(|card| card.id),
            }
        }))
    }

    /// The card that has the pull request whose link is all there is in the prompt.
    pub(super) fn session_of_pasted_pr(&self) -> Option<CardId> {
        let card = self.suggested_sessions()?.pasted?;
        // Hidden means the user wants a new session all the same.
        (!self.new_session()?.hidden.contains(&card)).then_some(card)
    }

    fn go_to_session(&mut self, command: Command, tx: &mut Tx) {
        self.sheet = None;
        self.run(command, tx);
    }
}

pub fn banner(app: &AppState, look: &Made<Theme>) -> Option<El> {
    let theme = &**look;
    let p = &theme.p;
    let new = app.new_session()?;
    let all = app.suggested_sessions()?;
    let found = all.sessions.iter();
    let found: Vec<_> = found
        .filter(|each| !new.hidden.contains(&each.id))
        .collect();
    if found.is_empty() {
        return None;
    }
    let has = |kind| found.iter().any(|each| each.kind == kind);
    let (is_exact, says) = if has(SuggestionKind::PullRequest) {
        (true, "This PR already has a session")
    } else if has(SuggestionKind::Ticket) {
        (true, "This ticket already has a session in progress")
    } else {
        (false, "Similar sessions in progress")
    };
    let (icon, tint) = if is_exact {
        (&icons::WARNING_FILL, p.amber)
    } else {
        (&icons::COPY, p.text_dim)
    };
    let hidden: Vec<_> = found.iter().map(|each| each.id).collect();
    let hide = Button::icon(&icons::XMARK, "Hide suggestions")
        .key("suggestions-hide")
        .help("Hide — start a new session anyway")
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            app.new_session_mut().hidden.extend(hidden.iter().copied());
        });
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let head = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(glyph(theme, icon, TypeRole::Meta, tint))
        .child(theme.styled(says, style, p.text_dim).role("heading"))
        .child(el().grow(1.0))
        .child(hide.build(theme));
    let rows = found.iter().map(|each| {
        memo(&each.key, (all.revision, look.revision), || {
            #[cfg(test)]
            new.suggested.built.set(new.suggested.built.get() + 1);
            session(theme, each)
        })
    });
    let (fill, line) = if is_exact {
        (p.amber.faded(0.07), p.amber.faded(0.35))
    } else {
        (p.accent.faded(0.07), p.hairline_strong.color())
    };
    Some(
        panel(fill, line)
            .key("suggestions")
            .shrink_by(0.0)
            .gap(6.0)
            .px(10.0)
            .py(8.0)
            .child(head)
            .children(rows),
    )
}

impl Session {
    fn of(view: &View, card: &Card, kind: SuggestionKind, seen: Seen<'_>) -> Self {
        let board = view.board(card.board_id);
        let state = card.agent.as_ref().zip(board).map(|(agent, board)| {
            let facts = view.facts(board, seen);
            agent.display_state(board.with(&facts).awaits_user(card, seen.now))
        });
        let similar = (kind == SuggestionKind::Similar).then(|| "Similar session".to_owned());
        let detail: Vec<_> = [similar, board.map(|b| b.name.clone()), state]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        Self {
            key: format!("suggestion-{}", card.id).into(),
            id: card.id,
            kind,
            title: card.title.clone(),
            ticket: card.linear.as_ref().map(|l| l.identifier.clone()),
            detail: detail.join(" · "),
        }
    }
}

fn session(theme: &Theme, session: &Session) -> El {
    let p = &theme.p;
    let id = session.id;
    let button = |label: &str, key: &str, command: Command| {
        Button::secondary(label)
            .key(format!("{key}-{id}"))
            .on_press(move |app: &mut AppState, tx| app.go_to_session(command.clone(), tx))
            .build(theme)
    };
    row()
        .role("group")
        .label(session.title.clone())
        .w_full()
        .center_y()
        .gap(7.0)
        .children(session.ticket.as_ref().map(|ticket| {
            theme
                .text(ticket, TypeRole::Mono, p.text_dim)
                .shrink_by(0.0)
        }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    theme
                        .text(&session.title, TypeRole::Body, p.text)
                        .truncate(),
                )
                .child(
                    theme
                        .text(&session.detail, TypeRole::Meta, p.text_faint)
                        .truncate(),
                ),
        )
        .child(button(
            "Open Chat",
            "suggestion-chat",
            Command::OpenAgent(id),
        ))
        .child(button(
            "Show Card",
            "suggestion-card",
            Command::OpenCard(id),
        ))
}
