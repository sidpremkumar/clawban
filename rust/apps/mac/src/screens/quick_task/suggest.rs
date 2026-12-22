//! Sessions under way that the prompt seems to be about, to go to instead of starting another.

use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_domain::search::sessions::{Suggestion, SuggestionKind};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, icons};
use rune::{El, Tx, col, el, row};

use crate::screens::bridge::forms::panel;
use crate::shell::command::Command;
use crate::shell::state::AppState;

impl AppState {
    fn suggested_sessions(&self) -> Vec<Suggestion> {
        let Some((new, view)) = self.new_session().zip(self.view()) else {
            return Vec::new();
        };
        let prompt = new.draft.markdown();
        if prompt.trim().is_empty() {
            return Vec::new();
        }
        let mut found = view.existing_sessions(&prompt, self.seen());
        found.retain(|each| !new.hidden.contains(&each.card_id));
        found
    }

    /// The card that has the pull request whose link is all there is in the prompt.
    pub(super) fn session_of_pasted_pr(&self) -> Option<CardId> {
        let new = self.new_session()?;
        let view = self.view()?;
        let card = view.session_for_pasted_pr(&new.draft.markdown(), self.seen())?;
        // Hidden means the user wants a new session all the same.
        (!new.hidden.contains(&card.id)).then_some(card.id)
    }

    fn go_to_session(&mut self, command: Command, tx: &mut Tx) {
        self.sheet = None;
        self.run(command, tx);
    }
}

pub fn banner(app: &AppState, theme: &Theme) -> Option<El> {
    let p = &theme.p;
    let found = app.suggested_sessions();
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
    let hidden: Vec<_> = found.iter().map(|each| each.card_id).collect();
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
    let view = app.view()?;
    let rows = found
        .iter()
        .filter_map(|each| Some(session(app, theme, view.card(each.card_id)?, each.kind)));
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

fn session(app: &AppState, theme: &Theme, card: &Card, kind: SuggestionKind) -> El {
    let p = &theme.p;
    let id = card.id;
    let view = app.view();
    let board = view.as_ref().and_then(|view| view.board(card.board_id));
    let state = card.agent.as_ref().zip(board).map(|(agent, board)| {
        let facts = view.as_ref().map(|view| view.facts(board, app.seen()));
        let awaits = facts.is_some_and(|f| board.with(&f).awaits_user(card, app.now()));
        agent.display_state(awaits)
    });
    let similar = (kind == SuggestionKind::Similar).then(|| "Similar session".to_owned());
    let detail: Vec<_> = [similar, board.map(|b| b.name.clone()), state]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    let button = |label: &str, key: &str, command: Command| {
        Button::secondary(label)
            .key(format!("{key}-{id}"))
            .on_press(move |app: &mut AppState, tx| app.go_to_session(command.clone(), tx))
            .build(theme)
    };
    row()
        .key(format!("suggestion-{id}"))
        .role("group")
        .label(card.title.clone())
        .w_full()
        .center_y()
        .gap(7.0)
        .children(card.linear.as_ref().map(|linear| {
            theme
                .text(linear.identifier.clone(), TypeRole::Mono, p.text_dim)
                .shrink_by(0.0)
        }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    theme
                        .text(card.title.clone(), TypeRole::Body, p.text)
                        .truncate(),
                )
                .child(
                    theme
                        .text(detail.join(" · "), TypeRole::Meta, p.text_faint)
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
