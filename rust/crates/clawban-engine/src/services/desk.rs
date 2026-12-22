//! The one set of services that act for the user, which the screens and the MCP tools use too.

use std::sync::Arc;

use clawban_domain::secrets::SecretKey;

use super::care::Care;
use crate::automation::log::MovesLog;
use crate::crew::errands::Errands;
use crate::crew::finished::Farewell;
use crate::crew::restarts;
use crate::crew::upkeep::Upkeep;
use crate::engine::Engine;
use crate::monitor::{Monitor, Progress};
use crate::notify::inbox::Triage;
use crate::notify::nudges::Nudges;
use crate::notify::{Badge, Tools};
use crate::outbound::Outbound;
use crate::outbox::{Dispatcher, Mail, file};
use crate::ports::Outside;
use crate::recycle::gauge::Gauge;
use crate::sync::due_today::DueToday;
use crate::sync::suggest::Suggestions;
use crate::sync::{AskLinear, LinearReader, Syncer};
use crate::theme::Follower;

/// Made by [`super::start`] and handed out by [`Engine::services`]: one gate, one outbox and one monitor, so nothing is
/// sent twice or past the gate.
pub struct Desk {
    /// The gate is its `out`, the mail for coordinators its `mail`.
    pub tools: Tools,
    pub monitor: Monitor,
    /// Say here what the user looks at: [`Triage::shows`].
    pub triage: Triage,
    pub dispatcher: Dispatcher,
    pub nudges: Nudges,
    pub upkeep: Upkeep,
    /// What missions leave to do. The screens ask it how starting a mission's mate goes.
    pub errands: Errands,
    /// Keeps boards and Linear the same.
    pub syncer: Syncer,
    /// Makes the board of the day's tickets.
    pub due_today: DueToday,
    /// The Linear projects that could use a captain.
    pub suggestions: Suggestions,
    /// How full the coordinators' sessions are.
    pub gauge: Gauge,
    pub theme: Follower,
    /// `moves.log`.
    pub(super) moves: MovesLog,
    care: Arc<Care>,
    linear: AskLinear,
    farewell: Farewell,
    badge: Badge,
}

impl Desk {
    pub(super) fn new(
        engine: &Engine,
        outside: &Arc<dyn Outside>,
        out: Outbound,
        care: Arc<Care>,
    ) -> Self {
        let mail = Arc::new(Mail::new(engine.now()));
        let mut tools = Tools::new(engine.clone(), out, mail, outside.eyes(engine));
        tools.redactor = outside.redactor();
        let root = engine.root();
        let asked = outside.clone();
        let linear: AskLinear = Arc::new(move || asked.linear());
        Self {
            monitor: Monitor::new(tools.clone()),
            triage: Triage::new(tools.clone()),
            dispatcher: Dispatcher::new(tools.clone(), file::path(root)),
            nudges: Nudges::new(tools.clone()),
            upkeep: Upkeep::new(tools.clone(), outside.build(), restarts::path(root)),
            errands: Errands::new(tools.clone()),
            syncer: Syncer::new(engine.clone(), tools.out.clone(), linear.clone()),
            due_today: DueToday::new(engine.clone(), tools.out.clone(), linear.clone()),
            suggestions: Suggestions::new(engine.clone(), linear.clone()),
            gauge: Gauge::new(engine.clone(), outside.measure()),
            theme: Follower::new(engine.clone(), outside.theme_paths()),
            moves: MovesLog::new(engine),
            care,
            linear,
            farewell: Farewell::new(tools.clone()),
            badge: Badge::default(),
            tools,
        }
    }

    /// The user's Linear, to read. `None` while it isn't connected.
    pub fn linear(&self) -> Option<LinearReader> {
        (self.linear)()
    }

    /// Brings the number on the app's icon up to date.
    pub fn show_badge(&self) {
        self.badge.update(&self.tools.engine);
    }

    /// Looks at the agents, and tells coordinators and the user what is due.
    pub(super) fn round(&self) -> Vec<Progress> {
        let progress = self.monitor.poll(self.tools.is_in_front());
        self.errands.poll_builds(&self.monitor);
        self.upkeep.check();
        self.triage.check();
        self.triage.refresh_owed();
        self.nudges.check();
        self.farewell.check();
        self.show_badge();
        progress
    }

    /// What is wrong with Clawban's own files, each of which is left as it is until the user corrects it, and which
    /// services have stopped. For the app to show.
    pub fn troubles(&self) -> Vec<String> {
        let engine = &self.tools.engine;
        let files = [self.dispatcher.trouble(), self.upkeep.trouble()];
        let files = files.into_iter().flatten().map(|why| why.to_string());
        // Any key does: the file is read as a whole.
        let secrets = engine.ports().secrets.read(SecretKey::LinearApiKey);
        let tokens = engine.tokens().map(|tokens| tokens.troubles());
        let tokens = tokens.unwrap_or_default().into_iter();
        files
            .chain(secrets.err().map(|why| why.to_string()))
            .chain(tokens.map(|why| why.to_string()))
            .chain(self.care.troubles())
            .collect()
    }
}

impl std::fmt::Debug for Desk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut desk = f.debug_struct("Desk");
        desk.field("out", &self.tools.out).finish_non_exhaustive()
    }
}
