//! What this copy of the app is and how its updater is doing. S21 adds the rest of the diagnostics.

use clawban_kit::tokens::TypeRole;
use rune::{Cx, El, col, row};

use super::Screen;
use crate::shell::route::Route;
use crate::shell::state::{AppState, Build};

pub const SCREEN: Screen = Screen::new(Route::Diagnostics, ("diagnostics", "Diagnostics"), view);

/// The facts the screen lists, top to bottom.
fn facts(build: &Build) -> Vec<(&'static str, String)> {
    let identity = match &build.identity {
        Ok(identity) => identity,
        Err(why) => return vec![("Build", why.to_string())],
    };
    let (track, status) = match &build.updates {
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

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let facts = facts(&app.build).into_iter().map(|(name, value)| {
        row()
            .key(name)
            .gap(16.0)
            .child(theme.text(name, TypeRole::Body, theme.p.text_dim).w(80.0))
            .child(theme.text(value, TypeRole::Body, theme.p.text))
    });
    col()
        .key("diagnostics")
        .w_full()
        .h_full()
        .px(32.0)
        .py(32.0)
        .gap(14.0)
        .children(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::tests::lab;
    use crate::update::NoUpdates;

    #[test]
    fn the_screen_says_which_build_it_is() {
        let build = Build {
            identity: Ok(lab()),
            updates: Err(NoUpdates::NotConfigured),
        };
        assert_eq!(
            facts(&build),
            [
                ("Version", "0.1.1001 (202601010001)".to_owned()),
                ("Channel", "none".to_owned()),
                ("Bundle id", "com.example.lab".to_owned()),
                ("Updates", "this build doesn't update itself".to_owned()),
            ]
        );
    }
}
