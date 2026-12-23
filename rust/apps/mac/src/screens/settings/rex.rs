//! Rex Runtime: turning it on, what it needs, the repos boards can use, and how each CLI is started.

use std::path::Path;

use clawban_domain::agent_runtime::RexCli;
use clawban_integrations::rex::hooks::{HookStatus, TRUST_HINT};
use clawban_integrations::rex::models::allowed_args;
use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, Field, LoadingState, icons, mono_badge, rule};
use clawban_store::settings::local_repos::{LocalRepo, remove};
use clawban_store::settings::{RexArguments, RexClis, RexSettings};
use rune::{El, FileDialogOptions, TextEdit, Tx, col, el, row};

use super::catalog::Section;
use super::group::change;
use super::outside::{Outside, Refused};
use super::readiness::{Item, Readiness};
use super::services::short;
use super::{Shown, card, disclosure, form, look_up, state};
use crate::screens::board_settings::models::{CLIS, cli_id, cli_of};
use crate::shell::state::AppState;

#[derive(Default)]
pub(super) struct Rex {
    /// `None` while Rex is off, or until it was looked up.
    pub readiness: Option<Readiness>,
    pub is_probing: bool,
    /// Which look counts: the last one asked for.
    probe: u64,
    hook_busy: Option<RexCli>,
    pub hook_refused: Option<Refused>,
    is_listing_repos: bool,
    pub repo_refused: Option<Refused>,
    /// "Rex Runtime (optional)" is open.
    is_open: bool,
    pub args_open: bool,
    args_cli: Option<RexCli>,
    pub new_arg: TextEdit,
    pub arg_warning: Option<String>,
}

impl Rex {
    fn cli(&self) -> RexCli {
        self.args_cli.unwrap_or(RexCli::Claude)
    }
}

fn rex(app: &mut AppState) -> &mut Rex {
    &mut state(app).rex
}

/// Looks at what Rex needs. While Rex is off nothing is started: somebody who only uses T3 pays nothing for it.
pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let is_on = app.settings().rex.enabled;
    let outside = Outside::of(app);
    let rex = rex(app);
    rex.probe += 1;
    rex.is_probing = is_on;
    if !is_on {
        rex.readiness = None;
        return;
    }
    let probe = rex.probe;
    let done = move |app: &mut AppState, found: Readiness, _: &mut Tx| {
        let rex = self::rex(app);
        if rex.probe == probe {
            rex.readiness = Some(found);
            rex.is_probing = false;
        }
    };
    look_up(app, tx, move || outside.readiness(), done);
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let is_on = shown.settings.rex.enabled;
    let enable = form::toggle(
        theme,
        "rex-enabled",
        "Enable Rex Runtime",
        is_on,
        |app, tx| {
            change(app, tx, |g: &mut RexSettings| g.enabled = !g.enabled);
            load(app, tx);
        },
    );
    let mut rows = Vec::new();
    if is_on {
        rows.extend([enable, rule(theme)]);
        rows.extend(readiness(shown));
        rows.push(rule(theme));
        rows.extend(repos(shown));
        rows.push(rule(theme));
        rows.extend(defaults(shown, layer));
        rows.push(rule(theme));
        rows.extend(arguments(shown, layer));
    } else {
        let is_open = shown.state.rex.is_open;
        rows.push(disclosure(
            theme,
            ("rex-optional", "Rex Runtime (optional)"),
            is_open,
            None,
            |app, _| rex(app).is_open = !rex(app).is_open,
        ));
        if is_open {
            let words = "Run agents locally in Rex terminal panes using Claude Code, Codex, or Antigravity (agy). Off \
                         by default; existing T3 Code boards are unaffected.";
            rows.extend([enable, form::note(theme, words)]);
        }
    }
    card(shown, Section::Rex, None, rows)
}

fn heading(shown: &Shown<'_>, words: &str) -> El {
    let theme = shown.theme;
    theme
        .strong(words, TypeRole::Body, theme.p.text)
        .role("heading")
        .label(words)
}

fn small_heading(shown: &Shown<'_>, words: &str) -> El {
    let theme = shown.theme;
    let font = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    theme.styled(words, font, theme.p.text_dim)
}

fn headed(title: El, buttons: impl IntoIterator<Item = El>) -> El {
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(title)
        .child(el().grow(1.0).min_w(4.0))
        .children(buttons)
}

fn readiness(shown: &Shown<'_>) -> Vec<El> {
    let (theme, rex) = (shown.theme, &shown.state.rex);
    let refresh = Button::secondary("Refresh")
        .key("refresh-readiness")
        .help("Refresh Rex readiness checks")
        .busy(rex.is_probing)
        .disabled(rex.is_probing)
        .on_press(load);
    let mut rows = vec![headed(heading(shown, "Readiness"), [refresh.build(theme)])];
    let Some(found) = &rex.readiness else {
        let words = "Checking Rex CLI, server, Clove, CLIs, and hooks…";
        let checking = LoadingState::Spinner(words.to_owned()).build(theme);
        rows.extend(
            rex.is_probing
                .then(|| el().w_full().h(28.0).child(checking)),
        );
        return rows;
    };
    rows.push(item(shown, "1. Rex CLI", &found.cli));
    rows.push(item(shown, "2. Rex Server & Remote Control", &found.server));
    rows.push(item(shown, "3. Clove", &found.clove));
    let clis = found.agents.iter().map(|(cli, path)| {
        let (mark, color) = is_there(shown, path.is_some());
        let path = path.as_deref().unwrap_or("Not found");
        let path = theme.text(path, TypeRole::Mono, theme.p.text_dim);
        line(shown, (mark, color), cli.display_name())
            .key(format!("cli-path-{}", cli_id(Some(*cli))))
            .child(path.max_lines(1).truncate().shrink())
    });
    let codex = found.hooks.iter().find(|(cli, _)| *cli == RexCli::Codex);
    let trust = match codex.map(|(_, status)| status) {
        Some(Ok(HookStatus::Installed)) => {
            let mark = icons::named("checkmark.circle.fill");
            Some(form::marked(
                theme,
                mark,
                "Codex hooks trusted",
                theme.p.green,
            ))
        }
        Some(Ok(HookStatus::Untrusted)) => Some(form::trouble(theme, TRUST_HINT)),
        _ => None,
    };
    rows.push(
        col()
            .w_full()
            .gap(4.0)
            .child(small_heading(shown, "4. Coding CLIs"))
            .children(clis)
            .children(trust),
    );
    let hooks = found
        .hooks
        .iter()
        .map(|(cli, status)| hook(shown, *cli, status));
    let refused = rex.hook_refused.as_ref();
    let words = "Installs signed clawban-rex-hook entries for waiting/completion telemetry. Preserves existing hooks and \
                 writes a .clawban-rune.bak backup.";
    rows.push(
        col()
            .w_full()
            .gap(6.0)
            .child(small_heading(shown, "5. Signed Lifecycle Hooks"))
            .children(hooks)
            .children(refused.map(|why| form::refusal(theme, why).key("hook-refused")))
            .child(form::note(theme, words)),
    );
    rows
}

fn is_there(shown: &Shown<'_>, there: bool) -> (&'static str, ThemeColor) {
    if there {
        ("checkmark.circle.fill", shown.theme.p.green)
    } else {
        ("circle", shown.theme.p.text_faint)
    }
}

/// A small mark and a name, with room at the right.
fn line(shown: &Shown<'_>, (mark, color): (&'static str, ThemeColor), name: &str) -> El {
    let theme = shown.theme;
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .min_h(theme.t.control_height())
        .child(icons::glyph(theme, icons::named(mark), TypeRole::Meta, color).a11y_hidden())
        .child(
            theme
                .text(name, TypeRole::Body, theme.p.text)
                .shrink_by(0.0),
        )
        .child(el().grow(1.0).min_w(4.0))
}

fn item(shown: &Shown<'_>, title: &str, item: &Item) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let (mark, color, words) = match item {
        Item::Ok(words) => ("checkmark.circle.fill", p.green, words),
        Item::Warning(words) => ("exclamationmark.triangle.fill", p.amber_text, words),
        Item::Failing(words) => ("xmark.octagon.fill", p.red_text, words),
        Item::Optional(words) => ("info.circle", p.text_dim, words),
    };
    let said = form::marked(theme, icons::named(mark), words, color);
    row()
        .key(format!("ready-{title}"))
        .role("group")
        .label(format!("{title}: {words}"))
        .w_full()
        .items_start()
        .gap(12.0)
        .child(
            theme
                .text(title, TypeRole::Body, p.text_dim)
                .w(theme.t.scaled(210.0))
                .shrink_by(0.0),
        )
        .child(el().grow(1.0).min_w(0.0).child(said))
}

fn hook(shown: &Shown<'_>, cli: RexCli, status: &Result<HookStatus, String>) -> El {
    let theme = shown.theme;
    let name = cli.display_name();
    let busy = shown.state.rex.hook_busy;
    let (installs, removes) = match status {
        Ok(HookStatus::NotInstalled) => (Some("Install"), false),
        Ok(HookStatus::Outdated) => (Some("Repair"), true),
        Ok(HookStatus::Installed | HookStatus::Untrusted) => (None, true),
        Err(_) => (None, false),
    };
    let button = |label: &str, install: bool| {
        Button::secondary(label)
            .key(format!(
                "{}-hook-{}",
                label.to_lowercase(),
                cli_id(Some(cli))
            ))
            .help(format!("{label} {name} hooks"))
            .busy(busy == Some(cli))
            .disabled(busy.is_some())
            .on_press(move |app: &mut AppState, tx| set_hook(app, cli, install, tx))
            .build(theme)
    };
    let words = match status {
        Ok(HookStatus::Outdated) => Some("Outdated"),
        Ok(HookStatus::Untrusted) => Some("Not trusted yet"),
        _ => None,
    };
    let words = words.map(|words| theme.text(words, TypeRole::Meta, theme.p.amber_text));
    let mark = is_there(
        shown,
        matches!(status, Ok(HookStatus::Installed | HookStatus::Untrusted)),
    );
    let line = line(shown, mark, name)
        .children(words)
        .children(installs.map(|label| button(label, true)))
        .children(removes.then(|| button("Uninstall", false)));
    let why = status.as_ref().err().map(|why| form::trouble(theme, why));
    col().w_full().gap(4.0).child(line).children(why)
}

fn set_hook(app: &mut AppState, cli: RexCli, install: bool, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let rex = rex(app);
    rex.hook_busy = Some(cli);
    rex.hook_refused = None;
    let done = |app: &mut AppState, done: Result<(), Refused>, tx: &mut Tx| {
        let rex = self::rex(app);
        rex.hook_busy = None;
        rex.hook_refused = done.err();
        load(app, tx);
    };
    look_up(
        app,
        tx,
        move || outside.set_hook(&engine, cli, install),
        done,
    );
}

fn repos(shown: &Shown<'_>) -> Vec<El> {
    let (theme, rex) = (shown.theme, &shown.state.rex);
    let refresh = Button::secondary("Refresh Clove")
        .key("refresh-clove")
        .help("Refresh Clove repositories")
        .busy(rex.is_listing_repos)
        .disabled(rex.is_listing_repos)
        .on_press(refresh_clove);
    let add = Button::secondary("Add Repository…")
        .key("add-repo")
        .help("Add local git repository")
        .on_press(pick_repo);
    let title = heading(shown, "Local Repositories");
    let mut rows = vec![headed(title, [refresh.build(theme), add.build(theme)])];
    let repos = &shown.settings.rex.local_repos;
    if repos.is_empty() {
        let words = "No local repositories registered yet. Add a git repo here or directly in Board Settings.";
        rows.push(form::note(theme, words).key("no-repos"));
    }
    rows.extend(repos.iter().map(|repo| repo_row(shown, repo)));
    rows.extend(
        (rex.repo_refused.as_ref()).map(|why| form::refusal(theme, why).key("repo-refused")),
    );
    rows.push(form::note(
        theme,
        "Inspect and manually sweep clean git/Clove worktrees per board in Board Settings → Worktrees (protected by the \
         7-rule safety guard).",
    ));
    rows
}

fn repo_row(shown: &Shown<'_>, repo: &LocalRepo) -> El {
    let theme = shown.theme;
    let path = repo.path.clone();
    let remove_it = Button::icon(
        icons::named("trash"),
        format!("Remove repository {}", repo.title),
    )
    .key(format!("remove-repo-{}", repo.path))
    .tint(theme.p.red_text)
    .on_press(move |app: &mut AppState, tx| {
        change(app, tx, |g: &mut RexSettings| {
            remove(&mut g.local_repos, Path::new(&path));
        });
    });
    let with_clove = (repo.uses_clove).then(|| mono_badge(theme, "clove", Some(theme.p.accent)));
    let name = row()
        .center_y()
        .gap(6.0)
        .child(theme.text(&repo.title, TypeRole::Body, theme.p.text))
        .children(with_clove)
        .child(mono_badge(theme, &repo.default_branch, None));
    let path = theme.text(short(&repo.path), TypeRole::Mono, theme.p.text_dim);
    row()
        .key(format!("repo-{}", repo.path))
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(name)
                .child(path.max_lines(1).truncate()),
        )
        .child(remove_it.build(theme))
}

/// The window can be gone, or opened again, before the dialog is.
pub(super) fn pick_repo(app: &mut AppState, tx: &mut Tx) {
    let opened = state(app).ask();
    let options = FileDialogOptions {
        title: "Add Repository".to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_folder(
        options,
        move |app: &mut AppState, answer, tx| match answer {
            _ if !state(app).is_current(opened) => {}
            Ok(Some(folder)) => add_repo(app, &folder, tx),
            Ok(None) => {}
            Err(why) => rex(app).repo_refused = Some(Refused::because(why)),
        },
    );
}

pub(super) fn add_repo(app: &mut AppState, folder: &Path, tx: &mut Tx) {
    let (outside, folder) = (Outside::of(app), folder.to_owned());
    rex(app).repo_refused = None;
    let done = |app: &mut AppState, found: Result<LocalRepo, Refused>, tx: &mut Tx| match found {
        Ok(repo) => app.remember_repo(repo, tx),
        Err(why) => rex(app).repo_refused = Some(why),
    };
    look_up(app, tx, move || outside.local_repo(&folder), done);
}

fn refresh_clove(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let rex = rex(app);
    rex.is_listing_repos = true;
    rex.repo_refused = None;
    let done = |app: &mut AppState,
                found: Result<Vec<std::path::PathBuf>, Refused>,
                tx: &mut Tx| {
        let rex = self::rex(app);
        rex.is_listing_repos = false;
        match found {
            Ok(with_clove) => change(app, tx, |g: &mut RexSettings| {
                for repo in &mut g.local_repos {
                    repo.uses_clove = with_clove.iter().any(|path| *path == Path::new(&repo.path));
                }
            }),
            Err(why) => rex.repo_refused = Some(why),
        }
    };
    look_up(app, tx, move || outside.clove_repos(), done);
}

fn defaults(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    type Role = fn(&mut RexClis) -> &mut RexCli;
    let theme = shown.theme;
    let clis = &shown.settings.rex.default_cli;
    let roles: [(&str, RexCli, Role); 3] = [
        ("Card", clis.card, |g| &mut g.card),
        ("Captain", clis.captain, |g| &mut g.captain),
        ("Minion", clis.minion, |g| &mut g.minion),
    ];
    let mut rows = vec![heading(shown, "Default Rex CLIs (all Rex boards)")];
    for (label, cli, role) in roles {
        let key = format!("rex-default-{label}");
        let name = format!("Default Rex CLI for {label}");
        let menu = cli_menu(&key, &name, cli);
        let menu = menu.build(shown.app, theme, layer, move |app, id, tx| {
            if let Some(cli) = cli_of(id) {
                change(app, tx, |g: &mut RexSettings| {
                    *role(&mut g.default_cli) = cli
                });
            }
        });
        rows.push(form::labelled(theme, label, menu));
    }
    rows.push(form::note(
        theme,
        "Used when a Rex board leaves a role on Use Settings. Individual boards can override each role in Board \
         Settings.",
    ));
    rows
}

fn cli_menu<'a>(key: &'a str, label: &'a str, cli: RexCli) -> form::Menu<'a> {
    form::Menu {
        key,
        label,
        options: CLIS
            .map(|(cli, id)| (id.to_owned(), cli.display_name().to_owned()))
            .into(),
        current: cli_id(Some(cli)),
        width: 180.0,
        enabled: true,
    }
}

const fn args(all: &RexArguments, cli: RexCli) -> &Vec<String> {
    match cli {
        RexCli::Claude => &all.claude,
        RexCli::Codex => &all.codex,
        RexCli::Agy => &all.agy,
    }
}

const fn args_mut(all: &mut RexArguments, cli: RexCli) -> &mut Vec<String> {
    match cli {
        RexCli::Claude => &mut all.claude,
        RexCli::Codex => &mut all.codex,
        RexCli::Agy => &mut all.agy,
    }
}

fn arguments(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, rex) = (shown.theme, &shown.state.rex);
    let mut rows = vec![disclosure(
        theme,
        ("rex-arguments", "Custom CLI Arguments (Advanced)"),
        rex.args_open,
        None,
        |app, _| self::rex(app).args_open = !self::rex(app).args_open,
    )];
    if !rex.args_open {
        return rows;
    }
    let cli = rex.cli();
    let menu = cli_menu("arguments-cli", "CLI for custom arguments", cli);
    let menu = menu.build(shown.app, theme, layer, |app, id, _| {
        let rex = self::rex(app);
        rex.args_cli = cli_of(id);
        rex.new_arg = TextEdit::new("");
        rex.arg_warning = None;
    });
    rows.push(form::labelled(theme, "CLI", menu));
    let tokens = args(&shown.settings.rex.arguments, cli);
    if tokens.is_empty() {
        let words = format!("No custom arguments set for {}.", cli.display_name());
        rows.push(form::note(theme, words).key("no-arguments"));
    }
    rows.extend(tokens.iter().enumerate().map(|(at, token)| {
        let remove = Button::icon(icons::named("minus"), format!("Remove argument {token}"))
            .key(format!("remove-argument-{at}"))
            .on_press(move |app: &mut AppState, tx| remove_arg(app, cli, at, tx));
        row()
            .key(format!("argument-{at}"))
            .w_full()
            .center_y()
            .child(mono_badge(theme, token, None))
            .child(el().grow(1.0))
            .child(remove.build(theme))
    }));
    let field = Field::new("New custom argument token", &rex.new_arg)
        .placeholder("Single argv token (e.g. --verbose)")
        .role(TypeRole::Mono)
        .key("new-argument")
        .on_edit(|app: &mut AppState| &mut self::rex(app).new_arg)
        .on_submit(add_arg);
    let add = Button::secondary("Add")
        .key("add-argument")
        .disabled(rex.new_arg.text.trim().is_empty())
        .on_press(add_arg);
    rows.push(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(el().grow(1.0).min_w(0.0).child(field.build(theme)))
            .child(add.build(theme)),
    );
    rows.extend(
        (rex.arg_warning.as_ref()).map(|why| form::trouble(theme, why).key("argument-warning")),
    );
    rows.push(form::note(
        theme,
        "Stored as individual argv tokens (never passed through a shell). Dangerous permission-bypass flags are \
         automatically stripped at launch.",
    ));
    rows
}

fn stripped(what: &str) -> String {
    format!(
        "\"{what}\" is on Clawban's blocked permission-bypass list and will be stripped at launch."
    )
}

/// What is wrong with the arguments as they are: the first that a launch would leave out.
pub(super) fn blocked(args: &[String], cli: RexCli) -> Option<String> {
    let is_kept = |some: &[String]| allowed_args(some, cli).len() == some.len();
    (0..args.len()).find_map(|at| {
        let alone = &args[at..=at];
        if !is_kept(alone) {
            return Some(stripped(&args[at]));
        }
        let pair = args.get(at..at + 2)?;
        // The second may be blocked by itself, which its own turn says.
        (!is_kept(pair) && is_kept(&pair[1..])).then(|| stripped(&pair.join(" ")))
    })
}

/// Why `token` can't be added after `before`.
pub(super) fn refused_arg(before: &[String], token: &str, cli: RexCli) -> Option<String> {
    if token.contains(char::is_whitespace) {
        return Some("Enter one argument token at a time (without spaces).".to_owned());
    }
    if token == "--" || token.contains(['\0', '\n', '\r']) {
        let words = "Control characters and bare `--` separators are not allowed.";
        return Some(words.to_owned());
    }
    let after: Vec<_> = before
        .last()
        .into_iter()
        .cloned()
        .chain([token.to_owned()])
        .collect();
    blocked(&after, cli)
}

fn add_arg(app: &mut AppState, tx: &mut Tx) {
    let settings = app.settings();
    let rex = rex(app);
    let (cli, token) = (rex.cli(), rex.new_arg.text.trim().to_owned());
    if token.is_empty() {
        return;
    }
    rex.arg_warning = refused_arg(args(&settings.rex.arguments, cli), &token, cli);
    if rex.arg_warning.is_some() {
        return;
    }
    rex.new_arg = TextEdit::new("");
    change(app, tx, |g: &mut RexSettings| {
        args_mut(&mut g.arguments, cli).push(token)
    });
}

fn remove_arg(app: &mut AppState, cli: RexCli, at: usize, tx: &mut Tx) {
    change(app, tx, |g: &mut RexSettings| {
        let args = args_mut(&mut g.arguments, cli);
        if at < args.len() {
            args.remove(at);
        }
    });
    // Two that were apart may be next to each other now.
    let settings = app.settings();
    rex(app).arg_warning = blocked(args(&settings.rex.arguments, cli), cli);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::settings::fresh;
    use crate::shell::command::Command;
    use crate::shell::route::About;
    use crate::testing::Rig;

    /// A dialog that ends when the window was opened again says nothing there.
    #[test]
    fn a_dialog_that_fails_says_so_only_in_the_window_that_asked() {
        for is_reopened in [false, true] {
            let mut rig = Rig::new();
            rig.run(Command::Settings(None));
            // While one dialog is open, asking for another fails.
            rig.update(pick_repo);
            rig.update(|app, tx| {
                pick_repo(app, tx);
                if is_reopened {
                    let asked = state(app).ask();
                    let again = fresh(app, About::Nothing, asked);
                    *state(app) = again;
                }
            });
            let mut says_so = false;
            rig.update(|app, _| says_so = rex(app).repo_refused.is_some());
            assert_eq!(says_so, !is_reopened);
        }
    }
}
