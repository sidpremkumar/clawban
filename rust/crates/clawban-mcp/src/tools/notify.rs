//! Telling the user something while they look elsewhere.

use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_engine::ports::{Notification, Target};
use serde::{Deserialize, Serialize};

use super::lookup::given;
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError};
use crate::authz::Who;

pub(super) struct NotifyUser;

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    /// The caller needs an answer.
    #[default]
    Question,
    /// It wants the user's word before it answers an agent.
    ReplyToAgent,
    /// Nothing is needed.
    Update,
}

#[derive(Deserialize)]
pub(super) struct NotifyArgs {
    message: Option<String>,
    kind: Option<Kind>,
    title: Option<String>,
    board: Option<String>,
    card: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Notified {
    kind: Kind,
}

/// The link a click on it follows.
fn link(target: Target) -> DeepLink {
    match target {
        Target::Board(id) => DeepLink::Captain(id),
        Target::Inbox(id) => DeepLink::Inbox(id),
        Target::Card(id) => DeepLink::Card(id),
        Target::Mission(id) => DeepLink::Mission(id),
    }
}

impl Tool for NotifyUser {
    type Args = NotifyArgs;
    type Output = Notified;

    fn run(args: NotifyArgs, ask: &Ask<'_>) -> Result<Answer<Notified>, ToolError> {
        let message = given(args.message.as_deref()).ok_or(Refusal::NothingToSay)?;
        let kind = args.kind.unwrap_or_default();
        let who = ask.guard.caller.who;
        if matches!(who, Who::Minion { .. }) {
            return Err(Refusal::MinionNotifies.into());
        }
        let on = given(args.board.as_deref());
        let named = on.map(|text| ask.board_in_scope(Some(text))).transpose()?;
        let card = args.card.as_deref();
        let card: Option<&Card> = card
            .map(|text| ask.card_in_scope(Some(text), on))
            .transpose()?;
        let board = named
            .or_else(|| ask.view.board(card?.board_id))
            .or_else(|| ask.view.board(who.board()?));
        // A mission's own mate asks in the mission's chat, the captain in the board's.
        let mission = match who {
            Who::MissionMate { mission, .. } => ask.view.mission(mission),
            _ => None,
        };
        let mission = mission.filter(|(on, _)| board.is_some_and(|board| board.id == on.id));
        let chat = match (&mission, board) {
            (Some((_, mission)), _) => Some(Target::Mission(mission.id)),
            (None, Some(board)) => Some(Target::Board(board.id)),
            (None, None) => None,
        };
        // A question is answered in the chat, where its picker is. An update about a card opens the card.
        let about = card.map(|card| Target::Card(card.id));
        let target = match kind {
            Kind::Update => about.or(chat),
            Kind::Question | Kind::ReplyToAgent => chat.or(about),
        };
        let speaker = if mission.is_some() {
            "Mission mate"
        } else {
            "Captain"
        };
        let title = given(args.title.as_deref()).map(str::to_owned);
        let title = title.unwrap_or_else(|| match kind {
            Kind::Question => format!("{speaker} has a question"),
            Kind::ReplyToAgent => format!("{speaker} wants your call on an agent"),
            Kind::Update => format!("{speaker} update"),
        });
        let body = match card {
            Some(card) => format!("{} — {message}", card.label()),
            None => message.to_owned(),
        };
        ask.desk()?.tools.post(Notification {
            // Each stays until the user has seen it.
            id: format!("mate-{}", ask.engine.now().unix_millis()),
            title,
            body,
            target,
            card: card.map(|card| card.id),
            sound: kind != Kind::Update,
        });
        let link = target.map(|target| format!(" {}", link(target).markdown()));
        let next = match kind {
            Kind::Update => "",
            Kind::Question | Kind::ReplyToAgent => {
                " Now ask it with your question tool (AskUserQuestion) so they can pick an answer, or else stop and wait \
                 for their reply in this thread; don't act on it yet."
            }
        };
        let said = format!("Notified the user.{}{next}", link.unwrap_or_default());
        Ok(Answer::Plain(said, Notified { kind }))
    }
}
