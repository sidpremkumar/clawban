//! The sidebar's groups of boards.

use clawban_domain::board::{Board, BoardSection};
use clawban_domain::card::title;
use clawban_domain::ids::{BoardId, SectionId};

use super::{CommandError, Made};
use crate::engine::Draft;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionCommand {
    /// Adds a section below the others.
    Add {
        name: String,
    },
    Rename {
        section: SectionId,
        name: String,
    },
    /// Its boards go back under Boards or Linear.
    Delete(SectionId),
    /// Puts it just before another one, or last.
    Move {
        section: SectionId,
        before: Option<SectionId>,
    },
    /// Puts a board in a section (`None`: under Boards or Linear), just before another board there, or last.
    PlaceBoard {
        board: BoardId,
        section: Option<SectionId>,
        before: Option<BoardId>,
    },
    /// Files a board under a section and leaves the order alone.
    File {
        board: BoardId,
        section: Option<SectionId>,
    },
}

impl SectionCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::Add { name } => {
                let id = SectionId::random_from(draft.seed.bytes());
                let last = draft.work.sections.iter().map(|s| s.sort_order);
                draft.work.sections.push(BoardSection {
                    id,
                    name: title::typed(&name).ok_or(CommandError::NoName)?,
                    sort_order: last.max_by(f64::total_cmp).map_or(0.0, |last| last + 1.0),
                });
                return Ok(Made::Section(id));
            }
            Self::Rename { section, name } => {
                let name = title::typed(&name).ok_or(CommandError::NoName)?;
                let mut sections = draft.work.sections.iter_mut();
                let found = sections.find(|s| s.id == section);
                found.ok_or(CommandError::SectionGone)?.name = name;
            }
            Self::Delete(section) => {
                check(draft, Some(section))?;
                draft.work.sections.retain(|s| s.id != section);
                for board in boards_where(draft, |b| b.section_id == Some(section)) {
                    draft.board_mut(board)?.section_id = None;
                }
            }
            Self::Move { section, before } => move_section(draft, section, before)?,
            Self::PlaceBoard {
                board,
                section,
                before,
            } => place_board(draft, board, section, before)?,
            Self::File { board, section } => {
                check(draft, section)?;
                draft.board_mut(board)?.section_id = section;
            }
        }
        Ok(Made::Nothing)
    }
}

fn check(draft: &Draft<'_>, section: Option<SectionId>) -> Result<(), CommandError> {
    let is_there = |id| draft.work.sections.iter().any(|s| s.id == id);
    if section.is_none_or(is_there) {
        Ok(())
    } else {
        Err(CommandError::SectionGone)
    }
}

fn boards_where(draft: &Draft<'_>, is_one: impl Fn(&Board) -> bool) -> Vec<BoardId> {
    let boards = draft.work.boards.iter().filter(|b| is_one(b));
    boards.map(|b| b.id).collect()
}

fn move_section(
    draft: &mut Draft<'_>,
    section: SectionId,
    before: Option<SectionId>,
) -> Result<(), CommandError> {
    check(draft, Some(section))?;
    if before == Some(section) {
        return Ok(());
    }
    let sections = &mut draft.work.sections;
    sections.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
    let place = |id| sections.iter().position(|s| s.id == id);
    let (Some(from), to) = (place(section), before.and_then(place)) else {
        return Ok(());
    };
    let to = to.unwrap_or(sections.len());
    let moved = sections.remove(from);
    sections.insert(if from < to { to - 1 } else { to }, moved);
    for (order, section) in (0_u32..).zip(sections) {
        section.sort_order = f64::from(order);
    }
    Ok(())
}

fn place_board(
    draft: &mut Draft<'_>,
    board: BoardId,
    section: Option<SectionId>,
    before: Option<BoardId>,
) -> Result<(), CommandError> {
    check(draft, section)?;
    let is_linear = draft.board(board)?.linear.is_some();
    if before == Some(board) {
        return Ok(());
    }
    draft.board_mut(board)?.section_id = section;
    let sections: Vec<_> = draft.work.sections.iter().map(|s| s.id).collect();
    // Only the group the board lands in gets a new order.
    let is_in_group = |b: &Board| match section {
        Some(section) => b.section_id == Some(section),
        None => {
            b.linear.is_some() == is_linear && b.section_id.is_none_or(|id| !sections.contains(&id))
        }
    };
    let boards = &draft.work.boards;
    let mut group: Vec<_> = boards.iter().filter(|b| is_in_group(b)).collect();
    group.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
    let mut ids: Vec<_> = group
        .iter()
        .map(|b| b.id)
        .filter(|id| *id != board)
        .collect();
    let at = before.and_then(|before| ids.iter().position(|id| *id == before));
    ids.insert(at.unwrap_or(ids.len()), board);
    for (order, id) in (0_u32..).zip(ids) {
        let order = f64::from(order);
        if draft.board(id)?.sort_order.total_cmp(&order).is_ne() {
            draft.board_mut(id)?.sort_order = order;
        }
    }
    Ok(())
}
