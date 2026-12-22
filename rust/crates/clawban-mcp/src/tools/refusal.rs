//! What a tool that changes something says when it won't. Each says what to do instead.

use clawban_domain::board::icon::IconError;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::ids::{
    CanvasId, CardId, InboxItemId, RexBlockId, RexSessionId, RexWindowId, ThreadId,
};
use clawban_domain::mission::strings::refusals::{AnswerError, StartRefusal};
use clawban_engine::crew::CrewError;
use clawban_engine::for_mcp::{DbError, GrafanaError, LinearError, ModelError};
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

    #[error("The sketch needs `blocks`: a list of {{type: flow|compare|steps|note, …}}.")]
    NothingToDraw,
    #[error("Unknown block type \"{0}\". Use flow, compare, steps or note.")]
    UnknownBlock(String),
    #[error("A flow needs `nodes`: [{{id, label}}].")]
    FlowWithoutNodes,
    #[error("The flow couldn't be encoded.")]
    FlowNotDrawn,
    #[error("A compare needs `columns`: [{{title, points}}].")]
    CompareWithoutColumns,
    #[error("Steps needs `items`: [{{label, status?}}].")]
    StepsWithoutItems,

    #[error("No canvas \"{0}\" on \"{1}\". Use clawban_canvas_list.")]
    NoCanvas(CanvasId, String),
    #[error("\"{0}\" has no canvas yet. Make one with clawban_canvas_publish.")]
    NoCanvasYet(String),
    #[error("Pass `html`: the page to show.")]
    NoPage,
    #[error("Couldn't read canvas \"{0}\": {1}")]
    PageUnread(String, String),
    #[error("A canvas can declare at most 20 queries.")]
    TooManyQueries,
    #[error("Query name \"{0}\" must be 1 to 40 letters, digits, _ . or -.")]
    QueryName(String),
    #[error("Query \"{0}\" needs a `datasource`.")]
    QueryWithoutSource(String),
    #[error("Query \"{0}\" needs exactly one of `expr` (PromQL) or `sql` (ClickHouse).")]
    QueryAsksTwice(String),
    #[error("Pass `id`, or `ids` for several (see clawban_canvas_list).")]
    WhichCanvas,
    #[error("Deleted nothing. {0}")]
    NothingDeleted(String),
    #[error(
        "`canvas` must be a Studio canvas link (https://studio.vitalize.build/c/<id>) or a canvas id."
    )]
    NotAStudioCanvas,
    #[error("That canvas isn't linked to \"{0}\" (see clawban_get_canvases).")]
    CanvasNotLinked(String),
    #[error("\"{0}\" is neither true nor false.")]
    NeitherTrueNorFalse(String),

    #[error(
        "clawban_start_mission is for the board's captain. You own one mission; ask the board's captain with \
         clawban_post_to_board if the job needs another."
    )]
    MateStartsMission,
    #[error("\"{0}\" has no captain; missions run through it.")]
    MissionsNeedACaptain(String),
    #[error("{tool} is for \"{board}\"'s captain: the thread the user talks to.")]
    ForTheCaptain { tool: String, board: String },
    #[error("{tool} is for \"{board}\"'s minion or captain.")]
    ForMinionOrCaptain { tool: String, board: String },
    #[error("Your mission no longer exists on \"{0}\".")]
    OwnMissionGone(String),
    #[error(
        "You are the mate for \"{own}\" only; \"{other}\" has its own mate or the board's captain. Post to the board with \
         clawban_post_to_board if it concerns that one."
    )]
    OtherMatesMission { own: String, other: String },
    #[error("\"{0}\" has no mission yet. Propose one with clawban_start_mission.")]
    NoMissionYet(String),
    #[error(
        "Plan amendments can only be approved or rejected by the user in the Clawban UI, never via MCP."
    )]
    AmendmentsAreTheUsers,
    #[error(
        "Plan digests and freeze timestamps are managed exclusively by Clawban upon human approval."
    )]
    DigestsAreClawbans,
    #[error("\"{0}\" already belongs to another mission; a card is in at most one.")]
    InAnotherMission(String),
    #[error(transparent)]
    NotDecided(#[from] AnswerError),
    #[error("`plan_revision` must be an integer.")]
    NotARevision,

    #[error("create_linear_project needs a `name`.")]
    NoProjectName,
    #[error("Couldn't create the Linear project: {0}. No board was made.")]
    ProjectNotMade(String),

    #[error("Missing `{0}`.")]
    Missing(&'static str),
    #[error("\"{title}\" has no agent. Start one with clawban_start_agent. {link}")]
    NoAgent { title: String, link: String },
    #[error("Pass `model` along with `provider`.")]
    ProviderAlone,
    #[error(transparent)]
    AgentModel(#[from] ModelError),
    #[error(
        "An agent is already working on \"{title}\" ({state}, thread {thread}). Don't start another: message it with \
         clawban_send_to_agent, or open it in {app}."
    )]
    AgentRunning {
        title: String,
        state: String,
        thread: ThreadId,
        app: &'static str,
    },
    #[error(
        "An agent is already starting on \"{0}\". Don't start another: wait for it, then check it with clawban_read_agent."
    )]
    AgentStarting(String),
    #[error(transparent)]
    Start(StartRefusal),
    #[error(
        "{name} is a parent of {children}: start agents on the subtasks; pass `parent_ok: true` to start one on the parent \
         anyway. {link}"
    )]
    Parent {
        name: String,
        children: String,
        link: String,
    },
    #[error(
        "\"{title}\" has no T3 Code project and board \"{board}\" isn't linked to one. Pass `project` (see \
         clawban_list_t3_projects), or link one in Clawban's Board Settings."
    )]
    NoProject { title: String, board: String },
    #[error(
        "There is no project or repo for an agent on \"{0}\" to work in. Link one in Clawban's Board Settings."
    )]
    CardWithoutProject(String),
    #[error("Couldn't start the agent: {0}.{1}")]
    NotStarted(String, &'static str),
    #[error("Couldn't detach the agent: {0}")]
    NotDetached(String),
    #[error("The agent on \"{0}\" is still running; settle it once it has finished. {1}")]
    StillRunning(String, String),
    #[error("Couldn't {what} thread {thread}: {why}")]
    NotSettled {
        what: &'static str,
        thread: ThreadId,
        why: String,
    },

    #[error("{0}")]
    LoopPaused(String),
    #[error(
        "The Rex agent on \"{0}\" is waiting for the user's answer in Rex. Don't answer or steer it. {1}"
    )]
    WaitsInRex(String, String),
    #[error(
        "The agent on \"{0}\" is waiting for the user's answer to its question, so it can't take messages now. Read the \
         question with clawban_read_agent, ask the user it with your question tool (same questions and options), then pass \
         on exactly what they answer with clawban_answer_agent. Never answer it yourself. {1}"
    )]
    WaitsForUser(String, String),
    #[error("Couldn't send to thread {thread}: {why}.{hint}")]
    NotSent {
        thread: ThreadId,
        why: String,
        hint: &'static str,
    },
    #[error("Couldn't send to Rex pane {0}: {1}")]
    NotSentToPane(ThreadId, String),
    #[error("Couldn't read thread {thread}: {why}. Is T3 Code running?")]
    Unread { thread: ThreadId, why: String },
    #[error("Couldn't read Rex pane {thread}: {why}")]
    UnreadPane { thread: ThreadId, why: String },
    #[error(
        "The minion doesn't answer agents' questions to the user: the captain asks the user and passes their answer on."
    )]
    MinionAnswers,
    #[error("Rex agents are answered directly in Rex, not through clawban_answer_agent.")]
    AnswerInRex,
    #[error(
        "Missing `answers`: question id (from clawban_read_agent's pending_questions) to the user's answer."
    )]
    NoAnswers,
    #[error("Couldn't read the agent's questions from T3. Is T3 Code running?")]
    UnreadQuestions,
    #[error(
        "The agent on \"{title}\" waits on {what} ({asked}), not a question. Only the user can answer that, with the \
         card's Answer button in Clawban. {link}"
    )]
    NotAQuestion {
        title: String,
        what: String,
        /// Fenced.
        asked: String,
        link: String,
    },
    #[error(
        "The agent on \"{0}\" isn't waiting on a question (it may have been answered already). {1}"
    )]
    NothingAsked(String, String),
    #[error(
        "Unknown question id(s) {0}. The agent's questions: {1}. Use the ids from clawban_read_agent's pending_questions."
    )]
    UnknownQuestions(String, String),
    #[error(
        "These questions are from two requests. Answer the questions of one request in one call, and the others in the next."
    )]
    TwoRequests,
    #[error(
        "No answer for {id} (\"{question}\"). Ask the user every question of the request, then send all their answers \
         together."
    )]
    Unanswered {
        id: String,
        /// Fenced.
        question: String,
    },
    #[error("Couldn't send the answer to T3: {0}. Is T3 Code running?")]
    NotAnswered(String),

    #[error("Pass `thread_id`: this call didn't come from a T3 thread Clawban could identify.")]
    WhichThread,
    #[error("clawban_tell_minion is for the board's captain; the minion cannot call it.")]
    MinionTellsMinion,
    #[error(
        "clawban_tell_minion is for the board's captain. You're a mission mate: report to the board with \
         clawban_post_to_board."
    )]
    MateTellsMinion,
    #[error("\"{0}\" has no minion: you run the board yourself.")]
    NoMinion(String),
    #[error("\"{0}\" has no captain. Tell the user with clawban_notify_user instead.")]
    NoCaptain(String),
    #[error("\"{0}\" has no minion: clawban_tell_mate is for a board's minion.")]
    NoMinionToTell(String),
    #[error(
        "clawban_tell_mate is for the board's minion; the captain talks with the user directly."
    )]
    NotTheMinion,
    #[error(
        "clawban_post_to_board is for a mission's own mate. The board's captain talks to the user directly and reaches a \
         mission mate with clawban_tell_mission_mate."
    )]
    NotAMate,
    #[error(
        "clawban_tell_mission_mate is for the board's captain. A mission mate reports with clawban_post_to_board."
    )]
    NotTheCaptain,
    #[error("clawban_tell_mission_mate is for \"{0}\"'s captain: the thread the user talks to.")]
    OtherCaptain(String),
    #[error("\"{0}\" has no open mission.")]
    NoOpenMission(String),
    #[error("Which mission? Pass `mission` (id or name). Open: {0}.")]
    WhichMission(String),
    #[error(
        "\"{0}\" has no mate of its own yet (it starts when the user starts planning, or when they open the mission's \
         tab). Until then you run it: use the mission tools yourself."
    )]
    NoMateYet(String),
    #[error("Saved on the message board, but couldn't reach \"{0}\"'s mate: {1}.")]
    MateUnreached(String, String),
    #[error(
        "clawban_ask_board_mate is for chats with the user (such as a PR review), not for a board's own agents."
    )]
    OnlyForChats,
    #[error("Several missions match \"{0}\". Use the mission id: {1}")]
    SeveralMissions(String, String),
    #[error("No open mission \"{0}\"{1}. Use the id from the link the user gave.")]
    UnknownMission(String, String),
    #[error(
        "Mission \"{0}\" has no mate of its own yet (it starts when the user starts planning). Ask the board's captain \
         instead, or tell the user."
    )]
    NoMateToAsk(String),
    #[error(
        "\"{0}\" has no captain to ask. Tell the user, or read its canvases with clawban_canvas_get."
    )]
    NobodyToAsk(String),
    #[error("That's this chat's own thread; you can't ask yourself.")]
    AsksItself,
    #[error("Couldn't reach {0}: {1}.")]
    Unreached(String, String),

    #[error("Pass `datasource`.")]
    NoDatasource,
    #[error(transparent)]
    Grafana(#[from] GrafanaError),
    #[error("Canvas \"{0}\" has no page to draw.")]
    EmptyCanvas(String),
    #[error("`width` must be between 320 and 2400.")]
    PictureWidth,
    #[error("`scale` must be 1, 2 or 3.")]
    PictureScale,
    #[error("`placement` is \"comment\" or \"description\".")]
    PicturePlacement,
    #[error(
        "`pr` must be a pull request URL (https://github.com/owner/repo/pull/12) or owner/repo#12."
    )]
    PictureOnWhat,
    #[error("`path` must be absolute (e.g. inside your worktree).")]
    RelativePicture,
    #[error("`path` must end in .png.")]
    PictureNotPng,
    #[error(
        "A dev build writes pictures only outside the shipped app's folder, and takes no path with `..` or a broken link in it."
    )]
    PictureElsewhere,
    #[error("Couldn't draw the canvas: {0}.")]
    CanvasNotDrawn(String),
    #[error("Couldn't write {0}: {1}.")]
    PictureNotKept(String, String),

    #[error("`kind` must be decision, action or fyi.")]
    InboxKind,
    #[error("Each of `options` needs a `label`.")]
    OptionWithoutLabel,
    #[error("`pick` needs `options` to pick from.")]
    PickWithoutOptions,
    #[error("`pick` must be an option's 0-based index (0…{0}) or its exact label.")]
    NoSuchPick(usize),
    #[error("Missing `item`: the inbox item's id (ib-…), from clawban_inbox.")]
    NoItem,
    #[error("No inbox item \"{0}\". clawban_inbox lists them.")]
    UnknownItem(String),
    #[error("{0} is already resolved{1}.")]
    AlreadyResolved(InboxItemId, String),
    #[error("Couldn't send the answer to the minion: {0}.")]
    MinionUnreached(String),

    #[error("Pass `message`: what the user should know or answer.")]
    NothingToSay,
    #[error(
        "You're the minion: you don't notify the user yourself. Put it in their Inbox with clawban_tell_mate (decisions \
         and actions notify them)."
    )]
    MinionNotifies,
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
