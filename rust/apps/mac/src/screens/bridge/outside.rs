//! An app whose services run without `--live`, on a world where nothing happens. What the screens would have sent is in
//! the gate's own list, and asking for the hands that would send it fails the test.

use std::sync::Arc;

use clawban_engine::outbound::Act;
use clawban_engine::ports::fakes::{FakeNotifier, Quiet};

use crate::shell::state::Phase;
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

pub fn rig() -> Rig {
    rig_and_notifier().0
}

/// The same, with what the user would be shown outside the window.
pub fn rig_and_notifier() -> (Rig, Arc<FakeNotifier>) {
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    let PortsFor::Demo(fakes) = &mut place.ports else {
        panic!("the demo has fakes");
    };
    fakes.outside = Some(Arc::new(Quiet::default()));
    let notifier = Arc::clone(&fakes.notifier);
    let phase = Phase::of(place.open());
    (Rig::with(app_at(place, phase), folder), notifier)
}

/// What the gate held back, oldest first.
pub fn withheld(rig: &Rig) -> Vec<Act> {
    let desk = rig.app().engine().unwrap().services().unwrap();
    let entries = desk.tools.out.entries();
    entries.into_iter().map(|entry| entry.act).collect()
}
