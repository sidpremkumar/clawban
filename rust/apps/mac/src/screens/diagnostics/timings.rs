//! How long the window takes to show what the user did, for the log of timings. Only while the user has them on; without,
//! all there is to it is one look at the setting. A line has fixed words and numbers, and nothing from the boards.
//!
//! For an action: `cpu_ms`, what the main thread worked on it; `idle_ms`, until it first had nothing left to do; and
//! `frame_ms`, until the frame that shows it was on the display. For dragging the panel's edge: how long, how many
//! frames, and the longest that one was waited for. -1 stands for what isn't known.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::time::Timestamp;
use clawban_engine::query::{captain_width, mission_filter};
use clawban_store::settings::ui_state::PanelTab;
use rune::{PresentedOutcome, Tx};

use super::logs;
use crate::platform::main_thread::{Turns, cpu_time};
use crate::screens::settings::form;
use crate::shell::state::AppState;

/// A drag is over when the edge stands still for this long, in seconds.
const STILL: f64 = 0.25;
/// No frame comes later than this, in seconds.
const NO_FRAME: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    BoardSwitch,
    PanelOpen,
    PanelClose,
    PanelWidth,
    CaptainSelect,
    Sidebar,
}

impl Event {
    const fn name(self) -> &'static str {
        match self {
            Self::BoardSwitch => "switch",
            Self::PanelOpen => "panel.open",
            Self::PanelClose => "panel.close",
            Self::PanelWidth => "panel.width",
            Self::CaptainSelect => "captain.select",
            Self::Sidebar => "sidebar.toggle",
        }
    }
}

/// What is on show, as far as its changes are timed.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    board: Option<BoardId>,
    is_open: bool,
    width: f64,
    /// The tab, and whose chat it is.
    chat: (PanelTab, Option<MissionId>, Option<CardId>, bool),
    sidebar: bool,
}

impl Shown {
    fn of(app: &AppState) -> Self {
        let ui = app.ui();
        let board = app.selected;
        let panel = board.and_then(|board| ui.boards.captain_panels.get(&board));
        let panel = panel.cloned().unwrap_or_default();
        Self {
            board,
            is_open: panel.open,
            width: board.map_or(0.0, |board| captain_width(&ui, board)),
            chat: (panel.tab, panel.mission, panel.agent_card, panel.crew_open),
            sidebar: app.sidebar_shown,
        }
    }

    /// What the user did to get from here to `now`: the largest of the changes.
    fn event(&self, now: &Self) -> Option<Event> {
        if self.board != now.board {
            Some(Event::BoardSwitch)
        } else if self.is_open != now.is_open {
            Some(if now.is_open {
                Event::PanelOpen
            } else {
                Event::PanelClose
            })
        } else if (self.width - now.width).abs() > f64::EPSILON {
            Some(Event::PanelWidth)
        } else if self.chat != now.chat {
            Some(Event::CaptainSelect)
        } else {
            (self.sidebar != now.sidebar).then_some(Event::Sidebar)
        }
    }
}

/// An action whose frame isn't on the display yet.
struct Pending {
    event: Event,
    /// Tells its frame from the one of an action before it.
    number: u64,
    start: Instant,
    worked: Duration,
    /// By the window's clock.
    given_up_at: f64,
}

struct Drag {
    start: Instant,
    worked: Duration,
    frames: u32,
    last_frame: Option<Instant>,
    longest: Duration,
    /// The first move that no frame shows yet.
    waiting: Option<Instant>,
    /// By the window's clock.
    over_at: f64,
}

/// What is kept while timings are on.
#[derive(Default)]
struct Timings {
    shown: Option<Shown>,
    pending: Option<Pending>,
    drag: Option<Drag>,
    count: u64,
    /// `None` where no run loop turns, as in tests.
    turns: Option<Turns>,
    /// Held while a line is written, so that lines don't cut each other's file short.
    file: Arc<Mutex<()>>,
}

/// `None` while timings are off.
#[derive(Default)]
struct Kept(Option<Timings>);

fn kept(app: &mut AppState) -> Option<&mut Timings> {
    app.screens.get_mut::<Kept>()?.0.as_mut()
}

/// Something was done, or came in: starts the clock when what is on show is another thing now.
pub fn settled(app: &mut AppState, tx: &mut Tx) {
    let is_running = app.handle.is_some();
    settle(app, is_running, tx);
}

/// `is_running`: in the app, whose run loop turns.
fn settle(app: &mut AppState, is_running: bool, tx: &mut Tx) {
    if !app.settings().app.perf_timings {
        if kept(app).is_some() {
            app.screens.insert(Kept::default());
        }
        return;
    }
    let now = Shown::of(app);
    let clock = Arc::clone(&app.place.clock);
    let timings = form::kept::<Kept>(app).0.get_or_insert_default();
    if timings.turns.is_none() && is_running {
        timings.turns = Some(Turns::follow(Arc::clone(&clock)));
    }
    let before = timings.shown.replace(now.clone());
    let Some(event) = before.and_then(|before| before.event(&now)) else {
        return;
    };
    let now = clock.instant();
    // The moves after the first one are the drag's.
    if event == Event::PanelWidth && moved(app, now, tx) {
        return;
    }
    let start = tx.input_time().unwrap_or(now);
    mark(app, event, start, tx);
}

fn mark(app: &mut AppState, event: Event, start: Instant, tx: &mut Tx) {
    finish(app, None, true, tx);
    let Some(timings) = kept(app) else { return };
    timings.count += 1;
    let number = timings.count;
    if let Some(turns) = &timings.turns {
        turns.restart();
    }
    let given_up_at = tx.clock() + NO_FRAME;
    timings.pending = Some(Pending {
        event,
        number,
        start,
        worked: timings.turns.as_ref().map_or_else(cpu_time, Turns::woke),
        given_up_at,
    });
    tx.wake_at(given_up_at);
    tx.after_presented(move |app, shown, tx| came(app, number, shown, tx));
}

/// The frame after an action was on the display, or never will be.
fn came(app: &mut AppState, number: u64, shown: PresentedOutcome, tx: &mut Tx) {
    let pending = kept(app).and_then(|timings| timings.pending.as_ref());
    if pending.is_some_and(|pending| pending.number == number) {
        let at = on_display(app, shown);
        finish(app, at, false, tx);
    }
}

/// When the frame was on the display, if it ever was.
fn on_display(app: &AppState, shown: PresentedOutcome) -> Option<Instant> {
    match shown {
        PresentedOutcome::Presented(at) => Some(at.unwrap_or_else(|| app.place.clock.instant())),
        PresentedOutcome::Discarded => None,
    }
}

/// Writes down the action that is timed, with or without its frame.
fn finish(app: &mut AppState, frame: Option<Instant>, is_superseded: bool, tx: &mut Tx) {
    let Some(timings) = kept(app) else { return };
    let Some(done) = timings.pending.take() else {
        return;
    };
    let turns = timings.turns.as_ref();
    let rest = turns.and_then(Turns::first_rest);
    let worked = turns.map_or_else(cpu_time, Turns::worked);
    let after =
        |at: Option<Instant>| at.map_or(-1.0, |at| ms(at.saturating_duration_since(done.start)));
    let mut fields = vec![
        ("cpu_ms", ms(worked.saturating_sub(done.worked))),
        ("idle_ms", after(rest)),
        ("frame_ms", after(frame)),
    ];
    if is_superseded {
        fields.push(("superseded", 1.0));
    }
    let cards = cards(app);
    write(app, done.event.name(), &fields, cards, tx);
}

/// The panel's edge was dragged a bit. Returns whether it was on the move before.
fn moved(app: &mut AppState, now: Instant, tx: &mut Tx) -> bool {
    let over_at = tx.clock() + STILL;
    let Some(timings) = kept(app) else {
        return false;
    };
    let was_moving = timings.drag.is_some();
    let drag = timings.drag.get_or_insert_with(|| Drag {
        start: now,
        worked: cpu_time(),
        frames: 0,
        last_frame: None,
        longest: Duration::ZERO,
        waiting: None,
        over_at,
    });
    drag.over_at = over_at;
    tx.wake_at(over_at);
    if drag.waiting.replace(drag.waiting.unwrap_or(now)).is_none() {
        tx.after_presented(|app, shown, _| drew(app, shown));
    }
    was_moving
}

/// The frame after a move of the edge was on the display.
fn drew(app: &mut AppState, shown: PresentedOutcome) {
    let at = on_display(app, shown);
    let drag = kept(app).and_then(|timings| timings.drag.as_mut());
    if let (Some(drag), Some(at)) = (drag, at) {
        drag.drew(at);
    }
}

impl Drag {
    fn drew(&mut self, at: Instant) {
        // While the hand rests there is nothing to draw, and no frame is late.
        let since = self.waiting.take().max(self.last_frame);
        let gap = since.map_or(Duration::ZERO, |since| at.saturating_duration_since(since));
        self.longest = self.longest.max(gap);
        self.last_frame = Some(at);
        self.frames += 1;
    }
}

/// Ends what waited long enough. Nothing is drawn for it.
pub fn poll(app: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let Some(timings) = kept(app) else {
        return false;
    };
    let is_late = (timings.pending.as_ref()).is_some_and(|pending| now >= pending.given_up_at);
    let still = timings.drag.take_if(|drag| now >= drag.over_at);
    if is_late {
        finish(app, None, false, tx);
    }
    if let Some(drag) = still {
        let took = drag.last_frame.unwrap_or(drag.start);
        let took = took.saturating_duration_since(drag.start);
        let seconds = took.as_secs_f64();
        let frames = f64::from(drag.frames);
        let fps = if seconds > 0.0 { frames / seconds } else { 0.0 };
        let fields = [
            ("dur_ms", ms(took)),
            ("frames", frames),
            ("fps", fps),
            ("max_gap_ms", ms(drag.longest)),
            ("cpu_ms", ms(cpu_time().saturating_sub(drag.worked))),
        ];
        write(app, "panel.drag", &fields, None, tx);
    }
    false
}

fn ms(took: Duration) -> f64 {
    took.as_secs_f64() * 1000.0
}

/// The cards in the columns the board opens with: neither done nor cancelled, and of the mission it is narrowed to.
fn cards(app: &AppState) -> Option<usize> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let mission = mission_filter(&app.ui(), &view, board.id);
    let columns = board.columns.iter();
    let columns = columns.filter(|column| !column.hidden && !column.role.is_closed());
    Some(columns.map(|c| view.cards_in(c.id, mission).len()).sum())
}

fn write(
    app: &mut AppState,
    event: &str,
    fields: &[(&str, f64)],
    cards: Option<usize>,
    tx: &mut Tx,
) {
    let Some(timings) = kept(app) else { return };
    let file = Arc::clone(&timings.file);
    let at = Timestamp::from(app.place.clock.now());
    let line = logs::timing(at, event, fields, cards);
    let log: PathBuf = logs::timings_in(&app.place.root);
    let work = move || {
        let _alone = file.lock().unwrap_or_else(PoisonError::into_inner);
        logs::add_timing(&log, &line).map_err(|why| why.to_string())
    };
    let done = |_: &mut AppState, written: Result<(), String>, _: &mut Tx| {
        if let Err(why) = written {
            eprintln!("can't write the log of timings: {why}");
        }
    };
    app.in_background(work, done, tx);
}

#[cfg(test)]
mod tests {
    use clawban_engine::command::{PanelEdit, SettingsCommand, UiCommand};

    use super::*;
    use crate::shell::command::Command;
    use crate::testing::Rig;

    fn is_on(rig: &Rig) -> bool {
        let kept = rig.app().screens.get::<Kept>();
        kept.is_some_and(|kept| kept.0.is_some())
    }

    /// Draws a frame and says it was on the display, as the window does.
    fn show(rig: &mut Rig) {
        rig.frames();
        rig.update(|app, tx| {
            let shown = PresentedOutcome::Presented(None);
            let count = kept(app).map_or(0, |timings| timings.count);
            came(app, count, shown, tx);
            if kept(app).is_some_and(|t| t.drag.as_ref().is_some_and(|d| d.waiting.is_some())) {
                drew(app, shown);
            }
        });
    }

    fn turn(rig: &mut Rig, on: bool) {
        rig.update(|app, tx| {
            let mut now = app.settings().app.clone();
            now.perf_timings = on;
            app.apply(SettingsCommand::App(Box::new(now)), tx);
            app.settle(tx);
        });
        show(rig);
    }

    fn lines(rig: &Rig) -> Vec<String> {
        let log = logs::timings_in(&rig.app().place.root);
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// The names of what was timed.
    fn events(rig: &Rig) -> Vec<String> {
        let lines = lines(rig).into_iter();
        lines
            .filter_map(|line| Some(line.split(' ').nth(1)?.to_owned()))
            .collect()
    }

    fn field(line: &str, name: &str) -> f64 {
        let fields = line.split(' ').filter_map(|field| field.split_once('='));
        let found = fields
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value);
        let [value] = found.collect::<Vec<_>>()[..] else {
            panic!("not one {name} in `{line}`");
        };
        value.parse().unwrap()
    }

    fn panel(rig: &mut Rig, edit: PanelEdit) {
        let board = rig.app().selected.unwrap();
        rig.update(|app, tx| {
            app.apply(UiCommand::Panel { board, edit }, tx);
            app.settle(tx);
        });
        show(rig);
    }

    #[test]
    fn nothing_is_kept_or_written_while_timings_are_off() {
        let mut rig = Rig::new();
        let board = rig.board("Chores");
        rig.run(Command::ToggleSidebar);
        rig.run(Command::OpenBoard(board));
        assert!(!is_on(&rig) && lines(&rig).is_empty());
        turn(&mut rig, true);
        assert!(
            is_on(&rig) && lines(&rig).is_empty(),
            "turning them on is no action"
        );
        turn(&mut rig, false);
        rig.run(Command::ToggleSidebar);
        show(&mut rig);
        assert!(!is_on(&rig) && lines(&rig).is_empty());
    }

    #[test]
    fn the_run_loop_is_followed_only_while_timings_are_on() {
        let mut rig = Rig::new();
        let is_followed = |rig: &mut Rig| {
            rig.update(|app, tx| settle(app, true, tx));
            let kept = rig.app().screens.get::<Kept>();
            kept.and_then(|kept| kept.0.as_ref())
                .is_some_and(|timings| timings.turns.is_some())
        };
        assert!(!is_followed(&mut rig));
        turn(&mut rig, true);
        assert!(is_followed(&mut rig));
        turn(&mut rig, false);
        assert!(!is_followed(&mut rig));
    }

    #[test]
    fn timings_that_are_off_cost_nothing_to_speak_of() {
        const TIMES: u32 = 10_000;
        let mut rig = Rig::new();
        rig.update(|app, tx| {
            let start = cpu_time();
            for _ in 0..TIMES {
                settled(app, tx);
            }
            let each = (cpu_time() - start) / TIMES;
            // A frame is 8 ms or more.
            assert!(each < Duration::from_micros(20), "{each:?} for each change");
        });
    }

    #[test]
    fn each_action_is_one_line_with_its_frame_and_the_cards() {
        let mut rig = Rig::new();
        let (chores, trailhead) = (rig.board("Chores"), rig.board("Trailhead"));
        rig.run(Command::OpenBoard(chores));
        panel(&mut rig, PanelEdit::Open(false));
        turn(&mut rig, true);
        rig.run(Command::ToggleSidebar);
        show(&mut rig);
        panel(&mut rig, PanelEdit::Open(true));
        panel(&mut rig, PanelEdit::Tab(PanelTab::Inbox));
        panel(&mut rig, PanelEdit::Open(false));
        rig.run(Command::OpenBoard(trailhead));
        show(&mut rig);
        let names = [
            "sidebar.toggle",
            "panel.open",
            "captain.select",
            "panel.close",
            "switch",
        ];
        assert_eq!(events(&rig), names);
        for line in lines(&rig) {
            assert!(
                field(&line, "frame_ms") >= 0.0 && field(&line, "cpu_ms") >= 0.0,
                "{line}"
            );
            assert!(field(&line, "cards") > 0.0, "{line}");
            assert!(
                !line.contains("superseded") && !line.contains("Trailhead"),
                "{line}"
            );
        }
    }

    #[test]
    fn an_action_before_the_last_ones_frame_ends_it() {
        let mut rig = Rig::new();
        turn(&mut rig, true);
        rig.update(|app, tx| {
            app.run(Command::ToggleSidebar, tx);
            app.run(Command::ToggleSidebar, tx);
        });
        show(&mut rig);
        let [first, second] = &lines(&rig)[..] else {
            panic!("not two: {:?}", lines(&rig));
        };
        assert_eq!(
            (field(first, "superseded"), field(first, "frame_ms")),
            (1.0, -1.0)
        );
        assert!(field(second, "frame_ms") >= 0.0 && !second.contains("superseded"));
    }

    #[test]
    fn a_drag_is_one_line_once_the_edge_stands_still() {
        let mut rig = Rig::new();
        turn(&mut rig, true);
        for width in [500.0, 510.0, 520.0, 530.0] {
            panel(&mut rig, PanelEdit::Width(width));
        }
        assert_eq!(events(&rig), ["panel.width"], "the first move, by itself");
        for _ in 0..30 {
            rig.rt.frame(1.0 / 60.0);
        }
        assert_eq!(events(&rig), ["panel.width", "panel.drag"]);
        let drag = &lines(&rig)[1];
        assert_eq!(field(drag, "frames"), 4.0, "{drag}");
        assert!(field(drag, "dur_ms") >= field(drag, "max_gap_ms"), "{drag}");
    }

    #[test]
    fn a_hand_that_rests_makes_no_frame_late() {
        let start = clawban_domain::time::Clock::instant(&clawban_domain::time::SystemClock);
        let at = |millis| start + Duration::from_millis(millis);
        let mut drag = Drag {
            start,
            worked: Duration::ZERO,
            frames: 0,
            last_frame: None,
            longest: Duration::ZERO,
            waiting: Some(at(0)),
            over_at: 0.0,
        };
        drag.drew(at(10));
        drag.waiting = Some(at(200));
        drag.drew(at(216));
        assert_eq!((drag.frames, drag.longest), (2, Duration::from_millis(16)));
        // A move that came right after a frame waits from that frame on.
        drag.waiting = Some(at(214));
        drag.drew(at(240));
        assert_eq!(drag.longest, Duration::from_millis(24));
    }
}
