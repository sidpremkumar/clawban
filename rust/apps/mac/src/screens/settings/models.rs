//! Models: what new T3 threads start with, and one for each kind of thread.

use clawban_domain::board::workspace::ThreadModel;
use clawban_kit::tokens::TypeRole;
use clawban_store::settings::T3Settings;
use rune::El;

use super::catalog::Section;
use super::group::change;
use super::services::{ROLES, role_mut};
use super::{Shown, card, form};
use crate::screens::board_settings::models::{t3_choice, t3_id, t3_options};

/// On a Mac with only Rex, no models in T3 is as it should be.
pub(super) const fn warns_of_none(has_models: bool, is_installed: bool, has_rex: bool) -> bool {
    !has_models && (is_installed || !has_rex)
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let facts = shown.state.t3.facts.as_ref();
    let providers = facts.map_or(&[][..], |facts| &facts.found.providers);
    let t3 = &shown.settings.t3;
    let default = t3.provider.clone().zip(t3.model.clone());
    let default = default.map(|(provider, model)| ThreadModel { provider, model });
    let by_role = [&t3.models.captain, &t3.models.minion, &t3.models.agent];
    let roles = ROLES.into_iter().zip(by_role.map(Option::as_ref));
    let all = std::iter::once((("default", "Default"), default.as_ref())).chain(roles);
    let mut rows = Vec::new();
    for ((id, name), chosen) in all {
        let unset = if id == "default" {
            "Automatic"
        } else {
            "Same as default"
        };
        let current = chosen.map(|m| t3_id(&m.provider, &m.model));
        let menu = form::Menu {
            key: &format!("model-{id}"),
            label: &format!("{name} model"),
            options: t3_options(providers, chosen, unset),
            current: current.as_deref().unwrap_or_default(),
            width: 240.0,
            enabled: true,
        };
        let menu = menu.build(shown.app, theme, layer, move |app, picked, tx| {
            let picked = t3_choice(picked);
            change(app, tx, |g: &mut T3Settings| {
                if id == "default" {
                    let picked = picked.map(|m| (m.provider, m.model));
                    (g.provider, g.model) = picked.unzip();
                } else {
                    *role_mut(&mut g.models, id) = picked;
                }
            });
        });
        rows.push(form::labelled(theme, name, menu));
    }
    if let Some(facts) = facts
        && warns_of_none(
            !providers.is_empty(),
            facts.found.is_installed,
            shown.settings.rex.enabled,
        )
    {
        let words =
            "Couldn't find any models in T3 Code. Open T3 Code and enable a provider there.";
        let words = theme.text(words, TypeRole::Meta, theme.p.amber_text);
        rows.push(words.wrap().w_full().key("no-models").role("status"));
    }
    let footer = "For threads Clawban starts from now on; running threads keep their model. Automatic uses the T3 \
                  project's default model, then the model last used in that project. A board can have its own models \
                  in Board Settings.";
    card(shown, Section::Models, Some(footer), rows)
}
