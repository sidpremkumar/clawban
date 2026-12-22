//! What a pane is, and where its state lives.

use std::any::{Any, TypeId};
use std::collections::HashMap;

use rune::{AppHandle, Cx, El};
use rune_kit::Kit;

use crate::command::Command;
use crate::empty_state::empty_state;
use crate::panes;

/// A named state of the window, for `--scene`.
pub type Scene = (&'static str, fn(&mut Workbench));

/// One pane. Each file under `panes/` defines a `PANE`; `panes/mod.rs` lists them.
pub struct Pane {
    /// Also the name of the pane's first scene.
    pub id: &'static str,
    pub title: &'static str,
    /// Adds the pane's own state, if it has any: `|states| states.insert(MyState::default())`.
    pub init: fn(&mut PaneStates),
    pub view: fn(&Workbench, &mut Cx<Workbench>, &Kit) -> El,
    /// The first opens the pane; add more for states worth a snapshot.
    pub scenes: &'static [Scene],
    /// Run as `clawban-workbench <name>`.
    pub commands: &'static [Command],
}

impl Pane {
    /// A pane a later stage fills in.
    pub const fn stub(id: &'static str, title: &'static str, scenes: &'static [Scene]) -> Self {
        Self {
            id,
            title,
            init: |_| {},
            view: not_built_yet,
            scenes,
            commands: &[],
        }
    }
}

/// An app that shows one pane and nothing else, so that a golden of it changes only when that pane does.
#[cfg(test)]
pub fn alone(id: &'static str) -> rune::App<Workbench> {
    let pane = panes::ALL
        .iter()
        .find(|pane| pane.id == id)
        .unwrap_or_else(|| panic!("no pane is called `{id}`"));
    let mut spec = rune::AppSpec::without_init("Pane", (900.0, 600.0), |w: &Workbench, cx| {
        let kit = Kit::neutral(true);
        rune::col()
            .w_full()
            .h_full()
            .child((w.pane().view)(w, cx, &kit))
    });
    spec.scenes = pane.scenes;
    spec.families = ("Inter", clawban_kit::testing::MONO_FAMILY);
    rune::App::new(spec).init(move || {
        let mut workbench = Workbench::new(None);
        workbench.open(id);
        workbench
    })
}

fn not_built_yet(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    empty_state(
        k,
        "Not built yet",
        format!(
            "A later stage of the Rune port fills in {}.",
            w.pane().title
        ),
        None,
    )
}

/// The window's state: the open pane, and every pane's own state.
pub struct Workbench {
    open: &'static str,
    pub states: PaneStates,
    /// Posts results from background work back to the UI thread. `None` in tests that have no app.
    #[allow(dead_code, reason = "the first pane with background work uses it")]
    pub handle: Option<AppHandle<Workbench>>,
}

impl Workbench {
    pub fn new(handle: Option<AppHandle<Workbench>>) -> Self {
        let mut states = PaneStates::default();
        for pane in panes::ALL {
            (pane.init)(&mut states);
        }
        Self {
            open: panes::ALL[0].id,
            states,
            handle,
        }
    }

    /// Opens the pane with this id. Unknown ids leave the window as it is.
    pub fn open(&mut self, id: &str) {
        if let Some(pane) = panes::ALL.iter().find(|pane| pane.id == id) {
            self.open = pane.id;
        }
    }

    pub fn pane(&self) -> &'static Pane {
        panes::ALL
            .iter()
            .find(|pane| pane.id == self.open)
            .unwrap_or(&panes::ALL[0])
    }
}

/// Each pane's state, found by its type, so adding a pane's state touches no shared file.
#[derive(Default)]
pub struct PaneStates(HashMap<TypeId, Box<dyn Any>>);

impl PaneStates {
    pub fn insert<T: 'static>(&mut self, state: T) {
        self.0.insert(TypeId::of::<T>(), Box::new(state));
    }

    /// The state the pane's `init` inserted, or `None` if it inserted none of this type.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref()
    }

    #[allow(dead_code, reason = "the first interactive pane uses it")]
    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.0.get_mut(&TypeId::of::<T>())?.downcast_mut()
    }
}
