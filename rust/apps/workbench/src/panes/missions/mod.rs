//! Missions: one invented mission per phase, moved on by the domain crate's state machine. Every button feeds it an
//! event; what it refuses is shown word for word.

mod demo;

use clawban_domain::mission::MissionPhase;
use clawban_domain::mission::build::StageStatus;
use clawban_domain::mission::checks::CheckState;
use clawban_domain::mission::decisions::question_tag;
use clawban_domain::mission::plan::{MissionStage, stage_tag};
use clawban_domain::mission::{checks::MissionCheck, dag};
use rune::{Cx, El, ScrollSpec, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ControlSize, Kit, SegmentedControl};

use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};
use demo::{Act, Demo, Outcome};

pub const PANE: Pane = Pane {
    id: "missions",
    title: "Missions",
    init: |states| states.insert(MissionsPane::new()),
    view,
    scenes: &[
        ("missions", |w| w.open("missions")),
        ("missions/plan", |w| show(w, PLAN, &[])),
        ("missions/build", |w| show(w, PLAN, &TO_BUILD)),
    ],
    commands: &[],
};

/// The mission in Plan, among [`demo::all`].
const PLAN: usize = 1;

/// From Plan until its first stage merged and the next runs, then a start that is refused.
const TO_BUILD: [Act; 8] = [
    Act::AnswerDecision,
    Act::SubmitPlan,
    Act::RecordReview,
    Act::Approve,
    Act::PrUp(0),
    Act::Merge(0),
    Act::Start(1),
    Act::Start(3),
];

struct MissionsPane {
    demos: Vec<Demo>,
    selected: usize,
}

impl MissionsPane {
    fn new() -> Self {
        Self {
            demos: demo::all(),
            selected: PLAN,
        }
    }

    fn demo(&mut self) -> Option<&mut Demo> {
        self.demos.get_mut(self.selected)
    }
}

/// Opens the pane at a fresh mission these acts happened to.
fn show(w: &mut Workbench, mission: usize, acts: &[Act]) {
    w.open("missions");
    let mut pane = MissionsPane::new();
    pane.selected = mission;
    if let Some(demo) = pane.demo() {
        acts.iter().for_each(|act| demo.act(*act));
    }
    w.states.insert(pane);
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let pane = w.states.get::<MissionsPane>();
    let Some((pane, demo)) = pane.and_then(|p| Some((p, p.demos.get(p.selected)?))) else {
        return empty_state(k, "No missions", "The sample has none.", None);
    };
    // A row of its own for each phase, so no button slides under the pointer when the phase changes.
    let acts = row()
        .key(format!("acts-{}", demo.mission.phase.as_str()))
        .gap(6.0)
        .children(demo.acts().iter().map(|act| button(*act, k)));
    let body = row()
        .key("mission")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(24.0)
        .child(stages(demo, k))
        .child(side(demo, k));
    col()
        .key("missions")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(14.0)
        .child(row().child(picker(pane.selected, k)))
        .child(header(demo, k))
        .child(acts)
        .children(demo.outcome.as_ref().map(|o| outcome(o, k)))
        .child(body)
}

/// One mission per phase it started this demo in.
fn picker(selected: usize, k: &Kit) -> El {
    let names: Vec<&str> = MissionPhase::ALL.iter().map(|p| p.label()).collect();
    (0..names.len())
        .fold(SegmentedControl::new(&names, Some(selected)), |all, i| {
            all.segment_key(i, format!("mission-{i}"))
        })
        .label("Mission")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| {
            if let Some(pane) = w.states.get_mut::<MissionsPane>() {
                pane.selected = i;
            }
        })
        .build(k)
}

/// Its title and goal, and the phase it is in now.
fn header(demo: &Demo, k: &Kit) -> El {
    let m = &demo.mission;
    let variant = match m.phase {
        MissionPhase::Done => BadgeVariant::Success,
        MissionPhase::Cancelled => BadgeVariant::Neutral,
        _ if m.is_waiting_on_user() => BadgeVariant::Warning,
        _ => BadgeVariant::Accent,
    };
    let phase = Badge::new(m.phase.label()).variant(variant).build(k);
    let title = text(m.title.as_str())
        .key("title")
        .font(k.ty.body_medium)
        .color(k.c.text_base);
    let goal = faint(format!("{} · {}", m.goal, m.autonomy.label()), k).key("goal");
    col()
        .key("header")
        .gap(2.0)
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(title)
                .child(phase.key("phase")),
        )
        .child(goal)
}

fn button(act: Act, k: &Kit) -> El {
    Button::new(act.label())
        .control_size(ControlSize::Small)
        .on_press(move |w: &mut Workbench, _: &mut rune::Tx| {
            let pane = w.states.get_mut::<MissionsPane>();
            if let Some(demo) = pane.and_then(MissionsPane::demo) {
                demo.act(act);
            }
        })
        .build(k)
        .key(format!("{act:?}"))
}

/// The refusal in full, or the first line of each thing that was done.
fn outcome(outcome: &Outcome, k: &Kit) -> El {
    let (color, lines) = match outcome {
        Outcome::Refused(why) => (k.c.text_base, vec![why.clone()]),
        Outcome::Did(did) if did.is_empty() => {
            (k.c.text_muted, vec!["Nothing more to do.".to_owned()])
        }
        Outcome::Did(did) => (k.c.text_muted, did.clone()),
    };
    let refused = matches!(outcome, Outcome::Refused(_));
    let badge = refused.then(|| Badge::new("Refused").variant(BadgeVariant::Danger).build(k));
    let lines = lines.into_iter().enumerate().map(|(i, line)| {
        let line = text(line)
            .key(format!("line-{i}"))
            .font(k.ty.small)
            .color(color);
        if refused {
            line.wrap()
        } else {
            line.truncate()
        }
    });
    row()
        .key("outcome")
        .role("status")
        .w_full()
        .gap(10.0)
        .children(badge)
        .child(col().grow(1.0).min_w(0.0).gap(2.0).children(lines))
}

/// The plan's stages under the wave they are in.
fn stages(demo: &Demo, k: &Kit) -> El {
    let m = &demo.mission;
    let statuses = demo.statuses();
    let waves = dag::waves(&m.stages).into_iter().map(|wave| {
        let rows = wave
            .stages
            .iter()
            .map(|i| stage_row(demo, *i, &m.stages[*i], statuses[*i], k));
        col()
            .key(format!("wave-{}", wave.number))
            .w_full()
            .gap(6.0)
            .child(heading(format!("Wave {}", wave.number), k))
            .children(rows)
    });
    let none = m
        .stages
        .is_empty()
        .then(|| faint("No plan yet.".to_owned(), k));
    scrolling("stages")
        .grow(1.0)
        .min_w(0.0)
        .gap(14.0)
        .children(none)
        .children(waves)
}

fn stage_row(demo: &Demo, i: usize, stage: &MissionStage, status: StageStatus, k: &Kit) -> El {
    let (label, variant) = match status {
        StageStatus::Merged => (status.label(), BadgeVariant::Success),
        StageStatus::PrOpen => (status.label(), BadgeVariant::Warning),
        StageStatus::Working => (status.label(), BadgeVariant::Accent),
        StageStatus::NotStarted if demo.can_start(i) => ("Can start", BadgeVariant::Neutral),
        StageStatus::NotStarted => (status.label(), BadgeVariant::Subtle),
    };
    let after = dag::dependency_tags(&demo.mission.stages, i);
    let mut details = vec![if after.is_empty() {
        "Depends on nothing".to_owned()
    } else {
        format!("After {}", after.join(", "))
    }];
    details.extend(stage.size.map(|s| s.as_str().to_owned()));
    details.push(match stage.shown_proof() {
        Some(proof) => format!("Proof: {}", proof.text),
        None => "No proof yet".to_owned(),
    });
    let title = text(format!("{}  {}", stage_tag(i), stage.title))
        .key("title")
        .font(k.ty.ui)
        .color(k.c.text_base)
        .truncate();
    let is_building = demo.mission.phase == MissionPhase::Build;
    let acts = [Act::Start(i), Act::PrUp(i), Act::Merge(i)];
    let acts = acts.into_iter().filter(|_| is_building);
    col()
        .key(format!("stage-{i}"))
        .role("listitem")
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(title.grow(1.0).min_w(0.0))
                .child(Badge::new(label).variant(variant).build(k).key("status"))
                .children(acts.map(|act| button(act, k))),
        )
        .child(faint(details.join(" · "), k).key("details").truncate())
}

/// What the user decided and still has to, and how the review and the closing checks went.
fn side(demo: &Demo, k: &Kit) -> El {
    let m = &demo.mission;
    let waiting = m.questions.iter().enumerate().map(|(i, q)| {
        let options = format!("Waiting for you: {}", q.options.join(" or "));
        side_row(question_tag(i), &q.question, options, k)
    });
    let decided = m
        .decisions
        .iter()
        .map(|d| side_row(d.tag(), &d.question, d.answer.clone(), k));
    let decisions: Vec<El> = waiting.chain(decided).collect();
    let none = decisions
        .is_empty()
        .then(|| faint("None yet.".to_owned(), k));
    let review = m.review.as_ref().map(|r| {
        let verdict = r.effective_verdict().label();
        section(
            "Review",
            [side_row("review".to_owned(), verdict, r.summary.clone(), k)],
            k,
        )
    });
    let checks = (!m.checks.is_empty()).then(|| {
        section(
            "Closing checks",
            m.checks.iter().map(|c| check_row(c, k)),
            k,
        )
    });
    scrolling("side")
        .w(190.0)
        .gap(14.0)
        .child(section("Decisions", none.into_iter().chain(decisions), k))
        .children(review)
        .children(checks)
}

fn check_row(check: &MissionCheck, k: &Kit) -> El {
    let state = match check.state {
        CheckState::Pending => "Not asked for yet".to_owned(),
        CheckState::Running => "Running".to_owned(),
        CheckState::Passed => format!("Passed. {}", check.summary),
        CheckState::Failed => format!("Failed. {}", check.summary),
    };
    side_row(check.kind.as_str().to_owned(), check.kind.label(), state, k)
}

fn section(title: &'static str, rows: impl IntoIterator<Item = El>, k: &Kit) -> El {
    col()
        .key(title)
        .w_full()
        .gap(8.0)
        .child(heading(title.to_owned(), k))
        .children(rows)
}

fn side_row(key: String, title: &str, details: String, k: &Kit) -> El {
    let title = text(title.to_owned())
        .key("title")
        .font(k.ty.ui)
        .color(k.c.text_base);
    col()
        .key(key)
        .role("listitem")
        .w_full()
        .child(title.wrap())
        .child(faint(details, k).key("details").wrap())
}

fn faint(words: String, k: &Kit) -> El {
    text(words).font(k.ty.small).color(k.c.text_faint)
}

fn heading(title: String, k: &Kit) -> El {
    text(title)
        .key("heading")
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
}

#[cfg(test)]
mod tests {
    use rune::Env;

    use super::*;

    #[test]
    fn there_is_a_mission_in_every_phase() {
        let phases: Vec<_> = demo::all().iter().map(|d| d.mission.phase).collect();
        assert_eq!(phases, MissionPhase::ALL);
    }

    /// The steps of the stage's proof, pressed on screen.
    #[test]
    fn the_buttons_take_a_mission_from_plan_into_its_build() {
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        rt.state.open("missions");
        rt.frame(0.0);
        let mut time = 0.0;
        let mut press = |key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key} on screen"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            time += 1.0 / 60.0;
            rt.frame(time);
            let pane = rt.state.states.get_mut::<MissionsPane>().unwrap();
            let demo = pane.demo().unwrap();
            let startable: Vec<_> = (0..4).filter(|i| demo.can_start(*i)).collect();
            (demo.mission.phase, startable, demo.outcome.clone())
        };
        press("mission-1");
        assert_eq!(press("AnswerDecision").0, MissionPhase::Planning);
        assert_eq!(press("SubmitPlan").0, MissionPhase::Approve);
        assert_eq!(press("RecordReview").0, MissionPhase::Approve);
        let (phase, startable, _) = press("Approve");
        assert_eq!((phase, startable), (MissionPhase::Build, vec![0]));
        press("PrUp(0)");
        assert_eq!(press("Merge(0)").1, [1, 2]);
        let Some(Outcome::Refused(why)) = press("Start(3)").2 else {
            panic!("S4 waits for S2 and S3");
        };
        assert!(why.contains("S4 \"Sync when back online\""), "{why}");
        assert!(why.contains("S2 \"Offline banner\""), "{why}");
    }
}
