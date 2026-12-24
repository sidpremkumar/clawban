//! Where the slots are, which is all there is off the main thread. What the layers in them look like is in the pictures
//! of `docs/perf-spinner.md`.

use rune::{Env, NativeViewPlacement, Runtime, ScrollSpec, Side, col};

use super::*;
use crate::board::agent_claw;
use crate::effects::{pulse_dot, running_border, spinner};
use crate::theme::Palette;

const WINDOW: (f32, f32) = (200.0, 100.0);
/// How big the spinner is, and its slot around it.
const SIZE: f32 = 10.0;
const SLOT: f32 = 12.0;

struct Shown {
    is_wanted: bool,
    has_spinner: bool,
    /// Something lies over its right half.
    is_covered: bool,
    ink: Color,
    size: f32,
    /// How far down it is in a list that scrolls.
    top: f32,
    presses: usize,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            is_wanted: true,
            has_spinner: true,
            is_covered: false,
            ink: Color::WHITE,
            size: SIZE,
            top: 20.0,
            presses: 0,
        }
    }
}

fn view(app: &Shown, cx: &mut Cx<Shown>) -> El {
    with_native_loops(cx, app.is_wanted, |_| {
        let spinner = app.has_spinner.then(|| spinner(app.ink, app.size, 1.5));
        let press = el().key("press").size(app.size, app.size);
        let press = press.on_press(|app: &mut Shown, _: &mut rune::Tx| app.presses += 1);
        let list = col()
            .key("list")
            .size(WINDOW.0, WINDOW.1)
            .scroll(ScrollSpec::default())
            .child(el().w_full().h(app.top).shrink_by(0.0))
            .child(press.ml(20.0).shrink_by(0.0).children(spinner))
            .child(el().w_full().h(400.0).shrink_by(0.0));
        let cover = app.is_covered.then(|| {
            let cover = el().size(40.0, 40.0).fill(Color::BLACK);
            cover
                .anchored("press", Side::Right, rune::Align::Center, -5.0)
                .raise()
        });
        el().size(WINDOW.0, WINDOW.1).child(list).children(cover)
    })
}

fn shown(app: Shown, scale: f32) -> Runtime<Shown> {
    let mut rt = Runtime::new(app, view, WINDOW, Env::new(true, scale));
    frames(&mut rt);
    rt
}

fn frames<S>(rt: &mut Runtime<S>) {
    for _ in 0..4 {
        rt.frame(0.5);
    }
}

/// Whether the slot goes. Rune keeps what it built for some redraws, in case it is shown again.
fn is_let_go(rt: &mut Runtime<Shown>, slot: &std::rc::Weak<dyn std::any::Any>) -> bool {
    (0..1000).any(|_| {
        rt.invalidate();
        rt.frame(0.01);
        slot.upgrade().is_none()
    })
}

/// The slots of a view, wanted and shown on its own.
fn slots_of(what: fn() -> El, reduced: bool) -> usize {
    let view = |what: &fn() -> El, cx: &mut Cx<fn() -> El>| {
        with_native_loops(cx, true, |_| el().padding(10.0).child(what()))
    };
    let mut rt = Runtime::new(what, view, WINDOW, Env::new(true, 1.0));
    rt.set_system_reduced_motion(reduced);
    frames(&mut rt);
    rt.native_views().len()
}

const ALL: [fn() -> El; 4] = [
    || spinner(Color::WHITE, 10.0, 1.5),
    || {
        let p = Palette::CLASSIC;
        let face = el().w_full().h_full().fill(p.card.color());
        running_border(p.working(), 8.0, [80.0, 40.0], face)
    },
    || pulse_dot(Palette::CLASSIC.amber, 6.0),
    || agent_claw(Palette::CLASSIC.working(), 12.0, true),
];

#[test]
fn what_moves_for_hours_leaves_the_window_asleep() {
    let mut rt = shown(Shown::default(), 1.0);
    assert_eq!(rt.native_views().len(), 1);
    assert_eq!(rt.next_wake(), None, "nothing is left for Rune to draw");
    rt.update(|app, _| app.is_wanted = false);
    frames(&mut rt);
    assert!(rt.native_views().is_empty());
    assert!(rt.next_wake().is_some(), "Rune draws it instead");
}

#[test]
fn each_has_a_slot_and_under_reduce_motion_only_the_spinner() {
    assert_eq!(ALL.map(|what| slots_of(what, false)), [1; 4]);
    assert_eq!(ALL.map(|what| slots_of(what, true)), [1, 0, 0, 0]);
}

#[test]
fn what_is_turned_as_a_whole_stays_with_rune() {
    let turned: [fn() -> El; 4] = [
        || drawn_by_rune(ALL[0]),
        || drawn_by_rune(ALL[1]),
        || drawn_by_rune(ALL[2]),
        || drawn_by_rune(ALL[3]),
    ];
    assert_eq!(turned.map(|what| slots_of(what, false)), [0; 4]);
    assert_eq!(slots_of(ALL[0], false), 1, "and only that");
}

#[test]
fn a_slot_is_around_its_spinner_at_every_size_and_scale() {
    for (size, scale) in [(10.0, 1.0), (10.0, 2.0), (13.0, 2.0)] {
        let app = Shown {
            size,
            ..Shown::default()
        };
        let rt = shown(app, scale);
        let slot = &rt.native_views()[0];
        let points = slot.rect.map(|side| side / scale);
        assert_eq!(points, [19.0, 19.0, size + 2.0, size + 2.0]);
        assert_eq!(slot.placement, NativeViewPlacement::Above);
        assert!(slot.inert && !slot.ignores_invert_colors);
    }
}

#[test]
fn presses_go_to_what_it_lies_on_and_voiceover_passes_it() {
    let mut rt = shown(Shown::default(), 1.0);
    let (x, y) = rt.find("press").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt);
    assert_eq!(rt.state.presses, 1);
    let named = rt.elements().into_iter().filter(|e| {
        let is_slot = e.rect[2..] == [SLOT, SLOT];
        is_slot && (e.focusable || e.accessible_name.is_some())
    });
    assert_eq!(named.count(), 0);
}

#[test]
fn a_list_clips_it_at_its_edge() {
    let mut rt = shown(Shown::default(), 1.0);
    assert_eq!(rt.native_views()[0].clip, None);
    rt.wheel(50.0, 50.0, -25.0);
    frames(&mut rt);
    let slot = &rt.native_views()[0];
    assert_eq!(slot.rect[1], -6.0);
    assert_eq!(slot.clip.map(|clip| (clip[1], clip[3])), Some((0.0, 6.0)));
    rt.wheel(50.0, 50.0, -60.0);
    frames(&mut rt);
    assert!(rt.native_views().is_empty(), "scrolled out of sight");
}

#[test]
fn what_lies_over_it_is_cut_out() {
    let mut rt = shown(Shown::default(), 1.0);
    assert!(rt.native_views()[0].occluders.is_empty());
    rt.update(|app, _| app.is_covered = true);
    frames(&mut rt);
    let slot = &rt.native_views()[0];
    assert_eq!(slot.occluders.len(), 1);
    assert_eq!(slot.occluders[0].rect[0], 25.0);
}

#[test]
fn a_slot_lives_as_long_as_its_spinner_looks_the_same() {
    let mut rt = shown(Shown::default(), 1.0);
    let (id, first) = {
        let slot = &rt.native_views()[0];
        (slot.view_id, slot.weak.clone())
    };
    rt.update(|app, _| app.top = 30.0);
    frames(&mut rt);
    assert_eq!(rt.native_views()[0].view_id, id, "it only moved");
    rt.update(|app, _| app.ink = Color::BLACK);
    frames(&mut rt);
    let second = rt.native_views()[0].weak.clone();
    assert_ne!(rt.native_views()[0].view_id, id, "another theme's colour");
    assert!(is_let_go(&mut rt, &first), "the first is gone");
    rt.update(|app, _| app.has_spinner = false);
    frames(&mut rt);
    assert!(rt.native_views().is_empty());
    assert!(is_let_go(&mut rt, &second), "nothing is left behind");
}

#[test]
fn each_window_has_its_own() {
    let [one, other] = [(); 2].map(|()| shown(Shown::default(), 1.0));
    let id = |rt: &Runtime<Shown>| rt.native_views()[0].view_id;
    assert_ne!(id(&one), id(&other));
}
