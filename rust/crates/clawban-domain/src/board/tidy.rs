//! Keeping a board's canvases few: who may delete which, and the nudge once there are too many. Coordinators draw canvas
//! after canvas, and the one that matters gets buried.

use super::BoardContext;
use super::canvas::Canvas;
use super::mission_facts::MissionFacts;
use crate::ids::{CanvasId, MissionId};
use crate::time::Timestamp;

/// More canvases than this, and a coordinator is asked to tidy up.
pub const THRESHOLD: usize = 6;
/// Most canvases the nudge names.
const NAMED: usize = 8;

/// Who wants to delete canvases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    /// The board's captain or minion, or anyone else.
    Board,
    /// This mission's own mate.
    MissionMate(MissionId),
}

/// The mission a canvas belongs to: the one it was drawn for, else the one that shows it as its plan.
pub fn owner<'a>(canvas: &Canvas, on: BoardContext<'a>) -> Option<&'a MissionFacts> {
    let drawn_for = canvas.mission_id.and_then(|id| on.mission(id));
    drawn_for.or_else(|| {
        on.missions
            .iter()
            .find(|m| m.canvas_id.as_ref() == Some(&canvas.id))
    })
}

/// Its own mate looks after the mission's canvases.
fn is_looked_after(mission: &MissionFacts) -> bool {
    mission.is_open() && mission.mate.is_some()
}

/// Why `caller` may not delete the canvas, or `None` when it may.
pub fn refusal(
    canvas: &Canvas,
    on: BoardContext<'_>,
    caller: Caller,
    include_favorites: bool,
) -> Option<String> {
    let owner = owner(canvas, on);
    match (caller, owner) {
        (Caller::MissionMate(_), None) => {
            return Some(
                "it is the board's, not your mission's (ask the board's captain with clawban_post_to_board)"
                    .to_owned(),
            );
        }
        (Caller::MissionMate(own), Some(m)) if m.id != own => {
            return Some(format!("it belongs to mission \"{}\", not yours", m.title));
        }
        (Caller::Board, Some(m)) if is_looked_after(m) => {
            return Some(format!(
                "it belongs to mission \"{}\", which is still open and has its own mate",
                m.title
            ));
        }
        _ => {}
    }
    if let Some(m) = owner.filter(|m| m.is_open() && m.canvas_id.as_ref() == Some(&canvas.id)) {
        return Some(format!(
            "it is the plan of mission \"{}\", which is still open: update it instead",
            m.title
        ));
    }
    (canvas.favorite && !include_favorites).then(|| {
        "it is a favorite (a main canvas): delete it only if the user asked, with include_favorites: true"
            .to_owned()
    })
}

/// How many canvases count against [`THRESHOLD`] for this caller.
pub fn count(on: BoardContext<'_>, caller: Caller) -> usize {
    let counts = |c: &&Canvas| match caller {
        Caller::MissionMate(own) => owner(c, on).is_some_and(|m| m.id == own),
        Caller::Board => !owner(c, on).is_some_and(is_looked_after),
    };
    on.board.canvases.iter().filter(counts).count()
}

/// What this caller may delete, the longest untouched first.
fn candidates<'a>(
    on: BoardContext<'a>,
    caller: Caller,
    except: Option<&CanvasId>,
) -> Vec<&'a Canvas> {
    let mut out: Vec<_> = on
        .board
        .canvases
        .iter()
        .filter(|c| Some(&c.id) != except && refusal(c, on, caller, false).is_none())
        .collect();
    out.sort_by_key(|c| (c.updated_at, &c.id));
    out
}

/// Asks the caller to tidy up and names what could go, once there are too many and something can.
pub fn nudge(
    on: BoardContext<'_>,
    caller: Caller,
    just_published: Option<&CanvasId>,
    now: Timestamp,
) -> Option<String> {
    let count = count(on, caller);
    let list = candidates(on, caller, just_published);
    if count <= THRESHOLD || list.is_empty() {
        return None;
    }
    let place = match caller {
        Caller::Board => format!("\"{}\"", on.board.name),
        Caller::MissionMate(_) => "Your mission".to_owned(),
    };
    let mut lines: Vec<_> = list
        .iter()
        .take(NAMED)
        .map(|c| {
            let about = c.summary.as_ref().map(|s| format!(": {s}"));
            let age = age(c.updated_at, now);
            format!(
                "- {} — id {}, updated {age}{}",
                c.title,
                c.id,
                about.unwrap_or_default()
            )
        })
        .collect();
    if list.len() > NAMED {
        lines.push(format!(
            "- …and {} more (clawban_canvas_list)",
            list.len() - NAMED
        ));
    }
    Some(format!(
        "Tidy up: {place} has {count} canvases now, which buries the ones that matter. Fold whatever is still useful from \
         these into the main canvas (or one that replaces several), then delete the rest in one call with \
         clawban_canvas_delete {{ids: [...]}}. Oldest first:\n{}",
        lines.join("\n")
    ))
}

/// "5m ago", "3h ago", "2d ago"; never less than a minute.
pub fn age(at: Timestamp, now: Timestamp) -> String {
    let seconds = now.since(at).as_seconds().max(0);
    match seconds {
        ..3600 => format!("{}m ago", (seconds / 60).max(1)),
        3600..86_400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::board::fixtures::{T0, after, mission_id, personal_board};
    use crate::board::mission_facts::MissionStanding;
    use crate::coordinator::MissionMate;

    fn canvas(id: &str, updated_at: Timestamp) -> Canvas {
        Canvas {
            id: CanvasId::new(id),
            title: id.to_uppercase(),
            version: 1,
            updated_at,
            queries: std::collections::BTreeMap::default(),
            summary: None,
            favorite: false,
            mission_id: None,
        }
    }

    fn mission(standing: MissionStanding) -> MissionFacts {
        MissionFacts {
            mate: Some(MissionMate::new("mission-mate-1", T0)),
            ..MissionFacts::new(mission_id(), "S2S", "Services", standing)
        }
    }

    /// A board with a sketch, a mission's plan, a draft its mate drew, and a favorite.
    fn board(mission: &mut MissionFacts) -> Board {
        let mut board = personal_board("Plans");
        mission.canvas_id = Some("plan".into());
        let draft = Canvas {
            mission_id: Some(mission.id),
            ..canvas("draft", T0)
        };
        let status = Canvas {
            favorite: true,
            ..canvas("status", T0)
        };
        board.canvases = vec![canvas("sketch", T0), canvas("plan", T0), draft, status];
        board
    }

    fn deletable(board: &Board, missions: &[MissionFacts], caller: Caller) -> Vec<String> {
        let on = board.with(missions);
        let free = |c: &&Canvas| refusal(c, on, caller, false).is_none();
        board
            .canvases
            .iter()
            .filter(free)
            .map(|c| c.id.to_string())
            .collect()
    }

    #[test]
    fn a_mission_mate_tidies_only_its_own_missions_canvases() {
        let mut mission = mission(MissionStanding::Underway);
        let board = board(&mut mission);
        let mate = Caller::MissionMate(mission.id);
        let missions = [mission];
        assert_eq!(deletable(&board, &missions, mate), ["draft"]);
        let on = board.with(&missions);
        let why = |i: usize| refusal(&board.canvases[i], on, mate, false).unwrap();
        assert!(why(0).contains("the board's, not your mission's"));
        assert!(why(1).contains("still open"));
        let other = Caller::MissionMate(mission_id());
        let why = refusal(&board.canvases[2], on, other, false).unwrap();
        assert!(why.contains("not yours"), "{why}");
    }

    #[test]
    fn the_captain_leaves_an_open_missions_canvases_to_its_mate_then_tidies_them_once_it_is_done() {
        let mut open = mission(MissionStanding::Underway);
        let board = board(&mut open);
        let closed = MissionFacts {
            standing: MissionStanding::Closed,
            ..open.clone()
        };
        assert_eq!(deletable(&board, &[open], Caller::Board), ["sketch"]);
        let closed = [closed];
        assert_eq!(
            deletable(&board, &closed, Caller::Board),
            ["sketch", "plan", "draft"]
        );
        let favorite = &board.canvases[3];
        let on = board.with(&closed);
        assert_eq!(refusal(favorite, on, Caller::Board, true), None);
    }

    #[test]
    fn an_open_missions_canvases_dont_count_against_the_captain() {
        let mission = mission(MissionStanding::Underway);
        let mate = Caller::MissionMate(mission.id);
        let mut board = personal_board("Plans");
        board.canvases = (0..=THRESHOLD)
            .map(|n| Canvas {
                mission_id: Some(mission.id),
                ..canvas(&format!("m{n}"), T0)
            })
            .collect();
        let missions = [mission];
        let on = board.with(&missions);
        assert_eq!(nudge(on, Caller::Board, None, T0), None);
        assert!(nudge(on, mate, None, T0).is_some());
    }

    #[test]
    fn past_the_threshold_the_nudge_names_the_oldest_first() {
        let mut board = personal_board("Plans");
        board.canvases = (0..THRESHOLD)
            .map(|n| canvas(&format!("c{n}"), after(100 - i64::try_from(n).unwrap())))
            .collect();
        board.canvases[0].favorite = true;
        let on = board.with(&[]);
        assert_eq!(nudge(on, Caller::Board, None, after(200)), None);
        board.canvases.push(canvas("new", after(200)));
        let on = board.with(&[]);
        let text = nudge(on, Caller::Board, Some(&"new".into()), after(200)).unwrap();
        assert!(text.contains("clawban_canvas_delete {ids"), "{text}");
        assert!(!text.contains("C0 —"), "favorites aren't offered up");
        assert!(!text.contains("NEW —"), "nor the canvas just drawn");
        assert!(text.find("C5 —").unwrap() < text.find("C1 —").unwrap());
    }

    #[test]
    fn age_is_compact() {
        assert_eq!(age(T0, T0), "1m ago");
        assert_eq!(age(T0, after(7200)), "2h ago");
        assert_eq!(age(T0, after(3 * 86_400)), "3d ago");
    }
}
