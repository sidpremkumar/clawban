//! The setup steps of the Getting Started tour: the window's own controls on the window's own state, so what is set up
//! there is set up here.

use clawban_integrations::http::status::Service;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_store::settings::AppSettings;
use rune::{El, Tx};

use super::catalog::Section;
use super::outside::Outside;
use super::{Shown, Window, form, fresh, linear, look_up, notifications, state, system, texts};
use crate::shell::after_panic::AfterPanic;
use crate::shell::route::About;
use crate::shell::state::AppState;

/// The agent tools that are on this Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tools {
    pub t3: bool,
    pub rex: bool,
}

impl AfterPanic for Tools {
    /// As before there are any: the step says how to get them.
    fn after_panic() -> Self {
        Self {
            t3: false,
            rex: false,
        }
    }
}

/// Starts keeping what the steps show, as the window does while it is up.
pub fn open(app: &mut AppState, tx: &mut Tx) {
    let asked = app.screens.get::<Window>().map_or(0, |w| w.asked);
    let made = fresh(app, About::Nothing, asked);
    app.screens.insert(made);
    linear::load(app, tx);
    notifications::load(app, tx);
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    look_up(
        app,
        tx,
        move || outside.tools(&engine),
        |app, tools, _| state(app).tools = Some(tools),
    );
}

pub fn close(app: &mut AppState, tx: &mut Tx) {
    texts::save(app, tx);
    state(app).of = None;
}

/// What there is to do about a section, or that it is done. `skip` stands beside the sign-in.
pub fn rows(app: &AppState, theme: &Theme, section: Section, skip: El) -> Vec<El> {
    let kept = app.screens.get::<Window>();
    let (Some(state), Some(_)) = (kept.filter(|w| w.of.is_some()), app.engine()) else {
        let words = "You can do this in Settings once you have boards.";
        return vec![form::note(theme, words)];
    };
    let settings = app.settings();
    let shown = Shown {
        app,
        theme,
        state,
        settings: &settings,
    };
    match section {
        Section::Linear => linear::setup(&shown, skip),
        Section::T3 | Section::Rex => agents(theme, state.tools),
        Section::Notifications => notifications::setup(&shown),
        Section::Updates => system::setup(&shown),
        _ => Vec::new(),
    }
}

/// Something that needs no more setting up.
pub(super) fn done(theme: &Theme, words: &str) -> El {
    let mark = icons::named("checkmark.circle.fill");
    form::marked(theme, mark, words, theme.p.green).role("status")
}

fn agents(theme: &Theme, tools: Option<Tools>) -> Vec<El> {
    let Some(tools) = tools else {
        return vec![form::note(theme, "Checking…")];
    };
    let line = |service: Service, is_there: bool| {
        if is_there {
            return done(theme, &format!("{} found", service.name()));
        }
        let mark = icons::named("circle.dashed");
        let words = format!("{} not found", service.name());
        form::marked(theme, mark, &words, theme.p.text_dim)
    };
    let mut rows = vec![line(Service::T3, tools.t3), line(Service::Rex, tools.rex)];
    if !tools.t3 && !tools.rex {
        let words = "Neither is installed yet. Install one, then reopen this from Help.";
        let words = theme.text(words, TypeRole::Meta, theme.p.text_faint);
        rows.push(words.wrap().w_full());
    }
    rows
}

/// For scenes: nothing is set up yet, or everything is.
pub fn pretend(app: &mut AppState, is_done: bool) {
    use rune_notify::Permission;
    let mut made = fresh(app, About::Nothing, 0);
    made.linear.saved = Some(Ok(linear::Saved {
        signed_in: is_done,
        has_key: false,
    }));
    made.alerts.permission = Some(if is_done {
        Permission::Allowed
    } else {
        Permission::NotDetermined
    });
    made.tools = Some(Tools {
        t3: is_done,
        rex: is_done,
    });
    made.system.updater = is_done.then(|| system::Updater {
        is_automatic: true,
        installs_by_itself: false,
        is_beta: false,
        line: String::new(),
    });
    app.screens.insert(made);
}

/// The tour was shown, so it doesn't come by itself again.
pub fn keep_seen(app: &mut AppState, tx: &mut Tx) {
    super::group::change(app, tx, |g: &mut AppSettings| g.tour_seen = true);
}
