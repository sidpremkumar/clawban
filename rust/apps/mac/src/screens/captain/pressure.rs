//! How full the conversation of a captain, a minion or a mission mate is, and a new session for one that is nearly full.
//! The new one starts from the digest the old one leaves, so without a fresh digest the old one is asked for it first.

use std::collections::HashMap;

use clawban_domain::coordinator::HandoffDigest;
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::time::Timestamp;
use clawban_engine::command::Seat;
use clawban_engine::crew::Place;
use clawban_engine::engine::Engine;
use clawban_engine::outbound::Answer;
use clawban_engine::recycle::digest::{Digests, Status};
use clawban_engine::recycle::pressure::{ContextHealth, Level};
use clawban_engine::recycle::swap::{self, Recycled};
use clawban_engine::services::Desk;
use clawban_kit::board::{ContextPressure, Digest, PressureLevel, PressurePress, Recycling};
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Toast, ToastTone};
use rune::{El, Tx, el};

use super::subject::{Subject, Who};
use crate::screens::bridge::act::Sent;
use crate::screens::prs::clock_here;
use crate::shell::state::AppState;

/// Whose session it is about.
type Of = (BoardId, Who);

/// What is known of a session's digest, and how far its replacement is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swap {
    /// What was found the last time somebody looked.
    pub digest: Option<Status>,
    /// The digest its board had noted then. Another one is a reason to look again.
    noted: Option<HandoffDigest>,
    /// Since when it is asked for a digest.
    pub asked_at: Option<Timestamp>,
    pub is_running: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Pressure {
    /// The session whose panel is open.
    pub open: Option<Of>,
    pub swaps: HashMap<Of, Swap>,
    /// How full sessions are where nothing measures them, as in the demo.
    pub staged: HashMap<ThreadId, ContextHealth>,
}

impl Who {
    /// The place on the board it has, if it is a coordinator.
    pub const fn seat(&self) -> Option<Seat> {
        match self {
            Self::Captain => Some(Seat::Captain),
            Self::Minion => Some(Seat::Minion),
            Self::MissionMate(mission) => Some(Seat::MissionMate(*mission)),
            Self::Agent(_) | Self::PrChat(_) | Self::ReviewBuddy(_) => None,
        }
    }
}

const fn level(health: &ContextHealth) -> PressureLevel {
    match health.level() {
        Level::Healthy => PressureLevel::Healthy,
        Level::Elevated => PressureLevel::Elevated,
        Level::High => PressureLevel::High,
    }
}

/// "Context ~74%", also while there is nothing to worry about: its panel can be open still.
fn label(health: &ContextHealth) -> String {
    health.pill().unwrap_or_else(|| {
        let about = if health.is_exact { "" } else { "~" };
        format!("Context {about}{}%", health.percent())
    })
}

/// "~148k / 200k · post-compaction estimate".
fn ratio(health: &ContextHealth) -> String {
    let how = if health.is_exact {
        "exact token usage"
    } else {
        "post-compaction estimate"
    };
    format!("{} · {how}", health.ratio())
}

/// Who wrote it, when and where. `clock` says a time as the user's clock has it.
fn digest(status: Option<&Status>, now: Timestamp, clock: impl Fn(Timestamp) -> String) -> Digest {
    let Some(status) = status else {
        return Digest {
            fresh: false,
            summary: "Looking for its handoff digest…".into(),
            facts: Vec::new(),
        };
    };
    let written = match status {
        Status::Missing => None,
        Status::Fresh { digest, .. }
        | Status::WrongSession(digest)
        | Status::Stale { digest, .. }
        | Status::Incomplete { digest, .. } => Some(digest),
    };
    let facts = written.map(|digest| {
        let at = digest.written_at;
        let when = format!("{} ({})", now.since(at).ago(), clock(at));
        vec![
            ("Written".into(), when.into()),
            ("Session".into(), digest.session_id.as_str().into()),
            ("Source".into(), digest.path_or_canvas_id.as_str().into()),
        ]
    });
    Digest {
        fresh: matches!(status, Status::Fresh { .. }),
        summary: status.to_string().into(),
        facts: facts.unwrap_or_default(),
    }
}

/// What came of it, for the user to read.
fn replaced(old: &ThreadId, new: &ThreadId, is_old_retired: bool) -> String {
    let left = if is_old_retired {
        "settled"
    } else {
        "left open"
    };
    format!(
        "Recycled to {new} (old session {old} {left}). Outbox, PR watches, and instructions preserved."
    )
}

/// Recycles, and tells a dry run from a digest that was really asked for.
fn recycle(desk: &Desk, at: (BoardId, Seat)) -> Result<Answer<Recycled>, String> {
    let tools = &desk.tools;
    let done = swap::recycle(&tools.engine, &tools.out, &tools.mail, at);
    Ok(match done.map_err(|why| why.to_string())? {
        Recycled::DryRun => Answer::DryRun,
        Recycled::Asked(_) if !tools.out.is_live() => Answer::DryRun,
        done => Answer::Done(done),
    })
}

/// The gauge of `of`, or nothing while its conversation has room.
pub fn view(app: &AppState, theme: &Theme, of: &Subject, layer: &mut Vec<El>) -> Option<El> {
    of.who.seat()?;
    let health = app.context_health(of.thread())?;
    let own = &app.chats()?.pressure;
    let at = (of.board, of.who.clone());
    let nothing = Swap::default();
    let swap = own.swaps.get(&at).unwrap_or(&nothing);
    let now = app.now();
    let recycling = match (&swap.error, swap.asked_at) {
        _ if swap.is_running => Recycling::Running,
        (Some(why), _) => Recycling::Failed(why.as_str().into()),
        (None, Some(at)) => {
            Recycling::WaitingForDigest(format!("prompted {}", now.since(at).ago()).into())
        }
        (None, None) => Recycling::Idle,
    };
    let gauge = ContextPressure {
        level: level(&health),
        label: label(&health).into(),
        ratio: ratio(&health).into(),
        digest: digest(swap.digest.as_ref(), now, |at| clock_here(app, at)),
        recycling,
        open: own.open.as_ref() == Some(&at),
    };
    let subject = of.clone();
    let press = move |app: &mut AppState, press, tx: &mut Tx| {
        app.pressure_pressed(&subject, press, tx);
    };
    let pill = gauge.build(theme, press, layer)?;
    // Its panel goes with it, or a page on show elsewhere would stay covered.
    let left = move |app: &mut AppState, _: &mut Tx| {
        let own = &mut app.chats_mut().pressure;
        own.open = own.open.take().filter(|open| *open != at);
    };
    let key = format!("gauge-{}", of.thread());
    Some(el().key(key).shrink_by(0.0).on_unmount(left).child(pill))
}

impl AppState {
    /// How full a coordinator's conversation is, once it was measured.
    pub fn context_health(&self, thread: &ThreadId) -> Option<ContextHealth> {
        let desk = self.engine().and_then(Engine::services);
        let measured = desk.and_then(|desk| desk.gauge.health(thread));
        measured.or_else(|| self.chats()?.pressure.staged.get(thread).copied())
    }

    fn swap_of(&mut self, at: &Of) -> &mut Swap {
        let swaps = &mut self.chats_mut().pressure.swaps;
        swaps.entry(at.clone()).or_default()
    }

    /// A press on the gauge, or in its panel.
    pub fn pressure_pressed(&mut self, of: &Subject, press: PressurePress, tx: &mut Tx) {
        let at = (of.board, of.who.clone());
        match press {
            PressurePress::Toggle(open) => {
                self.chats_mut().pressure.open = open.then(|| at.clone());
                if open {
                    self.swap_of(&at).error = None;
                    self.look_for_digest(&at, tx);
                }
            }
            PressurePress::Recheck => self.look_for_digest(&at, tx),
            PressurePress::Recycle => self.recycle(of, tx),
        }
    }

    /// Reads the digest again of the session whose panel is open, if its board has another now.
    pub(super) fn digest_changed(&mut self, tx: &mut Tx) {
        let Some(at) = self.chats().and_then(|chats| chats.pressure.open.clone()) else {
            return;
        };
        let (view, seat) = (self.view(), at.1.seat());
        let place = view.as_ref().zip(seat);
        let place = place.and_then(|(view, seat)| Place::find(view, at.0, seat));
        let noted = place.and_then(|place| place.handoff().cloned());
        if self.swap_of(&at).noted != noted {
            self.look_for_digest(&at, tx);
        }
    }

    /// Judges the digest of whoever has the seat now, off the UI thread.
    fn look_for_digest(&mut self, at: &Of, tx: &mut Tx) {
        let (board, Some(seat)) = (at.0, at.1.seat()) else {
            return;
        };
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let look = move || {
            let view = engine.view();
            let place = Place::find(&view, board, seat)?;
            let live = &place.thread()?.thread_id;
            let status = Digests::of(&engine).check(&view, &place, live, engine.now());
            Some((status, place.handoff().cloned()))
        };
        let at = at.clone();
        let found = move |app: &mut Self, found: Option<(Status, _)>, _: &mut Tx| {
            let Some((status, noted)) = found else { return };
            let swap = app.swap_of(&at);
            if matches!(status, Status::Fresh { .. }) {
                swap.asked_at = None;
            }
            (swap.digest, swap.noted) = (Some(status), noted);
        };
        self.in_background(look, found, tx);
    }

    /// Puts a new session in the seat, or asks the old one for the digest that needs.
    fn recycle(&mut self, of: &Subject, tx: &mut Tx) {
        let at = (of.board, of.who.clone());
        let Some(seat) = of.who.seat() else { return };
        let now = self.now();
        let swap = self.swap_of(&at);
        swap.error = None;
        if std::mem::replace(&mut swap.is_running, true) {
            return;
        }
        let name = of.who.name();
        let would = if matches!(swap.digest, Some(Status::Fresh { .. })) {
            format!("Start a new {name} session from its handoff digest")
        } else {
            format!("Ask the {name} for a fresh handoff digest")
        };
        let board = of.board;
        let done = move |app: &mut Self, outcome, tx: &mut Tx| match outcome {
            Sent::DryRun => {
                app.swap_of(&at).is_running = false;
                app.say_withheld(would, tx);
            }
            Sent::Done(came) => app.recycled(&at, Ok(came), now, tx),
            Sent::Failed(why) => app.recycled(&at, Err(why), now, tx),
        };
        self.reach_outside(move |desk| recycle(desk, (board, seat)), done, tx);
    }

    /// What came of it, begun at `since`.
    pub(super) fn recycled(
        &mut self,
        at: &Of,
        came: Result<Recycled, String>,
        since: Timestamp,
        tx: &mut Tx,
    ) {
        let swap = self.swap_of(at);
        swap.is_running = false;
        match came {
            Err(why) => swap.error = Some(why),
            Ok(Recycled::Asked(status)) => {
                (swap.digest, swap.asked_at) = (Some(status), Some(since));
            }
            Ok(Recycled::Overtaken { .. }) => {
                let why = "Coordinator changed before cutover; recycle aborted safely.";
                swap.error = Some(why.to_owned());
                self.look_for_digest(at, tx);
            }
            Ok(Recycled::Replaced {
                old,
                new,
                is_old_retired,
            }) => {
                // The new session has room, so its gauge is gone with the panel.
                let chats = self.chats_mut();
                chats.pressure.swaps.remove(at);
                chats.pressure.open = chats.pressure.open.take().filter(|open| open != at);
                chats.hand_over(&old, &new);
                let words = replaced(&old, &new, is_old_retired);
                self.show_toast(Toast::new(ToastTone::Success, words), tx);
            }
            // `recycle` made another answer of it.
            Ok(Recycled::DryRun) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::time::Span;

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix(100_000);

    #[test]
    fn the_ratio_says_how_it_was_counted() {
        let exact = ContextHealth::exact(172_000, 200_000);
        assert_eq!(label(&exact), "Context 86%");
        assert_eq!(
            label(&ContextHealth::estimate(400_000, 200_000)),
            "Context ~50%"
        );
        assert_eq!(ratio(&exact), "172k / 200k · exact token usage");
        let about = ContextHealth::estimate(592_000, 200_000);
        assert_eq!(ratio(&about), "~148k / 200k · post-compaction estimate");
    }

    #[test]
    fn a_digest_says_who_wrote_it_when_and_where() {
        let clock = |_| "3:04 PM".to_owned();
        let written = HandoffDigest {
            session_id: "m-1".into(),
            written_at: NOW - Span::minutes(5),
            path_or_canvas_id: "canvas:plan".to_owned(),
        };
        let fresh = Status::Fresh {
            digest: written.clone(),
            text: String::new(),
        };
        let shown = digest(Some(&fresh), NOW, clock);
        assert!(shown.fresh);
        let facts = shown.facts.iter().map(|(name, value)| (&**name, &**value));
        let expected = [
            ("Written", "5m ago (3:04 PM)"),
            ("Session", "m-1"),
            ("Source", "canvas:plan"),
        ];
        assert_eq!(facts.collect::<Vec<_>>(), expected);
        assert!(!digest(Some(&Status::WrongSession(written)), NOW, clock).fresh);
        assert_eq!(digest(Some(&Status::Missing), NOW, clock).facts, []);
        assert!(!digest(None, NOW, clock).fresh);
    }

    #[test]
    fn a_new_session_is_told_of_with_what_became_of_the_old_one() {
        let (old, new) = ("m-1".into(), "m-2".into());
        let said = replaced(&old, &new, true);
        assert!(said.starts_with("Recycled to m-2 (old session m-1 settled)."));
        assert!(replaced(&old, &new, false).contains("m-1 left open"));
    }
}
