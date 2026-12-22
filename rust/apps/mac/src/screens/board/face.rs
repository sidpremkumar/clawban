//! What a card shows, from the engine's data.

use std::rc::Rc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::BoardContext;
use clawban_domain::card::agent::{AgentStatus, CardAgent, RequestKind};
use clawban_domain::card::needs_you::{GENERIC_FAILURE, NeedsYou};
use clawban_domain::card::session::Workspace;
use clawban_domain::card::{Card, Priority, needs_you};
use clawban_domain::pr::list::deduplicated;
use clawban_domain::pr::status::{ShownState, is_failing, shown_state};
use clawban_domain::pr::{PrDetails, PrReview};
use clawban_domain::subtask::{Parent, Relations};
use clawban_integrations::t3::db::failures::suggested_fix;
use clawban_kit::board as kit;
use clawban_kit::board::{CardFace, CardStatus};

use super::hold;
use super::words::Now;

const YOUR_TURN: &str = "The agent finished without opening a PR and nothing is running, so the next step is yours. It \
    clears when you reply, a PR opens or the card moves to Done. Done with it? Settle the thread (right-click the card \
    or use the card panel).";

/// What the faces of one board are made from.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    pub on: BoardContext<'a>,
    pub now: Now,
    /// Pull requests as they were last read.
    pub pulls: &'a [PrDetails],
    /// Cards whose agent is being started.
    pub starting: &'a [clawban_domain::ids::CardId],
}

pub fn priority(priority: Priority) -> kit::Priority {
    match priority {
        Priority::None => kit::Priority::None,
        Priority::Urgent => kit::Priority::Urgent,
        Priority::High => kit::Priority::High,
        Priority::Medium => kit::Priority::Medium,
        Priority::Low => kit::Priority::Low,
    }
}

pub fn app(runtime: RuntimeKind) -> kit::AgentApp {
    match runtime {
        RuntimeKind::T3 => kit::AgentApp::T3,
        RuntimeKind::Rex => kit::AgentApp::Rex,
    }
}

fn app_name(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "T3",
        RuntimeKind::Rex => "Rex",
    }
}

fn shared(text: impl AsRef<str>) -> Rc<str> {
    text.as_ref().into()
}

pub fn card(card: &Card, relations: Option<&Relations>, site: Site<'_>) -> CardFace {
    let board = site.on.board;
    let done = board.is_closed_column(card.column_id);
    let workspace = Workspace::of(card, Some(board));
    let is_starting = site.starting.contains(&card.id);
    let badge = card.agent.as_ref().and_then(|a| a.loop_state.as_ref());
    let badge = badge.filter(|state| state.shows_badge() && !is_starting);
    CardFace {
        title: shared(&card.title),
        done,
        meta: meta(card, done, workspace.auto_moves(), site),
        parent: relations.and_then(|r| r.parent.as_ref()).map(parent),
        subtasks: relations
            .map(|r| r.rollup)
            .filter(|r| r.total + r.canceled > 0)
            .map(|r| kit::Subtasks {
                total: r.total,
                done: r.done,
                started: r.in_progress,
                canceled: r.canceled,
            }),
        stuck: badge.map(|state| kit::StuckLoop {
            label: shared(state.badge_label()),
            paused: state.is_paused(),
            summary: state.summary.as_ref().filter(|s| !s.is_empty()).map(shared),
            help: shared(state.help_text()),
        }),
        status: status(card, workspace, is_starting, site),
        action: match &card.agent {
            _ if is_starting => kit::CardAction::None,
            Some(agent) => kit::CardAction::Agent(actions(agent, site.pulls)),
            None if !done && workspace.root().is_some() => kit::CardAction::Start {
                app: app(workspace.runtime),
            },
            None => kit::CardAction::None,
        },
    }
}

fn parent(parent: &Parent) -> kit::ParentLink {
    let title = match parent {
        Parent::Card { title, .. } => Some(shared(title)),
        Parent::OffBoard { .. } => None,
    };
    kit::ParentLink {
        id: parent.identifier().map(shared),
        title,
        on_board: parent.card_id().is_some(),
    }
}

fn meta(card: &Card, done: bool, auto_moves: bool, site: Site<'_>) -> kit::CardMeta {
    let board = site.on.board;
    let stays_put = (card.agent.is_some() && !card.moves_with_agent && auto_moves).then(|| {
        shared(if card.auto_move_off_by_move {
            "Auto-move off: this card was reopened out of Done, so it goes back to Done only by hand"
        } else {
            "Auto-move off: this card stays where you put it"
        })
    });
    kit::CardMeta {
        issue: card.linear_issue().map(|issue| kit::Issue {
            id: shared(&issue.identifier),
            assignee: issue.assignee.as_ref().map(|person| kit::Assignee {
                name: shared(&person.name),
                is_you: person.is_you,
            }),
        }),
        priority: priority(card.priority),
        due: card.due_date.map(|due| kit::Due {
            text: shared(site.now.due(due)),
            late: !done && site.now.is_late(due),
        }),
        labels: card.labels.iter().map(shared).collect(),
        settled: card.agent.as_ref().is_some_and(|a| a.settled),
        hands_off: card.hands_off,
        stays_put,
        linear_column: card.pinned_linear_column(board).map(|c| shared(&c.name)),
        sync: match board.linear {
            None => kit::Sync::InStep,
            Some(_) if card.local_only => kit::Sync::LocalOnly,
            Some(_) if card.dirty => kit::Sync::Waiting,
            Some(_) => kit::Sync::InStep,
        },
    }
}

fn status(
    card: &Card,
    workspace: Workspace<'_>,
    is_starting: bool,
    site: Site<'_>,
) -> Option<CardStatus> {
    if is_starting {
        let app = app_name(workspace.runtime);
        return Some(CardStatus::Starting(shared(format!(
            "Starting agent in {app}…"
        ))));
    }
    let (agent, board, now) = (card.agent.as_ref()?, site.on.board, site.now);
    let need = NeedsYou::of(card, site.on, now.at);
    // A run that merely waits on its own work asks nothing.
    if let Some(need) = need.filter(|n| n.failed || !agent.is_waiting_on_work()) {
        let help = if need.failed {
            let why = agent.failure.as_deref();
            let fix = suggested_fix(why, agent.branch.as_deref());
            format!("{}\n\n{fix}", why.unwrap_or(GENERIC_FAILURE))
        } else if site.on.awaits_user(card, now.at) {
            YOUR_TURN.to_owned()
        } else {
            need.detail.clone().unwrap_or_else(|| need.headline.clone())
        };
        return Some(CardStatus::NeedsYou {
            headline: shared(&need.headline),
            detail: need.detail.map(shared),
            failed: need.failed,
            help: shared(help),
        });
    }
    let column = board.columns.iter().find(|c| c.id == card.column_id);
    let moves = workspace.auto_moves() && card.moves_with_agent;
    let next = hold::next_column(agent, board, moves);
    if let Some(hold) = hold::reason(agent, column.map(|c| c.name.as_str()), next) {
        let (text, help) = (shared(hold.text), shared(hold.help));
        return Some(if hold.running {
            let elapsed = shared(now.at.since(agent.started_at).compact());
            CardStatus::Working {
                text,
                elapsed,
                help,
            }
        } else {
            CardStatus::Holding { text, help }
        });
    }
    let has_badge = agent.loop_state.as_ref().is_some_and(|s| s.shows_badge());
    let said = if agent.status == AgentStatus::Missing {
        missing(agent).to_owned()
    } else if agent.status.is_finished_badly() {
        format!("Agent stopped ({})", agent.status.as_str())
    } else if site.on.is_with_coordinator(card, now.at) {
        "Agent finished, the captain has it".to_owned()
    } else if !has_badge && agent.pull_requests.is_empty() {
        match agent.updated_at {
            Some(at) => format!("Agent finished {}", now.ago(at)),
            None => "Agent finished".to_owned(),
        }
    } else {
        return None;
    };
    Some(CardStatus::Quiet(shared(said)))
}

/// What is said of an agent whose thread or pane is gone.
pub fn missing(agent: &CardAgent) -> &'static str {
    match agent.effective_runtime() {
        RuntimeKind::Rex => "Pane missing in Rex",
        RuntimeKind::T3 => "Thread missing in T3",
    }
}

pub fn answer_help(kind: Option<RequestKind>) -> &'static str {
    match kind {
        Some(RequestKind::Approval) => "Approve or decline what the agent wants to run",
        Some(RequestKind::Secret) => "Give the agent the secret it asked for",
        Some(RequestKind::Link) => "See what the agent asked",
        _ => "Answer the agent's question",
    }
}

fn actions(agent: &CardAgent, pulls: &[PrDetails]) -> kit::AgentActions {
    let answer = match agent.effective_runtime() {
        RuntimeKind::Rex => agent
            .needs_input()
            .then_some("Open this waiting agent in Rex"),
        RuntimeKind::T3 => {
            let asks = agent.waiting_request.as_ref();
            asks.map(|_| answer_help(agent.waiting_kind))
        }
    };
    let prs = deduplicated(agent.pull_requests.clone());
    kit::AgentActions {
        app: app(agent.effective_runtime()),
        answer: answer.map(shared),
        prs: prs
            .iter()
            .map(|pr| {
                let details = pulls.iter().find(|d| d.url == pr.url);
                kit::CardPr {
                    number: u32::try_from(pr.number).unwrap_or(u32::MAX),
                    state: pr_state(shown_state((pr, details))),
                    failing: is_failing((pr, details)),
                    signal: details.and_then(signal),
                }
            })
            .collect(),
        chat: agent.can_chat(),
    }
}

pub fn pr_state(state: ShownState) -> kit::PrState {
    match state {
        ShownState::Open => kit::PrState::Open,
        ShownState::Draft => kit::PrState::Draft,
        ShownState::Merged => kit::PrState::Merged,
        ShownState::Closed => kit::PrState::Closed,
        ShownState::Unknown => kit::PrState::Unknown,
    }
}

fn signal(details: &PrDetails) -> Option<kit::PrSignal> {
    if details.review == PrReview::ChangesRequested {
        Some(kit::PrSignal::ChangesRequested)
    } else if details.in_merge_queue {
        Some(kit::PrSignal::Queued(details.queue_position))
    } else if details.review == PrReview::Approved {
        Some(kit::PrSignal::Approved)
    } else {
        details.auto_merge.then_some(kit::PrSignal::AutoMerge)
    }
}

/// Why its agent failed, in a line.
#[allow(dead_code, reason = "the card panel's")]
pub fn failure(agent: &CardAgent) -> String {
    needs_you::failure_summary(agent.failure.as_deref()).unwrap_or_else(|| "Agent failed".into())
}
