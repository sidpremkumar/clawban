//! Adding cards and changing them.

use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Priority;
use clawban_domain::ids::{CardId, ColumnId};
use clawban_engine::command::{
    By, CardCommand, CardDraft, CardField, Command, CommandError, MoveTo, ParentRef, SubtaskCommand,
};
use clawban_engine::query::View;
use serde::{Deserialize, Serialize};

use super::args::{PriorityArg, due};
use super::lookup::{LookupError, column, given};
use super::refusal::Refusal;
use super::show::CardInfo;
use super::{Answer, Ask, Tool, ToolError};

/// The parts of a card that is a whole brief.
const SECTIONS: &str = include_str!("../guides/card_sections.md");
const MOST: usize = 50;

/// Too short to hand to an agent, or without what tells when it is done.
pub(super) fn is_thin(notes: &str) -> bool {
    const SHORTEST: usize = 280;
    let text = notes.trim().to_lowercase();
    let criteria = ["done when", "acceptance", "- [ ]"];
    text.chars().count() < SHORTEST || !criteria.iter().any(|c| text.contains(c))
}

pub(super) struct AddCards;

#[derive(Deserialize)]
pub(super) struct AddArgs {
    board: Option<String>,
    #[serde(default)]
    cards: Vec<NewCard>,
}

#[derive(Deserialize)]
struct NewCard {
    title: Option<String>,
    notes: Option<String>,
    priority: Option<PriorityArg>,
    column: Option<String>,
    labels: Option<Vec<String>>,
    due_date: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Added {
    board: String,
    cards: Vec<CardInfo>,
}

/// A card that can be added, and what is set on it afterwards.
struct Planned {
    card: CardDraft,
    fields: Vec<CardField>,
}

impl Tool for AddCards {
    type Args = AddArgs;
    type Output = Added;

    fn run(args: AddArgs, ask: &Ask<'_>) -> Result<Answer<Added>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        if args.cards.is_empty() {
            return Err(Refusal::NoCards.into());
        }
        if args.cards.len() > MOST {
            return Err(Refusal::TooManyCards(args.cards.len()).into());
        }
        let plan = |title: &str, new: &NewCard| -> Result<Planned, ToolError> {
            let mut fields = Vec::new();
            let priority = new.priority.as_ref().map(PriorityArg::read).transpose()?;
            let column = column(new.column.as_deref(), board)?.id;
            if let Some(at) = due(new.due_date.as_deref().unwrap_or_default(), ask)? {
                fields.push(CardField::Due(Some(at)));
            }
            if let Some(labels) = new.labels.clone().filter(|l| !l.is_empty()) {
                fields.push(CardField::Labels(labels));
            }
            let card = CardDraft {
                board: board.id,
                column,
                title: title.to_owned(),
                notes: new.notes.clone().unwrap_or_default(),
                priority: priority.unwrap_or(Priority::None),
                local_only: false,
            };
            Ok(Planned { card, fields })
        };
        // All of them are looked at first, so a bad one doesn't leave half of them behind.
        let mut planned = Vec::with_capacity(args.cards.len());
        for (at, new) in args.cards.iter().enumerate() {
            let number = at + 1;
            let title = given(new.title.as_deref()).ok_or(Refusal::CardWithoutTitle(number))?;
            planned.push(plan(title, new).map_err(|why| Refusal::BadCard {
                number,
                title: title.to_owned(),
                why: why.to_string(),
            })?);
        }

        let mut ids = Vec::with_capacity(planned.len());
        for Planned { card, fields } in planned {
            let made = ask.engine.apply(CardCommand::Add(card))?.made;
            let id = made.card().ok_or(CommandError::CardGone)?;
            if !fields.is_empty() {
                ask.engine.apply(CardCommand::Edit(id, fields))?;
            }
            ids.push(id);
        }

        let view = ask.engine.view();
        let added = || ids.iter().filter_map(|id| view.card(*id));
        let link = DeepLink::Board(board.id).markdown();
        let mut said = format!("Added {} card(s) to \"{}\". {link}", ids.len(), board.name);
        let thin = added().filter(|c| is_thin(&c.notes));
        let thin: Vec<_> = thin.map(|c| format!("\"{}\"", c.title)).collect();
        if !thin.is_empty() {
            said += &format!(
                "\n\nThese cards are too thin to hand to an agent: {}. Rewrite their notes with clawban_update_card. {}",
                thin.join(", "),
                SECTIONS.trim_end()
            );
        }
        if board.linear.is_some() {
            said += "\nThey will appear in Linear as issues within a few seconds (identifiers show up in \
                     clawban_get_board after the sync).";
        }
        let shown = |id: &CardId| CardInfo::now(*id, &view, ask);
        let cards = ids.iter().filter_map(shown).map(CardInfo::without_notes);
        let data = Added {
            board: board.name.clone(),
            cards: cards.collect(),
        };
        Ok(Answer::Fenced(said, data))
    }
}

pub(super) struct UpdateCard;

#[derive(Deserialize)]
pub(super) struct UpdateArgs {
    card: Option<String>,
    board: Option<String>,
    title: Option<String>,
    notes: Option<String>,
    priority: Option<PriorityArg>,
    due_date: Option<String>,
    labels: Option<Vec<String>>,
    column: Option<String>,
    parent: Option<String>,
    auto_move: Option<bool>,
}

/// Letters, a dash and digits: "PLA-123".
fn is_identifier(text: &str) -> bool {
    let parts = text.split_once('-');
    parts.is_some_and(|(team, number)| {
        team.starts_with(|c: char| c.is_ascii_alphabetic())
            && team.chars().all(|c| c.is_ascii_alphanumeric())
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
    })
}

impl Ask<'_> {
    /// The parent `text` means for a card on `board`. An identifier no card there has is kept by its name.
    fn parent(
        &self,
        text: &str,
        board: &clawban_domain::board::Board,
    ) -> Result<Option<ParentRef>, LookupError> {
        let Some(text) = given(Some(text)) else {
            return Ok(None);
        };
        match self.find_card(Some(text), Some(board)) {
            Ok(card) => Ok(Some(ParentRef::Card(card.id))),
            Err(_) if is_identifier(text) => Ok(Some(ParentRef::Issue(text.to_uppercase()))),
            Err(why) => Err(why),
        }
    }
}

impl Tool for UpdateCard {
    type Args = UpdateArgs;
    type Output = CardInfo;

    fn run(args: UpdateArgs, ask: &Ask<'_>) -> Result<Answer<CardInfo>, ToolError> {
        let card = ask.card_in_scope(args.card.as_deref(), args.board.as_deref())?;
        if args.auto_move.is_some() {
            ask.guard.auto_move()?;
        }
        ask.refuse_hands_off(card)?;
        let board = ask.view.board(card.board_id);
        let board = board.ok_or(Refusal::CardWithoutBoard)?;

        let mut changed: Vec<String> = Vec::new();
        let mut fields = Vec::new();
        let mut commands: Vec<Command> = Vec::new();
        if let Some(title) = given(args.title.as_deref()).filter(|t| *t != card.title) {
            fields.push(CardField::Title(title.to_owned()));
            changed.push("title".to_owned());
        }
        if let Some(notes) = args.notes {
            if notes != card.notes {
                changed.push("notes".to_owned());
            }
            // Also when they are the same: from now on they are a tool's words and not the user's.
            fields.push(CardField::NotesFromTool(notes));
        }
        if let Some(priority) = args.priority.as_ref().map(PriorityArg::read).transpose()?
            && priority != card.priority
        {
            fields.push(CardField::Priority(priority));
            changed.push("priority".to_owned());
        }
        if let Some(text) = &args.due_date {
            let at = due(text, ask)?;
            if at != card.due_date {
                fields.push(CardField::Due(at));
                changed.push("due date".to_owned());
            }
        }
        if let Some(labels) = args.labels.filter(|l| *l != card.labels) {
            fields.push(CardField::Labels(labels));
            changed.push("labels".to_owned());
        }
        let target: Option<(ColumnId, &str)> = match &args.column {
            Some(text) => {
                let column = column(Some(text), board)?;
                Some((column.id, &column.name))
            }
            None => None,
        };
        if !fields.is_empty() {
            commands.push(CardCommand::Edit(card.id, fields).into());
        }
        if let Some(text) = &args.parent {
            let parent = ask.parent(text, board)?;
            let (id, issue) = match &parent {
                Some(ParentRef::Card(id)) => (Some(*id), None),
                Some(ParentRef::Issue(name)) => (None, Some(name.as_str())),
                None => (None, None),
            };
            if (id, issue) != (card.parent_card_id, card.parent_identifier.as_deref()) {
                changed.push("parent".to_owned());
            }
            // It refuses a card whose parent is Linear's to say, also when nothing would change.
            let card = card.id;
            commands.push(SubtaskCommand::SetParent { card, parent }.into());
        }
        if let Some(on) = args.auto_move.filter(|on| *on != card.moves_with_agent) {
            commands.push(CardCommand::SetAutoMove(card.id, on).into());
            changed.push(format!("auto-move {}", if on { "on" } else { "off" }));
        }
        if let Some((id, name)) = target.filter(|(id, _)| *id != card.column_id) {
            let by = "a clawban_update_card tool call (an agent or the captain)";
            commands.push(
                CardCommand::Move {
                    card: card.id,
                    to: MoveTo::Column(id),
                    by: By::Other(by.to_owned()),
                }
                .into(),
            );
            changed.push(format!("column → {name}"));
        }
        if !commands.is_empty() {
            ask.engine.apply_all(commands)?;
        }

        let view = ask.engine.view();
        let now = view.card(card.id).ok_or(CommandError::CardGone)?;
        let said = if changed.is_empty() {
            format!("Nothing changed on \"{}\".", now.title)
        } else {
            let syncs = if now.syncs_on(board) {
                " Syncing to Linear."
            } else {
                ""
            };
            format!("Updated \"{}\": {}.{syncs}", now.title, changed.join(", "))
        };
        let link = DeepLink::Card(now.id).markdown();
        let info = CardInfo::now(now.id, &view, ask).ok_or(CommandError::CardGone)?;
        Ok(Answer::Fenced(format!("{said} {link}"), info))
    }
}

impl CardInfo {
    /// The card as it is in `view`, which can be newer than the call.
    pub(super) fn now(id: CardId, view: &View, ask: &Ask<'_>) -> Option<Self> {
        let card = view.card(id)?;
        let board = view.board(card.board_id)?;
        let relations = view.board_columns(board.id, None);
        let relations = relations.and_then(|mut shown| shown.relations.remove(&id));
        Some(Self::of(card, board, relations, view, ask))
    }
}
