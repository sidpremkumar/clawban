//! "Suggested Captains": the user's Linear projects that have no board yet. A press makes the project's board and starts
//! its captain. Gray throughout, so it reads as an offer and not as one of the user's boards.

use clawban_domain::ids::LinearProjectId;
use clawban_engine::sync::suggest::Suggestions;
use clawban_integrations::linear::model::MyProject;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, icons};
use rune::{El, Key, KeyEvent, PopupAnchor, PopupItem, PopupMenu, Tx, el, icon, row};

use super::{fold, pressable};
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

/// The section, or nothing when there is no project to suggest.
pub fn rows(app: &AppState, theme: &Theme) -> Vec<El> {
    let projects = app
        .suggestions(|suggestions| suggestions.shown())
        .unwrap_or_default();
    if projects.is_empty() {
        return Vec::new();
    }
    let is_folded = app.ui().collapsed.suggested_captains;
    let help = "Linear projects you're on that have no board yet.";
    let title = fold(theme, "Suggested Captains", projects.len(), is_folded, help).on_press(
        |app: &mut AppState, tx: &mut Tx| {
            app.fold(|c| c.suggested_captains = !c.suggested_captains, tx);
        },
    );
    let shown = if is_folded { &[][..] } else { &projects[..] };
    let rows = shown.iter().map(|project| offer(theme, project));
    std::iter::once(title).chain(rows).collect()
}

fn offer(theme: &Theme, project: &MyProject) -> El {
    let muted = theme.p.sidebar_muted;
    let key = format!("suggested-{}", project.id);
    let teams = project.teams.iter().map(|team| team.key.as_str());
    let teams = teams.collect::<Vec<_>>().join(", ");
    let (pressed, by_key, clicked) = (project.clone(), project.clone(), project.clone());
    let anchor = key.clone();
    let open =
        pressable(theme, false)
            .key(key)
            .label(format!("{}, {teams}", project.name))
            .help(format!(
                "Make a board for {} and start its captain",
                project.name
            ))
            .py(5.5)
            .fill(theme.p.text.faded(0.04))
            .on_press(move |app: &mut AppState, _: &mut Tx| app.make_board_for(&pressed))
            .on_key(move |_: &mut AppState, ev: &KeyEvent, tx| {
                let is_menu =
                    ev.key == Key::ContextMenu || (ev.key == Key::Function(10) && ev.mods.shift);
                if is_menu {
                    menu(&by_key, anchor.clone().into(), tx);
                }
                is_menu
            })
            .child(el().w(16.0).center().child(
                icon(&icons::SAILBOAT, theme.t.icon_size(TypeRole::Meta)).color(muted.color()),
            ))
            .child(
                theme
                    .text(&project.name, TypeRole::Body, muted)
                    .truncate()
                    .grow(1.0),
            )
            .child(theme.text(teams, TypeRole::Mono, muted).shrink_by(0.0))
            // The button that dismisses it lies here.
            .child(el().w(theme.t.icon_button()).shrink_by(0.0));
    let id = project.id.clone();
    let dismiss = Button::icon(&icons::XMARK, "Don't suggest this project")
        .key(format!("dismiss-{id}"))
        .help("Don't suggest this project")
        .on_press(move |app: &mut AppState, tx| app.dismiss_suggestion(&id, tx));
    // It is beside the row's own button, not in it, so that each can be pressed by itself.
    el().key(format!("suggestion-{}", project.id))
        .w_full()
        .on_secondary_press(move |_: &mut AppState, press, tx| menu(&clicked, press.into(), tx))
        .child(open)
        .child(
            row()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center_y()
                .justify_end()
                .px(5.0)
                .child(dismiss.build(theme)),
        )
}

fn menu(project: &MyProject, anchor: PopupAnchor, tx: &mut Tx) {
    let mut menu = PopupMenu::new().item(PopupItem::new("make", "Make Board and Start Captain…"));
    if project.url.is_some() {
        menu = menu.item(PopupItem::new("linear", "Open in Linear"));
    }
    menu = menu
        .separator()
        .item(PopupItem::new("dismiss", "Don't Suggest"));
    let project = project.clone();
    tx.popup_menu(
        menu,
        anchor,
        move |app: &mut AppState, picked, tx| match picked {
            Some("make") => app.make_board_for(&project),
            Some("linear") => {
                let url = project.url.as_deref().unwrap_or_default();
                app.open_in_linear(None, url, tx);
            }
            Some("dismiss") => app.dismiss_suggestion(&project.id, tx),
            _ => {}
        },
    );
}

impl AppState {
    /// Asks the engine's suggestions. A demo has no services to find any, so it has made-up ones.
    fn suggestions<T>(&self, ask: impl FnOnce(&Suggestions) -> T) -> Option<T> {
        let engine = self.engine()?;
        if let Some(desk) = engine.services() {
            return Some(ask(&desk.suggestions));
        }
        let sample = &self.sidebar.sample_projects;
        (!sample.is_empty()).then(|| ask(&Suggestions::sample(engine.clone(), sample.clone())))
    }

    /// Opens New Board filled in for the project.
    fn make_board_for(&mut self, project: &MyProject) {
        let prefill = self.suggestions(|suggestions| suggestions.prefill(project));
        if let Some(prefill) = prefill.flatten() {
            self.sheet = Some(Sheet {
                route: Route::BoardSettings,
                about: About::NewBoardFor(Box::new(prefill)),
            });
        }
    }

    fn dismiss_suggestion(&mut self, project: &LinearProjectId, tx: &mut Tx) {
        let done = self.suggestions(|suggestions| suggestions.dismiss(project.clone()));
        if let Some(Err(why)) = done {
            self.warn(why.to_string(), tx);
        }
    }
}
