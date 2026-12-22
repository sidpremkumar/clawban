//! The models T3 Code offers, which its CLI can't list: T3 keeps what each provider said in `caches/<instance>.json`, and
//! the models the user hid in its settings.

use std::collections::{HashMap, HashSet};
use std::fs;

use clawban_domain::board::workspace::{ByRole, ThreadModel};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

use super::json::{self, Document, Object};
use super::paths::T3Paths;

/// The provider and model used when nothing else says which.
const FALLBACK: (&str, &str) = ("claudeAgent", "claude-opus-5-5");

/// Names of the option that sets how hard a model thinks, in the order T3 looks for them.
const REASONING_OPTIONS: [&str; 7] = [
    "reasoningEffort",
    "effort",
    "reasoning",
    "variant",
    "reasoning_effort",
    "thinking_level",
    "thought_level",
];

/// The value of a model option.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum OptionValue {
    Choice(String),
    Switch(bool),
}

impl OptionValue {
    fn read(value: Option<&Value>) -> Option<Self> {
        match value? {
            Value::String(text) => {
                let text = text.trim();
                (!text.is_empty()).then(|| Self::Choice(text.to_owned()))
            }
            Value::Bool(on) => Some(Self::Switch(*on)),
            _ => None,
        }
    }

    /// As `t3 thread start --option id=value` takes it.
    pub fn cli_value(&self) -> &str {
        match self {
            Self::Choice(id) => id,
            Self::Switch(true) => "true",
            Self::Switch(false) => "false",
        }
    }

    fn choice(&self) -> Option<&str> {
        match self {
            Self::Choice(id) => Some(id),
            Self::Switch(_) => None,
        }
    }
}

/// An option set on a thread's model.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct OptionSelection {
    pub id: String,
    pub value: OptionValue,
}

/// The model a thread uses, and the options set on it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelSelection {
    pub model: ThreadModel,
    pub options: Vec<OptionSelection>,
}

/// As T3's commands take it. No options are left out rather than sent empty.
impl Serialize for ModelSelection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("ModelSelection", 3)?;
        out.serialize_field("instanceId", &self.model.provider)?;
        out.serialize_field("model", &self.model.model)?;
        if !self.options.is_empty() {
            out.serialize_field("options", &self.options)?;
        }
        out.end()
    }
}

impl From<ThreadModel> for ModelSelection {
    fn from(model: ThreadModel) -> Self {
        Self {
            model,
            options: Vec::new(),
        }
    }
}

impl ModelSelection {
    /// T3's `modelSelection` JSON. `None` without a provider and a model.
    pub fn from_json(json: &str) -> Option<Self> {
        Self::from_object(Document::parse(json)?.root())
    }

    pub(super) fn from_object(selection: Object<'_>) -> Option<Self> {
        let provider = ["instanceId", "providerInstanceId", "provider"]
            .iter()
            .find_map(|key| selection.text(key))?;
        Some(Self {
            model: thread_model(provider, selection.text("model")?)?,
            options: option_selections(selection),
        })
    }

    /// The value set for an option.
    pub fn option(&self, id: &str) -> Option<&OptionValue> {
        self.options
            .iter()
            .find(|option| option.id == id)
            .map(|option| &option.value)
    }

    /// Sets one option and leaves the others.
    pub fn set_option(&mut self, id: &str, value: OptionValue) {
        match self.options.iter_mut().find(|option| option.id == id) {
            Some(option) => option.value = value,
            None => self.options.push(OptionSelection {
                id: id.to_owned(),
                value,
            }),
        }
    }

    /// The selection after switching to `model`. Options `model` doesn't have, or not with that value, are dropped.
    pub fn switched_to(&self, model: ThreadModel, providers: &[Provider]) -> Self {
        if self.model == model {
            return self.clone();
        }
        let offered = find_model(&model, providers);
        let fits = |option: &&OptionSelection| {
            let known = offered.and_then(|m| m.options.iter().find(|o| o.id == option.id));
            known.is_some_and(|known| known.takes(&option.value))
        };
        Self {
            options: self.options.iter().filter(fits).cloned().collect(),
            model,
        }
    }
}

fn thread_model(provider: &str, model: &str) -> Option<ThreadModel> {
    (!provider.is_empty() && !model.is_empty()).then(|| ThreadModel {
        provider: provider.to_owned(),
        model: model.to_owned(),
    })
}

/// A list of options, or an object from older versions of T3.
fn option_selections(selection: Object<'_>) -> Vec<OptionSelection> {
    let option = |id: &str, value| {
        let id = id.trim();
        Some(OptionSelection {
            id: (!id.is_empty()).then(|| id.to_owned())?,
            value: OptionValue::read(value)?,
        })
    };
    if let Some(older) = selection.object("options") {
        return older
            .entries()
            .filter_map(|(id, value)| option(id, Some(value)))
            .collect();
    }
    selection
        .objects("options")
        .filter_map(|o| option(o.text("id")?, o.value("value")))
        .collect()
}

/// One value an option can have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub is_default: bool,
}

/// What kind of value an option takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionKind {
    Select(Vec<Choice>),
    Switch,
}

/// Something a model lets the user set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    /// The provider's word for what it is about, such as `reasoning`.
    pub role: Option<String>,
    /// Without the choices that only work as words in the prompt.
    pub kind: OptionKind,
    /// What the provider uses when nothing is set.
    pub current: Option<OptionValue>,
    /// Choices that only work as words in the prompt, such as `ultrathink`.
    pub prompt_only: Vec<String>,
}

impl ModelOption {
    fn read(option: Object<'_>) -> Option<Self> {
        let id = option.trimmed("id")?;
        let prompt_only: Vec<_> = option.texts("promptInjectedValues").unwrap_or_default();
        let kind = match option.text("type")? {
            "select" => OptionKind::Select(
                option
                    .objects("options")
                    .filter_map(|choice| {
                        let id = choice.trimmed("id")?;
                        Some(Choice {
                            label: choice.trimmed("label").unwrap_or(id).to_owned(),
                            description: choice.owned("description"),
                            is_default: choice.flag("isDefault") == Some(true),
                            id: id.to_owned(),
                        })
                    })
                    .filter(|choice| !prompt_only.contains(&choice.id.as_str()))
                    .collect(),
            ),
            "boolean" => OptionKind::Switch,
            _ => return None,
        };
        Some(Self {
            label: option.trimmed("label").unwrap_or(id).to_owned(),
            id: id.to_owned(),
            role: option.owned("role"),
            kind,
            current: OptionValue::read(option.value("currentValue")),
            prompt_only: prompt_only.into_iter().map(str::to_owned).collect(),
        })
    }

    /// What the user can pick; empty for a switch.
    pub fn choices(&self) -> &[Choice] {
        match &self.kind {
            OptionKind::Select(choices) => choices,
            OptionKind::Switch => &[],
        }
    }

    fn has_choice(&self, id: &str) -> bool {
        self.choices().iter().any(|choice| choice.id == id)
    }

    fn takes(&self, value: &OptionValue) -> bool {
        match value {
            OptionValue::Choice(id) => self.has_choice(id),
            OptionValue::Switch(_) => self.kind == OptionKind::Switch,
        }
    }

    /// The value in force: what was set on the thread, else what the provider reported for the same model, else the
    /// option's default. `None` when a select has none.
    pub fn effective(
        &self,
        selection: Option<&ModelSelection>,
        reported: Option<&ModelSelection>,
    ) -> Option<OptionValue> {
        let reported = reported.filter(|r| selection.is_some_and(|s| s.model == r.model));
        let set = selection
            .and_then(|s| s.option(&self.id))
            .or_else(|| reported.and_then(|r| r.option(&self.id)))
            .or(self.current.as_ref());
        if self.kind == OptionKind::Switch {
            let is_switch = |v: &&OptionValue| matches!(v, OptionValue::Switch(_));
            return set
                .filter(is_switch)
                .or(self.current.as_ref().filter(is_switch))
                .cloned()
                .or(Some(OptionValue::Switch(false)));
        }
        let default = self.choices().iter().find(|choice| choice.is_default);
        let default = default.map(|choice| choice.id.as_str());
        let current = self.current.as_ref().and_then(OptionValue::choice);
        let fallback = current.filter(|id| self.has_choice(id)).or(default);
        let id = match set.and_then(OptionValue::choice) {
            Some(id) if self.prompt_only.iter().any(|p| p == id) => default.or(fallback),
            Some(id) if self.has_choice(id) => Some(id),
            Some("ultracode") if self.id == "effort" && self.has_choice("xhigh") => Some("xhigh"),
            _ => fallback,
        };
        id.map(|id| OptionValue::Choice(id.to_owned()))
    }

    /// A few words for the value, for the chat's thinking pill.
    pub fn value_label<'a>(&'a self, value: Option<&'a OptionValue>) -> &'a str {
        match (&self.kind, value) {
            (OptionKind::Switch, Some(OptionValue::Switch(true))) => "Thinking",
            (OptionKind::Switch, _) => "No thinking",
            (OptionKind::Select(choices), Some(OptionValue::Choice(id))) => choices
                .iter()
                .find(|choice| choice.id == *id)
                .map_or(id, |choice| &choice.label),
            (OptionKind::Select(_), _) => &self.label,
        }
    }
}

/// A model a provider offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub slug: String,
    pub name: String,
    pub aliases: Vec<String>,
    /// The user hid it in T3's picker. It still works by name.
    pub hidden: bool,
    pub options: Vec<ModelOption>,
}

impl Model {
    /// The option that sets how hard it thinks.
    pub fn reasoning(&self) -> Option<&ModelOption> {
        let selects = || self.options.iter().filter(|o| !o.choices().is_empty());
        selects()
            .find(|option| option.role.as_deref() == Some("reasoning"))
            .or_else(|| {
                REASONING_OPTIONS
                    .iter()
                    .find_map(|id| selects().find(|option| option.id == *id))
            })
            .or_else(|| {
                let is_switch = |o: &&ModelOption| o.kind == OptionKind::Switch;
                let mut switches = self.options.iter().filter(is_switch);
                switches.find(|option| option.id == "thinking")
            })
    }
}

/// A provider set up in T3, and its models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    /// T3's instance id.
    pub id: String,
    pub name: String,
    pub models: Vec<Model>,
}

impl Provider {
    /// What T3 recorded about a provider. `None` when it is turned off, offers nothing, or `json` is something else.
    fn from_json(json: &str, hidden: &HashMap<String, HashSet<String>>) -> Option<Self> {
        let document = Document::parse(json)?;
        let provider = document.root();
        let id = provider.text("instanceId").filter(|id| !id.is_empty())?;
        if provider.flag("enabled") != Some(true) {
            return None;
        }
        let hidden = hidden.get(id);
        let model = |model: Object<'_>| {
            let slug = model.text("slug").filter(|slug| !slug.is_empty())?;
            let capabilities = model.object("capabilities");
            let options = capabilities
                .into_iter()
                .flat_map(|c| c.objects("optionDescriptors"));
            let aliases = model.texts("aliases").unwrap_or_default();
            Some(Model {
                slug: slug.to_owned(),
                name: model.text("name").unwrap_or(slug).to_owned(),
                aliases: aliases.into_iter().map(str::to_owned).collect(),
                hidden: hidden.is_some_and(|slugs| slugs.contains(slug)),
                options: options.filter_map(ModelOption::read).collect(),
            })
        };
        let models: Vec<_> = provider.objects("models").filter_map(model).collect();
        (!models.is_empty()).then(|| Self {
            id: id.to_owned(),
            name: provider.text("displayName").unwrap_or(id).to_owned(),
            models,
        })
    }

    /// Its name, with its id when another of `providers` has the same name.
    pub fn label(&self, providers: &[Self]) -> String {
        if providers.iter().filter(|p| p.name == self.name).count() > 1 {
            format!("{} ({})", self.name, self.id)
        } else {
            self.name.clone()
        }
    }
}

/// The providers that are on and have models, by name. Empty when T3's files can't be read.
pub fn load(paths: &T3Paths) -> Vec<Provider> {
    let settings = fs::read_to_string(paths.settings()).unwrap_or_default();
    let hidden = hidden_models(&settings);
    let files = fs::read_dir(paths.caches()).into_iter().flatten().flatten();
    let mut providers: Vec<_> = files
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter_map(|path| Provider::from_json(&fs::read_to_string(path).ok()?, &hidden))
        .collect();
    providers.sort_by_cached_key(|p| (p.name.to_lowercase(), p.id.clone()));
    providers
}

/// Provider id to the models the user hid in T3's picker.
fn hidden_models(settings: &str) -> HashMap<String, HashSet<String>> {
    let Some(document) = Document::parse(settings) else {
        return HashMap::new();
    };
    let preferences = document.root().object("providerModelPreferences");
    let hidden = |(id, value): (&str, _)| {
        let slugs = json::object(value)?.texts("hiddenModels")?;
        Some((
            id.to_owned(),
            slugs.into_iter().map(str::to_owned).collect(),
        ))
    };
    preferences
        .into_iter()
        .flat_map(Object::entries)
        .filter_map(hidden)
        .collect()
}

/// The entry for `model`, or `None` when T3 doesn't offer it (any more).
pub fn find_model<'a>(model: &ThreadModel, providers: &'a [Provider]) -> Option<&'a Model> {
    let provider = providers.iter().find(|p| p.id == model.provider)?;
    provider.models.iter().find(|m| m.slug == model.model)
}

/// Which of a board's threads a model is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadRole {
    Captain,
    Minion,
    Agent,
}

impl ThreadRole {
    fn of<T>(self, models: &ByRole<T>) -> Option<&T> {
        match self {
            Self::Captain => models.captain.as_ref(),
            Self::Minion => models.minion.as_ref(),
            Self::Agent => models.agent.as_ref(),
        }
    }
}

/// The model the user chose for a kind of thread: the board's, else the role's in Settings, else the default there.
/// `None` leaves it to [`choose`].
pub fn configured<'a>(
    role: ThreadRole,
    board: Option<&'a ByRole<ThreadModel>>,
    settings: &'a ByRole<ThreadModel>,
    default: Option<&'a ThreadModel>,
) -> Option<&'a ThreadModel> {
    board
        .and_then(|models| role.of(models))
        .or_else(|| role.of(settings))
        .or(default)
}

/// The model for a thread the user chose none for: the project's own, else the one last used in it, else a fixed one.
pub fn choose(
    project_default: Option<ModelSelection>,
    last_used: Option<ThreadModel>,
) -> ModelSelection {
    project_default.unwrap_or_else(|| {
        let (provider, model) = FALLBACK;
        let fallback = || ThreadModel {
            provider: provider.to_owned(),
            model: model.to_owned(),
        };
        last_used.unwrap_or_else(fallback).into()
    })
}

/// `provider/model` as settings store it. A model may contain a slash, a provider can't.
pub fn parse_stored(stored: &str) -> Option<ThreadModel> {
    let (provider, model) = stored.split_once('/')?;
    thread_model(provider.trim(), model.trim())
}

/// The model someone named isn't one of T3's.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error(
        "Couldn't read T3 Code's models, so pass `provider` (T3's provider instance id) with the model's exact id."
    )]
    NoProviders,
    #[error("Several providers offer \"{model}\": pass `provider` as one of {}.", providers.join(", "))]
    Ambiguous {
        model: String,
        providers: Vec<String>,
    },
    #[error("T3 Code has no model \"{model}\"{}. Available: {available}.", from_provider(.provider))]
    Unknown {
        model: String,
        provider: Option<String>,
        /// Every model the user hasn't hidden, by provider.
        available: String,
    },
}

fn from_provider(provider: &Option<String>) -> String {
    let name = provider.as_ref();
    name.map(|p| format!(" from provider \"{p}\""))
        .unwrap_or_default()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The model called `model`: by id, name or alias, from `provider` (an id or a name) when that is given. Also takes
/// `provider/model`.
pub fn resolve(
    model: &str,
    provider: Option<&str>,
    providers: &[Provider],
) -> Result<ThreadModel, ModelError> {
    let is_provider = |id: &str| providers.is_empty() || providers.iter().any(|p| same(&p.id, id));
    let both = model
        .split_once('/')
        .filter(|(p, m)| provider.is_none() && !p.is_empty() && !m.is_empty() && is_provider(p));
    let (provider, model) = match both {
        Some((provider, model)) => (Some(provider), model),
        None => (provider, model),
    };
    if providers.is_empty() {
        return Ok(ThreadModel {
            provider: provider.ok_or(ModelError::NoProviders)?.to_owned(),
            model: model.to_owned(),
        });
    }
    let find = |p: &Provider| {
        let by_id = p.models.iter().find(|m| same(&m.slug, model));
        let named = |m: &&Model| same(&m.name, model) || m.aliases.iter().any(|a| same(a, model));
        let found = by_id.or_else(|| p.models.iter().find(named))?;
        Some(ThreadModel {
            provider: p.id.clone(),
            model: found.slug.clone(),
        })
    };
    let mut matches: Vec<_> = providers
        .iter()
        .filter(|p| provider.is_none_or(|name| same(&p.id, name) || same(&p.name, name)))
        .filter_map(find)
        .collect();
    match (matches.pop(), matches.is_empty()) {
        (Some(only), true) => Ok(only),
        (Some(last), false) => Err(ModelError::Ambiguous {
            model: model.to_owned(),
            providers: matches
                .into_iter()
                .chain([last])
                .map(|m| m.provider)
                .collect(),
        }),
        (None, _) => Err(ModelError::Unknown {
            model: model.to_owned(),
            provider: provider.map(str::to_owned),
            available: available(providers),
        }),
    }
}

fn available(providers: &[Provider]) -> String {
    let shown = |p: &Provider| {
        let models = p.models.iter().filter(|m| !m.hidden);
        let slugs: Vec<_> = models.map(|m| m.slug.as_str()).collect();
        (!slugs.is_empty()).then(|| format!("{}: {}", p.id, slugs.join(", ")))
    };
    providers
        .iter()
        .filter_map(shown)
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests;
