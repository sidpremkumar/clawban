//! Which column a card goes to as its agent works.

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::automation::AutomationAction;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::CardId;

use crate::command::{By, CardCommand, Command, MoveTo};

/// What to do with a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    steps: Vec<Step>,
    /// Lines for `moves.log` about moves a hands-off card didn't make.
    pub suppressed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    To {
        role: ColumnRole,
        why: String,
    },
    /// Only the user moves it to Done now.
    StopAutoMove,
}

impl Moves {
    pub fn commands(self, card: CardId) -> impl Iterator<Item = Command> {
        self.steps.into_iter().map(move |step| {
            Command::from(match step {
                Step::To { role, why } => CardCommand::Move {
                    card,
                    to: MoveTo::Role(role),
                    by: By::Other(format!("auto-move: {why}")),
                },
                Step::StopAutoMove => CardCommand::StopAutoMove(card),
            })
        })
    }

    /// The columns it goes through.
    pub fn roles(&self) -> Vec<ColumnRole> {
        let role = |step: &Step| match step {
            Step::To { role, .. } => Some(*role),
            Step::StopAutoMove => None,
        };
        self.steps.iter().filter_map(role).collect()
    }
}

/// The card on its way.
struct Walk<'a> {
    board: &'a Board,
    at: Option<ColumnRole>,
    moves_with_agent: bool,
    out: Moves,
}

impl<'a> Walk<'a> {
    fn new(card: &Card, board: &'a Board) -> Self {
        let mut columns = board.columns.iter();
        Self {
            board,
            at: columns.find(|c| c.id == card.column_id).map(|c| c.role),
            moves_with_agent: card.moves_with_agent,
            out: Moves::default(),
        }
    }

    fn go(&mut self, role: ColumnRole, why: &str) {
        if self.board.column_for(role).is_some() {
            self.at = Some(role);
            let why = why.to_owned();
            self.out.steps.push(Step::To { role, why });
        }
    }

    /// Forward only: a card never leaves a column the user put it in for an earlier one.
    fn advance(&mut self, role: ColumnRole, why: &str) {
        let place = |role| ColumnRole::ALL.iter().position(|r| *r == role);
        let is_forward = self.at.is_some_and(|at| place(at) < place(role));
        if self.moves_with_agent && is_forward {
            self.go(role, why);
        }
    }

    /// Its work had merged, and there is more of it.
    fn return_to_review(&mut self) {
        if self.moves_with_agent && self.at == Some(ColumnRole::Done) {
            let has_review = self.board.column_for(ColumnRole::Review).is_some();
            let role = if has_review {
                ColumnRole::Review
            } else {
                ColumnRole::InProgress
            };
            self.go(role, "its agent opened another PR after its work merged");
        }
    }

    /// The one move back that ignores the card's own switch, since unsettling is the user's doing. From then on only the
    /// user puts it back in Done.
    fn reopen(&mut self, why: &str) {
        if self.at.is_some_and(|at| at != ColumnRole::InProgress) {
            self.go(ColumnRole::InProgress, why);
            self.moves_with_agent = false;
            self.out.steps.push(Step::StopAutoMove);
        }
    }

    fn done(self, card: &Card, action: AutomationAction, detail: &str) -> Moves {
        if self.out.steps.is_empty() || action.is_allowed_on(Some(card)) {
            return self.out;
        }
        let line = action.suppressed_line(card, &self.board.name, Some(detail));
        Moves {
            steps: vec![],
            suppressed: vec![line],
        }
    }
}

/// What follows from the card's agent going from `old` to `new`. `is_unsettling`: Clawban is taking the thread out of
/// settled itself, and moves the card once that worked.
pub fn after(
    card: &Card,
    board: &Board,
    old: &CardAgent,
    new: &CardAgent,
    is_unsettling: bool,
) -> Moves {
    let workspace = Workspace::of(card, Some(board));
    if !workspace.auto_moves() {
        return Moves::default();
    }
    let mut walk = Walk::new(card, board);
    if new.status.is_active() && !old.status.is_active() {
        walk.advance(ColumnRole::InProgress, "its agent started running");
    }
    if old.settled && !new.settled && !is_unsettling {
        walk.reopen("its thread was unsettled in T3");
    }
    let has_open_pr = |agent: &CardAgent| agent.open_pr_count() > 0;
    if old.all_prs_done() && has_open_pr(new) {
        walk.return_to_review();
    }
    // A card stays where it is until the work ends.
    if !new.is_working() {
        let stopped = old.is_working();
        let has_finished = matches!(new.status, AgentStatus::Completed | AgentStatus::Idle);
        if new.all_prs_done() && (!old.all_prs_done() || stopped) {
            walk.advance(ColumnRole::Done, "all its PRs merged or closed");
        } else if has_open_pr(new) && (!has_open_pr(old) || stopped) {
            walk.advance(ColumnRole::Review, "its agent opened a PR");
        } else if stopped
            && has_finished
            && new.pull_requests.is_empty()
            && !new.needs_input()
            && workspace.moves_to_review_on_finish()
        {
            walk.advance(ColumnRole::Review, "its agent finished");
        }
    }
    walk.done(card, AutomationAction::AutoMove, "agent transition")
}

/// The card's agent was just started.
pub fn started(card: &Card, board: &Board) -> Moves {
    let mut walk = Walk::new(card, board);
    if Workspace::of(card, Some(board)).auto_moves() {
        walk.advance(ColumnRole::InProgress, "its agent started");
    }
    walk.done(card, AutomationAction::AutoMove, "agent transition")
}

/// The user unsettled the card's thread from Clawban.
pub fn reopened(card: &Card, board: &Board, why: &str) -> Moves {
    let mut walk = Walk::new(card, board);
    if Workspace::of(card, Some(board)).auto_moves() {
        walk.reopen(why);
    }
    walk.done(card, AutomationAction::Reopen, why)
}
