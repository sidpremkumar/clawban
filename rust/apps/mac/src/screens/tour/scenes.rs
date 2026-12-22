//! The picture over each step. Every scene is a function of the moment in its loop, so it can be shown live, held still
//! under Reduce Motion, and filmed.

use clawban_domain::mission::phase::MissionPhase;
use clawban_kit::board::{agent_claw, card_in_claw};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{REGULAR, SEMIBOLD, Tokens};
use rune::{El, col, el, row};

use super::mock::{
    BOARD_ROW, CAPTAIN_BUTTON, Callout, Chip, Mock, MockCard, PANEL, PANEL_X, TOOLBAR, card,
    card_face, ramp, symbol, tab, words,
};
use super::steps::{Scene, TourStep, what_happens};

/// As wide as the sheet, and as high as the still pictures.
pub const STAGE: [f32; 2] = [600.0, 284.0];

/// The scene of a step at `t`, from 0 to 1 of its loop.
pub fn stage(theme: &Theme, step: TourStep, t: f64) -> El {
    let picture = match step.scene() {
        Scene::Claw => claw(theme, t),
        Scene::Board => board(theme, t).offset(0.0, 14.0),
        Scene::Captain => captain(theme, t).offset(0.0, 14.0),
        Scene::Minion => minion(theme, t).offset(0.0, 14.0),
        Scene::Mission => mission(theme, t).offset(0.0, 14.0),
        Scene::Setup => setup(theme, step, t),
    };
    col()
        .w_full()
        .h(STAGE[1])
        .shrink_by(0.0)
        .center()
        .clip_corners([0.0; 4])
        .fill(theme.p.column.color())
        .a11y_hidden()
        .child(picture)
}

/// The claw picks a card up and carries it one column over.
fn claw(theme: &Theme, t: f64) -> El {
    let p = &theme.p;
    let down = ramp(t, 0.0, 0.2) - ramp(t, 0.82, 1.0);
    let grip = ramp(t, 0.2, 0.3) - ramp(t, 0.7, 0.8);
    let moved = ramp(t, 0.3, 0.7);
    let columns = [(20.0, "To do"), (192.0, "Doing"), (364.0, "Done")].map(|(left, name)| {
        el().absolute(left, 22.0)
            .size(160.0, 190.0)
            .radius(10.0)
            .fill(p.canvas.faded(0.7))
            .child(
                row()
                    .absolute(0.0, 8.0)
                    .w(160.0)
                    .justify_center()
                    .child(words(theme, name, (11.0, SEMIBOLD), p.text_faint)),
            )
    });
    let size = [140.0, 40.0];
    let done = card(theme, "Write the docs", size, 12.0, p.green).absolute(374.0, 62.0);
    let (x, y) = (30.0 + moved * 172.0, 120.0 - grip * 10.0);
    let above = (down > 0.02).then_some((1.0 - down) * 90.0);
    let face = card_face(theme, "Add dark mode", 12.0, p.accent);
    let held = card_in_claw(theme, size, grip, above, face).absolute(x, y);
    el().size(STAGE[0], STAGE[1])
        .children(columns)
        .child(done)
        .child(held)
}

fn mock_card(column: u8, row: u8, text: &'static str, tint: ThemeColor) -> MockCard {
    MockCard {
        column,
        row,
        text,
        tint,
        is_working: false,
        pop: 1.0,
    }
}

/// When the first, second and third of something happen: `first`, and every `step` after it.
fn in_turn(first: f64, step: f64) -> [f64; 3] {
    [first, first + step, first + 2.0 * step]
}

/// Boards are in the sidebar, and each one is a Linear project.
fn board(theme: &Theme, t: f64) -> El {
    let p = &theme.p;
    let [first, second, third] = in_turn(0.2, 0.12).map(|at| ramp(t, at, at + 0.15));
    let cards = vec![
        MockCard {
            pop: first,
            ..mock_card(0, 0, "Sign-up page", p.blue)
        },
        MockCard {
            pop: second,
            ..mock_card(0, 1, "Fix login bug", p.amber)
        },
        MockCard {
            pop: third,
            ..mock_card(1, 0, "Write docs", p.green)
        },
    ];
    Mock {
        t,
        cards,
        callout: Some(Callout {
            around: BOARD_ROW,
            text: "Each board is a Linear project",
        }),
        ..Mock::default()
    }
    .build(theme)
}

/// The mission's three cards.
fn dark_mode(tint: ThemeColor) -> [MockCard; 3] {
    [
        mock_card(0, 0, "Colors", tint),
        mock_card(0, 1, "Toggle", tint),
        mock_card(1, 0, "Tests", tint),
    ]
}

/// The captain lives behind the Captain button, in the panel on the right.
fn captain(theme: &Theme, t: f64) -> El {
    let open = ramp(t, 0.2, 0.32);
    let mut cards = dark_mode(theme.p.accent);
    for (card, at) in cards.iter_mut().zip(in_turn(0.68, 0.07)) {
        card.pop = ramp(t, at, at + 0.08);
    }
    let callout = if open < 0.5 {
        Callout {
            around: CAPTAIN_BUTTON,
            text: "Your captain lives behind this button",
        }
    } else {
        Callout {
            around: [PANEL_X + 6.0, TOOLBAR + 36.0, PANEL - 12.0, 150.0],
            text: "Talk to it here",
        }
    };
    let body = vec![
        bubble(theme, "Add dark mode", true).opacity(ramp(t, 0.4, 0.48)),
        bubble(theme, "On it. Making 3 cards.", false).opacity(ramp(t, 0.55, 0.63)),
    ];
    Mock {
        t,
        panel: open,
        cards: cards.into(),
        callout: Some(callout),
        body,
        ..Mock::default()
    }
    .build(theme)
}

fn bubble(theme: &Theme, text: &str, is_mine: bool) -> El {
    let p = &theme.p;
    let (ink, fill) = if is_mine {
        (p.accent_foreground, p.accent)
    } else {
        (p.text, p.card)
    };
    let bubble = row()
        .px(9.0)
        .py(6.0)
        .radius(9.0)
        .fill(fill.color())
        .child(words(theme, text, (11.0, REGULAR), ink));
    let line = row().w_full().child(bubble);
    if is_mine { line.justify_end() } else { line }
}

/// The minion has a tab of its own in the captain's panel, and every card on the board an agent.
fn minion(theme: &Theme, t: f64) -> El {
    let p = &theme.p;
    let is_on_its_tab = t > 0.2;
    let mut cards = dark_mode(p.green);
    for (card, at) in cards.iter_mut().zip(in_turn(0.35, 0.1)) {
        card.is_working = t > at;
    }
    let line = |mark: &str, text: &str, at: f64| {
        row()
            .center_y()
            .gap(6.0)
            .opacity(ramp(t, at, at + 0.08))
            .child(symbol(mark, 11.0, p.text_dim))
            .child(words(theme, text, (10.5, REGULAR), p.text_dim))
    };
    let body = if is_on_its_tab {
        vec![
            line("play.fill", "Started an agent on Colors", 0.3),
            line("play.fill", "Started an agent on Toggle", 0.4),
            line("play.fill", "Started an agent on Tests", 0.5),
            line("eye.fill", "Watching their PRs", 0.6),
        ]
    } else {
        let text = "The captain and you talk here.";
        vec![words(theme, text, (10.5, REGULAR), p.text_faint)]
    };
    Mock {
        t,
        panel: 1.0,
        tab: usize::from(is_on_its_tab),
        chips: vec![chip("Board", true)],
        cards: cards.into(),
        callout: Some(Callout {
            around: tab(1),
            text: "The Minion tab: it runs the board",
        }),
        body,
    }
    .build(theme)
}

const fn chip(text: &'static str, is_selected: bool) -> Chip {
    Chip {
        text,
        badge: None,
        is_selected,
    }
}

/// Which of the mission's steps is under way at `t`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a small index"
)]
pub fn active_step(t: f64) -> usize {
    let count = MissionPhase::STEPS.len();
    let at = (t - 0.25).max(0.0) / 0.75 * count as f64;
    (at as usize).min(count - 1)
}

/// Each mission is a chip along the top of the captain's chat, with its own steps.
fn mission(theme: &Theme, t: f64) -> El {
    let is_shown = t > 0.12;
    let active = active_step(t);
    let chips = if is_shown {
        let mission = Chip {
            badge: (active >= 2).then_some("1/3"),
            ..chip("Dark mode", true)
        };
        vec![chip("Board", false), mission]
    } else {
        vec![chip("Board", true)]
    };
    let body = if is_shown {
        mission_steps(theme, active)
    } else {
        Vec::new()
    };
    let callout = is_shown.then_some(Callout {
        around: [PANEL_X + 52.0, TOOLBAR + 36.0, 92.0, 22.0],
        text: "A mission gets its own tab",
    });
    Mock {
        t,
        panel: 1.0,
        chips,
        callout,
        body,
        ..Mock::default()
    }
    .build(theme)
}

fn mission_steps(theme: &Theme, active: usize) -> Vec<El> {
    let p = &theme.p;
    let steps = MissionPhase::STEPS
        .into_iter()
        .enumerate()
        .map(|(index, phase)| {
            let is_active = index == active;
            let mark = match index.cmp(&active) {
                std::cmp::Ordering::Less => "checkmark.circle.fill",
                std::cmp::Ordering::Equal => "largecircle.fill.circle",
                std::cmp::Ordering::Greater => "circle",
            };
            let tint = if index <= active {
                p.accent
            } else {
                p.text_faint
            };
            let (weight, ink) = if is_active {
                (SEMIBOLD, p.text)
            } else {
                (REGULAR, p.text_dim)
            };
            let what = is_active.then(|| {
                let font = Tokens::MAC.sized(9.5, REGULAR);
                let what = theme.styled(what_happens(phase), font, p.text_faint);
                what.wrap().w(PANEL - 38.0)
            });
            row()
                .items_start()
                .gap(6.0)
                .child(symbol(mark, 11.0, tint).mt(1.0))
                .child(
                    col()
                        .gap(1.0)
                        .child(words(theme, phase.label(), (10.5, weight), ink))
                        .children(what),
                )
        });
    let title = words(theme, "Add dark mode", (11.0, SEMIBOLD), p.text);
    std::iter::once(title).chain(steps).collect()
}

/// The claw waits, working, over a badge for the thing that is set up.
#[expect(clippy::cast_possible_truncation, reason = "a few points")]
fn setup(theme: &Theme, step: TourStep, t: f64) -> El {
    let p = &theme.p;
    let mark = match step {
        TourStep::Linear => "link",
        TourStep::Agents => "terminal",
        TourStep::Notifications => "exclamationmark.circle.fill",
        TourStep::Updates => "arrow.triangle.2.circlepath",
        _ => "checkmark",
    };
    let bob = (t * std::f64::consts::TAU).sin() as f32 * 3.0;
    let badge = col()
        .size(52.0, 52.0)
        .center()
        .radius(26.0)
        .fill(p.accent.faded(0.16))
        .offset(0.0, bob)
        .child(symbol(mark, 24.0, p.accent));
    col()
        .center()
        .gap(14.0)
        .child(agent_claw(p.accent, 58.0, true))
        .child(badge)
}
