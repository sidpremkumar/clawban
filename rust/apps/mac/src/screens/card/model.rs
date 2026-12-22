//! Which T3 model the agent gets and how hard it thinks: the default, until the user picks another.

use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::ids::CardId;
use clawban_integrations::t3::models::find_model;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use rune::{El, Tx, row};

use super::Shown;
use super::parts::{key, picker};
use super::state::Start;
use crate::screens::board::menus::{Menu, Pick};
use crate::screens::quick_task::{Models, values};
use crate::shell::state::AppState;

impl Start {
    /// As far as it is known.
    fn models(&self) -> Models<'_> {
        let found = self.found.as_ref();
        Models {
            providers: found.map_or(&[], |found| &found.providers),
            default: found.and_then(|found| found.default_model.as_ref()),
            picked: self.model.as_ref(),
        }
    }
}

/// The two menus. `None` while there is nothing to say.
pub fn view(shown: &Shown<'_>, start: &Start) -> Option<El> {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let known = start.models();
    if known.providers.is_empty() && known.used().is_none() {
        return None;
    }
    let model = picker(theme, key("model", id), "T3 model", known.says().0, None)
        .help(known.help())
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            let start = app.card_panel(id).map(|panel| models(&panel.start));
            if let Some(menu) = start {
                menu.open(Some(id), key("model", id), tx);
            }
        });
    let model = if known.offered().is_empty() {
        model.disabled(true)
    } else {
        model
    };
    let reasoning = known.reasoning().map(|(used, option)| {
        let value = option.effective(Some(used), None);
        let says = option.value_label(value.as_ref()).to_owned();
        let lead = icons::glyph(theme, &icons::BRAIN, TypeRole::Micro, theme.p.text_dim);
        let help = format!("{}: {says} — click to change", option.label);
        picker(theme, key("reasoning", id), &option.label, says, lead)
            .help(help)
            .on_press(move |app: &mut AppState, tx: &mut Tx| open_reasoning(app, id, tx))
    });
    let label = theme.text("Model", TypeRole::Meta, theme.p.text_dim);
    Some(
        row()
            .key(key("models", id))
            .w_full()
            .center_y()
            .gap(6.0)
            .child(label.shrink_by(0.0))
            .child(model)
            .children(reasoning),
    )
}

/// The models T3 offers. One the user picked can be taken back.
pub fn models(start: &Start) -> Menu {
    let known = start.models();
    let used = known.used();
    let mut menu = Menu::default();
    if start.model.is_some() {
        menu.add(known.use_default(), Pick::Model(None));
        menu.separator();
    }
    if used.is_some_and(|used| find_model(&used.model, known.providers).is_none()) {
        menu.heading(known.says().1, true);
        menu.separator();
    }
    let offered = known.offered();
    for (provider, models) in &offered {
        if offered.len() > 1 {
            menu.heading(provider.label(known.providers), false);
        }
        for model in models {
            let each = ThreadModel {
                provider: provider.id.clone(),
                model: model.slug.clone(),
            };
            let is_used = used.is_some_and(|used| used.model == each);
            let next = match used {
                Some(used) => used.switched_to(each, known.providers),
                None => each.into(),
            };
            menu.add_with(&model.name, Pick::Model(Some(Box::new(next))), |item| {
                item.checked(is_used)
            });
        }
    }
    menu
}

pub fn reasoning(start: &Start) -> Option<Menu> {
    let (used, option) = start.models().reasoning()?;
    let now = option.effective(Some(used), None);
    let mut menu = Menu::default();
    menu.heading(option.label.clone(), false);
    for (label, value) in values(option) {
        let is_now = now.as_ref() == Some(&value);
        let mut next = used.clone();
        next.set_option(&option.id, value);
        menu.add_with(label, Pick::Model(Some(Box::new(next))), |item| {
            item.checked(is_now)
        });
    }
    Some(menu)
}

fn open_reasoning(app: &AppState, id: CardId, tx: &mut Tx) {
    if let Some(menu) = app.card_panel(id).and_then(|panel| reasoning(&panel.start)) {
        menu.open(Some(id), key("reasoning", id), tx);
    }
}
