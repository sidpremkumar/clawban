//! Which T3 model the session uses and how hard it thinks: what it gets by itself, until the user picks another.

use clawban_domain::board::workspace::ThreadModel;
use clawban_integrations::t3::models::{
    Model, ModelOption, ModelSelection, OptionKind, OptionValue, Provider, find_model,
};
use clawban_kit::theme::Theme;
use clawban_kit::ui::icons;
use rune::El;

use super::controls::{Choice, Menu, menu};
use super::state::{NewSession, Picker};
use crate::shell::state::AppState;

/// The providers with something to pick. A model the user hid in T3 is left out, unless it is the one in use.
pub fn on_offer<'p>(
    providers: &'p [Provider],
    used: Option<&ThreadModel>,
) -> Vec<(&'p Provider, Vec<&'p Model>)> {
    let shown = |provider: &'p Provider| {
        let is_used = |model: &Model| {
            used.is_some_and(|used| used.provider == provider.id && used.model == model.slug)
        };
        let models = provider.models.iter();
        let models: Vec<_> = models.filter(|m| !m.hidden || is_used(m)).collect();
        (!models.is_empty()).then_some((provider, models))
    };
    providers.iter().filter_map(shown).collect()
}

impl NewSession {
    pub(super) fn pick_model(&mut self, model: ThreadModel) {
        let now = self.shown_model().cloned();
        self.model = Some(match now {
            Some(now) => now.switched_to(model, &self.providers),
            None => model.into(),
        });
        self.open = None;
    }

    pub(super) fn pick_option(&mut self, id: &str, value: OptionValue) {
        if let Some(mut model) = self.shown_model().cloned() {
            model.set_option(id, value);
            self.model = Some(model);
        }
        self.open = None;
    }

    /// The model in use and its reasoning option, when it has one.
    fn reasoning(&self) -> Option<(&ModelSelection, &ModelOption)> {
        let used = self.shown_model()?;
        let model = find_model(&used.model, &self.providers)?;
        Some((used, model.reasoning()?))
    }
}

/// The model's button, and the one for how hard it thinks. `None` while there is nothing to say.
pub fn controls(theme: &Theme, new: &NewSession, layer: &mut Vec<El>) -> Option<Vec<El>> {
    let used = new.shown_model();
    if new.providers.is_empty() && used.is_none() {
        return None;
    }
    let offered = on_offer(&new.providers, used.map(|used| &used.model));
    let known = used.and_then(|used| find_model(&used.model, &new.providers));
    let name = known.map(|model| model.name.clone());
    let name = name
        .or_else(|| used.map(|used| used.model.model.clone()))
        .unwrap_or_else(|| "Automatic".to_owned());
    let provider = used.map(|used| {
        let mut all = new.providers.iter();
        let known = all.find(|provider| provider.id == used.model.provider);
        known.map_or_else(
            || used.model.provider.clone(),
            |provider| provider.label(&new.providers),
        )
    });
    let says = match &provider {
        Some(provider) => format!("{name} · {provider}"),
        None => name.clone(),
    };
    let whose = if new.model.is_some() {
        "for this session"
    } else {
        "default"
    };

    let mut choices = Vec::new();
    if new.model.is_some() {
        let default = new.default_model.as_ref();
        let default = default.map(|default| {
            let known = find_model(&default.model, &new.providers);
            known.map_or(default.model.model.as_str(), |model| model.name.as_str())
        });
        let says = match default {
            Some(name) => format!("Use default ({name})"),
            None => "Use default".to_owned(),
        };
        choices.push(Choice::new(says, false, |app: &mut AppState, _| {
            let new = app.new_session_mut();
            (new.model, new.open) = (None, None);
        }));
    }
    for (provider, models) in &offered {
        let heading = (offered.len() > 1).then(|| provider.label(&new.providers));
        for (at, model) in models.iter().enumerate() {
            let each = ThreadModel {
                provider: provider.id.clone(),
                model: model.slug.clone(),
            };
            let is_used = used.is_some_and(|used| used.model == each);
            let pick = move |app: &mut AppState, _: &mut rune::Tx| {
                app.new_session_mut().pick_model(each.clone());
            };
            let choice = Choice::new(model.name.clone(), is_used, pick);
            choices.push(choice.under(heading.clone().filter(|_| at == 0)));
        }
    }
    let is_ambiguous = offered.len() > 1;
    let picker = Menu {
        picker: Picker::Model,
        name: "T3 model",
        icon: None,
        value: if is_ambiguous { says.clone() } else { name },
        is_missing: false,
        help: format!("{says} ({whose}) — click to change model"),
        choices,
    };
    let mut controls = vec![menu(theme, new, picker, layer)];
    if let Some((used, option)) = new.reasoning() {
        controls.push(reasoning(theme, new, used, option, layer));
    }
    Some(controls)
}

fn reasoning(
    theme: &Theme,
    new: &NewSession,
    used: &ModelSelection,
    option: &ModelOption,
    layer: &mut Vec<El>,
) -> El {
    let value = option.effective(Some(used), None);
    let says = option.value_label(value.as_ref()).to_owned();
    let values: Vec<_> = match &option.kind {
        OptionKind::Select(choices) => {
            let choices = choices.iter();
            let choices = choices.map(|c| (c.label.clone(), OptionValue::Choice(c.id.clone())));
            choices.collect()
        }
        OptionKind::Switch => [("On", true), ("Off", false)]
            .map(|(label, on)| (label.to_owned(), OptionValue::Switch(on)))
            .into(),
    };
    let choices = values.into_iter().map(|(label, each)| {
        let (id, is_on) = (option.id.clone(), value.as_ref() == Some(&each));
        Choice::new(label, is_on, move |app: &mut AppState, _| {
            app.new_session_mut().pick_option(&id, each.clone());
        })
    });
    let picker = Menu {
        picker: Picker::Reasoning,
        name: &option.label,
        icon: Some(&icons::BRAIN),
        help: format!("{}: {says} — click to change", option.label),
        value: says,
        is_missing: false,
        choices: choices.collect(),
    };
    menu(theme, new, picker, layer)
}
