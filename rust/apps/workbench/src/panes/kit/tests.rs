use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};
use rune::{App, AppSpec, col};
use rune_kit::Kit;

use super::{PANE, SCENES};
use crate::pane::Workbench;

/// The gallery alone, so that no other pane's change shows in its goldens.
fn app() -> App<Workbench> {
    let mut spec = AppSpec::without_init("Kit", (900.0, 600.0), |w: &Workbench, cx| {
        let kit = Kit::neutral(true);
        col().w_full().h_full().child((PANE.view)(w, cx, &kit))
    });
    spec.scenes = SCENES;
    spec.families = ("Inter", MONO_FAMILY);
    App::new(spec).init(|| Workbench::new(None))
}

fn check(name: &str, size: (u32, u32)) {
    assert_golden(
        app(),
        &Golden {
            area: "kit",
            name,
            scene: &format!("kit/{name}"),
            size,
            tolerance: Tolerance::default(),
        },
    );
}

#[test]
fn the_primitives_match_their_goldens() {
    check("primitives", (1040, 840));
    check("primitives-iris", (1040, 840));
    check("primitives-light", (1040, 840));
    check("primitives-iphone", (1040, 1100));
    check("popover", (1040, 840));
}

#[test]
fn the_states_match_their_goldens() {
    check("states", (760, 660));
    check("states-iris", (760, 660));
}
