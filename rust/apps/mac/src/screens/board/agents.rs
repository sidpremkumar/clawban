//! What a card does with its agent outside Clawban: start, settle, detach. All of it goes through the engine's
//! services, which have the one gate.
//!
//! The demo has nothing outside it and so no services. There each act says what it would have done.

use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::PrDetails;
use clawban_engine::automation::guard;
use clawban_engine::command::CardCommand;
use clawban_engine::monitor::acts::{ActError, Worktree};
use clawban_engine::monitor::start::{StartError, StartOptions};
use clawban_engine::monitor::{Health, Reach};
use clawban_engine::notify::OnShow;
use clawban_engine::outbound::{Act, Answer};
use clawban_engine::services::Desk;
use clawban_integrations::github::GhError;
use clawban_kit::ui::DryRunNotice;
use rune::Tx;

use super::words::Now;
use crate::shell::route::Route;
use crate::shell::state::AppState;

const NO_SERVICES: &str = "Clawban's services aren't running, so nothing was sent.";

/// What the monitor last said about the board on show.
#[derive(Default)]
pub struct Agents {
    pub pulls: Rc<[PrDetails]>,
    /// Cards whose agent is being started, by anyone.
    pub starting: Vec<CardId>,
    pub health: Health,
    /// Those the user pressed Start on, until it is known what came of it.
    pressed: Vec<CardId>,
    /// Why settling a card's agent failed.
    pub settle_error: Option<(CardId, String)>,
    /// The card whose agent is being settled.
    pub settling: Option<CardId>,
    /// The card whose agent and pull requests are being read.
    pub reading: Option<CardId>,
    /// What triage was last told the user looks at.
    pub on_show: OnShow,
}

/// What came of asking the services for something.
enum Came<E> {
    Of(Result<Answer<()>, E>),
    /// The demo's: there is nothing to ask.
    Withheld,
    NotRunning,
}

impl AppState {
    pub fn agents(&self) -> Option<&Agents> {
        self.screens.get::<Agents>()
    }

    pub fn agents_mut(&mut self) -> Option<&mut Agents> {
        self.screens.get_mut::<Agents>()
    }

    fn desk(&self) -> Option<Arc<Desk>> {
        self.engine()?.services()
    }

    /// Why pull requests have no titles, checks and reviews now, and what to do about it.
    pub fn github_hint(&self) -> Option<String> {
        let Reach::Silent(why) = &self.agents()?.health.github else {
            return None;
        };
        Some(match why {
            GhError::NotInstalled => {
                "Install the GitHub CLI (gh) to see titles, checks and reviews.".to_owned()
            }
            GhError::NotLoggedIn => {
                "Run `gh auth login` to see titles, checks and reviews.".to_owned()
            }
            GhError::RateLimited { until } => format!(
                "GitHub rate limit low · PR updates paused until {}",
                Now::of(self).clock(*until)
            ),
            other => other.to_string(),
        })
    }

    /// Says which agents of missions couldn't start.
    pub fn say_failures(&mut self, tx: &mut Tx) {
        let Some(desk) = self.desk() else { return };
        for failed in desk.errands.take_failures() {
            self.warn(failed.why, tx);
        }
    }

    /// Takes over what the monitor knows by now.
    pub fn read_monitor(&mut self) {
        let desk = self.desk();
        let pulls: Vec<_> = match (&desk, self.view(), self.selected) {
            (Some(desk), Some(view), Some(board)) => {
                let agents = view.cards_on(board).filter_map(|c| c.agent.as_ref());
                let pulls = agents.flat_map(|agent| &agent.pull_requests);
                pulls.filter_map(|pr| desk.monitor.pull(&pr.url)).collect()
            }
            _ => Vec::new(),
        };
        let Some(agents) = self.agents_mut() else {
            return;
        };
        if let Some(desk) = desk {
            agents.starting = desk.monitor.starting();
            agents.health = desk.monitor.health();
            if *agents.pulls != *pulls {
                agents.pulls = pulls.into();
            }
        } else {
            agents.starting.clear();
        }
        let pressed = agents.pressed.iter().copied();
        let new: Vec<_> = pressed.filter(|id| !agents.starting.contains(id)).collect();
        agents.starting.extend(new);
    }

    /// What the user looks at: nothing while another app is in front. The Shipping Yard shows the board's captain at
    /// work, but no card.
    pub fn on_show(&self) -> OnShow {
        let route = self.main_route().filter(|_| self.is_in_front);
        let shows_board = matches!(route, Some(Route::Board | Route::Yard));
        OnShow {
            board: self.selected.filter(|_| shows_board),
            card: self.card.filter(|_| route == Some(Route::Board)),
        }
    }

    /// Tells triage what the user looks at, when that changed: no notification is needed about it.
    pub fn note_on_show(&mut self) {
        let now = self.on_show();
        let Some(desk) = self.desk() else { return };
        if let Some(agents) = self.agents_mut()
            && agents.on_show != now
        {
            agents.on_show = now;
            desk.triage.shows(now);
        }
    }

    fn say_dry_run(&mut self, act: &Act, tx: &mut Tx) {
        self.show_toast(DryRunNotice::new(act.to_string()).toast(), tx);
    }

    /// Asks the services for something, which can take a while, and hears what came of it.
    fn ask<E: Send + 'static>(
        &mut self,
        act: impl FnOnce(&Desk) -> Result<Answer<()>, E> + Send + 'static,
        done: impl FnOnce(&mut Self, Came<E>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        match self.desk() {
            Some(desk) => {
                let done = |app: &mut Self, said, tx: &mut Tx| done(app, Came::Of(said), tx);
                self.in_background(move || act(&desk), done, tx);
            }
            None if self.place.is_demo() => done(self, Came::Withheld, tx),
            None => done(self, Came::NotRunning, tx),
        }
    }

    pub fn start_agent(&mut self, id: CardId, options: StartOptions, tx: &mut Tx) {
        let title = self
            .view()
            .and_then(|view| Some(view.card(id)?.title.clone()));
        let Some(title) = title else { return };
        if let Some(agents) = self.agents_mut() {
            agents.pressed.push(id);
        }
        let done = move |app: &mut Self, came: Came<StartError>, tx: &mut Tx| {
            if let Some(agents) = app.agents_mut() {
                agents.pressed.retain(|each| *each != id);
            }
            let act = Act::Start {
                card: Some(id),
                title,
            };
            match came {
                Came::Of(Ok(Answer::Done(()))) => {}
                Came::Of(Ok(Answer::DryRun)) | Came::Withheld => app.say_dry_run(&act, tx),
                Came::Of(Err(why)) => app.warn(why.to_string(), tx),
                Came::NotRunning => app.warn(NO_SERVICES, tx),
            }
            app.board_changed(tx);
        };
        self.ask(
            move |desk| desk.monitor.start_agent(id, &options).map(|did| did.0),
            done,
            tx,
        );
        self.board_changed(tx);
    }

    /// Files the card's thread away as done, or takes it back out.
    pub fn settle_agent(&mut self, id: CardId, settled: bool, worktree: Worktree, tx: &mut Tx) {
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        if let Some(agents) = self.agents_mut() {
            agents.settle_error = None;
            agents.settling = Some(id);
        }
        let done = move |app: &mut Self, came: Came<ActError>, tx: &mut Tx| {
            if let Some(agents) = app.agents_mut() {
                agents.settling = None;
            }
            let act = Act::Settle {
                thread: agent.thread_id,
                settled,
            };
            match came {
                Came::Of(Ok(Answer::Done(()))) => {}
                Came::Of(Ok(Answer::DryRun)) | Came::Withheld => app.say_dry_run(&act, tx),
                Came::Of(Err(why)) => app.settle_failed(id, why.to_string(), tx),
                Came::NotRunning => app.settle_failed(id, NO_SERVICES.to_owned(), tx),
            }
        };
        self.ask(
            move |desk| {
                let did = desk.monitor.set_settled(id, settled, worktree);
                did.map(|did| did.0)
            },
            done,
            tx,
        );
    }

    /// The card panel offers what can be done about it.
    fn settle_failed(&mut self, id: CardId, why: String, tx: &mut Tx) {
        self.warn(why.clone(), tx);
        if let Some(agents) = self.agents_mut() {
            agents.settle_error = Some((id, why));
        }
    }

    /// Takes the agent off the card. Its thread or pane goes on.
    pub fn detach_agent(&mut self, id: CardId, tx: &mut Tx) {
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        let done = move |app: &mut Self, came: Came<ActError>, tx: &mut Tx| match came {
            Came::Of(Ok(Answer::Done(()))) => {}
            Came::Of(Ok(Answer::DryRun)) => app.say_dry_run(&Act::LetGo(agent.thread_id), tx),
            Came::Withheld => {
                app.apply(CardCommand::SetAgent(id, None), tx);
                // A thread in T3 isn't told.
                if agent.effective_runtime() == RuntimeKind::Rex {
                    app.say_dry_run(&Act::LetGo(agent.thread_id), tx);
                }
            }
            Came::Of(Err(why)) => app.warn(why.to_string(), tx),
            Came::NotRunning => app.warn(NO_SERVICES, tx),
        };
        self.ask(move |desk| desk.monitor.detach(id), done, tx);
    }

    /// Reads a card's agent and its pull requests again.
    pub fn refresh_agent(&mut self, id: CardId, tx: &mut Tx) {
        let Some(desk) = self.desk() else { return };
        if let Some(agents) = self.agents_mut() {
            agents.reading = Some(id);
        }
        let done = move |app: &mut Self, (), tx: &mut Tx| {
            if let Some(agents) = app.agents_mut() {
                agents.reading = agents.reading.filter(|each| *each != id);
            }
            app.board_changed(tx);
        };
        let read = move || {
            desk.monitor.refresh(id);
        };
        self.in_background(read, done, tx);
    }

    /// Lets the captain steer a stuck agent again.
    pub fn reset_loop_from_card(&mut self, id: CardId, tx: &mut Tx) {
        if let Some(engine) = self.engine() {
            guard::reset_card(engine, id, "Reset from Card Detail");
        }
        self.board_changed(tx);
    }

    /// Looks at the board's agents and pull requests again, unless that was just done.
    pub fn refresh_pulls(&mut self, tx: &mut Tx) {
        if let Some(board) = self.selected {
            self.refresh_agents(board, tx);
        }
    }

    pub fn refresh_agents(&mut self, board: BoardId, tx: &mut Tx) {
        let Some(desk) = self.desk() else { return };
        self.in_background(
            move || {
                desk.monitor.refresh_board(board);
            },
            |app: &mut Self, (), tx: &mut Tx| app.board_changed(tx),
            tx,
        );
    }

    /// Why T3 or Rex can't be reached, when this board needs it.
    pub fn silent_runtime(&self) -> Option<String> {
        let view = self.view()?;
        let board = self.board(&view)?;
        let health = &self.agents()?.health;
        let silent = |reach: &Reach, name: &str| match reach {
            Reach::Silent(why) => Some(format!("{name}: {why}")),
            Reach::NotAsked | Reach::Answers => None,
        };
        let rex = board.rex.as_ref().and_then(|_| silent(&health.rex, "Rex"));
        rex.or_else(|| {
            board
                .t3
                .as_ref()
                .and_then(|_| silent(&health.t3, "T3 Code"))
        })
    }

    pub fn agent_of(&self, id: CardId) -> Option<CardAgent> {
        self.view()?.card(id)?.agent.clone()
    }
}
