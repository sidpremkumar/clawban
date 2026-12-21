//! Versioned changes to the coordinators' instructions.
//!
//! A running thread only ever saw its starting prompt, so when the prompt gains something, an entry here tells every
//! thread below that version once. Threads Clawban starts begin at [`CURRENT_VERSION`]; adopted ones have no version
//! and get everything. The texts are in `updates/texts/`.

use crate::board::BoardContext;
use crate::ids::{MissionId, ThreadId};

/// The newest version. Raise it with every new entry.
pub const CURRENT_VERSION: u32 = 28;

/// The part a coordinator plays on its board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The captain of a board without a minion: it runs the board too.
    Captain,
    /// The captain of a board whose minion runs it.
    CaptainWithMinion,
    Minion,
    MissionMate(MissionId),
}

/// Who an entry is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Audience {
    All,
    Captains,
    CaptainAlone,
    CaptainWithMinion,
    Minion,
    MissionMate,
    NotMinion,
    /// Threads that hear a board's or mission's events.
    GetsEvents,
}

impl Audience {
    const fn includes(self, role: Role) -> bool {
        match self {
            Self::All => true,
            Self::Captains => matches!(role, Role::Captain | Role::CaptainWithMinion),
            Self::CaptainAlone => matches!(role, Role::Captain),
            Self::CaptainWithMinion => matches!(role, Role::CaptainWithMinion),
            Self::Minion => matches!(role, Role::Minion),
            Self::MissionMate => matches!(role, Role::MissionMate(_)),
            Self::NotMinion => !matches!(role, Role::Minion),
            Self::GetsEvents => !matches!(role, Role::CaptainWithMinion),
        }
    }
}

/// One change to the instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub version: u32,
    audience: Audience,
    text: &'static str,
}

impl Entry {
    /// What changed, in Markdown.
    pub fn text(&self) -> &'static str {
        self.text.trim_end()
    }
}

const fn entry(version: u32, audience: Audience, text: &'static str) -> Entry {
    Entry {
        version,
        audience,
        text,
    }
}

/// Every change, oldest first. Version 8 told threads about a name that is no longer used, so it has no entries.
const ENTRIES: &[Entry] = &[
    entry(
        1,
        Audience::NotMinion,
        include_str!("updates/texts/draw_in_chat.md"),
    ),
    entry(1, Audience::All, include_str!("updates/texts/canvas.md")),
    entry(
        1,
        Audience::CaptainWithMinion,
        include_str!("updates/texts/minion_split.md"),
    ),
    entry(
        2,
        Audience::GetsEvents,
        include_str!("updates/texts/outside_signals.md"),
    ),
    entry(
        3,
        Audience::GetsEvents,
        include_str!("updates/texts/subtasks_guidance.md"),
    ),
    entry(
        4,
        Audience::CaptainAlone,
        include_str!("updates/texts/draw_in_chat.md"),
    ),
    entry(
        4,
        Audience::CaptainWithMinion,
        include_str!("updates/texts/captain_inbox.md"),
    ),
    entry(
        4,
        Audience::Minion,
        include_str!("updates/texts/minion_and_captain.md"),
    ),
    entry(
        5,
        Audience::CaptainWithMinion,
        include_str!("updates/texts/captain_triages_inbox.md"),
    ),
    entry(
        5,
        Audience::Minion,
        include_str!("updates/texts/inbox_writing.md"),
    ),
    entry(
        6,
        Audience::NotMinion,
        include_str!("updates/texts/sketch_first.md"),
    ),
    entry(
        6,
        Audience::Minion,
        include_str!("updates/texts/sketch_inbox.md"),
    ),
    entry(
        7,
        Audience::All,
        include_str!("updates/texts/multi_step_cards.md"),
    ),
    entry(
        9,
        Audience::NotMinion,
        include_str!("updates/texts/chat_budget.md"),
    ),
    entry(
        10,
        Audience::All,
        include_str!("updates/texts/themed_canvases.md"),
    ),
    entry(
        10,
        Audience::All,
        include_str!("updates/texts/canvas_organizing.md"),
    ),
    entry(
        11,
        Audience::NotMinion,
        include_str!("updates/texts/ask_with_options.md"),
    ),
    entry(
        11,
        Audience::Minion,
        include_str!("updates/texts/minion_no_ask_tool.md"),
    ),
    entry(
        12,
        Audience::NotMinion,
        include_str!("updates/texts/show_board.md"),
    ),
    entry(
        13,
        Audience::All,
        include_str!("updates/texts/watch_prs.md"),
    ),
    entry(
        14,
        Audience::CaptainWithMinion,
        include_str!("updates/texts/captain_says_what_it_handles.md"),
    ),
    entry(
        14,
        Audience::Minion,
        include_str!("updates/texts/minion_skips_what_captain_handles.md"),
    ),
    entry(
        15,
        Audience::NotMinion,
        include_str!("updates/texts/missions.md"),
    ),
    entry(
        16,
        Audience::NotMinion,
        include_str!("updates/texts/relay_agent_questions.md"),
    ),
    entry(
        16,
        Audience::Minion,
        include_str!("updates/texts/agent_questions_go_to_captain.md"),
    ),
    entry(
        17,
        Audience::NotMinion,
        include_str!("updates/texts/mission_canvas.md"),
    ),
    entry(
        18,
        Audience::NotMinion,
        include_str!("updates/texts/mission_mentions.md"),
    ),
    entry(
        19,
        Audience::All,
        include_str!("updates/texts/canvas_pictures.md"),
    ),
    entry(
        20,
        Audience::Captains,
        include_str!("updates/texts/mission_mates.md"),
    ),
    entry(
        21,
        Audience::Captains,
        include_str!("updates/texts/answers_to_your_messages.md"),
    ),
    entry(
        21,
        Audience::Minion,
        include_str!("updates/texts/minion_leaves_captain_answers.md"),
    ),
    entry(
        22,
        Audience::Captains,
        include_str!("updates/texts/decision_brief.md"),
    ),
    entry(
        23,
        Audience::Captains,
        include_str!("updates/texts/board_canvas.md"),
    ),
    entry(
        24,
        Audience::Captains,
        include_str!("updates/texts/renamed_to_captain.md"),
    ),
    entry(
        24,
        Audience::Minion,
        include_str!("updates/texts/renamed_to_captain_minion.md"),
    ),
    entry(
        24,
        Audience::MissionMate,
        include_str!("updates/texts/renamed_to_captain_mission_mate.md"),
    ),
    entry(
        25,
        Audience::All,
        include_str!("updates/texts/canvas_tidying.md"),
    ),
    entry(
        26,
        Audience::NotMinion,
        include_str!("updates/texts/mission_stage_waves.md"),
    ),
    entry(
        27,
        Audience::NotMinion,
        include_str!("updates/texts/mission_scoping_acceptance_and_amendments.md"),
    ),
    entry(
        28,
        Audience::All,
        include_str!("updates/texts/mission_five_lens_plan_review.md"),
    ),
];

/// What a captain does with new Inbox items. `inbox_link` says where the user finds them.
pub fn inbox_triage(inbox_link: &str) -> String {
    include_str!("updates/texts/inbox_triage.md")
        .trim_end()
        .replace("{inbox_link}", inbox_link)
}

/// The part `thread` plays on the board; `None` when it coordinates nothing there.
pub fn role(thread: &ThreadId, on: BoardContext<'_>) -> Option<Role> {
    let board = on.board;
    if board
        .minion
        .as_ref()
        .is_some_and(|m| m.thread.thread_id == *thread)
    {
        return Some(Role::Minion);
    }
    if board
        .captain
        .as_ref()
        .is_some_and(|c| c.thread.thread_id == *thread)
    {
        return Some(if board.minion.is_some() {
            Role::CaptainWithMinion
        } else {
            Role::Captain
        });
    }
    on.mission_with_mate(thread)
        .map(|m| Role::MissionMate(m.id))
}

/// What a thread told up to `since` still needs, in order.
pub fn pending(since: Option<u32>, role: Role) -> Vec<Entry> {
    let is_new = |e: &&Entry| e.version > since.unwrap_or(0) && e.audience.includes(role);
    ENTRIES.iter().filter(is_new).copied().collect()
}

/// The one message for a thread at `since`; `None` when nothing applies to it, and it is then just marked current.
pub fn message(since: Option<u32>, role: Role) -> Option<String> {
    let all = pending(since, role);
    // An entry that a later one repeats is sent once, in its newer place.
    let is_repeated = |i: usize, e: &Entry| {
        all[i + 1..]
            .iter()
            .any(|later| later.text().contains(e.text()))
    };
    let items: Vec<_> = all
        .iter()
        .enumerate()
        .filter(|(i, e)| !is_repeated(*i, e))
        .collect();
    if items.is_empty() {
        return None;
    }
    let who = match role {
        Role::Minion => "board's minion",
        Role::MissionMate(_) => "mission's mate",
        Role::Captain | Role::CaptainWithMinion => "board's captain",
    };
    let list: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(n, (_, e))| format!("{}. {}", n + 1, e.text()))
        .collect();
    Some(format!(
        "[Clawban] Your instructions as this {who} have been updated. What changed:\n\n{}\n\nThese replace anything older \
         in your starting instructions. Reply in one line to confirm.",
        list.join("\n\n")
    ))
}
