//! What a card does with its agent outside Clawban: start, settle, detach, label its pull requests.
//!
//! GAP (S15 part 5): the engine will hand the app one shared set with `Outbound`, `Triage`, `Monitor` and the pull
//! requests as GitHub has them. Until then this holds an `Outbound` that sends nothing, with `--live` too, and
//! [`AppState::on_show`] is where `Triage::shows` goes. Nothing else in the two screens knows the difference.

use clawban_domain::agent_runtime::{RuntimeKind, StartIn, StartRequest, Started};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::PrDetails;
use clawban_engine::command::CardCommand;
use clawban_engine::outbound::{Acted, Answer, Outbound, Settle};
use clawban_kit::ui::DryRunNotice;
use rune::Tx;

use crate::shell::state::AppState;

/// How the user starts an agent, when it isn't the board's way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartChoice {
    pub start_in: Option<StartIn>,
    pub instructions: String,
    /// `None`: a worktree unless the workspace says otherwise.
    pub use_worktree: Option<bool>,
}

/// Whether `gh` can say more of a pull request than its number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GitHub {
    #[default]
    Ready,
    Missing,
    SignedOut,
}

impl GitHub {
    pub const fn hint(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::Missing => Some("Install the GitHub CLI (gh) to see titles, checks and reviews."),
            Self::SignedOut => Some("Run `gh auth login` to see titles, checks and reviews."),
        }
    }
}

#[derive(Default)]
pub struct Agents {
    pub github: GitHub,
    outbound: Option<Outbound>,
    /// Pull requests as they were last read.
    pub pulls: Vec<PrDetails>,
    /// Cards whose agent is being started.
    pub starting: Vec<CardId>,
    /// Why settling a card's agent failed.
    pub settle_error: Option<(CardId, String)>,
    /// What was last asked of the monitor's triage.
    #[allow(dead_code, reason = "part 5 of S15 reads it")]
    on_show: Option<(Option<BoardId>, Option<CardId>)>,
}

impl AppState {
    pub fn agents(&self) -> Option<&Agents> {
        self.screens.get::<Agents>()
    }

    pub fn agents_mut(&mut self) -> Option<&mut Agents> {
        self.screens.get_mut::<Agents>()
    }

    fn outbound(&mut self) -> Option<&Outbound> {
        let clock = self.place.clock.clone();
        let agents = self.agents_mut()?;
        Some(
            agents
                .outbound
                .get_or_insert_with(|| Outbound::dry_run(clock)),
        )
    }

    /// Tells the monitor what the user looks at, so that comes first.
    pub fn note_on_show(&mut self) {
        let now = (self.selected, self.card);
        if let Some(agents) = self.agents_mut() {
            // GAP (S15 part 5): `Triage::shows(OnShow { board, card })` goes here, when this changes.
            agents.on_show = Some(now);
        }
    }

    /// Says what a dry run kept back.
    fn say_dry_run(&mut self, tx: &mut Tx) {
        let last = self.outbound().and_then(|o| o.entries().pop());
        if let Some(entry) = last {
            self.show_toast(DryRunNotice::new(entry.act.to_string()).toast(), tx);
        }
    }

    pub fn start_agent(&mut self, id: CardId, choice: &StartChoice, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some((card, board)) = view
            .card(id)
            .and_then(|c| Some((c, view.board(c.board_id)?)))
        else {
            return;
        };
        let workspace = Workspace::of(card, Some(board));
        let usual = match (workspace.runtime, workspace.t3, workspace.rex) {
            (RuntimeKind::T3, Some(t3), _) => Some(StartIn::T3 {
                project: t3.project_id.clone(),
                model: board.models.as_ref().and_then(|m| m.agent.clone()),
            }),
            (RuntimeKind::Rex, _, Some(rex)) => Some(StartIn::Rex {
                workspace: rex.clone(),
                cli: clawban_domain::agent_runtime::RexCli::Claude,
                model: None,
            }),
            _ => None,
        };
        let Some(start_in) = choice.start_in.clone().or(usual) else {
            self.warn("Pick a T3 Code project first.", tx);
            return;
        };
        let (base, in_folder) = match (workspace.t3, workspace.rex) {
            (Some(t3), _) => (Some(t3.base_branch.clone()), t3.project_folder),
            (None, Some(rex)) => (Some(rex.base_branch.clone()), rex.project_folder),
            (None, None) => (None, false),
        };
        let parts = [&card.title, &card.notes, &choice.instructions];
        let parts: Vec<_> = parts.iter().map(|p| p.trim()).collect();
        let request = StartRequest {
            card: Some(id),
            board: board.id,
            board_name: board.name.clone(),
            title: Some(card.title.clone()),
            prompt: parts
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
            base_branch: base,
            branch: None,
            use_worktree: choice.use_worktree.unwrap_or(!in_folder),
            start_in,
            allow_slash_passthrough: card.allow_slash_passthrough,
        };
        if let Some(agents) = self.agents_mut() {
            agents.starting.push(id);
        }
        let done = move |app: &mut Self, said: Acted<Started>, tx: &mut Tx| {
            if let Some(agents) = app.agents_mut() {
                agents.starting.retain(|each| *each != id);
            }
            match said {
                // GAP (S15 part 6): `Monitor::start_agent` starts and follows it, and refuses a card whose agent works.
                Ok(Answer::Done(_)) => {}
                Ok(Answer::DryRun) => app.say_dry_run(tx),
                Err(why) => app.warn(why.to_string(), tx),
            }
            app.sync_board(Some(tx));
        };
        self.outside(move |outbound| outbound.start(&request), done, tx);
    }

    /// Asks the gate for something, which can take a while, and hears what came of it.
    fn outside<T: Send + 'static>(
        &mut self,
        act: impl FnOnce(&Outbound) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        if let Some(outbound) = self.outbound().cloned() {
            self.in_background(move || act(&outbound), done, tx);
        }
    }

    pub fn settle_agent(&mut self, id: CardId, settle: Settle, tx: &mut Tx) {
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        if let Some(agents) = self.agents_mut() {
            agents.settle_error = None;
        }
        let is_settled = settle.settled;
        let done = move |app: &mut Self, said: Acted<()>, tx: &mut Tx| match said {
            Ok(Answer::Done(())) => {
                if let Some(mut agent) = app.agent_of(id) {
                    agent.settled = is_settled;
                    app.apply(CardCommand::SetAgent(id, Some(Box::new(agent))), tx);
                }
            }
            Ok(Answer::DryRun) => app.say_dry_run(tx),
            Err(why) => {
                if let Some(agents) = app.agents_mut() {
                    agents.settle_error = Some((id, why.to_string()));
                }
            }
        };
        self.outside(move |outbound| outbound.settle(&agent, &settle), done, tx);
    }

    /// Forgets the card's agent. Its thread stays where it is.
    #[allow(dead_code, reason = "the card panel's")]
    pub fn detach_agent(&mut self, id: CardId, tx: &mut Tx) {
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        let done = move |app: &mut Self, said: Acted<()>, tx: &mut Tx| match said {
            Ok(Answer::Done(())) => {
                app.apply(CardCommand::SetAgent(id, None), tx);
            }
            Ok(Answer::DryRun) => app.say_dry_run(tx),
            Err(why) => app.warn(why.to_string(), tx),
        };
        self.outside(move |outbound| outbound.let_go(&agent), done, tx);
    }

    /// Reads the board's pull requests from GitHub again.
    pub fn refresh_pulls(&mut self, _: &mut Tx) {
        // GAP (S15 part 5): the monitor's own pull requests are read again here.
    }

    pub fn agent_of(&self, id: CardId) -> Option<CardAgent> {
        self.view()?.card(id)?.agent.clone()
    }
}
