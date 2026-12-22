//! Canvases: the pages coordinators draw on a board, and the Studio pages it is linked to.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::{Canvas, CanvasQuery, LinkedCanvas};
use clawban_domain::ids::{BoardId, CanvasId, MissionId};

use super::{CommandError, Made};
use crate::engine::Draft;

/// The most bytes a page may have.
pub const HTML_LIMIT: usize = 2_000_000;

/// A page to publish.
#[derive(Clone, Debug, Default)]
pub struct CanvasDraft {
    /// The canvas to replace, or the id a new one gets. `None` makes up an id.
    pub id: Option<String>,
    /// `None` or blank keeps the title it had.
    pub title: Option<String>,
    pub html: String,
    /// The live data the page shows. Replaces what was there.
    pub queries: BTreeMap<String, CanvasQuery>,
    /// `None` keeps it; blank clears it.
    pub summary: Option<String>,
    /// `None` keeps it.
    pub favorite: Option<bool>,
    /// The mission it is about. One that has a mission keeps it.
    pub mission: Option<MissionId>,
}

#[derive(Clone, Debug)]
pub enum CanvasCommand {
    /// Makes a canvas, or a new version of one.
    Publish {
        board: BoardId,
        canvas: Box<CanvasDraft>,
    },
    /// Makes it one of the board's main canvases, or not. That is no new version.
    SetFavorite {
        board: BoardId,
        canvas: CanvasId,
        favorite: bool,
    },
    /// Deletes a canvas and its page.
    Delete {
        board: BoardId,
        canvas: CanvasId,
    },
    /// The canvas a mission shows as its plan.
    SetMissionCanvas {
        board: BoardId,
        mission: MissionId,
        canvas: Option<CanvasId>,
    },
    /// Links a Studio page. One that is linked already keeps its place and takes a new title.
    Link {
        board: BoardId,
        canvas: CanvasId,
        title: Option<String>,
    },
    Unlink {
        board: BoardId,
        canvas: CanvasId,
    },
}

const UNTITLED: &str = "Canvas";

fn title(raw: Option<&str>) -> Option<String> {
    let title = raw.unwrap_or_default().trim();
    (!title.is_empty()).then(|| title.to_owned())
}

impl CanvasCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        let now = draft.now;
        match self {
            Self::Publish { board, canvas } => {
                return publish(draft, board, *canvas).map(|c| Made::Canvas(Box::new(c)));
            }
            Self::SetFavorite {
                board,
                canvas,
                favorite,
            } => find(&mut draft.board_mut(board)?.canvases, &canvas)?.favorite = favorite,
            Self::Delete { board, canvas } => {
                let canvases = &mut draft.board_mut(board)?.canvases;
                find(canvases, &canvas)?;
                canvases.retain(|c| c.id != canvas);
                let missions = draft.work.missions.get_mut(&board);
                for mission in missions.into_iter().flat_map(|m| m.edit()) {
                    if mission.canvas_id.as_ref() == Some(&canvas) {
                        mission.canvas_id = None;
                    }
                }
                draft.files.old_canvas_pages.push(canvas);
            }
            Self::SetMissionCanvas {
                board,
                mission,
                canvas,
            } => {
                let mission = draft.mission_mut(board, mission)?;
                if mission.canvas_id != canvas {
                    mission.canvas_id = canvas;
                    mission.updated_at = now;
                }
            }
            Self::Link {
                board,
                canvas,
                title: name,
            } => {
                let linked = &mut draft.board_mut(board)?.linked_canvases;
                let name = title(name.as_deref());
                match (linked.iter_mut().find(|c| c.id == canvas), name) {
                    (Some(there), Some(name)) => there.title = name,
                    (Some(_), None) => {}
                    (None, name) => linked.push(LinkedCanvas {
                        id: canvas,
                        title: name.unwrap_or_else(|| UNTITLED.to_owned()),
                        added_at: now,
                    }),
                }
            }
            Self::Unlink { board, canvas } => {
                let linked = &mut draft.board_mut(board)?.linked_canvases;
                linked.retain(|c| c.id != canvas);
            }
        }
        Ok(Made::Nothing)
    }
}

fn find<'c>(canvases: &'c mut [Canvas], id: &CanvasId) -> Result<&'c mut Canvas, CommandError> {
    let found = canvases.iter_mut().find(|c| c.id == *id);
    found.ok_or(CommandError::CanvasGone)
}

fn publish(
    draft: &mut Draft<'_>,
    board: BoardId,
    page: CanvasDraft,
) -> Result<Canvas, CommandError> {
    if page.html.len() > HTML_LIMIT {
        return Err(CommandError::CanvasTooLarge);
    }
    let now = draft.now;
    let [a, b, c, d, e, ..] = draft.seed.bytes();
    let is_it = |c: &Canvas| Some(c.id.as_str()) == page.id.as_deref();
    let there = draft.board(board)?.canvases.iter().position(is_it);
    if let (None, Some(id)) = (there, &page.id) {
        let mut all = draft.work.boards.iter().flat_map(|b| &b.canvases);
        // A valid id is ASCII.
        if all.any(|c| c.id.as_str().eq_ignore_ascii_case(id)) {
            return Err(CommandError::CanvasIdTaken(id.clone()));
        }
    }
    let canvases = &mut draft.board_mut(board)?.canvases;
    let name = title(page.title.as_deref());
    let index = if let Some(index) = there {
        let canvas = &mut canvases[index];
        canvas.version += 1;
        canvas.updated_at = now;
        if let Some(name) = name {
            canvas.title = name;
        }
        index
    } else {
        let id = match &page.id {
            Some(id) if CanvasId::is_valid(id) => CanvasId::new(id),
            Some(_) => return Err(CommandError::BadCanvasId),
            None => CanvasId::random_from([a, b, c, d, e]),
        };
        canvases.push(Canvas {
            id,
            title: name.unwrap_or_else(|| UNTITLED.to_owned()),
            version: 1,
            updated_at: now,
            queries: BTreeMap::new(),
            summary: None,
            favorite: false,
            mission_id: None,
        });
        canvases.len() - 1
    };
    let canvas = &mut canvases[index];
    canvas.queries = page.queries;
    canvas.mission_id = canvas.mission_id.or(page.mission);
    if let Some(summary) = &page.summary {
        canvas.summary = Canvas::clean_summary(summary);
    }
    canvas.favorite = page.favorite.unwrap_or(canvas.favorite);
    let canvas = canvas.clone();
    let id = canvas.id.clone();
    draft.files.canvas_pages.push((id, page.html));
    Ok(canvas)
}
