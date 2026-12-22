//! What the tests of the settings, import and tour screens share.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};
use rune::{Key, Mods};

use crate::app;
use crate::screens;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::{Rig, app_at};

/// The fields for secrets.
const SECRETS: [&str; 2] = ["linear-key", "grafana-token"];

pub const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};

/// Compares a scene of the demo with its picture in `goldens/mac/<screen>/`. The scene is `<screen>/<name>`. The window is
/// as large as the sheet, so nothing of the board behind it is in the picture.
pub fn golden(screen: &'static str, name: &str) {
    let mut spec = app::spec("Clawban".to_owned());
    spec.families = ("Inter", MONO_FAMILY);
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    let state = app_at(place, phase);
    let app = app::shell(spec).init(move || state);
    let area = format!("mac/{screen}");
    let sheet = screens::ALL.iter().find(|s| s.id == screen).unwrap();
    let (width, height) = sheet.size;
    assert_golden(
        app,
        &Golden {
            area: &area,
            name,
            scene: &format!("{screen}/{name}"),
            size: (width as u32, height as u32),
            tolerance: Tolerance::default(),
        },
    );
}

/// The names of a screen's own scenes, without its folder.
pub fn scenes_of(screen: &str) -> Vec<&'static str> {
    let own = format!("{screen}/");
    let scenes = screens::scenes().into_iter();
    let names: Vec<_> = scenes
        .filter_map(|(name, _)| name.strip_prefix(&own))
        .collect();
    assert!(!names.is_empty(), "{screen} has no scenes");
    names
}

/// The demo's window with a scene on show.
pub fn rig_at(scene: &str) -> Rig {
    let mut rig = Rig::new();
    let set = screens::scenes()
        .into_iter()
        .find(|(name, _)| *name == scene);
    let (_, set) = set.unwrap_or_else(|| panic!("no scene is called {scene}"));
    rig.update(move |app, _| set(app));
    rig
}

pub fn type_in(rig: &mut Rig, text: &str) {
    for letter in text.chars() {
        rig.key(Key::Text(letter.to_string()), NONE);
    }
}

/// Tabs through what is on show, and fails when a control in the element keyed `within` is never reached or has no name
/// for VoiceOver.
pub fn check_keyboard(rig: &mut Rig, within: &str, scene: &str) {
    let mut visited = Vec::new();
    for _ in 0..200 {
        rig.key(Key::Tab, NONE);
        let elements = rig.rt.elements();
        let Some(focused) = elements.iter().find(|e| e.focused) else {
            continue;
        };
        if visited.contains(&focused.path) {
            break;
        }
        visited.push(focused.path.clone());
    }
    let elements = rig.rt.elements();
    let inside = |path: &str| path.split('/').any(|part| part == within);
    let controls = elements
        .iter()
        .filter(|e| e.focusable && !e.disabled && inside(&e.path));
    let mut count = 0;
    for control in controls {
        count += 1;
        let path = &control.path;
        // A set of choices is one stop for Tab; the arrow keys go through it.
        let is_one_of_a_set = matches!(control.role, "radio" | "tab" | "option");
        assert!(
            is_one_of_a_set || visited.contains(path),
            "{scene}: Tab never reaches {path}: {visited:#?}"
        );
        let name = control.accessible_name.as_deref().unwrap_or_default();
        let key = control.key.as_deref().unwrap_or_default();
        let is_secret = SECRETS.contains(&key);
        assert!(
            // Rune tells tests nothing of what is in a field for a secret, its name included.
            is_secret || !name.trim().is_empty(),
            "{scene}: VoiceOver has no name for {path}"
        );
    }
    assert!(count > 0, "{scene} has no controls in {within}");
}
