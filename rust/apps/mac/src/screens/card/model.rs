//! Which T3 model the agent gets and how hard it thinks: the default, until the user picks another.

use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::ids::CardId;
use clawban_integrations::t3::models::{
    ModelOption, ModelSelection, OptionKind, OptionValue, Provider, find_model,
};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use rune::{El, Tx, row};

use super::Shown;
use super::parts::{key, picker};
use super::state::Start;
use crate::screens::board::menus::{Menu, Pick};
use crate::screens::quick_task::on_offer;
use crate::shell::state::AppState;

impl Start {
    /// The model the agent will use, as far as that is known.
    pub fn model_in_use(&self) -> Option<&ModelSelection> {
        let default = || self.found.as_ref()?.default_model.as_ref();
        self.model.as_ref().or_else(default)
    }

    fn providers(&self) -> &[Provider] {
        self.found.as_ref().map_or(&[], |found| &found.providers)
    }

    /// The model in use and what it offers to set how hard it thinks.
    fn reasoning(&self) -> Option<(&ModelSelection, &ModelOption)> {
        let used = self.model_in_use()?;
        Some((
            used,
            find_model(&used.model, self.providers())?.reasoning()?,
        ))
    }

    fn name_of(&self, model: &ThreadModel) -> String {
        find_model(model, self.providers())
            .map_or_else(|| model.model.clone(), |known| known.name.clone())
    }

    fn provider_of(&self, model: &ThreadModel) -> String {
        let all = self.providers();
        let known = all.iter().find(|provider| provider.id == model.provider);
        known.map_or_else(|| model.provider.clone(), |known| known.label(all))
    }
}

/// The two menus. `None` while there is nothing to say.
pub fn view(shown: &Shown<'_>, start: &Start) -> Option<El> {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let used = start.model_in_use();
    if start.providers().is_empty() && used.is_none() {
        return None;
    }
    let name = used.map_or_else(|| "Automatic".to_owned(), |used| start.name_of(&used.model));
    let full = used.map(|used| format!("{name} · {}", start.provider_of(&used.model)));
    let whose = if start.model.is_some() {
        "for this session"
    } else {
        "default"
    };
    let full = full.unwrap_or_else(|| name.clone());
    let model = picker(theme, key("model", id), "T3 model", name, None)
        .help(format!("{full} ({whose}) — click to change model"))
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            let start = app.card_panel(id).map(|panel| models(&panel.start));
            if let Some(menu) = start {
                menu.open(Some(id), key("model", id), tx);
            }
        });
    let model = if on_offer(start.providers(), used.map(|used| &used.model)).is_empty() {
        model.disabled(true)
    } else {
        model
    };
    let reasoning = start.reasoning().map(|(used, option)| {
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
    let used = start.model_in_use();
    let offered = on_offer(start.providers(), used.map(|used| &used.model));
    let mut menu = Menu::default();
    if start.model.is_some() {
        let default = start
            .found
            .as_ref()
            .and_then(|found| found.default_model.as_ref());
        let title = default.map_or_else(
            || "Use default".to_owned(),
            |default| format!("Use default ({})", start.name_of(&default.model)),
        );
        menu.add(title, Pick::Model(None));
        menu.separator();
    }
    if let Some(gone) = used.filter(|used| find_model(&used.model, start.providers()).is_none()) {
        let title = format!("{} · {}", gone.model.model, start.provider_of(&gone.model));
        menu.heading(title, true);
        menu.separator();
    }
    for (provider, models) in &offered {
        if offered.len() > 1 {
            menu.heading(provider.label(start.providers()), false);
        }
        for model in models {
            let each = ThreadModel {
                provider: provider.id.clone(),
                model: model.slug.clone(),
            };
            let is_used = used.is_some_and(|used| used.model == each);
            let next = match used {
                Some(used) => used.switched_to(each, start.providers()),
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
    let (used, option) = start.reasoning()?;
    let now = option.effective(Some(used), None);
    let values: Vec<_> = match &option.kind {
        OptionKind::Select(_) => {
            let choices = option.choices().iter();
            choices
                .map(|c| (c.label.clone(), OptionValue::Choice(c.id.clone())))
                .collect()
        }
        OptionKind::Switch => [("On", true), ("Off", false)]
            .map(|(label, on)| (label.to_owned(), OptionValue::Switch(on)))
            .into(),
    };
    let mut menu = Menu::default();
    menu.heading(option.label.clone(), false);
    for (label, value) in values {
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
