//! Canvases: the pages coordinators draw for the user, and the Studio pages a board is linked to.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::{Canvas, CanvasQuery, LinkedCanvas};
use clawban_domain::board::link::{DeepLink, parse_canvas_link};
use clawban_domain::board::mission_facts::MissionFacts;
use clawban_domain::board::{Board, BoardContext, tidy};
use clawban_domain::ids::{CanvasId, MissionId};
use clawban_domain::mission::model::find;
use clawban_engine::command::{CanvasCommand, CanvasDraft, CommandError, Made};
use clawban_engine::query::Seen;
use clawban_engine::recycle::digest::text_of;
use serde::{Deserialize, Serialize};

use super::args::Flag;
use super::lookup::given;
use super::refusal::Refusal;
use super::show::iso;
use super::sketch::{AFTER_DRAWING, Sketch};
use super::{Answer, Ask, Tool, ToolError};
use crate::authz::Who;

/// The most queries a canvas may declare.
const MAX_QUERIES: usize = 20;
/// The longest name of one.
const QUERY_NAME: usize = 40;

const HOW_TO: &str = "A linked canvas is the board's living tracking page on Vitalize Studio. Read it with the Vitalize \
                      MCP's canvas__get {id}; keep it current with canvas__publish {id, title, tsx or html} (the same id \
                      keeps the link and bumps the version; only the canvas's owner can change it); add PRs or issues to \
                      it with canvas__link {id, refs}.";

#[derive(Serialize)]
struct CanvasInfo {
    id: String,
    title: String,
    version: u32,
    updated: String,
    favorite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    queries: Vec<String>,
    /// The title of the mission it was drawn for.
    #[serde(skip_serializing_if = "Option::is_none")]
    mission: Option<String>,
}

impl CanvasInfo {
    fn of(canvas: &Canvas) -> Self {
        Self {
            id: canvas.id.to_string(),
            title: canvas.title.clone(),
            version: canvas.version,
            updated: iso(canvas.updated_at),
            favorite: canvas.favorite,
            description: canvas.summary.clone(),
            queries: canvas.queries.keys().cloned().collect(),
            mission: None,
        }
    }
}

/// The canvas `id` names, or a link to it, on `board`. Without one it is the latest.
pub(super) fn canvas_on<'b>(board: &'b Board, id: Option<&str>) -> Result<&'b Canvas, Refusal> {
    let mut canvases = board.canvases.iter();
    if let Some(id) = given(id) {
        let link = parse_canvas_link(id).map(|(_, canvas)| canvas);
        let id = link.unwrap_or_else(|| CanvasId::new(id));
        let found = canvases.find(|canvas| canvas.id == id);
        return found.ok_or_else(|| Refusal::NoCanvas(id, board.name.clone()));
    }
    let latest = canvases.max_by_key(|canvas| canvas.updated_at);
    latest.ok_or_else(|| Refusal::NoCanvasYet(board.name.clone()))
}

impl Ask<'_> {
    /// Whose canvases the caller tidies.
    fn tidies(&self) -> tidy::Caller {
        match self.guard.caller.who {
            Who::MissionMate { mission, .. } => tidy::Caller::MissionMate(mission),
            _ => tidy::Caller::Board,
        }
    }

    fn missions_of(&self, board: &Board) -> Vec<MissionFacts> {
        self.engine.view().facts(board, Seen::at(self.engine.now()))
    }

    /// The mission a canvas is said to be for. A mission's mate has only its own.
    fn drawn_for(&self, name: Option<&str>, board: &Board) -> Result<Option<MissionId>, ToolError> {
        let Some(name) = given(name) else {
            return Ok(None);
        };
        if let Who::MissionMate { .. } = self.guard.caller.who {
            return Ok(Some(self.pick_mission(Some(name), board)?.id));
        }
        let missions = self.view.missions_on(board.id);
        Ok(find(Some(name), missions, None).map(|mission| mission.id))
    }
}

/// A query as an agent declares it.
#[derive(Debug, Deserialize)]
struct QueryArg {
    datasource: Option<String>,
    expr: Option<String>,
    sql: Option<String>,
    legend: Option<String>,
}

fn queries(
    declared: Option<BTreeMap<String, QueryArg>>,
) -> Result<BTreeMap<String, CanvasQuery>, Refusal> {
    let declared = declared.unwrap_or_default();
    if declared.len() > MAX_QUERIES {
        return Err(Refusal::TooManyQueries);
    }
    let read = |(name, query): (String, QueryArg)| {
        let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
        if !(1..=QUERY_NAME).contains(&name.len()) || !name.bytes().all(is_plain) {
            return Err(Refusal::QueryName(name));
        }
        let Some(datasource) = given(query.datasource.as_deref()).map(str::to_owned) else {
            return Err(Refusal::QueryWithoutSource(name));
        };
        let filled = |text: Option<String>| text.filter(|text| !text.is_empty());
        let (expr, sql) = (filled(query.expr), filled(query.sql));
        if expr.is_some() == sql.is_some() {
            return Err(Refusal::QueryAsksTwice(name));
        }
        let query = CanvasQuery {
            datasource,
            expr,
            sql,
            legend: query.legend,
        };
        Ok((name, query))
    };
    declared.into_iter().map(read).collect()
}

/// What [`publish`] is to put up.
#[derive(Default)]
struct Page<'a> {
    board: Option<&'a str>,
    id: Option<&'a str>,
    title: Option<&'a str>,
    html: String,
    queries: BTreeMap<String, CanvasQuery>,
    description: Option<String>,
    favorite: Option<bool>,
    mission: Option<&'a str>,
}

fn publish(page: Page<'_>, ask: &Ask<'_>) -> Result<String, ToolError> {
    let board = ask.board_or_own(page.board)?;
    let plan_of = ask.drawn_for(page.mission, board)?;
    let mut warnings = ask.try_queries(&page.queries);
    if let (Some(name), None) = (given(page.mission), plan_of) {
        warnings.push(format!(
            "No mission \"{name}\", so the canvas isn't linked to one."
        ));
    }
    let id = page.id.filter(|id| !id.is_empty());
    if let Some(id) = id {
        // Pages are kept in files by id alone, and macOS doesn't tell "a" from "A" there: this would replace another
        // canvas's page.
        let is_on_it = |c: &Canvas| c.id.as_str() == id;
        let mut all = ask.view.workspace().boards.iter().flat_map(|b| &b.canvases);
        let is_taken = all.any(|c| c.id.as_str().to_lowercase() == id.to_lowercase());
        if is_taken && !board.canvases.iter().any(is_on_it) {
            return Err(Refusal::CanvasElsewhere(id.to_owned()).into());
        }
    }
    let own = match ask.guard.caller.who {
        Who::MissionMate { mission, .. } => Some(mission),
        _ => None,
    };
    let words = text_of(&page.html);
    let draft = CanvasDraft {
        id: id.map(str::to_owned),
        title: page.title.map(str::to_owned),
        html: page.html,
        queries: page.queries,
        summary: page.description,
        favorite: page.favorite,
        mission: own.or(plan_of),
    };
    let publish = CanvasCommand::Publish {
        board: board.id,
        canvas: Box::new(draft),
    };
    let Made::Canvas(canvas) = ask.engine.apply(publish)?.made else {
        return Err(CommandError::CanvasGone.into());
    };
    let Canvas {
        id, title, version, ..
    } = &*canvas;
    let mut said = format!(
        "Published canvas \"{title}\" (id {id}, version {version}) on \"{}\". The user sees it in the captain panel's \
         Canvas tab and inline in this chat. Canvas id: {id}",
        board.name
    );
    if let Some(mission) = plan_of {
        ask.engine.apply(CanvasCommand::SetMissionCanvas {
            board: board.id,
            mission,
            canvas: Some(id.clone()),
        })?;
        let title = ask.view.mission(mission).map(|(_, m)| m.title.as_str());
        let title = title.unwrap_or_default();
        said += &format!(". It is the canvas of mission \"{title}\"");
    }
    ask.note_handoff(board.id, format!("canvas:{id}"), &words)?;
    if canvas.favorite {
        said += " (a favorite: one of the board's main canvases)";
    }
    if canvas.summary.is_none() {
        warnings.push(
            "This canvas has no description. Publish it again with `description`: one line on what it is for."
                .to_owned(),
        );
    }
    if !warnings.is_empty() {
        said += &format!("\nWarnings:\n- {}", warnings.join("\n- "));
    }
    // A new canvas is when the pile grows, so that is when to ask for a tidy.
    if *version == 1 {
        let view = ask.engine.view();
        let board = view.board(board.id).ok_or(CommandError::BoardGone)?;
        let missions = ask.missions_of(board);
        let on = board.with(&missions);
        let nudge = tidy::nudge(on, ask.tidies(), Some(id), ask.engine.now());
        said += &nudge
            .map(|nudge| format!("\n\n{nudge}"))
            .unwrap_or_default();
    }
    Ok(said)
}

pub(super) struct PublishCanvas;

#[derive(Deserialize)]
pub(super) struct PublishArgs {
    board: Option<String>,
    id: Option<String>,
    title: Option<String>,
    html: Option<String>,
    data: Option<BTreeMap<String, QueryArg>>,
    description: Option<String>,
    favorite: Option<Flag>,
    mission: Option<String>,
}

impl Tool for PublishCanvas {
    type Args = PublishArgs;
    type Output = ();

    fn run(args: PublishArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        let html = args.html.filter(|html| given(Some(html)).is_some());
        let page = Page {
            board: args.board.as_deref(),
            id: args.id.as_deref(),
            title: args.title.as_deref(),
            html: html.ok_or(Refusal::NoPage)?,
            queries: queries(args.data)?,
            description: args.description,
            favorite: args.favorite.map(Flag::read).transpose()?,
            mission: args.mission.as_deref(),
        };
        publish(page, ask).map(Answer::Said)
    }
}

pub(super) struct DrawSketch;

#[derive(Deserialize)]
pub(super) struct SketchArgs {
    board: Option<String>,
    id: Option<String>,
    description: Option<String>,
    favorite: Option<Flag>,
    #[serde(flatten)]
    sketch: Sketch,
}

impl Tool for DrawSketch {
    type Args = SketchArgs;
    type Output = ();

    fn run(args: SketchArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        let page = Page {
            board: args.board.as_deref(),
            id: args.id.as_deref(),
            title: args.sketch.title(),
            html: args.sketch.html()?,
            description: args.description,
            favorite: args.favorite.map(Flag::read).transpose()?,
            ..Page::default()
        };
        let said = publish(page, ask)?;
        Ok(Answer::Said(format!("{said}\n\n{AFTER_DRAWING}")))
    }
}

pub(super) struct GetCanvas;

#[derive(Deserialize)]
pub(super) struct GetArgs {
    board: Option<String>,
    id: Option<String>,
}

impl Tool for GetCanvas {
    type Args = GetArgs;
    type Output = ();

    fn run(args: GetArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        // A link to a canvas names its board too.
        let link = args.id.as_deref().and_then(parse_canvas_link);
        let linked = link.map(|(board, _)| board.to_string());
        let board = given(args.board.as_deref()).or(linked.as_deref());
        let board = ask.board_or_own(board)?;
        let canvas = canvas_on(board, args.id.as_deref())?;
        let page = ask.engine.files().canvas_page(&canvas.id);
        let page =
            page.map_err(|why| Refusal::PageUnread(canvas.title.clone(), why.to_string()))?;
        let about = canvas.summary.as_ref().map(|about| format!(" {about}."));
        let mut said = format!(
            "Canvas \"{}\" (id {}, version {}).{}",
            canvas.title,
            canvas.id,
            canvas.version,
            about.unwrap_or_default()
        );
        if canvas.favorite {
            said += " A favorite (main canvas).";
        }
        Ok(Answer::Said(format!("{said} Its HTML:\n\n{page}")))
    }
}

pub(super) struct ListCanvases;

#[derive(Deserialize)]
pub(super) struct BoardArgs {
    board: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Listing {
    board: String,
    canvases: Vec<CanvasInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tidy: Option<String>,
}

/// The mission a canvas was drawn for, else the one that shows it as its plan.
fn mission_of<'a>(canvas: &Canvas, on: BoardContext<'a>) -> Option<&'a MissionFacts> {
    let drawn_for = canvas.mission_id.and_then(|id| on.mission(id));
    let shows = |m: &&MissionFacts| m.canvas_id.as_ref() == Some(&canvas.id);
    drawn_for.or_else(|| on.missions.iter().find(shows))
}

impl Tool for ListCanvases {
    type Args = BoardArgs;
    type Output = Listing;

    fn run(args: BoardArgs, ask: &Ask<'_>) -> Result<Answer<Listing>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let missions = ask.missions_of(board);
        let on = board.with(&missions);
        let now = ask.engine.now();
        let mut lines = Vec::new();
        let mut canvases = Vec::new();
        for canvas in Canvas::listed(&board.canvases) {
            let mission = mission_of(canvas, on);
            let star = if canvas.favorite { "★ " } else { "" };
            let age = tidy::age(canvas.updated_at, now);
            let mut line = format!(
                "{star}{} — id {}, version {}, updated {age}",
                canvas.title, canvas.id, canvas.version
            );
            if let Some(mission) = mission {
                let is_over = if mission.is_open() { "" } else { " (finished)" };
                line += &format!(" · mission \"{}\"{is_over}", mission.title);
            }
            if let Some(about) = &canvas.summary {
                line += &format!(": {about}");
            }
            lines.push(line);
            canvases.push(CanvasInfo {
                mission: mission.map(|mission| mission.title.clone()),
                ..CanvasInfo::of(canvas)
            });
        }
        let mut said = if lines.is_empty() {
            format!("\"{}\" has no canvas yet.", board.name)
        } else {
            lines.join("\n")
        };
        let tidy = tidy::nudge(on, ask.tidies(), None, now);
        if let Some(tidy) = &tidy {
            said += &format!("\n\n{tidy}");
        }
        let board = board.name.clone();
        let listing = Listing {
            board,
            canvases,
            tidy,
        };
        Ok(Answer::Plain(said, listing))
    }
}

pub(super) struct DeleteCanvas;

#[derive(Deserialize)]
pub(super) struct DeleteArgs {
    board: Option<String>,
    id: Option<String>,
    ids: Option<Vec<String>>,
    include_favorites: Option<Flag>,
}

#[derive(Serialize)]
pub(super) struct Deleted {
    id: String,
    deleted: Vec<String>,
    /// What stayed, and why.
    kept: Vec<String>,
    remaining: usize,
}

impl Tool for DeleteCanvas {
    type Args = DeleteArgs;
    type Output = Deleted;

    fn run(args: DeleteArgs, ask: &Ask<'_>) -> Result<Answer<Deleted>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let favorites = args.include_favorites.map(Flag::read).transpose()?;
        let favorites = favorites.unwrap_or(false);
        let mut ids: Vec<&str> = Vec::new();
        for id in args.id.iter().chain(args.ids.iter().flatten()) {
            if let Some(id) = given(Some(id)).filter(|id| !ids.contains(id)) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Err(Refusal::WhichCanvas.into());
        }
        let missions = ask.missions_of(board);
        let on = board.with(&missions);
        let (mut gone, mut kept) = (Vec::<&Canvas>::new(), Vec::new());
        for id in ids {
            let Ok(canvas) = canvas_on(board, Some(id)) else {
                kept.push(format!("{id}: no such canvas"));
                continue;
            };
            if gone.iter().any(|other| other.id == canvas.id) {
                continue;
            }
            match tidy::refusal(canvas, on, ask.tidies(), favorites) {
                Some(why) => kept.push(format!("\"{}\" ({}): {why}", canvas.title, canvas.id)),
                None => gone.push(canvas),
            }
        }
        let Some(first) = gone.first() else {
            return Err(Refusal::NothingDeleted(kept.join("; ")).into());
        };
        let delete = |canvas: &&Canvas| {
            let canvas = canvas.id.clone();
            let board = board.id;
            CanvasCommand::Delete { board, canvas }.into()
        };
        ask.engine.apply_all(gone.iter().map(delete))?;
        let titles: Vec<_> = gone.iter().map(|c| format!("\"{}\"", c.title)).collect();
        let mut said = match titles.as_slice() {
            [one] => format!("Deleted canvas {one}."),
            several => format!(
                "Deleted {} canvases: {}.",
                several.len(),
                several.join(", ")
            ),
        };
        let remaining = board.canvases.len() - gone.len();
        let s = if remaining == 1 { "" } else { "es" };
        said += &format!(" \"{}\" has {remaining} canvas{s} left.", board.name);
        if !kept.is_empty() {
            said += &format!("\nKept:\n- {}", kept.join("\n- "));
        }
        let deleted = Deleted {
            id: first.id.to_string(),
            deleted: gone.iter().map(|canvas| canvas.id.to_string()).collect(),
            kept,
            remaining,
        };
        Ok(Answer::Plain(said, deleted))
    }
}

#[derive(Serialize)]
pub(super) struct Links {
    board: String,
    canvases: Vec<LinkInfo>,
    how_to_use: &'static str,
}

#[derive(Serialize)]
struct LinkInfo {
    id: String,
    title: String,
    link: String,
}

fn links(ask: &Ask<'_>, board: &Board, said: String) -> Result<Answer<Links>, ToolError> {
    let view = ask.engine.view();
    let board = view.board(board.id).ok_or(CommandError::BoardGone)?;
    let info = |canvas: &LinkedCanvas| LinkInfo {
        id: canvas.id.to_string(),
        title: canvas.title.clone(),
        link: canvas.url(),
    };
    let links = Links {
        board: board.name.clone(),
        canvases: board.linked_canvases.iter().map(info).collect(),
        how_to_use: HOW_TO,
    };
    Ok(Answer::Plain(said, links))
}

pub(super) struct LinkedCanvases;

impl Tool for LinkedCanvases {
    type Args = BoardArgs;
    type Output = Links;

    fn run(args: BoardArgs, ask: &Ask<'_>) -> Result<Answer<Links>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let name = &board.name;
        let said = match board.linked_canvases.len() {
            0 => {
                format!("No canvas is linked to \"{name}\" yet. Link one with clawban_link_canvas.")
            }
            count => format!("{count} canvas(es) linked to \"{name}\"."),
        };
        links(ask, board, said)
    }
}

pub(super) struct LinkCanvas;

#[derive(Deserialize)]
pub(super) struct LinkArgs {
    board: Option<String>,
    canvas: Option<String>,
    title: Option<String>,
}

impl Tool for LinkCanvas {
    type Args = LinkArgs;
    type Output = Links;

    fn run(args: LinkArgs, ask: &Ask<'_>) -> Result<Answer<Links>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let canvas = args.canvas.as_deref().and_then(LinkedCanvas::parse_id);
        let canvas = canvas.ok_or(Refusal::NotAStudioCanvas)?;
        ask.engine.apply(CanvasCommand::Link {
            board: board.id,
            canvas: canvas.clone(),
            title: args.title,
        })?;
        let view = ask.engine.view();
        let mut linked = view
            .board(board.id)
            .into_iter()
            .flat_map(|b| &b.linked_canvases);
        let linked = linked
            .find(|c| c.id == canvas)
            .ok_or(CommandError::CanvasGone)?;
        let said = format!(
            "Linked canvas \"{}\" to \"{}\". {}",
            linked.title,
            board.name,
            DeepLink::Board(board.id).markdown()
        );
        links(ask, board, said)
    }
}

pub(super) struct UnlinkCanvas;

#[derive(Deserialize)]
pub(super) struct UnlinkArgs {
    board: Option<String>,
    canvas: Option<String>,
}

impl Tool for UnlinkCanvas {
    type Args = UnlinkArgs;
    type Output = Links;

    fn run(args: UnlinkArgs, ask: &Ask<'_>) -> Result<Answer<Links>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let canvas = args.canvas.as_deref().and_then(LinkedCanvas::parse_id);
        let is_linked = |id: &CanvasId| board.linked_canvases.iter().any(|c| c.id == *id);
        let canvas = canvas.filter(is_linked);
        let canvas = canvas.ok_or_else(|| Refusal::CanvasNotLinked(board.name.clone()))?;
        ask.engine.apply(CanvasCommand::Unlink {
            board: board.id,
            canvas,
        })?;
        links(
            ask,
            board,
            format!("Unlinked the canvas from \"{}\".", board.name),
        )
    }
}
