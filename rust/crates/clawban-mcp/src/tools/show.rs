//! How boards, cards and inbox items look in an answer. A field is left out when there is nothing to say.

use std::collections::BTreeMap;

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeKind};
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::board::{Board, BoardIcon};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::loop_guard::LoopState;
use clawban_domain::card::{Card, LinearIssueLink, Priority};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ColumnId;
use clawban_domain::inbox::{InboxItem, InboxOption};
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::subtask::{Parent, Relations};
use clawban_domain::time::Timestamp;
use clawban_engine::for_mcp::{Day, suggested_fix};
use clawban_engine::query::View;
use serde::Serialize;
use serde::ser::Serializer;

use super::Ask;

/// Most characters of a card's notes. The rest is behind its link.
const NOTES: usize = 400;

pub(super) const HANDS_OFF: &str =
    "The user handles this card themselves; the captain must not act on it.";

const PARENT: &str = "This card is a parent: the work happens on its subtasks and its column follows them. Don't start \
                      an agent on it (start them on the subtasks); the captain moves it as they progress.";

/// To the second, as the tools always gave it.
pub(super) fn iso(at: Timestamp) -> String {
    Timestamp::from_unix(at.unix_millis().div_euclid(1000)).to_string()
}

pub(super) fn column_name(id: ColumnId, board: &Board) -> String {
    let column = board.columns.iter().find(|c| c.id == id);
    column.map_or_else(|| "?".to_owned(), |c| c.name.clone())
}

fn some<T>(items: Vec<T>) -> Option<Vec<T>> {
    Some(items).filter(|items| !items.is_empty())
}

fn yes(is: bool) -> Option<bool> {
    is.then_some(true)
}

#[derive(Serialize)]
pub(super) struct BoardInfo {
    id: String,
    name: String,
    kind: &'static str,
    link: String,
    card_counts: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    linear: Option<LinearBoard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    t3_project: Option<T3Project>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rex_workspace: Option<RexRepo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    models: Option<Models>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mate_instructions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mate: Option<Coordinator>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minion: Option<Coordinator>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr_labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    canvases: Option<Vec<CanvasInfo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr_label_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<IconInfo>,
}

#[derive(Serialize)]
struct LinearBoard {
    team: String,
    team_key: String,
    team_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sync_error: Option<String>,
}

#[derive(Serialize)]
struct T3Project {
    id: String,
    title: String,
    path: String,
    base_branch: String,
    auto_move_cards: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    move_to_review_on_finish: Option<bool>,
}

#[derive(Serialize)]
struct RexRepo {
    repo_path: String,
    repo_title: String,
    base_branch: String,
    auto_move_cards: bool,
    use_clove: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_name: Option<String>,
}

/// `provider/model` for each kind of thread that has its own.
#[derive(Serialize)]
struct Models {
    #[serde(skip_serializing_if = "Option::is_none")]
    mate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
}

#[derive(Serialize)]
struct Coordinator {
    thread_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    t3_link: Option<String>,
    /// Only said when it hears nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    notifications: Option<bool>,
}

#[derive(Serialize)]
struct CanvasInfo {
    id: String,
    title: String,
    link: String,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum IconInfo {
    Emoji(String),
    Image(String),
}

fn coordinator(thread: &CoordinatorThread, is_told: bool) -> Coordinator {
    Coordinator {
        thread_id: thread.thread_id.to_string(),
        t3_link: thread.link.clone(),
        notifications: (!is_told).then_some(false),
    }
}

impl BoardInfo {
    pub(super) fn of(board: &Board, view: &View) -> Self {
        let mut card_counts = BTreeMap::new();
        for column in board.columns.iter().filter(|c| !c.hidden) {
            let count = view.cards_in(column.id, None).len();
            card_counts.entry(column.name.clone()).or_insert(count);
        }
        let model =
            |m: &Option<ThreadModel>| m.as_ref().map(|m| format!("{}/{}", m.provider, m.model));
        let models = board.models.as_ref().map(|by| Models {
            mate: model(&by.captain),
            minion: model(&by.minion),
            agent: model(&by.agent),
        });
        Self {
            id: board.id.to_string(),
            name: board.name.clone(),
            kind: if board.linear.is_some() {
                "linear"
            } else {
                "personal"
            },
            link: DeepLink::Board(board.id).to_string(),
            card_counts,
            linear: board.linear.as_ref().map(|l| LinearBoard {
                team: l.team_name.clone(),
                team_key: l.team_key.clone(),
                team_id: l.team_id.to_string(),
                project: l.project_name.clone(),
                project_id: l.project_id.as_ref().map(ToString::to_string),
                sync_error: l.last_sync_error.clone(),
            }),
            t3_project: board.t3.as_ref().map(|t| T3Project {
                id: t.project_id.to_string(),
                title: t.project_title.clone(),
                path: t.workspace_root.clone(),
                base_branch: t.base_branch.clone(),
                auto_move_cards: t.auto_move_cards,
                move_to_review_on_finish: yes(t.move_to_review_on_finish),
            }),
            rex_workspace: board.rex.as_ref().map(|r| RexRepo {
                repo_path: r.repo_path.clone(),
                repo_title: r.repo_title.clone(),
                base_branch: r.base_branch.clone(),
                auto_move_cards: r.auto_move_cards,
                use_clove: r.use_clove,
                session_name: r.session_name.clone(),
            }),
            models: models.filter(|m| m.mate.is_some() || m.minion.is_some() || m.agent.is_some()),
            mate_instructions: board.captain_instructions.clone(),
            mate: board
                .captain
                .as_ref()
                .map(|c| coordinator(&c.thread, board.notify_captain)),
            minion: board.minion.as_ref().map(|m| coordinator(&m.thread, true)),
            completed: yes(board.is_completed()),
            pr_labels: some(board.pr_labels.clone()),
            canvases: some(
                board
                    .linked_canvases
                    .iter()
                    .map(|c| CanvasInfo {
                        id: c.id.to_string(),
                        title: c.title.clone(),
                        link: c.url(),
                    })
                    .collect(),
            ),
            pr_label_error: board.pr_label_error.clone(),
            icon: board.icon.as_ref().map(|icon| match icon {
                BoardIcon::Emoji(emoji) => IconInfo::Emoji(emoji.clone()),
                BoardIcon::Image { file_name } => IconInfo::Image(file_name.clone()),
            }),
        }
    }
}

#[derive(Serialize)]
pub(super) struct CardInfo {
    id: String,
    title: String,
    column: String,
    priority: String,
    link: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    linear: Option<Linear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    imported_from: Option<Issue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr_labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hands_off: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hands_off_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_move: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<AgentInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    t3_project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<ParentInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtasks: Option<Subtasks>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Linear {
    Issue(Issue),
    /// It will have one once the board syncs.
    Pending(&'static str),
}

#[derive(Serialize)]
struct Issue {
    identifier: String,
    url: String,
    assignee: AssigneeInfo,
    /// Only said when it doesn't.
    #[serde(skip_serializing_if = "Option::is_none")]
    syncs: Option<bool>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum AssigneeInfo {
    Somebody { name: String, is_you: bool },
    Nobody(&'static str),
}

fn issue(link: &LinearIssueLink) -> Issue {
    let assignee = link.assignee.as_ref();
    Issue {
        identifier: link.identifier.clone(),
        url: link.url.clone(),
        assignee: assignee.map_or(AssigneeInfo::Nobody("unassigned"), |a| {
            AssigneeInfo::Somebody {
                name: a.name.clone(),
                is_you: a.is_you,
            }
        }),
        syncs: None,
    }
}

#[derive(Serialize)]
struct AgentInfo {
    thread_id: String,
    status: &'static str,
    state: String,
    needs_input: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    idle_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    t3_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime: Option<RuntimeKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rex: Option<RexPane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    suggested_fix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    loop_state: Option<LoopInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pull_requests: Option<Vec<PullInfo>>,
}

/// Rex's own words for the CLI and the worktree are the domain's, so they are given as they are saved.
struct RexPane(RexAgentRef);

impl Serialize for RexPane {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Pane<'a> {
            agent_id: &'a str,
            session_id: &'a str,
            window_id: &'a str,
            block_id: &'a str,
            cli: clawban_domain::agent_runtime::RexCli,
            worktree_kind: clawban_domain::agent_runtime::WorktreeKind,
            #[serde(skip_serializing_if = "Option::is_none")]
            model: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pane_count: Option<u32>,
        }
        let Self(r) = self;
        Pane {
            agent_id: r.agent_id.as_str(),
            session_id: r.session_id.as_str(),
            window_id: r.window_id.as_str(),
            block_id: r.block_id.as_str(),
            cli: r.cli,
            worktree_kind: r.worktree_kind,
            model: r.model.as_deref(),
            pane_count: r.pane_count,
        }
        .serialize(serializer)
    }
}

#[derive(Serialize)]
struct LoopInfo {
    kind: &'static str,
    bounce_count: u32,
    is_paused: bool,
    badge: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_failure_signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paused_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inbox_item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
}

/// A pull request as its runtime reported it. What GitHub says of it comes with the engine's monitor.
#[derive(Serialize)]
pub(super) struct PullInfo {
    number: u64,
    url: String,
    state: &'static str,
}

/// What an agent in T3 waits on, when it isn't the user.
pub(super) fn idle_reason(
    status: AgentStatus,
    awaits_user: bool,
    work: Option<&str>,
) -> Option<&'static str> {
    (status == AgentStatus::Waiting && !awaits_user).then(|| {
        if work.unwrap_or_default().starts_with("Watching PR") {
            "watching_pr"
        } else {
            "background_work"
        }
    })
}

fn loop_info(state: &LoopState) -> LoopInfo {
    LoopInfo {
        kind: state.kind.as_str(),
        bounce_count: state.bounce_count,
        is_paused: state.is_paused(),
        badge: state.badge_label(),
        last_failure_signature: state.last_failure_signature.clone(),
        paused_at: state.paused_at.map(iso),
        inbox_item_id: state.inbox_item_id.as_ref().map(ToString::to_string),
        summary: state.summary.clone(),
    }
}

pub(super) fn pull_info(pr: &PullRequestRef) -> PullInfo {
    PullInfo {
        number: pr.number,
        url: pr.url.clone(),
        state: pr.state.map_or("unknown", PrState::as_str),
    }
}

fn agent_info(agent: &CardAgent, ask: &Ask<'_>) -> AgentInfo {
    let is_rex = agent.effective_runtime() == RuntimeKind::Rex;
    let failure = agent.failure.as_deref();
    AgentInfo {
        thread_id: agent.thread_id.to_string(),
        status: AgentStatus::as_str(agent.status),
        // Whose turn it is depends on the column too, which the reader sees.
        state: ask.state_of(agent),
        needs_input: agent.awaits_user(),
        idle_reason: idle_reason(
            agent.status,
            is_rex || agent.awaits_user(),
            agent.background_work.as_deref(),
        ),
        t3_link: agent.link.clone(),
        runtime: is_rex.then_some(RuntimeKind::Rex),
        rex: agent.rex.clone().filter(|_| is_rex).map(RexPane),
        failure: agent.failure.clone(),
        suggested_fix: failure.map(|_| suggested_fix(failure, agent.branch.as_deref())),
        loop_state: agent.loop_state.as_ref().map(loop_info),
        pull_requests: some(agent.pull_requests.iter().map(pull_info).collect()),
    }
}

#[derive(Serialize)]
struct ParentInfo {
    on_board: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<String>,
}

#[derive(Serialize)]
struct Subtasks {
    summary: String,
    total: usize,
    done: usize,
    in_progress: usize,
    canceled: usize,
    children: Vec<Child>,
    note: &'static str,
}

#[derive(Serialize)]
struct Child {
    id: String,
    title: String,
    column: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hands_off: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_status: Option<&'static str>,
}

fn parent_info(parent: &Parent, board: &Board, view: &View) -> ParentInfo {
    let id = parent.card_id();
    let card = id.and_then(|id| view.card(id));
    ParentInfo {
        on_board: id.is_some(),
        identifier: parent.identifier().map(str::to_owned),
        title: match parent {
            Parent::Card { title, .. } => Some(title.clone()),
            Parent::OffBoard { .. } => None,
        },
        id: id.map(|id| id.to_string()),
        column: card.map(|c| column_name(c.column_id, board)),
    }
}

fn subtasks(relations: &Relations, board: &Board, view: &View) -> Option<Subtasks> {
    let children = relations.children.iter().filter_map(|id| view.card(*id));
    let children = some(
        children
            .map(|card| Child {
                id: card.id.to_string(),
                title: card.title.clone(),
                column: column_name(card.column_id, board),
                identifier: card.linear_issue().map(|l| l.identifier.clone()),
                hands_off: yes(card.hands_off),
                agent_status: card
                    .agent
                    .as_ref()
                    .filter(|_| !card.hands_off)
                    .map(|a| a.status.as_str()),
            })
            .collect(),
    )?;
    let rollup = relations.rollup;
    Some(Subtasks {
        summary: rollup.summary(),
        total: rollup.total,
        done: rollup.done,
        in_progress: rollup.in_progress,
        canceled: rollup.canceled,
        children,
        note: PARENT,
    })
}

fn shortened(notes: &str) -> Option<String> {
    let cut = notes.char_indices().nth(NOTES);
    let text = cut.map_or_else(
        || notes.to_owned(),
        |(end, _)| format!("{}…", &notes[..end]),
    );
    Some(text).filter(|text| !text.is_empty())
}

impl CardInfo {
    pub(super) fn of(
        card: &Card,
        board: &Board,
        relations: Option<Relations>,
        view: &View,
        ask: &Ask<'_>,
    ) -> Self {
        let zone = &*ask.engine.ports().zone;
        let is_linear = board.linear.is_some();
        let linear = match &card.linear {
            Some(link) => Some(Linear::Issue(issue(link))),
            None if is_linear && !card.local_only => Some(Linear::Pending("pending sync")),
            None => None,
        };
        let copied = card
            .imported_from
            .as_ref()
            .filter(|_| card.linear.is_none());
        let has_own_labels = card.pr_label_override.is_some() || !card.pr_labels.is_empty();
        let agent = card.agent.as_ref().filter(|_| !card.hands_off);
        let relations = relations.unwrap_or_default();
        Self {
            id: card.id.to_string(),
            title: card.title.clone(),
            column: column_name(card.column_id, board),
            priority: match card.priority {
                Priority::None => "none".to_owned(),
                other => other.label().to_lowercase(),
            },
            link: DeepLink::Card(card.id).to_string(),
            local_only: yes(card.linear.is_none() && is_linear && card.local_only),
            linear,
            imported_from: copied.map(|link| Issue {
                syncs: Some(false),
                ..issue(link)
            }),
            labels: some(card.labels.clone()),
            pr_labels: has_own_labels.then(|| card.agent_pr_labels(board)),
            due_date: card.due_date.map(|at| Day::of(at, zone).to_string()),
            notes: shortened(&card.notes),
            hands_off: yes(card.hands_off),
            hands_off_note: card
                .hands_off
                .then(|| format!("{HANDS_OFF} No agent details are shown.")),
            auto_move: agent.map(|_| card.moves_with_agent),
            agent: agent.map(|agent| agent_info(agent, ask)),
            t3_project: card.t3.as_ref().map(|t| t.project_title.clone()),
            parent: relations
                .parent
                .as_ref()
                .map(|p| parent_info(p, board, view)),
            subtasks: subtasks(&relations, board, view),
        }
    }

    pub(super) fn without_notes(self) -> Self {
        Self {
            notes: None,
            ..self
        }
    }
}

#[derive(Serialize)]
pub(super) struct InboxInfo {
    id: String,
    kind: clawban_domain::inbox::InboxKind,
    summary: String,
    age: String,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    card: Option<CardLink>,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<InboxOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pick: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    answer: Option<String>,
}

#[derive(Serialize)]
struct CardLink {
    id: String,
    link: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

impl InboxInfo {
    pub(super) fn of(item: &InboxItem, ask: &Ask<'_>) -> Self {
        Self {
            id: item.id.to_string(),
            kind: item.kind,
            summary: item.summary.clone(),
            age: ask.engine.now().since(item.created_at).compact(),
            created_at: iso(item.created_at),
            card: item.card_id.map(|id| CardLink {
                id: id.to_string(),
                link: DeepLink::Card(id).to_string(),
                title: ask.view.card(id).map(Card::label),
            }),
            detail: item.detail.clone(),
            options: some(item.options.clone()),
            pick: item.pick,
            resolved_at: item.resolved_at.map(iso),
            answer: item.resolution.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::card::Assignee;
    use serde_json::json;

    use super::*;

    #[test]
    fn an_issue_says_whose_it_is() {
        let shown = |assignee| {
            let link = LinearIssueLink {
                assignee,
                ..serde_json::from_value(json!({"issueID": "i", "identifier": "TRL-1", "url": "u"}))
                    .unwrap()
            };
            serde_json::to_value(issue(&link)).unwrap()["assignee"].clone()
        };
        assert_eq!(shown(None), "unassigned");
        let ada = Assignee {
            name: "Ada".to_owned(),
            is_you: false,
            avatar_url: None,
        };
        assert_eq!(shown(Some(ada)), json!({"name": "Ada", "is_you": false}));
    }
}
