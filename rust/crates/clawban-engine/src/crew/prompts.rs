//! What the captain, the minion and a mission mate are told when they start. The words are in `texts/`; the sections
//! that also go out as updates to running threads come from the domain, so both always say the same.

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::mission::mates::MateBrief;
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::site::Site;

use super::brief;

/// A section that `coordinator::updates` sends as well.
macro_rules! shared {
    ($name:literal) => {
        include_str!(concat!(
            "../../../clawban-domain/src/coordinator/updates/texts/",
            $name,
            ".md"
        ))
    };
}

macro_rules! own {
    ($name:literal) => {
        include_str!(concat!("texts/", $name, ".md"))
    };
}

/// Sent to a running captain when its board gets a minion.
pub fn minion_split_note() -> &'static str {
    own!("minion_split_note").trim_end()
}

/// What `{{name}}` in a text stands for.
enum Part {
    /// A text that can hold more of them.
    Section(&'static str),
    /// Put in as it is.
    Value(String),
}

fn section(name: &str) -> Option<&'static str> {
    Some(match name {
        "answers_to_your_messages" => shared!("answers_to_your_messages"),
        "board_canvas" => shared!("board_canvas"),
        "canvas_tidying" => shared!("canvas_tidying"),
        "chat_budget" => shared!("chat_budget"),
        "decision_brief" => shared!("decision_brief"),
        "draw_in_chat" => shared!("draw_in_chat"),
        "minion_and_captain" => shared!("minion_and_captain"),
        "mission_canvas" => shared!("mission_canvas"),
        "mission_mentions" => shared!("mission_mentions"),
        "multi_step_cards" => shared!("multi_step_cards"),
        "show_board" => shared!("show_board"),
        "subtasks_guidance" => shared!("subtasks_guidance"),
        "watch_prs" => shared!("watch_prs"),
        "ask_with_options" => own!("ask_with_options"),
        "canvas_rules" => own!("canvas_rules"),
        "hands_off" => own!("hands_off"),
        "relay_agent_questions" => own!("relay_agent_questions"),
        "rex_rules" => own!("rex_rules"),
        "rex_tools" => own!("rex_tools"),
        "tools" => own!("tools"),
        _ => return None,
    })
}

/// Fills in `text`. A name nothing knows stays as it is, which a test looks for.
fn fill(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.trim_end();
    while let Some((before, after)) = rest.split_once("{{") {
        out.push_str(before);
        let Some((name, after)) = after.split_once("}}") else {
            out.push_str("{{");
            rest = after;
            continue;
        };
        let part = section(name).map(Part::Section);
        match part.or_else(|| value(name).map(Part::Value)) {
            Some(Part::Section(text)) => out.push_str(&fill(text, value)),
            Some(Part::Value(value)) => out.push_str(&value),
            None => out.push_str(&format!("{{{{{name}}}}}")),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// What the prompts of a board need to know.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub site: Site<'a>,
    /// The user's standing instructions for every board.
    pub instructions: &'a str,
}

impl Scene<'_> {
    const fn board(&self) -> &Board {
        self.site.board
    }

    fn value(&self, name: &str) -> Option<String> {
        let board = self.board();
        Some(match name {
            "board_name" => board.name.clone(),
            "board_id" => board.id.to_string(),
            "board_link" => DeepLink::Board(board.id).markdown(),
            "sync" => sync_rule(board),
            "linked_canvases" => linked_canvases(board),
            "missions" => {
                // The update says how many stages run at once unless the user chose.
                let max = self.site.max_parallel;
                shared!("missions")
                    .trim_end()
                    .replace("up to 2 ", &format!("up to {max} "))
                    .replace("up to cap 2", &format!("up to cap {max}"))
            }
            _ => return None,
        })
    }

    fn prompt(&self, text: &str) -> String {
        let filled = fill(text, &|name| self.value(name));
        filled + &standing_instructions(self.instructions, self.board())
    }

    /// The captain's: alone, or beside the board's minion.
    pub fn captain(&self) -> String {
        let board = self.board();
        self.prompt(match (board.rex.is_some(), board.minion.is_some()) {
            (false, false) => own!("captain"),
            (false, true) => own!("captain_with_minion"),
            (true, false) => own!("rex_captain"),
            (true, true) => own!("rex_captain_with_minion"),
        })
    }

    pub fn minion(&self) -> String {
        self.prompt(if self.board().rex.is_some() {
            own!("rex_minion")
        } else {
            own!("minion")
        })
    }

    pub fn mission_mate(&self, mission: &Mission, brief: MateBrief) -> String {
        let value = |name: &str| {
            Some(match name {
                "mission_title" => mission.title.clone(),
                "mission_id" => mission.id.to_string(),
                "mission_link" => DeepLink::Mission(mission.id).markdown(),
                "brief" => brief::of(mission, &self.site),
                "canvas" => match &mission.canvas_id {
                    Some(id) => format!("`{id}` "),
                    None => String::new(),
                },
                "rex_note" if self.board().rex.is_some() => {
                    " Agents on this board run in Rex terminal panes; the tools are the same."
                        .to_owned()
                }
                "rex_note" => String::new(),
                _ => return self.value(name),
            })
        };
        let start = match brief {
            MateBrief::Planning => own!("mission_mate_start"),
            MateBrief::Handoff => own!("mission_mate_handoff"),
        };
        let prompt = fill(own!("mission_mate"), &value);
        let start = fill(start, &value);
        let instructions = standing_instructions(self.instructions, self.board());
        format!("{prompt}\n\n{start}{instructions}")
    }
}

fn sync_rule(board: &Board) -> String {
    let mut rule = match &board.linear {
        None => "This is a local board (not synced to Linear).".to_owned(),
        Some(LinearLink {
            team_key,
            team_name,
            project_name,
            ..
        }) => format!(
            "The board mirrors Linear ({}, team {team_key}). Cards you add or edit sync to Linear automatically; keep \
             titles and notes good enough to read as Linear issues. Each synced card's `linear.assignee` is who the \
             issue is assigned to in Linear (`is_you: true` is the user). Use it when the user talks about who owns \
             work, e.g. \"my cards\" or \"what's Sam working on\". Assignment is changed in Linear, not through \
             Clawban.",
            project_name.as_ref().unwrap_or(team_name)
        ),
    };
    if !board.pr_labels.is_empty() {
        let labels: Vec<_> = board.pr_labels.iter().map(|l| format!("`{l}`")).collect();
        rule += &format!(
            " Clawban automatically adds the GitHub labels {} to every PR an agent opens for this board's cards \
             (unless a card has its own PR labels), so agents don't need to label their PRs.",
            labels.join(", ")
        );
    }
    rule
}

fn linked_canvases(board: &Board) -> String {
    if board.linked_canvases.is_empty() {
        return String::new();
    }
    let canvases = board.linked_canvases.iter();
    let list: Vec<_> = canvases
        .map(|c| format!("{} ({}, id `{}`)", c.title, c.url(), c.id))
        .collect();
    format!(" Linked now: {}.", list.join("; "))
}

/// The user's instructions for every board, then this board's. `None` when there are none.
pub fn instructions_text(global: &str, board: &Board) -> Option<String> {
    let own = board.captain_instructions.as_deref().unwrap_or_default();
    let parts = [("For every board", global), ("For this board", own)];
    let filled: Vec<_> = parts
        .into_iter()
        .map(|(label, text)| (label, text.trim()))
        .filter(|(_, text)| !text.is_empty())
        .map(|(label, text)| format!("{label}:\n{text}"))
        .collect();
    (!filled.is_empty()).then(|| filled.join("\n\n"))
}

fn standing_instructions(global: &str, board: &Board) -> String {
    instructions_text(global, board).map_or_else(String::new, |text| {
        format!(
            "\n\n## The user's standing instructions\nFollow these on every card and event, on top of the rules above. \
             `clawban_board_status` always returns the current ones.\n\n{text}"
        )
    })
}
