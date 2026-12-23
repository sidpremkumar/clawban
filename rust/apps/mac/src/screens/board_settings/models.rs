//! The models the board's threads start with, where they differ from Settings.

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::{ByRole, ThreadModel};
use clawban_integrations::t3::models::{Provider, find_model};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Field;
use rune::{El, Tx};

use super::draft::{Kind, RoleDraft, is_valid_optional_model};
use super::{Sheet, state};
use crate::screens::settings::form;
use crate::shell::state::AppState;

type RoleOf<T, M> = fn(&mut T) -> &mut M;

/// Threads of T3 can start on this board: it hands cards to T3, its cards have their own project, or models are set.
fn shows_t3(sheet: &Sheet<'_>) -> bool {
    let agents = &sheet.state.draft.agents;
    if agents.on {
        return agents.runtime == RuntimeKind::T3;
    }
    let view = sheet.app.view();
    let has_t3 = sheet.board.zip(view).is_some_and(|(board, view)| {
        let mut cards = view.cards_on(board.id);
        cards.any(|card| card.t3.is_some())
    });
    agents.models != ByRole::default() || has_t3
}

pub(super) fn cards(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let agents = &sheet.state.draft.agents;
    let mut cards = Vec::new();
    if shows_t3(sheet) {
        cards.push(t3(sheet, layer));
    }
    if sheet.shows_rex && agents.on && agents.runtime == RuntimeKind::Rex {
        cards.push(rex(sheet, layer));
    }
    cards
}

/// The models T3 offers, each with its provider. One that T3 no longer has stays while it is chosen.
pub fn t3_options(
    providers: &[Provider],
    chosen: Option<&ThreadModel>,
    unset: &str,
) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), unset.to_owned())];
    for provider in providers {
        let name = provider.label(providers);
        let is_shown =
            |slug: &str| chosen.is_some_and(|m| m.provider == provider.id && m.model == slug);
        let models = provider.models.iter();
        let models = models.filter(|model| !model.hidden || is_shown(&model.slug));
        options
            .extend(models.map(|m| (t3_id(&provider.id, &m.slug), format!("{name}: {}", m.name))));
    }
    if let Some(gone) = chosen.filter(|chosen| find_model(chosen, providers).is_none()) {
        let name = format!("{}/{}", gone.provider, gone.model);
        options.push((t3_id(&gone.provider, &gone.model), name));
    }
    options
}

pub fn t3_id(provider: &str, model: &str) -> String {
    format!("{provider}\n{model}")
}

/// Reads an option of [`t3_options`].
pub fn t3_choice(id: &str) -> Option<ThreadModel> {
    let (provider, model) = id.split_once('\n')?;
    Some(ThreadModel {
        provider: provider.to_owned(),
        model: model.to_owned(),
    })
}

fn t3(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let providers = sheet.state.workspaces.as_ref();
    let providers = providers.map_or(&[][..], |found| &found.providers);
    let models = &draft.agents.models;
    let roles: [(&str, &Option<ThreadModel>, RoleOf<_, _>); 3] = [
        (
            "Captains",
            &models.captain,
            |m: &mut ByRole<ThreadModel>| &mut m.captain,
        ),
        ("Minions", &models.minion, |m| &mut m.minion),
        ("Card agents", &models.agent, |m| &mut m.agent),
    ];
    let rows: Vec<_> = roles
        .into_iter()
        .map(|(label, chosen, role)| {
            let current = chosen.as_ref().map(|m| t3_id(&m.provider, &m.model));
            let menu = form::Menu {
                key: &format!("t3-model-{label}"),
                label: &format!("{label} model"),
                options: t3_options(providers, chosen.as_ref(), "Use Settings"),
                current: current.as_deref().unwrap_or_default(),
                width: 260.0,
                enabled: true,
            };
            let choose = move |app: &mut AppState, id: &str, _: &mut Tx| {
                *role(&mut state(app).draft.agents.models) = t3_choice(id);
            };
            let menu = menu.build(sheet.app, theme, layer, choose);
            form::labelled(theme, label, menu)
        })
        .collect();
    let words = if draft.is_new() && draft.kind == Kind::DueDay {
        "Left on Use Settings, the board takes over the models of the last Due Today (or Misc) board."
    } else {
        "For threads this board starts from now on; running threads keep their model."
    };
    form::card(theme, "Models", Some(words), rows)
}

pub const CLIS: [(RexCli, &str); 3] = [
    (RexCli::Claude, "claude"),
    (RexCli::Codex, "codex"),
    (RexCli::Agy, "agy"),
];

pub fn cli_id(cli: Option<RexCli>) -> &'static str {
    let known = CLIS.iter().find(|(known, _)| Some(*known) == cli);
    known.map_or("", |(_, id)| id)
}

pub fn cli_of(id: &str) -> Option<RexCli> {
    let known = CLIS.iter().find(|(_, known)| *known == id);
    known.map(|(cli, _)| *cli)
}

fn rex(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let defaults = sheet.app.settings().rex.default_cli;
    let agents = &draft.agents;
    let roles: [(&str, RexCli, &RoleDraft, RoleOf<_, _>); 3] = [
        (
            "Card",
            defaults.card,
            &agents.card,
            |a: &mut super::draft::Agents| &mut a.card,
        ),
        ("Captain", defaults.captain, &agents.captain, |a| {
            &mut a.captain
        }),
        ("Minion", defaults.minion, &agents.minion, |a| &mut a.minion),
    ];
    let mut rows = Vec::new();
    for (label, default, chosen, role) in roles {
        let unset = format!("Use Settings ({})", default.display_name());
        let clis = CLIS.map(|(cli, id)| (id.to_owned(), cli.display_name().to_owned()));
        let options = std::iter::once((String::new(), unset)).chain(clis);
        let menu = form::Menu {
            key: &format!("rex-cli-{label}"),
            label: &format!("{label} Rex CLI"),
            options: options.collect(),
            current: cli_id(chosen.cli),
            width: 230.0,
            enabled: true,
        };
        let choose = move |app: &mut AppState, id: &str, _: &mut Tx| {
            role(&mut state(app).draft.agents).cli = cli_of(id);
        };
        let menu = menu.build(sheet.app, theme, layer, choose);
        rows.push(form::labelled(theme, label, menu));
        if chosen.cli.is_none() {
            continue;
        }
        let is_valid = is_valid_optional_model(&chosen.model.text);
        let model = Field::new(format!("{label} model slug"), &chosen.model)
            .placeholder("e.g. claude-sonnet-4-5")
            .role(TypeRole::Mono)
            .padding(8.0, 4.0)
            .invalid(!is_valid)
            .key(format!("rex-model-{label}"))
            .on_edit(move |app: &mut AppState| &mut role(&mut state(app).draft.agents).model);
        rows.push(model.build(theme));
        if !is_valid {
            rows.push(form::said(
                theme,
                "Invalid model slug. Allowed: letters, digits, ., _, :, /, - (max 80 chars).",
                theme.p.red_text,
            ));
        }
    }
    let words = if draft.is_new() && draft.kind == Kind::DueDay {
        "Left on Use Settings, the board uses Settings defaults or inherits from the last Due Today (or Misc) board."
    } else {
        "For Rex panes this board starts from now on; running panes keep their CLI and model."
    };
    form::card(theme, "Rex CLI & Models", Some(words), rows)
}
