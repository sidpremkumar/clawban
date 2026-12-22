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
pub(super) fn on_offer<'p>(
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

/// The model a new thread gets and what else there is, from which a menu is made.
pub struct Models<'a> {
    pub providers: &'a [Provider],
    /// What it gets when the user picks nothing.
    pub default: Option<&'a ModelSelection>,
    pub picked: Option<&'a ModelSelection>,
}

impl<'a> Models<'a> {
    pub fn used(&self) -> Option<&'a ModelSelection> {
        self.picked.or(self.default)
    }

    pub fn offered(&self) -> Vec<(&'a Provider, Vec<&'a Model>)> {
        on_offer(self.providers, self.used().map(|used| &used.model))
    }

    pub fn name_of(&self, model: &ThreadModel) -> String {
        let known = find_model(model, self.providers);
        known.map_or_else(|| model.model.clone(), |known| known.name.clone())
    }

    pub fn provider_of(&self, model: &ThreadModel) -> String {
        let known = self.providers.iter().find(|p| p.id == model.provider);
        known.map_or_else(
            || model.provider.clone(),
            |known| known.label(self.providers),
        )
    }

    /// The model in use, in short and with its provider.
    pub fn says(&self) -> (String, String) {
        self.used().map_or_else(
            || ("Automatic".to_owned(), "Automatic".to_owned()),
            |used| {
                let name = self.name_of(&used.model);
                let full = format!("{name} · {}", self.provider_of(&used.model));
                (name, full)
            },
        )
    }

    pub fn help(&self) -> String {
        let whose = if self.picked.is_some() {
            "for this session"
        } else {
            "default"
        };
        format!("{} ({whose}) — click to change model", self.says().1)
    }

    /// The entry that takes back what the user picked.
    pub fn use_default(&self) -> String {
        self.default.map_or_else(
            || "Use default".to_owned(),
            |default| format!("Use default ({})", self.name_of(&default.model)),
        )
    }

    /// The model in use and its reasoning option, when it has one.
    pub fn reasoning(&self) -> Option<(&'a ModelSelection, &'a ModelOption)> {
        let used = self.used()?;
        Some((used, find_model(&used.model, self.providers)?.reasoning()?))
    }
}

/// What an option can be set to, with its label.
pub fn values(option: &ModelOption) -> Vec<(String, OptionValue)> {
    match &option.kind {
        OptionKind::Select(choices) => {
            let choices = choices.iter();
            let choices = choices.map(|c| (c.label.clone(), OptionValue::Choice(c.id.clone())));
            choices.collect()
        }
        OptionKind::Switch => [("On", true), ("Off", false)]
            .map(|(label, on)| (label.to_owned(), OptionValue::Switch(on)))
            .into(),
    }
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

    fn models(&self) -> Models<'_> {
        Models {
            providers: &self.providers,
            default: self.default_model.as_ref(),
            picked: self.model.as_ref(),
        }
    }
}

/// The model's button, and the one for how hard it thinks. `None` while there is nothing to say.
pub fn controls(theme: &Theme, new: &NewSession, layer: &mut Vec<El>) -> Option<Vec<El>> {
    let known = new.models();
    let used = known.used();
    if new.providers.is_empty() && used.is_none() {
        return None;
    }
    let offered = known.offered();
    let (name, full) = known.says();

    let mut choices = Vec::new();
    if new.model.is_some() {
        let says = known.use_default();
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
        value: if is_ambiguous { full } else { name },
        is_missing: false,
        help: known.help(),
        choices,
    };
    let mut controls = vec![menu(theme, new, picker, layer)];
    if let Some((used, option)) = known.reasoning() {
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
    let choices = values(option).into_iter().map(|(label, each)| {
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
