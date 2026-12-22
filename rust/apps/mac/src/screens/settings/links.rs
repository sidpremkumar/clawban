//! Links: which app takes sessions, pull requests and Linear tickets.

use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Field;
use clawban_store::settings::{LinearTarget, Links, PrTarget, SessionTarget};
use rune::{El, Tx};

use super::catalog::Section;
use super::group::change;
use super::{Shown, card, form, state, texts};
use crate::shell::open;
use crate::shell::state::AppState;

const WIDTH: f32 = 210.0;

const SESSIONS: [(&str, SessionTarget, &str); 2] = [
    ("clawban", SessionTarget::Clawban, "In Clawban"),
    ("agent", SessionTarget::AgentApp, "In T3 Code / Rex"),
];

/// Which apps that take links are on this Mac.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Apps {
    pub linear: bool,
    pub donzo: bool,
    pub donzo_code: bool,
}

pub(super) fn load(app: &mut AppState) {
    let has = app.outside.has_handler;
    state(app).links = Apps {
        linear: has("linear://linear.app"),
        donzo: has("donzo://task/x"),
        donzo_code: has("donzo-code://pr/a/b/1"),
    };
}

fn named(name: &str, is_there: bool) -> String {
    if is_there {
        name.to_owned()
    } else {
        format!("{name} (not installed)")
    }
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let (theme, links, apps) = (shown.theme, &shown.settings.links, shown.state.links);
    let session = SESSIONS.iter().find(|(_, to, _)| *to == links.sessions);
    let sessions = form::Menu {
        key: "session-links",
        label: "Pasted PR links open",
        options: SESSIONS
            .map(|(id, _, name)| (id.to_owned(), name.to_owned()))
            .into(),
        current: session.map_or("", |(id, ..)| id),
        width: WIDTH,
        enabled: true,
    };
    let sessions = sessions.build(shown.app, theme, layer, |app, id, tx| {
        if let Some((_, to, _)) = SESSIONS.iter().find(|(known, ..)| *known == id) {
            change(app, tx, |g: &mut Links| g.sessions = *to);
        }
    });

    let reviews_in = links
        .pull_requests
        .unwrap_or_else(|| open::default_pr_target(apps.linear));
    let pull_requests = form::Menu {
        key: "pr-links",
        label: "Pull requests (Review, Open)",
        options: vec![
            ("linear".to_owned(), named("Linear app", apps.linear)),
            ("browser".to_owned(), "Browser".to_owned()),
            ("donzo".to_owned(), named("Donzo Code", apps.donzo_code)),
            ("custom".to_owned(), "Custom…".to_owned()),
        ],
        current: match reviews_in {
            PrTarget::LinearApp => "linear",
            PrTarget::Browser => "browser",
            PrTarget::DonzoCode => "donzo",
            PrTarget::Custom => "custom",
        },
        width: WIDTH,
        enabled: true,
    };
    let pull_requests = pull_requests.build(shown.app, theme, layer, |app, id, tx| {
        let to = match id {
            "linear" => PrTarget::LinearApp,
            "donzo" => PrTarget::DonzoCode,
            "custom" => PrTarget::Custom,
            _ => PrTarget::Browser,
        };
        change(app, tx, |g: &mut Links| g.pull_requests = Some(to));
    });

    let tickets_in = links.linear.unwrap_or(match (apps.donzo, apps.linear) {
        (true, _) => LinearTarget::Donzo,
        (false, true) => LinearTarget::LinearApp,
        (false, false) => LinearTarget::Browser,
    });
    let tickets = form::Menu {
        key: "linear-links",
        label: "Linear links",
        options: vec![
            ("linear".to_owned(), named("Linear app", apps.linear)),
            ("donzo".to_owned(), named("Donzo", apps.donzo)),
            ("browser".to_owned(), "Browser".to_owned()),
        ],
        current: match tickets_in {
            LinearTarget::LinearApp => "linear",
            LinearTarget::Donzo => "donzo",
            LinearTarget::Browser => "browser",
        },
        width: WIDTH,
        enabled: true,
    };
    let tickets = tickets.build(shown.app, theme, layer, |app, id, tx: &mut Tx| {
        let to = match id {
            "linear" => LinearTarget::LinearApp,
            "donzo" => LinearTarget::Donzo,
            _ => LinearTarget::Browser,
        };
        change(app, tx, |g: &mut Links| g.linear = Some(to));
    });

    let mut rows = vec![
        form::labelled(theme, "Pasted PR links open", sessions),
        form::labelled(theme, "Pull requests (Review, Open)", pull_requests),
    ];
    if reviews_in == PrTarget::Custom {
        let typed = &shown.state.texts.template.edit;
        let template = Field::new("URL template", typed)
            .placeholder("myapp://pr/{owner}/{repo}/{number}")
            .role(TypeRole::Mono)
            .key("pr-template")
            .on_edit(|app: &mut AppState| &mut state(app).texts.template.edit);
        rows.push(form::titled(theme, "URL template", template.build(theme)));
        rows.push(texts::watch("pr-template", typed));
    }
    rows.push(form::labelled(theme, "Linear links", tickets));
    let footer = [
        "⌘V or ⌘N with a GitHub PR link a session already has opens that session: its chat in Clawban, or its thread \
         in T3 Code (Rex for Rex agents). Any other PR link goes to ⌘K.",
        if reviews_in == PrTarget::Custom {
            "Placeholders: {owner} {repo} {number} {url} (URL-encoded). Falls back to GitHub if nothing handles the \
             link."
        } else {
            "Review and Open use the pull request app above. Right-click a PR for \"Open on GitHub\"."
        },
        if tickets_in == LinearTarget::Donzo {
            "Tickets Donzo tracks open as that task; anything else opens in the Linear app if installed, otherwise \
             the browser."
        } else {
            "Linear tickets, projects and PR reviews open in the Linear desktop app when installed, falling back to \
             the browser."
        },
    ];
    card(shown, Section::Links, Some(&footer.join("\n")), rows)
}
