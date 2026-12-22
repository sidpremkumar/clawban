//! The one window: which build this is and what the updater is doing.

use std::path::PathBuf;

use rune::{App, AppSpec, Cx, El, MenuItem, QuitReason, QuitResponse, Tx, col, row, text};
use rune_kit::Kit;

use crate::identity::{Identity, IdentityError};
use crate::update::{LabArgs, NoUpdates, Updates};

const SIZE: (f32, f32) = (520.0, 260.0);

pub struct Main {
    identity: Result<Identity, IdentityError>,
    updates: Result<Updates, NoUpdates>,
}

impl Main {
    /// The facts the window lists, top to bottom.
    fn facts(&self) -> Vec<(&'static str, String)> {
        let identity = match &self.identity {
            Ok(identity) => identity,
            Err(why) => return vec![("Build", why.to_string())],
        };
        let (track, status) = match &self.updates {
            Ok(updates) => (updates.track().as_str(), updates.line()),
            Err(why) => ("none", why.to_string()),
        };
        vec![
            (
                "Version",
                format!("{} ({})", identity.version, identity.build),
            ),
            ("Channel", track.into()),
            ("Bundle id", identity.bundle_id.clone()),
            ("Updates", status),
        ]
    }

    fn with_updates(&mut self, act: impl FnOnce(&mut Updates)) {
        if let Ok(updates) = &mut self.updates {
            act(updates);
        }
    }
}

pub fn app(exe: PathBuf, lab: LabArgs) -> App<Main> {
    let identity = Identity::of(&exe);
    let title = match &identity {
        Ok(identity) => identity.name.clone(),
        Err(_) => "Clawban".to_owned(),
    };
    let app = App::new(AppSpec::without_init(title, SIZE, view))
        .menu_item(update_item("check", "Check for Updates…", |main, _| {
            main.with_updates(Updates::check);
        }))
        .menu_item(update_item("install", "Restart to Update", |main, _| {
            main.with_updates(Updates::install);
        }))
        .menu_item(update_item(
            "track",
            "Switch Between Beta and Stable",
            |main, _| {
                main.with_updates(|updates| updates.switch(updates.track().other()));
            },
        ))
        .on_quit_request_with_reason(may_quit)
        .on_quit(|main, _| main.with_updates(Updates::quitting));
    let handle = app.handle();
    app.init(move || {
        let updates = match &identity {
            Ok(identity) if !rune::is_headless() => {
                Updates::start(exe, identity, &lab, &handle, poll)
            }
            _ => Err(NoUpdates::NotConfigured),
        };
        Main { identity, updates }
    })
    .on_ready(|_| rune::handoff::signal_ready())
}

fn update_item(
    id: &'static str,
    label: &'static str,
    act: fn(&mut Main, &mut Tx),
) -> MenuItem<Main> {
    MenuItem::new(label, act).id(id).menu("Updates")
}

fn poll(main: &mut Main, tx: &mut Tx) {
    main.with_updates(|updates| updates.poll(tx));
}

/// Nothing here can be lost yet. Screens with unsaved work answer `Defer` for `QuitReason::Update`.
fn may_quit(_: &mut Main, _: QuitReason, _: &mut Tx) -> QuitResponse {
    QuitResponse::Quit
}

fn view(main: &Main, cx: &mut Cx<Main>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let facts = main.facts().into_iter().map(|(name, value)| {
        row()
            .key(name)
            .gap(16.0)
            .child(text(name).font(k.ty.ui).color(k.c.text_muted).w(80.0))
            .child(text(value).font(k.ty.ui).color(k.c.text_base))
    });
    col()
        .key("main")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .px(32.0)
        .py(32.0)
        .gap(14.0)
        .children(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::tests::lab;

    #[test]
    fn the_window_says_which_build_it_is() {
        let main = Main {
            identity: Ok(lab()),
            updates: Err(NoUpdates::NotConfigured),
        };
        assert_eq!(
            main.facts(),
            [
                ("Version", "0.1.1001 (202601010001)".to_owned()),
                ("Channel", "none".to_owned()),
                ("Bundle id", "com.example.lab".to_owned()),
                ("Updates", "this build doesn't update itself".to_owned()),
            ]
        );
    }
}
