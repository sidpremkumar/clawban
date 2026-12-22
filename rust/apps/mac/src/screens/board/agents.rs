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
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::monitor::{Health, Reach};
use clawban_engine::notify::OnShow;
use clawban_engine::outbound::{Act, Asker};
use clawban_engine::services::Desk;
use rune::Tx;

use crate::screens::bridge::act::Sent;
use crate::screens::prs::github::Trouble;
use crate::shell::route::Route;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;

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
    /// The card whose agent and pull requests are being read.
    pub reading: Option<CardId>,
    /// What triage was last told the user looks at.
    pub on_show: OnShow,
}

impl Agents {
    /// Why GitHub says nothing about pull requests at the moment.
    pub fn github_trouble(&self) -> Option<Trouble> {
        match &self.health.github {
            Reach::Silent(why) => Some(why.clone().into()),
            Reach::NotAsked | Reach::Answers => None,
        }
    }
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

    pub fn start_agent(&mut self, id: CardId, options: StartOptions, tx: &mut Tx) {
        // The agent is told what the card says.
        self.save_card_text(tx);
        let title = self
            .view()
            .and_then(|view| Some(view.card(id)?.title.clone()));
        let Some(title) = title else { return };
        if let Some(agents) = self.agents_mut() {
            agents.pressed.push(id);
        }
        let act = Act::Start {
            card: Some(id),
            title,
        };
        let done = move |app: &mut Self, _: Sent<()>, tx: &mut Tx| {
            if let Some(agents) = app.agents_mut() {
                agents.pressed.retain(|each| *each != id);
            }
            app.board_changed(tx);
        };
        let start = move |desk: &Desk| desk.monitor.start_agent(id, &options).map(|did| did.0);
        self.act_outside(act.to_string(), start, done, tx);
        self.board_changed(tx);
    }

    /// Whether the card's agent is being settled or detached.
    pub fn is_letting_go(&self, id: CardId) -> bool {
        self.is_sending(&Sending::LetGo(id))
    }

    /// Files the card's thread away as done, or takes it back out.
    pub fn settle_agent(&mut self, id: CardId, settled: bool, worktree: Worktree, tx: &mut Tx) {
        if self.is_letting_go(id) {
            return;
        }
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        if let Some(agents) = self.agents_mut() {
            agents.settle_error = None;
        }
        let act = Act::Settle {
            thread: agent.thread_id,
            settled,
        };
        let done = move |app: &mut Self, sent: Sent<()>, _: &mut Tx| {
            // The card panel offers what can be done about it.
            if let (Some(agents), Sent::Failed(why)) = (app.agents_mut(), sent) {
                agents.settle_error = Some((id, why));
            }
        };
        let settle = move |desk: &Desk| {
            let did = desk.monitor.set_settled(id, settled, worktree, Asker::User);
            did.map(|did| did.0)
        };
        self.act_once(Sending::LetGo(id), act.to_string(), settle, done, tx);
    }

    /// Takes the agent off the card. Its thread or pane goes on.
    pub fn detach_agent(&mut self, id: CardId, tx: &mut Tx) {
        let Some(agent) = self.agent_of(id) else {
            return;
        };
        let is_rex = agent.effective_runtime() == RuntimeKind::Rex;
        let act = Act::LetGo(agent.thread_id).to_string();
        // The demo has no services to take it off.
        if self.desk().is_none() && self.place.is_demo() {
            self.apply(CardCommand::SetAgent(id, None), tx);
            // A thread in T3 isn't told.
            if is_rex {
                self.say_withheld(act, tx);
            }
            return;
        }
        let detach = move |desk: &Desk| desk.monitor.detach(id);
        let what = Sending::LetGo(id);
        self.act_once(what, act, detach, |_, _: Sent<()>, _| {}, tx);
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
    /// The runtime of the board on show that doesn't answer, and why.
    pub fn silent_runtime(&self) -> Option<(RuntimeKind, String)> {
        let view = self.view()?;
        let board = self.board(&view)?;
        let health = &self.agents()?.health;
        let silent = |reach: &Reach, runtime| match reach {
            Reach::Silent(why) => Some((runtime, why.to_string())),
            Reach::NotAsked | Reach::Answers => None,
        };
        let rex = board
            .rex
            .as_ref()
            .and_then(|_| silent(&health.rex, RuntimeKind::Rex));
        rex.or_else(|| {
            board
                .t3
                .as_ref()
                .and_then(|_| silent(&health.t3, RuntimeKind::T3))
        })
    }

    pub fn agent_of(&self, id: CardId) -> Option<CardAgent> {
        self.view()?.card(id)?.agent.clone()
    }
}
