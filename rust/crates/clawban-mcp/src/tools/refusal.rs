//! What a tool that changes something says when it won't. Each says what to do instead.

use clawban_domain::board::icon::IconError;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::ids::{CardId, RexBlockId, RexSessionId, RexWindowId, ThreadId};
use clawban_engine::crew::CrewError;
use clawban_engine::for_mcp::{DbError, LinearError, ModelError};
use clawban_engine::ports::PictureError;
use clawban_engine::sync::due_today::DueTodayFailed;

use super::Ask;
use super::show::HANDS_OFF;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Refusal {
    #[error(
        "\"{title}\" is marked hands-off: {HANDS_OFF} {tool} is not allowed on it. Leave it alone and tell the user if \
         it needs attention. {link}"
    )]
    HandsOff {
        title: String,
        tool: String,
        link: String,
    },
    #[error("The card's board no longer exists.")]
    CardWithoutBoard,
    #[error("No fields to update.")]
    NothingToUpdate,

    #[error("Missing `name`.")]
    NoName,
    #[error("`name` can't be empty.")]
    EmptyName,
    #[error("kind must be \"personal\" or \"linear\".")]
    Kind,
    #[error("`runtime` must be \"t3\" or \"rex\".")]
    Runtime,
    #[error("Rex runtime is not enabled. Enable Rex Runtime in Clawban Settings first.")]
    RexIsOff,
    #[error(
        "`runtime: \"rex\"` requires `repo` (a registered local repository; see clawban_list_repos)."
    )]
    NoRepo,
    #[error(
        "Repository \"{0}\" is not registered in Clawban. Register repos in Settings → Rex Runtime first.{1}"
    )]
    UnknownRepo(String, String),
    #[error("Invalid `base_branch` \"{0}\".")]
    BaseBranch(String),
    #[error("Unknown `cli` \"{0}\". Use claude, codex, or agy.")]
    Cli(String),
    #[error(
        "Invalid model slug \"{0}\". Allowed: letters, digits, ., _, :, /, - (1–80 chars, starting with alphanumeric)."
    )]
    ModelSlug(String),
    #[error("`start_mate: true` requires `t3_project`.")]
    StartNeedsProject,
    #[error("Link a `t3_project` before setting `{0}`.")]
    NeedsProject(&'static str),
    #[error("models.{0}: {1}")]
    Model(String, ModelError),
    #[error("models.{0} object requires `model`.")]
    ModelWithoutName(String),
    #[error("Unknown key \"{0}\" in `models`. Use mate (the captain), minion, agent or all.")]
    ModelKey(String),

    #[error("confirm_name must be exactly \"{0}\" to delete this board.")]
    ConfirmName(String),
    #[error(
        "\"{0}\" is a Linear board. Clawban won't delete it over MCP; the user can remove it in the app."
    )]
    LinearBoard(String),
    #[error("An agent is still working on \"{0}\". Stop it before deleting the board.")]
    AgentAtWork(String),

    #[error("Pass icon_emoji or icon_image_url, not both.")]
    TwoIcons,
    #[error("Pass exactly one of `emoji`, `image_url`, `image_path` or `clear: true`.")]
    OneIcon,
    #[error(
        "\"{0}\" isn't an emoji. Pass the emoji character itself (e.g. 🚀), not a :shortcode:."
    )]
    NotAnEmoji(String),
    #[error(transparent)]
    Picture(#[from] PictureError),
    #[error("image_path must be an absolute path.")]
    RelativePath,
    #[error("No image file at {0}.")]
    NoImage(String),
    #[error("Couldn't read {0}: {1}")]
    UnreadableImage(String, std::io::Error),
    #[error(transparent)]
    Icon(#[from] IconError),

    #[error(
        "`cards` must be a non-empty array of {{title, notes?, priority?, column?, labels?, due_date?}}."
    )]
    NoCards,
    #[error("At most 50 cards per call (got {0}). Split them up.")]
    TooManyCards(usize),
    #[error("Card {0} has no title.")]
    CardWithoutTitle(usize),
    #[error("Card {number} (\"{title}\"): {why}")]
    BadCard {
        number: usize,
        title: String,
        why: String,
    },
    #[error("Unknown priority \"{0}\". Use urgent, high, medium, low or none.")]
    Priority(String),
    #[error("due_date \"{0}\" isn't yyyy-mm-dd.")]
    DueDate(String),
    #[error("Missing `labels`. Pass an array of label names, or [] to turn labelling off.")]
    NoLabels,

    #[error(
        "Linear isn't connected. Ask the user to sign in with Linear (or paste an API key) in Clawban → Settings (⌘,) → \
         Linear."
    )]
    NoLinear,
    #[error(transparent)]
    Linear(#[from] LinearError),
    #[error("Missing `linear_team`. Pass a team id, key or name (see clawban_list_linear_teams).")]
    NoTeam,
    #[error("No Linear team \"{0}\". Teams: {1}.")]
    UnknownTeam(String, String),
    #[error("No project \"{0}\" in team {1}. Use clawban_list_linear_projects.")]
    UnknownProject(String, String),
    #[error("Missing `issue`. Pass an identifier like ENG-123 or a Linear issue URL.")]
    NoIssue,
    #[error("\"{0}\" isn't a Linear issue identifier (like ENG-123) or issue URL.")]
    NotAnIssue(String),

    #[error("T3 Code's CLI isn't installed (~/.t3/bin/t3). Open T3 Code once to install it.")]
    NoT3,
    #[error("No T3 Code projects found. Add the repo in T3 Code first.")]
    NoT3Projects,
    #[error("Couldn't read T3 Code's projects: {0}")]
    T3(#[from] DbError),
    #[error("No T3 Code project \"{0}\". Projects: {1}. Add the repo in T3 Code if it's missing.")]
    UnknownT3Project(String, String),
    #[error("Missing `thread`. Pass a T3 thread id or its thread link.")]
    NoThread,
    #[error(
        "Thread {0} is the captain or minion of board \"{1}\"; it can't be imported as a card."
    )]
    ThreadCoordinates(ThreadId, String),
    #[error("Thread {0} is already on board \"{1}\" (card {2}). {3}")]
    ThreadOnCard(ThreadId, String, CardId, String),
    #[error("No T3 thread {0} in any T3 Code project.{failed} Is T3 Code running?", failed = failed(.1))]
    UnknownThread(ThreadId, Vec<String>),
    #[error("Thread {0}'s T3 project isn't available.")]
    ThreadWithoutProject(ThreadId),

    #[error("Missing `session_id` (expected session:<hex>).")]
    NoSession,
    #[error("Couldn't inspect Rex session {0}: {1}")]
    UnreadableSession(RexSessionId, String),
    #[error("Block {0} was not found in Rex session {1}.")]
    NoBlock(RexBlockId, RexSessionId),
    #[error("Window {0} was not found or has no blocks in Rex session {1}.")]
    NoWindow(RexWindowId, RexSessionId),
    #[error("Rex session {0} has no blocks to import.")]
    EmptySession(RexSessionId),

    #[error(
        "Board \"{0}\" has no T3 project. Link one with clawban_update_board (t3_project) first."
    )]
    NowhereToWork(String),
    #[error("Clawban's services aren't running here, so it can't start or message anybody.")]
    NoServices,
    #[error(transparent)]
    DueToday(#[from] DueTodayFailed),
    #[error(transparent)]
    Crew(#[from] CrewError),

    #[error("Couldn't write the board's page: {0}")]
    Page(String),

    #[error(
        "Only \"{0}\"'s captain or minion can watch PRs (Clawban messages the thread that asked)."
    )]
    NotACoordinator(String),
    #[error("\"{0}\" has no captain to tell about the PR.")]
    NobodyToTell(String),
    #[error(
        "Couldn't tell which PR \"{0}\" is. Pass its GitHub URL (https://github.com/owner/repo/pull/123), \
         owner/repo#123, or the number with `repo`."
    )]
    UnknownPull(String),
    #[error(
        "\"{0}\" already watches {1} PRs; stop watching some first (clawban_watch_pr with stop: true)."
    )]
    TooManyWatches(String, usize),
}

fn failed(projects: &[String]) -> String {
    if projects.is_empty() {
        return String::new();
    }
    format!(
        " Some projects couldn't be listed: {}.",
        projects.join("; ")
    )
}

impl Ask<'_> {
    /// Refuses what would act on a card the user keeps for themselves.
    pub(super) fn refuse_hands_off(&self, card: &Card) -> Result<(), Refusal> {
        if !card.hands_off {
            return Ok(());
        }
        Err(Refusal::HandsOff {
            title: card.title.clone(),
            tool: self.guard.tool.to_owned(),
            link: DeepLink::Card(card.id).markdown(),
        })
    }
}
