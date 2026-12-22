//! The Settings window on the demo's boards, by mouse and by keyboard.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::color::HexColor;
use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::command::SettingsCommand;
use clawban_engine::engine::Engine;
use clawban_engine::monitor::eyes::Eyes;
use clawban_engine::outbound::Hands;
use clawban_engine::outbound::live::ShippedApp;
use clawban_engine::ports::fakes::{FakeLookups, Fakes, Quiet};
use clawban_engine::ports::{AgentCli, Outside as Mac, Ports};
use clawban_engine::tokens::Tokens;
use clawban_integrations::poller::CancelToken;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::hooks::{ConfigFiles, HookInstaller};
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::server::TokenStore;
use clawban_integrations::theme_sync::Paths;
use clawban_kit::theme::{CLASSIC_ID, Palette};
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::settings::local_repos::LocalRepo;
use clawban_store::settings::{AppearanceMode, PrTarget, RoleKey, SYNC_THEME};
use clawban_store::store::Store;
use rune::{ColorScheme, Key, TextEdit};

use super::outside::{Outside, Refused};
use super::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use super::*;
use crate::shell::command::Command;
use crate::shell::state::Phase;
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

fn open_window(rig: &mut Rig) {
    rig.run(Command::Settings(None));
}

fn show_category(rig: &mut Rig, category: Category) {
    open_window(rig);
    rig.update(move |app, tx| show(app, category, tx));
}

fn window(rig: &Rig) -> &Window {
    rig.app().screens.get().unwrap()
}

fn settings(rig: &Rig) -> std::sync::Arc<Settings> {
    rig.app().settings()
}

fn is_built(rig: &Rig, key: &str) -> bool {
    let elements = rig.rt.elements();
    let is_it = |e: &rune::ElementInfo| e.key.as_deref() == Some(key) && !e.exiting;
    elements.iter().any(is_it)
}

/// Scrolls to a control and presses it.
fn press(rig: &mut Rig, key: &'static str) {
    rig.update(move |_, tx| {
        tx.instant();
        tx.scroll_center(key);
    });
    rig.click(key);
}

fn apply(rig: &mut Rig, edit: impl FnOnce(&mut Settings)) {
    let mut now = (*settings(rig)).clone();
    edit(&mut now);
    rig.update(move |app, tx| {
        app.apply(SettingsCommand::Appearance(Box::new(now.appearance)), tx);
        app.apply(SettingsCommand::Links(Box::new(now.links)), tx);
        app.apply(SettingsCommand::Rex(Box::new(now.rex)), tx);
    });
}

// Every preference.

/// Where a preference of the Swift app is changed.
enum At {
    /// On this page, with this control.
    Page(Category, &'static str),
    /// Not in Settings, as in the Swift app: by what.
    Elsewhere(&'static str),
}

fn place_of(key: &str) -> Option<At> {
    use At::{Elsewhere, Page};
    use Category::{
        Appearance, Captain, Integrations, Links, Notifications, Reviews, Rex, System, T3,
    };
    Some(match key {
        "clawbanThemeSelection" => Page(Appearance, "theme"),
        "clawbanAppearanceMode" => Page(Appearance, "appearance-mode"),
        "clawbanSyncLinearStatusColors" => Page(Appearance, "sync-status-colors"),
        "clawbanCustomRoleColors" => Page(Appearance, "role-color-To Do"),
        "statusColors" => Page(Appearance, "status-colors"),
        "loudWorkingCards" => Page(Appearance, "loud-working-cards"),
        "grafanaURL" => Page(Integrations, "grafana-url"),
        "linearOpenTarget" => Page(Links, "linear-links"),
        "prOpenTarget" => Page(Links, "pr-links"),
        "prOpenCustomTemplate" => Page(Links, "pr-template"),
        "sessionLinkOpenTarget" => Page(Links, "session-links"),
        "masterInstructions" => Page(Captain, "captain-instructions"),
        "missionMaxParallelStages" => Page(Captain, "more-stages"),
        "dueToday.auto" => Page(Captain, "due-today-auto"),
        "dueToday.includeOverdue" => Page(Captain, "due-today-overdue"),
        "dueToday.instructions" => Page(Captain, "due-today-instructions"),
        "dueToday.startMaster" => Page(Captain, "due-today-captain"),
        "review.actions" => Page(Reviews, "add-action"),
        "review.bots" => Page(Reviews, "review-bots"),
        "review.mergeMethod" => Page(Reviews, "merge-method"),
        "t3Model" | "t3Provider" => Page(T3, "model-default"),
        "t3Model.agent" => Page(T3, "model-agent"),
        "t3Model.mate" => Page(T3, "model-captain"),
        "t3Model.minion" => Page(T3, "model-minion"),
        "rexEnabled" => Page(Rex, "rex-enabled"),
        "rexLocalRepos" => Page(Rex, "add-repo"),
        "rexDefaultCLI.card" => Page(Rex, "rex-default-Card"),
        "rexDefaultCLI.mate" => Page(Rex, "rex-default-Captain"),
        "rexDefaultCLI.minion" => Page(Rex, "rex-default-Minion"),
        "rexCustomArgs.agy" | "rexCustomArgs.claude" | "rexCustomArgs.codex" => {
            Page(Rex, "arguments-cli")
        }
        "clawban.dockBadgeEnabled" => Page(Notifications, "dock-badge"),
        "clawban.remindWaitingThreads" => Page(Notifications, "remind-waiting"),
        "clawban.remindAfterHours" => Page(Notifications, "remind-after"),
        "ClawbanBetaUpdates" => Page(System, "beta-updates"),
        "SUEnableAutomaticChecks" => Page(System, "automatic-updates"),
        "SUAutomaticallyUpdate" => Page(System, "install-automatically"),
        "perfTimingsEnabled" => Page(System, "perf-timings"),
        "gettingStarted.seen.v2" => Elsewhere("the tour, once it was shown"),
        "linearTeamKeys" => Elsewhere("the sync, from the user's teams in Linear"),
        "quickAddBoard" => Elsewhere("the menu bar's quick add"),
        "mcpSessionAutoRestarts"
        | "mcpSessionLastRestartAt"
        | "mcpSessionsRestartedForBuild.v2" => Elsewhere("nothing: the port doesn't keep it"),
        _ => return None,
    })
}

/// Everything on every page, with what is folded open and what depends on something else on.
fn all_pages() -> BTreeMap<String, Vec<String>> {
    let mut rig = Rig::new();
    apply(&mut rig, |s| {
        s.rex.enabled = true;
        s.appearance.theme = "iris".to_owned();
        s.links.pull_requests = Some(PrTarget::Custom);
    });
    let mut pages = BTreeMap::new();
    for category in Category::ALL {
        show_category(&mut rig, category);
        rig.update(|app, _| {
            let window = state(app);
            window.look.colors_open = true;
            window.rex.args_open = true;
            window.system.updater = Some(system::Updater {
                is_automatic: true,
                installs_by_itself: false,
                is_beta: false,
                line: String::new(),
            });
        });
        let elements = rig.rt.elements();
        let keys = elements.into_iter().filter_map(|e| e.key).collect();
        pages.insert(format!("{category:?}"), keys);
    }
    pages
}

#[test]
fn every_preference_is_changed_here_or_known_to_be_changed_elsewhere() {
    let doc = include_str!("../../../../../docs/settings-keys.md");
    let table = doc.lines().skip_while(|l| !l.starts_with("| Key |"));
    let rows = table.skip(2).take_while(|l| l.starts_with('|'));
    let rows: Vec<Vec<&str>> = rows
        .map(|row| row.split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows.len(), 57, "one row for each key");
    let pages = all_pages();
    let mut missing = Vec::new();
    let keys = rows
        .iter()
        .map(|row| (row[1].trim_matches('`'), row[5]))
        .chain([
            ("SUEnableAutomaticChecks", ""),
            ("SUAutomaticallyUpdate", ""),
        ]);
    for (key, home) in keys {
        let is_view_state = home.starts_with("`ui-state.json`");
        match place_of(key) {
            Some(At::Page(category, control)) => {
                assert!(!is_view_state, "{key} is how a window was left");
                if !pages[&format!("{category:?}")].iter().any(|k| {
                    // A menu is known by the button that opens it.
                    k == control || k.strip_suffix("-trigger") == Some(control)
                }) {
                    missing.push(format!("{key}: no {control} in {category:?}"));
                }
            }
            Some(At::Elsewhere(by)) => assert!(!by.is_empty()),
            None if is_view_state => {}
            None => missing.push(format!("{key}: nowhere")),
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

// Finding a section.

#[test]
fn search_goes_to_the_section_and_a_theme_recolours_the_app() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Links);
    rig.update(|_, tx| tx.focus(finder::FIELD, false));
    type_in(&mut rig, "theme");
    assert!(is_built(&rig, "find-appearance"));
    rig.key(Key::Enter, NONE);
    assert_eq!(window(&rig).category, Category::Appearance);
    assert!(window(&rig).is_lit(Section::Appearance));

    for id in ["grove", CLASSIC_ID, "iris"] {
        let before = rig.app().theme().p.clone();
        press(&mut rig, id_of_tile(id));
        assert_eq!(settings(&rig).appearance.theme, id);
        assert_ne!(rig.app().theme().p, before, "{id} has colours of its own");
    }
}

#[test]
fn the_rail_still_changes_the_page_while_a_search_finds_nothing() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Appearance);
    rig.update(|_, tx| tx.focus(finder::FIELD, false));
    type_in(&mut rig, "zzzz");
    rig.click("category-Rex Runtime");
    assert_eq!(window(&rig).category, Category::Rex);
}

fn id_of_tile(id: &str) -> &'static str {
    match id {
        "grove" => "theme-grove",
        "iris" => "theme-iris",
        _ => "theme-clawban-classic",
    }
}

#[test]
fn what_is_searched_for_finds_what_the_swift_app_found() {
    let first = |words: &str| Section::search(words).first().copied();
    assert_eq!(first("theme"), Some(Section::Appearance));
    assert_eq!(first("paste pr links"), Some(Section::Links));
    assert!(Section::search("pull request t3").contains(&Section::Links));
    assert_eq!(first("beta"), Some(Section::Updates));
    assert_eq!(first("stages in parallel"), Some(Section::Missions));
    assert!(Section::search("zzzz nothing").is_empty());
}

#[test]
fn nothing_found_says_so_and_claude_isnt_asked_without_live() {
    let mut rig = Rig::new();
    open_window(&mut rig);
    type_in(&mut rig, "zzzz");
    assert!(is_built(&rig, "no-match"));
    rig.key(Key::Enter, NONE);
    let notice = "ask Claude";
    let elements = rig.rt.elements();
    let said = |e: &rune::ElementInfo| {
        let words = [&e.text, &e.label, &e.accessible_name];
        words
            .iter()
            .any(|w| w.as_ref().is_some_and(|w| w.contains(notice)))
    };
    assert!(elements.iter().any(said), "the dry run is said");
}

#[test]
fn a_service_opens_its_own_section() {
    use clawban_integrations::http::status::Service;
    for service in Service::ALL {
        let mut rig = Rig::new();
        rig.run(Command::Settings(Some(service)));
        let section = catalog::section_of(service);
        assert_eq!(window(&rig).category, Category::of(section));
        assert!(window(&rig).is_lit(section));
        // For a moment only.
        rig.update(|app, tx| {
            poll(app, f64::MAX, tx);
        });
        assert!(!window(&rig).is_lit(section));
    }
}

// What is typed and picked.

#[test]
fn what_is_typed_is_saved_after_a_pause_and_when_the_window_closes() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Captain);
    rig.update(|_, tx| tx.focus("captain-instructions", false));
    type_in(&mut rig, "Be brief.");
    assert_eq!(settings(&rig).captain.instructions, "");
    rig.update(|app, tx| {
        let _ = texts::poll(app, f64::MAX, tx);
    });
    assert_eq!(settings(&rig).captain.instructions, "Be brief.");
    type_in(&mut rig, " Ask first.");
    rig.click("close-sheet");
    assert!(rig.app().sheet.is_none());
    assert_eq!(settings(&rig).captain.instructions, "Be brief. Ask first.");
}

#[test]
fn what_was_just_typed_is_saved_by_quitting() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Captain);
    rig.update(|_, tx| tx.focus("captain-instructions", false));
    type_in(&mut rig, "Be brief.");
    assert_eq!(settings(&rig).captain.instructions, "");
    rig.rt.update(crate::app::quit);
    assert_eq!(settings(&rig).captain.instructions, "Be brief.");
}

#[test]
fn switches_and_steps_change_the_settings_at_once() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Captain);
    press(&mut rig, "due-today-auto");
    press(&mut rig, "more-stages");
    show_category(&mut rig, Category::System);
    press(&mut rig, "perf-timings");
    show_category(&mut rig, Category::Reviews);
    press(&mut rig, "bot-cursor");
    let now = settings(&rig);
    assert!(now.due_today.auto && now.app.perf_timings);
    assert_eq!(now.missions.max_parallel().get(), 3);
    assert!(now.review.bots.is_empty(), "it was on");
}

#[test]
fn a_review_button_is_saved_once_it_has_a_name_and_a_command() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Reviews);
    press(&mut rig, "add-action");
    type_in(&mut rig, "Approve");
    rig.update(texts::save);
    let named = |rig: &Rig| {
        let actions = settings(rig).review.actions.clone().unwrap_or_default();
        actions.iter().any(|a| a.title == "Approve")
    };
    assert!(!named(&rig));
    rig.key(Key::Tab, NONE);
    type_in(&mut rig, "gh pr review {number} --approve");
    rig.update(texts::save);
    assert!(named(&rig));
}

#[test]
fn a_command_that_hands_a_value_to_a_second_shell_is_pointed_out() {
    let warned = [
        "sh -c 'echo {title}'",
        "bash -c \"echo {title}\"",
        "eval echo {title}",
    ];
    for command in warned {
        assert!(reviews::feeds_a_shell(command), "{command}");
    }
    let fine = [
        "gh pr merge {number} --repo {repo}",
        "echo {title}",
        "sh -c 'date'",
        "",
    ];
    for command in fine {
        assert!(!reviews::feeds_a_shell(command), "{command}");
    }
}

// Following T3 Code's theme.

/// Nothing real, but T3 Code's theme in a folder.
struct WithTheme(Quiet, Paths);

impl Mac for WithTheme {
    fn eyes(&self, engine: &Engine) -> Arc<dyn Eyes> {
        self.0.eyes(engine)
    }

    fn hands(&self, engine: &Engine) -> Arc<dyn Hands> {
        self.0.hands(engine)
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        self.0.shipped()
    }

    fn redactor(&self) -> Arc<Redactor> {
        self.0.redactor()
    }

    fn audit(&self) -> Arc<AuditLog> {
        self.0.audit()
    }

    fn build(&self) -> String {
        self.0.build()
    }

    fn github(&self) -> Arc<clawban_integrations::github::Client> {
        self.0.github()
    }

    fn listen_to_rex(&self, cancel: &CancelToken, hear: &mut dyn FnMut(&RexEvent)) {
        self.0.listen_to_rex(cancel, hear);
    }

    fn theme_paths(&self) -> Option<Paths> {
        Some(self.1.clone())
    }
}

/// The demo's boards with T3 Code's theme from a folder, which `write` fills first.
fn beside_t3(write: impl FnOnce(&Paths)) -> (Rig, Paths, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::in_home(home.path());
    std::fs::create_dir_all(&paths.themes).unwrap();
    write(&paths);
    let mut place = Place::demo(folder.path()).unwrap();
    if let PortsFor::Demo(fakes) = &mut place.ports {
        fakes.outside = Some(Arc::new(WithTheme(Quiet::default(), paths.clone())));
    }
    let phase = Phase::of(place.open());
    (Rig::with(app_at(place, phase), folder), paths, home)
}

#[test]
fn a_theme_the_user_made_in_t3_colours_the_window_when_it_is_picked_by_hand() {
    let (mut rig, _, _home) = beside_t3(|paths| {
        let dusk = r##"{"name":"Dusk","appearance":"dark","colors":{"canvas":"#140d24"}}"##;
        std::fs::write(paths.themes.join("dusk.json"), dusk).unwrap();
    });
    apply(&mut rig, |s| s.appearance.theme = "dusk".to_owned());
    let desk = rig.app().engine().and_then(Engine::services).unwrap();
    desk.theme.look();
    rig.update(|app, tx| app.changed(&Change::ThemeChanged, tx));
    assert_ne!(rig.app().theme().p, shell_palette(&rig, "no such theme"));
    assert!(!rig.app().has_both_appearances("dusk"));
}

#[test]
fn connecting_t3_and_rexs_hooks_go_through_the_gate_and_are_written_down_there() {
    use clawban_engine::outbound::Act;
    let (rig, _, home) = beside_t3(|_| {});
    let engine = rig.app().engine().unwrap();
    let files = ConfigFiles::in_home(home.path());
    let hooks = HookInstaller::new(files, "/Apps/clawban-rex-hook", home.path().join("states"));
    let mac = Outside::Mac {
        lookups: Some(Arc::new(FakeLookups {
            hooks: Some(hooks),
            ..FakeLookups::default()
        })),
        root: DataRoot::new(home.path().join("data")).unwrap(),
        live: false,
        clock: Arc::new(SystemClock),
    };
    assert!(matches!(mac.connect_t3(engine), Err(Refused::DryRun(_))));
    let (cli, install) = (RexCli::Codex, false);
    let refused = mac.set_hook(engine, cli, install).unwrap_err();
    let would = "remove Clawban's hooks in Codex";
    assert_eq!(refused, Refused::dry_run(would));
    let entries = engine.services().unwrap().tools.out.entries();
    let acts: Vec<_> = entries.into_iter().map(|e| e.act).collect();
    let hook = Act::SetRexHook { cli, install };
    assert!(acts.ends_with(&[Act::ConnectToT3, hook]), "{acts:?}");
}

#[test]
fn what_settings_write_outside_waits_for_the_gate_even_if_the_window_thinks_it_is_live() {
    let (rig, _, home) = beside_t3(|_| {});
    let engine = rig.app().engine().unwrap();
    let repo = home.path().join("trailhead");
    std::fs::create_dir(&repo).unwrap();
    let folder = repo.to_str().unwrap();
    let mac = Outside::Mac {
        lookups: None,
        root: DataRoot::new(home.path().join("data")).unwrap(),
        live: true,
        clock: Arc::new(SystemClock),
    };
    let trees = fixtures::trees();
    let names: Vec<_> = trees.iter().map(repos::Tree::name).collect();
    let out = &engine.services().unwrap().tools.out;
    let written = out.entries().len();
    let before = AgentCli::ALL.map(|cli| engine.ports().clis.status(cli));
    let held = [
        mac.set_tools(engine, AgentCli::Claude, true),
        mac.set_tools(engine, AgentCli::Codex, false),
        mac.set_clove(engine, true, folder),
        mac.sweep(engine, folder, &trees, false).map(|_| ()),
    ];
    let would_have = [
        "add Clawban's tools to T3 Code / Claude Code".to_owned(),
        "remove Clawban's tools from Codex".to_owned(),
        format!("add Clove to t3.json in {folder}"),
        format!("remove the worktrees {}", names.join(", ")),
    ];
    assert_eq!(held, would_have.map(|what| Err(Refused::dry_run(what))));
    let after = AgentCli::ALL.map(|cli| engine.ports().clis.status(cli));
    assert_eq!(after, before);
    assert!(!repo.join("t3.json").exists());
    assert_eq!(out.entries().len(), written + 4, "each is written down");
    assert_eq!(out.tally().sent, 0);
}

#[test]
fn a_theme_picked_in_t3_recolours_clawban_while_it_follows() {
    let (mut rig, paths, _home) = beside_t3(|_| {});
    apply(&mut rig, |s| s.appearance.theme = SYNC_THEME.to_owned());
    open_window(&mut rig);
    let desk = rig.app().engine().and_then(Engine::services).unwrap();
    desk.theme.look();
    assert_eq!(rig.app().theme().p, Palette::CLASSIC, "no T3 Code");
    assert_eq!(views::color_scheme(rig.app()), ColorScheme::Dark);
    assert!(!rig.app().has_both_appearances(SYNC_THEME));

    let mut pick = |id: &str| {
        let json = format!(r#"{{"defaultTheme":"{id}"}}"#);
        std::fs::write(&paths.settings, json).unwrap();
        let desk = rig.app().engine().and_then(Engine::services).unwrap();
        desk.theme.look();
        rig.update(|app, tx| app.changed(&Change::ThemeChanged, tx));
        let wanted = shell_palette(&rig, id);
        assert_eq!(rig.app().theme().p, wanted, "{id}");
    };
    pick("iris");
    pick("grove");
}

/// A theme's own colours, for the way the Mac is now.
fn shell_palette(rig: &Rig, id: &str) -> Palette {
    use crate::shell::state::{appearance, palette};
    let dark = rig.app().is_system_dark();
    palette(id, None, appearance(AppearanceMode::System, dark), dark)
}

#[test]
fn what_macos_draws_goes_with_the_theme() {
    let mut rig = Rig::new();
    let mut with = |theme: &str, mode| {
        apply(&mut rig, |s| {
            theme.clone_into(&mut s.appearance.theme);
            s.appearance.mode = mode;
        });
        views::color_scheme(rig.app())
    };
    assert_eq!(with("iris", AppearanceMode::Light), ColorScheme::Light);
    assert_eq!(with("iris", AppearanceMode::Dark), ColorScheme::Dark);
    assert_eq!(with("iris", AppearanceMode::System), ColorScheme::System);
    assert_eq!(with(CLASSIC_ID, AppearanceMode::Light), ColorScheme::Dark);
}

/// `SettingsFreezeTests`: 2 seconds for each change of the theme, with the window open. One of three goes has to keep to it
/// throughout. `cargo test --release -p clawban-mac blocks_the_window -- --ignored`
#[test]
#[ignore = "measures time, which a busy machine spoils"]
fn neither_opening_nor_a_new_theme_blocks_the_window() {
    const BUDGET: Duration = Duration::from_secs(2);
    let mut late = Vec::new();
    for _ in 0..3 {
        let took = open_and_recolour();
        println!("{took:.1?}");
        let slow: Vec<_> = (took.into_iter())
            .filter(|(_, took)| *took >= BUDGET)
            .collect();
        if slow.is_empty() {
            return;
        }
        late.push(slow);
    }
    panic!("over {BUDGET:?} in every go: {late:?}");
}

/// Opens the window, shows every page and picks each theme: what was done, and how long it took.
fn open_and_recolour() -> Vec<(String, Duration)> {
    let mut rig = Rig::new();
    let mut took = Vec::new();
    let mut time = |rig: &mut Rig, what: String, act: &mut dyn FnMut(&mut Rig)| {
        let start = SystemClock.instant();
        act(rig);
        took.push((what, SystemClock.instant() - start));
    };
    time(&mut rig, "opening".to_owned(), &mut open_window);
    for category in Category::ALL {
        time(&mut rig, format!("{category:?}"), &mut |rig| {
            show_category(rig, category);
        });
    }
    let changes = [
        ("iris", AppearanceMode::Light),
        ("iris", AppearanceMode::Dark),
        ("grove", AppearanceMode::Light),
        ("grove", AppearanceMode::Dark),
        (CLASSIC_ID, AppearanceMode::Dark),
    ];
    for (theme, mode) in changes {
        time(&mut rig, format!("{theme} {mode:?}"), &mut |rig| {
            rig.run(Command::Theme(theme.to_owned()));
            rig.run(Command::Appearance(mode));
        });
        let now = settings(&rig);
        assert_eq!(now.appearance.theme, theme);
        assert_eq!(now.appearance.mode, mode);
    }
    took
}

// Colours by status.

#[test]
fn all_role_colours_go_back_to_the_themes() {
    let mut rig = Rig::new();
    apply(&mut rig, |s| {
        let color = HexColor::parse("#2563EB").unwrap();
        s.appearance
            .role_colors
            .insert(RoleKey(ColumnRole::Todo), color);
    });
    open_window(&mut rig);
    press(&mut rig, "role-colors");
    press(&mut rig, "reset-role-colors");
    assert!(settings(&rig).appearance.role_colors.is_empty());
    assert!(!is_built(&rig, "reset-role-colors"));
}

// What reaches outside.

#[test]
fn nothing_outside_happens_without_live() {
    let acts: [(&str, &'static str, &str); 6] = [
        (
            "settings/integrations-not-connected",
            "linear-sign-in",
            "open Linear's sign-in page in your browser",
        ),
        (
            "settings/t3-not-connected",
            "connect-t3",
            "have T3 Code make Clawban a token",
        ),
        (
            "settings/t3",
            "disconnect-t3",
            "forget the token T3 Code gave Clawban",
        ),
        (
            "settings/rex",
            "install-hook-agy",
            "install Clawban's hooks in",
        ),
        (
            "settings/mcp",
            "register-claude",
            "add Clawban's tools to T3 Code / Claude Code",
        ),
        (
            "settings/updates",
            "beta-updates",
            "change which updates Clawban gets",
        ),
    ];
    for (scene, button, would_have) in acts {
        let mut rig = rig_at(scene);
        assert!(!rig.app().is_live());
        rig.update(|app, _| {
            let window = state(app);
            window.linear.result = None;
            window.t3.refused = None;
        });
        press(&mut rig, button);
        let said: Vec<_> = rig
            .rt
            .elements()
            .into_iter()
            .flat_map(|e| [e.text, e.label])
            .flatten()
            .collect();
        assert!(
            said.iter().any(|words| words.contains(would_have)),
            "{button}: {said:#?}"
        );
    }
    // Every other button about updates is held back too.
    for button in [
        "automatic-updates",
        "install-automatically",
        "check-updates",
        "install-update",
    ] {
        let mut rig = rig_at("settings/updates");
        press(&mut rig, button);
        assert!(is_built(&rig, "updates-refused"), "{button}");
    }
}

#[test]
fn a_waiting_update_says_whether_it_installs_by_itself() {
    let mut rig = rig_at("settings/updates");
    for (by_itself, says) in [(true, "It installs by itself"), (false, "It waits until")] {
        rig.update(|app, _| {
            let updater = state(app).system.updater.as_mut();
            updater.unwrap().installs_by_itself = by_itself;
        });
        let status = rig.rt.elements().into_iter();
        let mut status = status.filter(|e| e.key.as_deref() == Some("update-status"));
        let said = status.next().and_then(|e| e.text.or(e.label)).unwrap();
        assert!(said.starts_with(says), "{said}");
    }
}

#[test]
fn the_demos_mcp_button_says_what_it_would_do() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Mcp);
    press(&mut rig, "register-claude");
    let result = window(&rig).mcp.result.as_ref();
    let Some(Err(Refused::DryRun(notice))) = result else {
        panic!("not a dry run: {result:?}");
    };
    let would_have = "add Clawban's tools to T3 Code / Claude Code";
    assert_eq!(notice.would_have, would_have);
}

#[test]
fn a_key_is_saved_when_it_works_and_forgotten_when_asked() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Integrations);
    let has_key = |rig: &Rig| {
        let secrets = &rig.app().engine().unwrap().ports().secrets;
        secrets.read(SecretKey::LinearApiKey).unwrap().is_some()
    };
    rig.update(|app, tx| {
        state(app).linear.key_open = true;
        tx.focus("linear-key", false);
    });
    assert!(!has_key(&rig));
    type_in(&mut rig, "made-up");
    rig.key(Key::Enter, NONE);
    assert!(has_key(&rig));
    let result = window(&rig).linear.result.clone();
    assert_eq!(result.unwrap().unwrap(), "Connected as Robin Example");
    assert!(
        window(&rig).linear.key.text.is_empty(),
        "it isn't kept here"
    );
    press(&mut rig, "linear-remove-key");
    assert!(!has_key(&rig));
}

#[test]
fn a_file_of_keys_that_cant_be_read_can_only_be_tried_again() {
    let mut rig = rig_at("settings/integrations-unreadable");
    assert!(is_built(&rig, "unreadable"));
    for key in [
        "linear-sign-in",
        "linear-key",
        "linear-test",
        "grafana-test",
    ] {
        assert!(!is_built(&rig, key), "{key} would save over the file");
    }
    press(&mut rig, "read-again");
    assert!(!is_built(&rig, "unreadable"), "the demo's keys are fine");
}

// T3 Code and Rex.

#[test]
fn t3_is_folded_and_its_models_arent_missed_only_with_rex_alone() {
    assert!(!t3::is_folded(true, false));
    assert!(!t3::is_folded(true, true));
    assert!(t3::is_folded(false, true));
    assert!(!t3::is_folded(false, false));

    assert!(models::warns_of_none(false, true, false));
    assert!(models::warns_of_none(false, true, true));
    assert!(!models::warns_of_none(false, false, true));
    assert!(models::warns_of_none(false, false, false));
    assert!(!models::warns_of_none(true, true, true));
}

#[test]
fn rex_is_looked_at_only_while_it_is_on() {
    let mut rig = Rig::new();
    show_category(&mut rig, Category::Rex);
    assert!(window(&rig).rex.readiness.is_none(), "nothing was started");
    assert!(!window(&rig).rex.is_probing);
    press(&mut rig, "rex-optional");
    press(&mut rig, "rex-enabled");
    assert!(settings(&rig).rex.enabled);
    let found = window(&rig).rex.readiness.as_ref().unwrap();
    assert_eq!((found.agents.len(), found.hooks.len()), (3, 3));
    for title in ["1. Rex CLI", "2. Rex Server & Remote Control", "3. Clove"] {
        assert!(is_built(&rig, &format!("ready-{title}")), "{title}");
    }
    assert!(is_built(&rig, "cli-path-claude"));
    let trust = clawban_integrations::rex::hooks::TRUST_HINT;
    let elements = rig.rt.elements();
    let says = |e: &rune::ElementInfo| {
        e.text.as_deref() == Some(trust) || e.label.as_deref() == Some(trust)
    };
    assert!(elements.iter().any(says), "Codex' hooks aren't trusted yet");
    press(&mut rig, "rex-enabled");
    assert!(window(&rig).rex.readiness.is_none());
}

#[test]
fn a_repo_is_added_once_and_a_folder_without_one_says_so() {
    let mut rig = Rig::new();
    apply(&mut rig, |s| {
        s.rex.enabled = true;
        s.rex.local_repos = vec![LocalRepo {
            path: "/code/trailhead".to_owned(),
            title: "trailhead".to_owned(),
            default_branch: "main".to_owned(),
            uses_clove: false,
        }];
    });
    show_category(&mut rig, Category::Rex);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    rig.update(move |app, tx| rex::add_repo(app, &path, tx));
    assert!(matches!(
        window(&rig).rex.repo_refused,
        Some(Refused::Because(_))
    ));
    assert_eq!(settings(&rig).rex.local_repos.len(), 1);
    press(&mut rig, "remove-repo-/code/trailhead");
    assert!(settings(&rig).rex.local_repos.is_empty());
    assert!(is_built(&rig, "no-repos"));
}

#[test]
fn an_argument_is_one_token_and_none_that_a_launch_leaves_out() {
    let mut rig = rig_at("settings/rex");
    rig.update(|app, _| state(app).rex.args_open = true);
    let mut add = |words: &str| {
        let words = words.to_owned();
        rig.update(move |app, _| state(app).rex.new_arg = TextEdit::new(&words));
        press(&mut rig, "add-argument");
        window(&rig).rex.arg_warning.clone()
    };
    assert_eq!(add("--verbose"), None);
    assert!(add("--two words").unwrap().contains("one argument token"));
    assert!(add("--").unwrap().contains("separators"));
    let blocked = add("--dangerously-skip-permissions").unwrap();
    assert!(blocked.contains("will be stripped at launch"), "{blocked}");
    assert_eq!(settings(&rig).rex.arguments.claude, ["--verbose"]);
}

/// The demo keeps no tokens, so this is an engine that does.
fn with_tokens(folder: &std::path::Path) -> Engine {
    let root = DataRoot::new(folder.to_owned()).unwrap();
    let fakes = Fakes::at(SystemClock.now().into());
    let redactor = Arc::new(Redactor::default());
    let seed = Seed::fixed([1; 16]);
    let tokens = Tokens::open(&root, seed, redactor, fakes.clock.clone()).unwrap();
    let ports = Ports {
        tokens: Some(Arc::new(tokens)),
        ..fakes.ports()
    };
    let locked = LockedRoot::acquire(root).unwrap();
    let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
    Engine::with_seed(store, ports, Seed::fixed([2; 16])).unwrap()
}

#[test]
fn disconnecting_forgets_t3s_token_and_offers_to_connect_again() {
    let folder = tempfile::tempdir().unwrap();
    let engine = &with_tokens(folder.path());
    let mac = Outside::Mac {
        lookups: None,
        root: DataRoot::new(folder.path().to_owned()).unwrap(),
        live: false,
        clock: Arc::new(SystemClock),
    };
    let tokens = engine.tokens().unwrap();
    let secret = Redacted::new("sample-t3-token-123".to_owned());
    tokens.save(&secret).unwrap();
    assert!(mac.t3_facts(engine).has_token);
    mac.disconnect_t3(engine).unwrap();
    assert!(tokens.t3_token().unwrap().is_none());
    assert!(!mac.t3_facts(engine).has_token);

    let rig = rig_at("settings/t3-not-connected");
    assert!(is_built(&rig, "connect-t3") && !is_built(&rig, "disconnect-t3"));
    let rig = rig_at("settings/t3");
    assert!(is_built(&rig, "disconnect-t3") && !is_built(&rig, "connect-t3"));
}

#[test]
fn on_this_mac_hooks_and_tokens_are_only_touched_by_a_live_app() {
    let folder = tempfile::tempdir().unwrap();
    let demo = Rig::new();
    let mac = Outside::Mac {
        lookups: None,
        root: DataRoot::new(folder.path().join("data")).unwrap(),
        live: false,
        clock: demo.app().place.clock.clone(),
    };
    let engine = demo.app().engine().unwrap();
    let held = [
        mac.set_hook(engine, RexCli::Claude, true),
        mac.connect_t3(engine),
        mac.sign_in(engine).map(|_| ()),
        mac.set_clove(engine, true, "/code/trailhead"),
        mac.set_tools(engine, AgentCli::Codex, true),
        mac.sweep(engine, "/code/trailhead", &fixtures::trees(), false)
            .map(|_| ()),
        mac.icon("https://example.com/icon.png").map(|_| ()),
    ];
    for refused in held {
        assert!(matches!(refused, Err(Refused::DryRun(_))), "{refused:?}");
    }
}

#[test]
fn an_open_t3_page_looks_again_when_the_connection_changes() {
    let mut rig = Rig::new();
    open_window(&mut rig);
    show_category(&mut rig, Category::T3);
    let looks_again = |rig: &mut Rig| {
        rig.update(|app, tx| {
            state(app).t3 = t3::T3::default();
            app.changed(&Change::T3ConnectionChanged, tx);
        });
        let kept = rig.app().screens.get::<Window>().unwrap();
        kept.t3.facts.is_some()
    };
    assert!(looks_again(&mut rig));
    show_category(&mut rig, Category::Rex);
    assert!(!looks_again(&mut rig), "another page is on show");
}

// Every state.

#[test]
fn escape_closes_the_window() {
    let mut rig = Rig::new();
    open_window(&mut rig);
    rig.key(Key::Escape, NONE);
    assert!(rig.app().sheet.is_none());
}

#[test]
fn every_control_has_a_name_and_is_reached_with_tab() {
    for name in scenes_of("settings") {
        let scene = format!("settings/{name}");
        let mut rig = rig_at(&scene);
        check_keyboard(&mut rig, "sheet", &scene);
    }
}

#[test]
fn how_each_state_looks() {
    for name in scenes_of("settings") {
        golden("settings", name);
    }
}

/// Two names for one folder are one repo.
#[test]
fn a_repo_that_is_remembered_again_by_a_link_is_there_once() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    let (real, link) = (folder.join("kettle"), folder.join("link"));
    std::fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let repo = |path: &std::path::Path| LocalRepo {
        path: path.to_string_lossy().into_owned(),
        title: "kettle".to_owned(),
        default_branch: "main".to_owned(),
        uses_clove: false,
    };
    let mut rig = Rig::new();
    let first = repo(&real);
    apply(&mut rig, move |s| s.rex.local_repos = vec![first]);
    let again = repo(&link);
    rig.update(move |app, tx| app.remember_repo(again, tx));
    assert_eq!(settings(&rig).rex.local_repos, [repo(&link)]);
}
