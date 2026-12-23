//! The Settings window in each of its states, over the demo.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::color::HexColor;
use clawban_domain::search::settings::SettingsAnswer;
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::{AgentCli, CliStatus, PortError};
use clawban_integrations::t3::server::Connection;
use clawban_store::settings::local_repos::LocalRepo;
use clawban_store::settings::{ReviewAction, RoleKey, Settings};
use rune::TextEdit;
use rune_notify::Permission;

use super::catalog::{Category, Section};
use super::mcp::DEMO_BRIDGE;
use super::outside::Refused;
use super::readiness::Readiness;
use super::repos::Workspaces;
use super::services::{Control, T3Facts};
use super::system::Updater;
use super::{Window, fixtures, fresh};
use crate::screens::Scene;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("settings/appearance", |app| {
        fill(app, Category::Appearance, |_| {});
    }),
    ("settings/appearance-following", |app| {
        fill(app, Category::Appearance, |w| {
            w.look.t3 = Some(std::sync::Arc::new(fixtures::t3_theme()));
        });
    }),
    ("settings/appearance-colors", |app| {
        prefer(app, |s| {
            let color = HexColor::parse("#2563EB");
            s.appearance.theme = "iris".to_owned();
            s.appearance.status_colors = true;
            let colors = color.map(|color| (RoleKey(ColumnRole::Todo), color));
            s.appearance.role_colors.extend(colors);
        });
        fill(app, Category::Appearance, |w| w.look.colors_open = true);
    }),
    ("settings/integrations", |app| {
        fill(app, Category::Integrations, |w| {
            w.linear.saved = Some(Ok(super::linear::Saved {
                signed_in: true,
                has_key: false,
            }));
            w.grafana.has_token = Some(Ok(true));
            w.grafana.result = Some(Ok(fixtures::GRAFANA.to_owned()));
        });
    }),
    ("settings/integrations-not-connected", |app| {
        fill(app, Category::Integrations, |w| {
            w.linear.saved = Some(Ok(super::linear::Saved::default()));
            w.linear.key_open = true;
            w.linear.result = Some(Err(Refused::because(
                "Linear didn't accept that key. Check it and try again.",
            )));
            w.grafana.has_token = Some(Ok(false));
        });
    }),
    ("settings/integrations-dry-run", |app| {
        fill(app, Category::Integrations, |w| {
            w.linear.saved = Some(Ok(super::linear::Saved::default()));
            let would_have = "open Linear's sign-in page in your browser and save the sign-in";
            w.linear.result = Some(Err(Refused::dry_run(would_have)));
            w.grafana.has_token = Some(Ok(false));
        });
    }),
    ("settings/integrations-unreadable", |app| {
        fill(app, Category::Integrations, |w| {
            let why = "secrets.json can't be read: expected value at line 1 column 1.";
            w.linear.saved = Some(Err(why.to_owned()));
            w.grafana.has_token = Some(Err(why.to_owned()));
        });
    }),
    ("settings/hex", |app| {
        prefer(app, |s| s.hex.enabled = true);
        fill(app, Category::Integrations, |w| {
            w.hex.facts = Some(super::hex::demo_facts());
            w.lit = Some((Section::Hex, f64::MAX));
        });
    }),
    ("settings/links", |app| fill(app, Category::Links, |_| {})),
    ("settings/captain", |app| {
        fill(app, Category::Captain, |_| {})
    }),
    ("settings/reviews", |app| {
        prefer(app, |s| {
            let action = |id: &str, title: &str, command: &str| ReviewAction {
                id: id.to_owned(),
                title: title.to_owned(),
                symbol: None,
                command: command.to_owned(),
            };
            s.review.actions = Some(vec![
                action(
                    "a",
                    "Approve",
                    "gh pr review {number} --repo {repo} --approve",
                ),
                action("b", "Say it", "sh -c 'say {title}'"),
            ]);
        });
        fill(app, Category::Reviews, |_| {});
    }),
    ("settings/t3", |app| {
        fill(app, Category::T3, |w| w.t3.facts = Some(t3_facts()));
    }),
    ("settings/t3-not-connected", |app| {
        fill(app, Category::T3, |w| {
            w.t3.facts = Some(T3Facts {
                control: Control::Known(Connection::NotConnected),
                has_token: false,
                ..t3_facts()
            });
            let would_have = "have T3 Code make Clawban a token to settle and rename threads with";
            w.t3.refused = Some(Refused::dry_run(would_have));
        });
    }),
    ("settings/t3-not-installed", |app| {
        fill(app, Category::T3, |w| {
            w.t3.facts = Some(T3Facts {
                found: Workspaces::default(),
                control: Control::Unavailable,
                has_token: false,
                trouble: None,
            });
        });
    }),
    ("settings/t3-token-unreadable", |app| {
        fill(app, Category::T3, |w| {
            let why = "The file with T3's token can't be read: permission denied.";
            w.t3.facts = Some(T3Facts {
                trouble: Some(why.to_owned()),
                ..t3_facts()
            });
        });
    }),
    ("settings/rex-off", |app| fill(app, Category::Rex, |_| {})),
    ("settings/rex", |app| {
        prefer(app, |s| {
            s.rex.enabled = true;
            s.rex.local_repos = vec![LocalRepo {
                path: "/code/trailhead".to_owned(),
                title: "trailhead".to_owned(),
                default_branch: "main".to_owned(),
                uses_clove: true,
            }];
        });
        fill(app, Category::Rex, |w| {
            w.rex.readiness = Some(fixtures::readiness());
        });
    }),
    ("settings/rex-not-installed", |app| {
        prefer(app, |s| s.rex.enabled = true);
        fill(app, Category::Rex, |w| {
            w.rex.readiness = Some(Readiness::without_rex(fixtures::readiness()));
        });
    }),
    ("settings/mcp", |app| {
        fill(app, Category::Mcp, |w| {
            let clis = [(AgentCli::Claude, Ok(CliStatus::NotRegistered))];
            w.mcp.show(DEMO_BRIDGE.to_owned(), clis.into());
        });
    }),
    ("settings/mcp-unavailable", |app| {
        fill(app, Category::Mcp, |w| {
            let why = PortError(
                "only the installed Clawban is added to agent CLIs, not a development build"
                    .to_owned(),
            );
            w.mcp
                .show(DEMO_BRIDGE.to_owned(), vec![(AgentCli::Claude, Err(why))]);
        });
    }),
    ("settings/notifications", |app| {
        fill(app, Category::Notifications, |_| {})
    }),
    ("settings/notifications-off", |app| {
        fill(app, Category::Notifications, |w| {
            w.alerts.permission = Some(Permission::Denied);
        });
    }),
    ("settings/system", |app| fill(app, Category::System, |_| {})),
    ("settings/updates", |app| {
        fill(app, Category::System, |w| {
            w.system.updater = Some(Updater {
                is_automatic: true,
                installs_by_itself: true,
                is_beta: true,
                line: "Update ready: 1.42.0".to_owned(),
            });
            w.system.troubles =
                vec!["outbox.json can't be read. Clawban leaves it as it is.".to_owned()];
        });
    }),
    ("settings/finder", |app| {
        fill(app, Category::Appearance, |w| {
            w.finder.query = TextEdit::new("theme");
        });
    }),
    ("settings/finder-none", |app| {
        fill(app, Category::Appearance, |w| {
            w.finder.query = TextEdit::new("zzzz nothing");
        });
    }),
    ("settings/finder-answer", |app| {
        fill(app, Category::Appearance, |w| {
            w.finder.query = TextEdit::new("where do my charts come from");
            w.finder.answer_with(SettingsAnswer {
                sections: vec![Section::Grafana],
                note: "Set the address and token under Grafana.".to_owned(),
            });
        });
    }),
    ("settings/finder-dry-run", |app| {
        fill(app, Category::Appearance, |w| {
            w.finder.query = TextEdit::new("where do my charts come from");
            w.finder.dry_run();
        });
    }),
    ("settings/lit", |app| {
        fill(app, Category::T3, |w| {
            w.t3.facts = Some(t3_facts());
            w.lit = Some((Section::Models, f64::MAX));
        });
    }),
];

fn t3_facts() -> T3Facts {
    T3Facts {
        found: fixtures::workspaces(),
        control: Control::Known(Connection::Connected),
        has_token: true,
        trouble: None,
    }
}

/// Puts the demo's settings to what the scene is about.
fn prefer(app: &mut AppState, edit: impl FnOnce(&mut Settings)) {
    let mut settings = (*app.settings()).clone();
    edit(&mut settings);
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let commands = [
        SettingsCommand::Appearance(Box::new(settings.appearance)),
        SettingsCommand::Rex(Box::new(settings.rex)),
        SettingsCommand::Review(Box::new(settings.review)),
        SettingsCommand::Hex(Box::new(settings.hex)),
    ];
    for command in commands {
        // The demo's settings can always be saved.
        let _ = engine.apply(command);
    }
}

fn fill(app: &mut AppState, category: Category, set: impl FnOnce(&mut Window)) {
    let about = About::Nothing;
    let mut window = Window {
        category,
        ..fresh(app, about.clone(), 1)
    };
    set(&mut window);
    app.screens.insert(window);
    app.sheet = Some(Sheet {
        route: Route::Settings,
        about,
    });
}
