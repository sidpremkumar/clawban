//! Does what missions leave to do outside the workspace: telling coordinators and the user, and starting mates and
//! agents.
//!
//! A message that has to get through is repeated by [`Errands::poll_builds`] until it did, and only then the mission is
//! told so. Any other message goes to whoever looks after the mission, and waits in the outbox when it can't.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::report::UserNotice;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::checks::RunBy;
use clawban_domain::mission::mates::{MateBrief, MateStart, coordinator, needs_handoff};
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::{Effect, MissionEvent};
use clawban_domain::time::{Span, Timestamp};

use super::start_mission_mate;
use crate::command::{MissionCommand, Observed};
use crate::events::{Change, Errand, Event};
use crate::monitor::Monitor;
use crate::monitor::start::StartOptions;
use crate::notify::{Sent, Tools};
use crate::outbox::{Dispatcher, Line};
use crate::ports::Target;
use crate::query::View;
use crate::services::{Care, PANICKED};

/// How long a request to review a plan waits after it couldn't be sent. Nothing else would repeat it.
const ASK_AGAIN: Span = Span::seconds(30);
/// The most failures kept for the app to show.
const FAILURES: usize = 50;

/// Which mission of which board.
type Place = (BoardId, MissionId);

/// Something the user asked for that didn't happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub board: BoardId,
    pub mission: Option<MissionId>,
    pub why: String,
}

#[derive(Default)]
struct Desk {
    messages: VecDeque<Errand>,
    starts: VecDeque<Errand>,
    /// The messages that are repeated until they got through, while they are on their way. In a dry run they stay, so
    /// each is written down once.
    under_way: Vec<(MissionId, MissionEvent)>,
    /// Requests for a review that go out again at a time.
    later: Vec<(Timestamp, Errand)>,
    /// How starting a mission's mate goes, or went.
    mates: HashMap<MissionId, MateStart>,
    /// Missions whose Inbox already says that they couldn't get a mate.
    told: HashSet<MissionId>,
    failures: VecDeque<Failed>,
}

/// What the message is repeated for until it got through.
fn once_told(effect: &Effect) -> Option<&MissionEvent> {
    match effect {
        Effect::NotifyMate { once_told, .. } => once_told.as_deref(),
        Effect::AskMinionToVet { once_told, .. } | Effect::StartChecks { once_told, .. } => {
            Some(once_told)
        }
        _ => None,
    }
}

/// The mission whose mate the errand is to start.
fn mate_wanted(errand: &Errand) -> Option<MissionId> {
    match errand {
        Errand::HandOffMission { mission, .. } => Some(*mission),
        Errand::Mission {
            mission, effect, ..
        } if matches!(**effect, Effect::StartMate(_)) => Some(*mission),
        _ => None,
    }
}

const fn mission_of(errand: &Errand) -> Option<MissionId> {
    match errand {
        Errand::Mission { mission, .. } | Errand::HandOffMission { mission, .. } => Some(*mission),
        _ => None,
    }
}

impl Desk {
    fn add(&mut self, errand: &Errand) {
        if let Some(mission) = mate_wanted(errand) {
            // One start at a time.
            let before = self.mates.insert(mission, MateStart::InFlight);
            if before != Some(MateStart::InFlight) {
                self.starts.push_back(errand.clone());
            }
            return;
        }
        match errand {
            Errand::Mission {
                mission, effect, ..
            } => {
                if matches!(**effect, Effect::StartAgent(_)) {
                    self.starts.push_back(errand.clone());
                    return;
                }
                if let Some(event) = once_told(effect) {
                    let key = (*mission, event.clone());
                    if self.under_way.contains(&key) {
                        return;
                    }
                    self.under_way.push(key);
                }
                self.messages.push_back(errand.clone());
            }
            Errand::HandsOff { .. } | Errand::TellCaptain { .. } => {
                self.messages.push_back(errand.clone());
            }
            // Others do these.
            Errand::PushToLinear(_)
            | Errand::MoveReferencedIssue { .. }
            | Errand::LogMove(_)
            | Errand::HandOffMission { .. } => {}
        }
    }
}

/// The mission, while its board has it.
fn find(view: &View, (board, mission): Place) -> Option<&Mission> {
    view.missions_on(board).iter().find(|m| m.id == mission)
}

/// Who a message is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Captain,
    Minion,
    /// Whoever looks after the mission: its own mate, else the captain.
    Mission,
}

fn find_coordinator(
    view: &View,
    (id, mission): (BoardId, Option<MissionId>),
    to: To,
) -> Option<CoordinatorThread> {
    let board = view.board(id)?;
    match to {
        To::Captain => Some(board.captain.as_ref()?.thread.clone()),
        To::Minion => Some(board.minion.as_ref()?.thread.clone()),
        To::Mission => coordinator(find(view, (id, mission?))?, board).cloned(),
    }
}

/// The plan still waits for its review.
fn wants_review(mission: &Mission, event: &MissionEvent) -> bool {
    let MissionEvent::ReviewRequested { revision } = event else {
        return true;
    };
    mission.phase == MissionPhase::Approve
        && mission.plan_revision == *revision
        && mission.review.is_none()
}

/// The errands that wait, and whoever does them.
pub struct Errands {
    tools: Tools,
    desk: Arc<Mutex<Desk>>,
}

fn lock(desk: &Mutex<Desk>) -> MutexGuard<'_, Desk> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Errands {
    /// Takes down every errand from now on.
    pub fn new(tools: Tools) -> Self {
        let desk = Arc::<Mutex<Desk>>::default();
        let heard = Arc::downgrade(&desk);
        tools.engine.listen(move |event| {
            let Some(desk) = heard.upgrade() else {
                return false;
            };
            if let Event::Errand(errand) = event {
                lock(&desk).add(errand);
            }
            true
        });
        Self { tools, desk }
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        lock(&self.desk)
    }

    /// How starting a mission's own mate stands: for its tab, and for [`MissionCommand::Switch`].
    pub fn mate_start(&self, mission: MissionId) -> MateStart {
        self.desk().mates.get(&mission).copied().unwrap_or_default()
    }

    /// What went wrong since the last call, for the app to show.
    pub fn take_failures(&self) -> Vec<Failed> {
        self.desk().failures.drain(..).collect()
    }

    fn failed(&self, board: BoardId, mission: Option<MissionId>, why: String) {
        let mut desk = self.desk();
        if desk.failures.len() == FAILURES {
            desk.failures.pop_front();
        }
        desk.failures.push_back(Failed {
            board,
            mission,
            why,
        });
        drop(desk);
        self.tools.engine.announce(Change::MissionsChanged(board));
    }

    /// Looks whether a mission that is being built or checked owes its coordinator a message.
    pub fn poll_builds(&self, monitor: &Monitor) {
        self.tidy();
        let view = self.tools.engine.view();
        for board in view.workspace().boards.iter().filter(|b| !b.is_completed()) {
            let missions = view.missions_on(board.id).iter();
            let is_due = |m: &&Mission| match m.phase {
                MissionPhase::Build => true,
                MissionPhase::Checks => m.check_requested_at.is_none(),
                _ => false,
            };
            let due: Vec<_> = missions.filter(is_due).map(|m| m.id).collect();
            for mission in due {
                self.feed(monitor, (board.id, mission), MissionEvent::BuildPolled);
            }
        }
    }

    /// Lets go of what is known of missions that are gone.
    fn tidy(&self) {
        // What is known now, and only then the missions: what is learned meanwhile may be of a newer one.
        let known: HashSet<_> = {
            let desk = self.desk();
            let known = desk.mates.keys().chain(&desk.told);
            let under_way = desk.under_way.iter().map(|(mission, _)| mission);
            known.chain(under_way).copied().collect()
        };
        let view = self.tools.engine.view();
        let mut gone = known;
        gone.retain(|mission| view.mission(*mission).is_none());
        if gone.is_empty() {
            return;
        }
        let mut desk = self.desk();
        desk.mates.retain(|mission, _| !gone.contains(mission));
        desk.told.retain(|mission| !gone.contains(mission));
        desk.under_way
            .retain(|(mission, _)| !gone.contains(mission));
    }

    /// Tells the mission that something happened. One that is gone needn't know.
    fn feed(&self, monitor: &Monitor, (board, mission): Place, event: MissionEvent) {
        let engine = &self.tools.engine;
        let seen = Observed {
            pulls: monitor.known_pulls(engine.view().all_cards().on(board)),
            starting: monitor.starting(),
            ..Observed::default()
        };
        let _ = engine.apply(MissionCommand::Step {
            board,
            mission,
            event: Box::new(event),
            seen: Box::new(seen),
        });
    }

    /// Sends the messages that wait. Those of one mission go in order, those of several at once.
    pub fn send(&self, monitor: &Monitor, dispatcher: &Dispatcher) {
        let now = self.tools.engine.now();
        let waiting = {
            let mut desk = self.desk();
            let (due, later) = std::mem::take(&mut desk.later)
                .into_iter()
                .partition(|(at, _)| *at <= now);
            desk.later = later;
            let due: Vec<(Timestamp, Errand)> = due;
            for (_, errand) in &due {
                desk.add(errand);
            }
            std::mem::take(&mut desk.messages)
        };
        let care = self.tools.engine.care();
        side_by_side(&care, waiting, |errand| match errand {
            Errand::HandsOff { card, on, watches } => dispatcher.hands_off(card, on, watches),
            Errand::TellCaptain { board, text } => self.tell(board, None, To::Captain, &text, true),
            Errand::Mission {
                board,
                mission,
                effect,
            } => self.do_effect(monitor, (board, mission), *effect),
            _ => {}
        });
    }

    fn do_effect(&self, monitor: &Monitor, place: Place, effect: Effect) {
        let (board, mission) = place;
        match effect {
            Effect::NotifyMate { text, once_told } => match once_told {
                Some(event) => self.repeat(monitor, place, To::Mission, &text, *event),
                // Something the user did led to it, so it may reach a coordinator that is at work.
                None => self.tell(board, Some(mission), To::Mission, &text, false),
            },
            Effect::NotifyCaptain(text) => {
                self.tell(board, Some(mission), To::Captain, &text, true);
            }
            Effect::AskMinionToVet { text, once_told } => {
                self.repeat(monitor, place, To::Minion, &text, *once_told);
            }
            Effect::StartChecks {
                runner,
                text,
                once_told,
            } => {
                let to = match runner {
                    RunBy::Minion => To::Minion,
                    RunBy::Coordinator => To::Mission,
                };
                self.repeat(monitor, place, to, &text, *once_told);
            }
            Effect::NotifyUser(UserNotice { title, body }) => {
                let id = format!("mission-{mission}|{title}");
                let body = body.unwrap_or_default();
                let target = Target::Mission(mission);
                self.tools.notify(id, &title, &body, target);
            }
            // The workspace has the others already, and starts have a queue of their own.
            _ => {}
        }
    }

    fn send_to(&self, to: &CoordinatorThread, text: &str, automated: bool) -> Sent {
        match self.tools.obstacle(to) {
            Some(why) => Sent::NotNow(why.to_owned()),
            None => {
                let send = || self.tools.send_as(to, text.to_owned(), automated);
                let sent = self.tools.engine.care().once("a message", send);
                sent.unwrap_or_else(|| Sent::Failed(PANICKED.to_owned()))
            }
        }
    }

    /// Sends a message once. When a mission's mate can't be told, the captain is. What nobody could take now waits in
    /// the outbox.
    fn tell(
        &self,
        board: BoardId,
        mission: Option<MissionId>,
        to: To,
        text: &str,
        automated: bool,
    ) {
        let place = (board, mission);
        let who = |to| find_coordinator(&self.tools.engine.view(), place, to);
        let Some(first) = who(to) else {
            let why = "The board has no captain to tell. Start one, then tell it yourself.";
            return self.failed(board, mission, why.to_owned());
        };
        let is_sent = |sent| matches!(sent, Sent::Delivered | Sent::DryRun);
        let is_done = match self.send_to(&first, text, automated) {
            Sent::Failed(_) => {
                let captain = who(To::Captain).filter(|c| c.thread_id != first.thread_id);
                captain.is_some_and(|captain| is_sent(self.send_to(&captain, text, automated)))
            }
            sent => is_sent(sent),
        };
        if !is_done {
            self.put_off(place, to, text);
        }
    }

    /// Leaves a message in the outbox, for whoever has the seat by now.
    fn put_off(&self, place: (BoardId, Option<MissionId>), to: To, text: &str) {
        let mut mail = self.tools.mail.lock();
        if let Some(to) = find_coordinator(&self.tools.engine.view(), place, to) {
            mail.outbox.queue(&to.thread_id, Line::new(text));
        }
    }

    /// Sends a message that has to get through, and tells the mission once it did. Otherwise it is due again: the next
    /// poll says so, and a request for a review is put down for later here.
    fn repeat(&self, monitor: &Monitor, place: Place, to: To, text: &str, event: MissionEvent) {
        let view = self.tools.engine.view();
        let is_wanted = find(&view, place).is_some_and(|m| wants_review(m, &event));
        let who = find_coordinator(&view, (place.0, Some(place.1)), to).filter(|_| is_wanted);
        let sent = who.map(|who| self.send_to(&who, text, true));
        let is_told = match sent {
            Some(Sent::DryRun) => return,
            Some(Sent::Delivered) => true,
            Some(Sent::NotNow(_) | Sent::Failed(_)) | None => false,
        };
        if is_told {
            // Before it is forgotten, so a poll in between doesn't send it a second time.
            self.feed(monitor, place, event.clone());
        }
        let (board, mission) = place;
        let mut desk = self.desk();
        if sent.is_some() && !is_told && matches!(event, MissionEvent::ReviewRequested { .. }) {
            let effect = Box::new(Effect::AskMinionToVet {
                text: text.to_owned(),
                once_told: Box::new(event.clone()),
            });
            let errand = Errand::Mission {
                board,
                mission,
                effect,
            };
            let at = self.tools.engine.now() + ASK_AGAIN;
            desk.later.push((at, errand));
        }
        let key = (mission, event);
        desk.under_way.retain(|other| *other != key);
    }

    /// Starts the mates and agents that wait to be started, all at once. It takes as long as the slowest does.
    pub fn start(&self, monitor: &Monitor) {
        let waiting = std::mem::take(&mut self.desk().starts);
        let care = self.tools.engine.care();
        side_by_side(&care, waiting, |errand| match errand {
            Errand::HandOffMission {
                board,
                mission,
                otherwise,
            } => {
                let place = (board, mission);
                let brief = MateBrief::Handoff;
                if !self.start_mate(monitor, place, brief)
                    && let Some(text) = otherwise
                {
                    self.tell(board, Some(mission), To::Captain, &text, true);
                }
            }
            Errand::Mission {
                board,
                mission,
                effect,
            } => match *effect {
                Effect::StartMate(brief) => drop(self.start_mate(monitor, (board, mission), brief)),
                Effect::StartAgent(card) => self.start_agent(monitor, (board, mission), card),
                _ => {}
            },
            _ => {}
        });
    }

    fn start_agent(&self, monitor: &Monitor, (board, mission): Place, card: CardId) {
        let start = || monitor.start_agent(card, &StartOptions::default());
        let why = match self.tools.engine.care().once("an agent's start", start) {
            Some(Ok(_)) => return,
            Some(Err(why)) => why.to_string(),
            None => PANICKED.to_owned(),
        };
        self.failed(board, Some(mission), why);
    }

    /// Gives the mission a mate of its own, unless it has one or is over. When that fails, the captain keeps it.
    /// Returns whether the mission is in good hands, or needs none.
    fn start_mate(&self, monitor: &Monitor, place: Place, brief: MateBrief) -> bool {
        let engine = &self.tools.engine;
        let (board, id) = place;
        let is_wanted = || find(&engine.view(), place).is_some_and(needs_handoff);
        let started = if is_wanted() {
            let start = || start_mission_mate(engine, &self.tools.out, board, id, brief);
            match engine.care().once("a mate's start", start) {
                Some(started) => started.map(drop).map_err(|why| why.to_string()),
                None => Err(PANICKED.to_owned()),
            }
        } else {
            Ok(())
        };
        // A mission that was cancelled meanwhile, or got a mate some other way, has nothing to complain about.
        let failure = started.err().filter(|_| is_wanted());
        let mut desk = self.desk();
        let Some(why) = failure else {
            desk.mates.remove(&id);
            return true;
        };
        desk.mates.insert(id, MateStart::FailedAt(engine.now()));
        let is_news = desk.told.insert(id);
        drop(desk);
        // Whoever opens the tab again and again is told once. The start of planning has more to say than that.
        if is_news || brief == MateBrief::Planning {
            let failed = MissionEvent::MateFailed { brief, reason: why };
            self.feed(monitor, place, failed);
        }
        engine.announce(Change::MissionsChanged(board));
        false
    }

    /// Clawban quits: what nobody was told yet goes out after the next launch. What is repeated comes back by itself.
    pub(crate) fn leave(&self) {
        let (messages, later) = {
            let mut desk = self.desk();
            let desk = &mut *desk;
            (
                std::mem::take(&mut desk.messages),
                std::mem::take(&mut desk.later),
            )
        };
        let later = later.into_iter().map(|(_, errand)| errand);
        for errand in messages.into_iter().chain(later) {
            match errand {
                Errand::TellCaptain { board, text } => {
                    self.put_off((board, None), To::Captain, &text);
                }
                Errand::Mission {
                    board,
                    mission,
                    effect,
                } => match *effect {
                    Effect::NotifyMate {
                        text,
                        once_told: None,
                    } => self.put_off((board, Some(mission)), To::Mission, &text),
                    Effect::NotifyCaptain(text) => {
                        self.put_off((board, Some(mission)), To::Captain, &text);
                    }
                    Effect::AskMinionToVet { text, .. } => {
                        self.put_off((board, Some(mission)), To::Minion, &text);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

/// Does the errands of each mission in order, and those of several missions at the same time.
fn side_by_side(care: &Arc<Care>, errands: VecDeque<Errand>, run: impl Fn(Errand) + Sync) {
    let mut groups: Vec<(Option<MissionId>, Vec<Errand>)> = Vec::new();
    for errand in errands {
        let mission = mission_of(&errand);
        match groups.iter_mut().find(|(of, _)| *of == mission) {
            Some((_, group)) => group.push(errand),
            None => groups.push((mission, vec![errand])),
        }
    }
    // One that panics is a bug, and no reason to stop the others.
    let run = &|errand| {
        let _ = care.once("a mission's errand", || run(errand));
    };
    std::thread::scope(|scope| {
        let all: Vec<_> = groups
            .into_iter()
            .map(|(_, group)| scope.spawn(move || group.into_iter().for_each(run)))
            .collect();
        for one in all {
            let _ = one.join();
        }
    });
}

impl std::fmt::Debug for Errands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let desk = self.desk();
        f.debug_struct("Errands")
            .field("messages", &desk.messages.len())
            .field("starts", &desk.starts.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
