//! The model a chat's agent runs with, and how hard it thinks: under the message box, with a menu each. An agent in Rex
//! has its model set in its own pane, so there it is only shown.

use clawban_domain::board::workspace::ThreadModel;
use clawban_engine::outbound::{Asker, ThreadAct};
use clawban_engine::services::Desk;
use clawban_integrations::t3::models::{
    ModelOption, ModelSelection, OptionKind, OptionValue, Provider, find_model,
};
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, HasPopup, Icon, PopupItem, PopupMenu, Tx, row};

use super::chat::Chat;
use super::subject::Subject;
use crate::screens::bridge::act::Sent;
use crate::shell::state::AppState;
use crate::shell::views;

const MODEL: &str = "chat-model";
const THINKING: &str = "chat-thinking";

/// A menu, and what each of its rows picks: a row's id is its place in the list.
#[derive(Default)]
struct Picks {
    menu: PopupMenu,
    picks: Vec<ModelSelection>,
}

impl Picks {
    fn heading(&mut self, title: impl Into<String>) {
        let title = title.into();
        let heading = PopupItem::new(format!("heading-{title}"), title).enabled(false);
        self.menu = std::mem::take(&mut self.menu).item(heading);
    }

    fn pick(&mut self, title: &str, is_on: bool, picks: ModelSelection) {
        let item = PopupItem::new(self.picks.len().to_string(), title).checked(is_on);
        self.menu = std::mem::take(&mut self.menu).item(item);
        self.picks.push(picks);
    }
}

fn label_of(id: &str, providers: &[Provider]) -> String {
    let provider = providers.iter().find(|provider| provider.id == id);
    provider.map_or_else(|| id.to_owned(), |provider| provider.label(providers))
}

/// Every model T3 lists. One the user hid is left out unless the thread uses it, and one T3 doesn't list any more is
/// named on top.
fn models(now: &ModelSelection, providers: &[Provider]) -> Picks {
    let mut picks = Picks::default();
    if find_model(&now.model, providers).is_none() {
        let provider = label_of(&now.model.provider, providers);
        let gone = PopupItem::new("gone", format!("{} · {provider}", now.model.model));
        picks.menu = PopupMenu::new()
            .item(gone.checked(true).enabled(false))
            .separator();
    }
    let shown = providers.iter().map(|provider| {
        let models = provider.models.iter().map(|model| {
            let of = ThreadModel {
                provider: provider.id.clone(),
                model: model.slug.clone(),
            };
            (model, of)
        });
        let models: Vec<_> = models
            .filter(|(model, of)| !model.hidden || *of == now.model)
            .collect();
        (provider, models)
    });
    let shown: Vec<_> = shown.filter(|(_, models)| !models.is_empty()).collect();
    for (provider, models) in &shown {
        if shown.len() > 1 {
            picks.heading(provider.label(providers));
        }
        for (model, of) in models {
            let is_on = *of == now.model;
            picks.pick(&model.name, is_on, now.switched_to(of.clone(), providers));
        }
    }
    picks
}

/// What the option can be set to.
fn thinking(now: &ModelSelection, option: &ModelOption, value: Option<&OptionValue>) -> Picks {
    let mut picks = Picks::default();
    picks.heading(option.label.clone());
    let mut pick = |title: &str, to: OptionValue| {
        let mut next = now.clone();
        let is_on = value == Some(&to);
        next.set_option(&option.id, to);
        picks.pick(title, is_on, next);
    };
    match &option.kind {
        OptionKind::Select(choices) => {
            for choice in choices {
                pick(&choice.label, OptionValue::Choice(choice.id.clone()));
            }
        }
        OptionKind::Switch => {
            pick("On", OptionValue::Switch(true));
            pick("Off", OptionValue::Switch(false));
        }
    }
    picks
}

/// The option of the model in use that sets how hard it thinks, and its value.
fn thinking_of<'a>(
    chat: &Chat,
    now: &ModelSelection,
    providers: &'a [Provider],
) -> Option<(&'a ModelOption, Option<OptionValue>)> {
    let option = find_model(&now.model, providers)?.reasoning()?;
    let reported = chat
        .facts
        .model
        .as_ref()
        .and_then(|model| model.reported.as_ref());
    Some((option, option.effective(Some(now), reported)))
}

/// What goes beside the paperclip.
pub fn controls(theme: &Theme, subject: &Subject, chat: &Chat, providers: &[Provider]) -> Vec<El> {
    if let Some((rex, _)) = &subject.key.rex {
        let model = rex
            .model
            .as_deref()
            .map(str::trim)
            .filter(|model| !model.is_empty());
        let cli = rex.cli.display_name();
        let text = model.map_or_else(|| cli.to_owned(), |model| format!("{cli} · {model}"));
        return vec![shown(
            theme,
            &text,
            "Running in Rex (change model inside Rex)",
        )];
    }
    let Some(now) = chat.model() else {
        return Vec::new();
    };
    let known = find_model(&now.model, providers);
    let name = known.map_or(now.model.model.as_str(), |model| &model.name);
    let help = format!("{name} · {}", label_of(&now.model.provider, providers));
    if models(now, providers).picks.is_empty() {
        return vec![shown(theme, name, &help)];
    }
    let is_changing = chat.is_changing_model;
    let model = Control {
        key: MODEL,
        label: "Model",
        text: name,
        help: format!("{help} — click to change model"),
        icon: None,
        is_changing,
    };
    let thinking = thinking_of(chat, now, providers).map(|(option, value)| {
        let control = Control {
            key: THINKING,
            label: &option.label,
            text: option.value_label(value.as_ref()),
            help: format!("{} — click to change", option.label),
            icon: Some(&icons::BRAIN),
            is_changing,
        };
        control.build(theme, subject).shrink_by(0.0)
    });
    let mut controls = vec![model.build(theme, subject)];
    controls.extend(thinking);
    controls
}

/// A model that can't be changed here.
fn shown(theme: &Theme, text: &str, help: &str) -> El {
    let words = theme.text(text, TypeRole::Mono, theme.p.text_faint);
    row()
        .role("group")
        .label("Model")
        .a11y_value(text)
        .help(help)
        .px(6.0)
        .py(3.0)
        .min_w(0.0)
        .shrink()
        .child(words.max_lines(1).truncate().min_w(0.0).shrink())
}

struct Control<'a> {
    key: &'static str,
    label: &'a str,
    text: &'a str,
    help: String,
    icon: Option<&'static Icon>,
    is_changing: bool,
}

/// Two chats on show each have these: a menu opens at its own.
fn control_key(key: &str, subject: &Subject) -> String {
    format!("{key}-{}", subject.thread())
}

impl Control<'_> {
    fn build(self, theme: &Theme, subject: &Subject) -> El {
        let p = &theme.p;
        let (key, subject) = (self.key, subject.clone());
        let busy = (self.is_changing && key == MODEL)
            .then(|| spinner(p.text_dim.color(), 9.0, 1.5).a11y_hidden());
        let icon = self
            .icon
            .map(|icon| glyph(theme, icon, TypeRole::Micro, p.text_dim).a11y_hidden());
        let words = theme
            .text(self.text, TypeRole::Mono, p.text_dim)
            .max_lines(1)
            .truncate();
        let arrow = glyph(theme, &icons::CHEVRON_DOWN, TypeRole::Micro, p.text_faint);
        views::ring(theme, row())
            .key(control_key(key, &subject))
            .role("button")
            .label(self.label)
            .a11y_value(self.text)
            .help(self.help)
            .has_popup(HasPopup::Menu)
            .center_y()
            .gap(4.0)
            .px(6.0)
            .py(3.0)
            .radius(radius::SM)
            .hover_fill(p.ink().faded(0.08))
            .min_w(0.0)
            .shrink()
            .children(busy)
            .children(icon)
            .child(words.min_w(0.0).shrink().a11y_hidden())
            .child(arrow.a11y_hidden())
            .focusable(true)
            .disabled(self.is_changing)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| app.pick_model(&subject, key, tx))
    }
}

impl AppState {
    fn pick_model(&mut self, subject: &Subject, key: &'static str, tx: &mut Tx) {
        let Some(chats) = self.chats() else { return };
        let Some(chat) = chats.get(subject.thread()) else {
            return;
        };
        let (Some(now), providers) = (chat.model(), chats.providers()) else {
            return;
        };
        let picks = if key == THINKING {
            let Some((option, value)) = thinking_of(chat, now, providers) else {
                return;
            };
            thinking(now, option, value.as_ref())
        } else {
            models(now, providers)
        };
        let (subject, all) = (subject.clone(), picks.picks);
        let button = control_key(key, &subject);
        tx.popup_menu(picks.menu, button, move |app: &mut Self, id, tx| {
            let at = id.and_then(|id| id.parse::<usize>().ok());
            if let Some(next) = at.and_then(|at| all.get(at)) {
                app.set_model(&subject, next.clone(), tx);
            }
        });
    }

    /// Changes the model or how hard it thinks. It shows at once, and goes back if T3 won't have it.
    pub fn set_model(&mut self, subject: &Subject, next: ModelSelection, tx: &mut Tx) {
        let (thread, on) = (subject.thread().clone(), subject.clone());
        let chat = self.chats_mut().chat(&thread);
        if chat.is_changing_model || chat.model() == Some(&next) {
            return;
        }
        let act = ThreadAct::SetModel {
            selection: next.clone(),
            from: chat.model().map(|now| now.model.provider.clone()),
        };
        let before = chat.picked_model.replace(next);
        chat.is_changing_model = true;
        let change = move |desk: &Desk| desk.tools.out.change_thread(&thread, &act, Asker::User);
        let changed = move |app: &mut Self, outcome: Sent<()>, tx: &mut Tx| {
            let chat = app.chats_mut().chat(on.thread());
            chat.is_changing_model = false;
            if outcome != Sent::Done(()) {
                chat.picked_model = before;
            }
            let would = format!("Change the {}'s model", on.who.name());
            app.acted(&on, &outcome, would, "Couldn't change model", tx);
        };
        self.reach_outside(change, changed, tx);
    }
}

#[cfg(test)]
mod tests {
    use rune::PopupEntry;

    use clawban_engine::ports::fakes::FakeLookups;

    use super::super::demo;
    use super::*;

    fn titles(picks: &Picks) -> Vec<(String, bool)> {
        let items = picks.menu.entries.iter().filter_map(|entry| match entry {
            PopupEntry::Item(item) => Some((item.title.clone(), item.checked)),
            _ => None,
        });
        items.collect()
    }

    fn on(model: &str) -> ModelSelection {
        let mut now = demo::model().selection;
        model.clone_into(&mut now.model.model);
        now
    }

    #[test]
    fn a_hidden_model_is_listed_only_while_it_is_used() {
        let mut providers = FakeLookups::sample().models;
        providers[0].models[1].hidden = true;
        let hidden = providers[0].models[1].slug.clone();
        let used = providers[0].models[0].slug.clone();
        assert_eq!(models(&on(&used), &providers).picks.len(), 1);
        let picks = models(&on(&hidden), &providers);
        assert_eq!(picks.picks.len(), 2);
        assert!(titles(&picks)[1].1, "the one in use is ticked");
    }

    #[test]
    fn a_model_t3_no_longer_lists_is_named_on_top() {
        let picks = models(&on("claude-old"), &FakeLookups::sample().models);
        assert_eq!(titles(&picks)[0], ("claude-old · Claude".to_owned(), true));
        assert_eq!(picks.picks.len(), 2);
    }

    #[test]
    fn picking_a_level_changes_only_that() {
        let providers = FakeLookups::sample().models;
        let now = demo::model().selection;
        let option = providers[0].models[0].reasoning().unwrap();
        let value = option.effective(Some(&now), None);
        let picks = thinking(&now, option, value.as_ref());
        let ticked: Vec<_> = titles(&picks).into_iter().filter(|(_, on)| *on).collect();
        assert_eq!(ticked, [("High".to_owned(), true)]);
        let low = &picks.picks[0];
        assert_eq!(low.model, now.model);
        assert_eq!(
            low.option("effort"),
            Some(&OptionValue::Choice("low".to_owned()))
        );
    }
}
