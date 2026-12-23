//! Lets the mates of finished missions go.

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::ids::ThreadId;
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::mates::is_ready_to_settle;

use crate::command::{MissionCommand, Observed};
use crate::notify::Tools;
use crate::outbound::Answer;

/// Files the thread of a mission's mate away once the mission has been over for a while.
pub struct Farewell {
    tools: Tools,
    /// Those a dry run already wrote down.
    withheld: Mutex<HashSet<ThreadId>>,
}

impl Farewell {
    pub fn new(tools: Tools) -> Self {
        Self {
            tools,
            withheld: Mutex::default(),
        }
    }

    /// Lets go of every mate whose time has come, on finished boards too. One that can't go now is tried again with the
    /// next call. From then on the captain hears about the mission.
    pub fn check(&self) {
        let engine = &self.tools.engine;
        let (view, now) = (engine.view(), engine.now());
        let mut ready = HashSet::new();
        for board in &view.workspace().boards {
            for mission in view.missions_on(board.id) {
                let mate = mission.mate.as_ref();
                let Some(mate) = mate.filter(|_| is_ready_to_settle(mission, now)) else {
                    continue;
                };
                let thread = &mate.thread;
                ready.insert(&thread.thread_id);
                let has_mail = || {
                    let mail = self.tools.mail.lock();
                    mail.outbox.has_live(&thread.thread_id)
                };
                if self.withheld().contains(&thread.thread_id)
                    || has_mail()
                    || self.tools.obstacle(thread).is_some()
                {
                    continue;
                }
                match self.tools.out.retire(thread) {
                    Ok(Answer::Done(())) => {
                        // Its dead letters go too: nothing can be sent to a thread that is filed away.
                        let mut mail = self.tools.mail.lock();
                        mail.drop_thread(&thread.thread_id);
                        let _ = engine.apply(MissionCommand::Step {
                            board: board.id,
                            mission: mission.id,
                            event: Box::new(MissionEvent::MateSettled),
                            seen: Box::new(Observed::default()),
                        });
                    }
                    Ok(Answer::DryRun) => {
                        self.withheld().insert(thread.thread_id.clone());
                    }
                    Err(_) => {}
                }
            }
        }
        self.withheld().retain(|thread| ready.contains(thread));
    }

    fn withheld(&self) -> MutexGuard<'_, HashSet<ThreadId>> {
        self.withheld.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many a dry run holds.
    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.withheld().len()
    }
}
