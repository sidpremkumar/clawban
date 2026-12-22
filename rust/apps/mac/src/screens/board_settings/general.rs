//! How a board looks, what kind it is, and what its captain is told.

use std::path::PathBuf;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_integrations::http::status::Service;
use clawban_integrations::linear::model::Project;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{
    BoardIcon, Button, Field, board_icon, counted, icons, mono_badge, segmented,
};
use rune::{El, FileDialogOptions, SurfaceFit, TextEdit, Tx, col, el, row};

use super::draft::{IconKind, Kind, emoji};
use super::{Sheet, divider, open_settings, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::shell::views;

pub(super) fn card(sheet: &Sheet<'_>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let placeholder = match draft.kind {
        Kind::Personal => "Chores",
        _ => "Project name",
    };
    let name = Field::new("Board name", &draft.name)
        .placeholder(placeholder)
        .key("board-name")
        .on_edit(|app: &mut AppState| &mut state(app).draft.name)
        .on_submit(super::save::save)
        .build(theme);
    let mut rows = vec![
        form::titled(theme, "Name", name),
        divider(theme),
        icon(sheet),
    ];
    if draft.is_new() {
        rows.extend([divider(theme), kind(theme, draft.kind)]);
        rows.push(form::note(
            theme,
            match draft.kind {
                Kind::Personal => {
                    "Lives only on this Mac. Good for chores and odds and ends."
                }
                Kind::DueDay => {
                    "A personal board filled with the open Linear tickets assigned to you that are due on a day."
                }
                Kind::Linear => {
                    "Mirrors a Linear team (optionally one project). Columns are the team's workflow states; edits \
                     sync both ways."
                }
            },
        ));
    }
    form::card(theme, "General", None, rows)
}

fn kind(theme: &Theme, shown: Kind) -> El {
    const KINDS: [Kind; 3] = [Kind::Personal, Kind::Linear, Kind::DueDay];
    let selected = KINDS.iter().position(|kind| *kind == shown);
    let pick = |app: &mut AppState, index: usize, tx: &mut Tx| {
        let draft = &mut state(app).draft;
        draft.kind = KINDS[index];
        draft.suggest();
        if draft.kind == Kind::Linear {
            load_teams(app, tx);
        }
    };
    let choices = ["Personal", "Linear", "Due Day"];
    let control = segmented(theme, "Type", &choices, selected.unwrap_or(0), pick);
    form::labelled(theme, "Type", control)
}

// The icon.

fn icon(sheet: &Sheet<'_>) -> El {
    const KINDS: [IconKind; 3] = [IconKind::Symbol, IconKind::Emoji, IconKind::Image];
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let selected = KINDS.iter().position(|kind| *kind == draft.icon);
    let pick = |app: &mut AppState, index: usize, _: &mut Tx| {
        state(app).draft.icon = KINDS[index];
    };
    let choices = ["Symbol", "Emoji", "Image"];
    let control = segmented(theme, "Icon type", &choices, selected.unwrap_or(0), pick);
    let head = row()
        .center_y()
        .gap(10.0)
        .child(preview(sheet))
        .child(control);
    let picker = match draft.icon {
        IconKind::Symbol => symbols(theme, &draft.symbol),
        IconKind::Emoji => emoji_field(theme, &draft.emoji),
        IconKind::Image => picture_field(sheet),
    };
    row()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(
            theme
                .text("Icon", TypeRole::Body, theme.p.text_dim)
                .pt(8.0)
                .shrink_by(0.0),
        )
        .child(el().grow(1.0).min_w(8.0))
        .child(
            col()
                .w(theme.t.scaled(380.0))
                .shrink()
                .min_w(0.0)
                .gap(8.0)
                .child(head)
                .child(picker),
        )
}

fn preview(sheet: &Sheet<'_>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let typed = emoji(&draft.emoji.text);
    let picture = sheet.state.pictures.shown.as_ref();
    let what = match (draft.icon, &typed, picture) {
        (IconKind::Emoji, Some(emoji), _) => BoardIcon::Emoji(emoji),
        (IconKind::Image, _, Some(image)) => {
            let pixels = el().pixels_fit(image.pixels(), SurfaceFit::Fit);
            BoardIcon::Picture(pixels.radius(radius::SM))
        }
        _ => BoardIcon::Symbol(&draft.symbol),
    };
    let side = theme.t.scaled(36.0);
    el().size(side, side)
        .shrink_by(0.0)
        .center()
        .radius(radius::LG)
        .fill(theme.p.canvas.color())
        .border(1.0, theme.p.hairline.color())
        .child(board_icon(theme, what, theme.t.scaled(24.0), theme.p.text))
}

fn symbols(theme: &Theme, chosen: &str) -> El {
    let p = &theme.p;
    let clear = p.selection_fill.with_alpha(0.0);
    let side = theme.t.scaled(26.0);
    let all = icons::BOARD_SYMBOLS.iter().map(|symbol| {
        let is_on = *symbol == chosen;
        let (ink, fill, border) = if is_on {
            (p.text, p.selection_fill, p.selection_border)
        } else {
            (p.text_dim, clear, clear)
        };
        let face = el()
            .key(format!("symbol-{symbol}"))
            .size(side, side)
            .shrink_by(0.0)
            .center()
            .radius(radius::MD)
            .fill(fill.color())
            .border(1.0, border.color())
            .role("button")
            .label(symbol.replace('.', " "))
            .checked(is_on)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                (*symbol).clone_into(&mut state(app).draft.symbol);
            })
            .child(icons::glyph(
                theme,
                icons::named(symbol),
                TypeRole::Body,
                ink,
            ));
        views::ring(theme, face)
    });
    row()
        .key("symbols")
        .role("group")
        .label("Symbols")
        .w_full()
        .py(2.0)
        .scroll_x()
        .child(row().gap(4.0).children(all))
}

fn emoji_field(theme: &Theme, edit: &TextEdit) -> El {
    let isnt_one = !edit.text.is_empty() && emoji(&edit.text).is_none();
    let field = Field::new("Emoji", edit)
        .key("board-emoji")
        .invalid(isnt_one)
        .on_edit(|app: &mut AppState| &mut state(app).draft.emoji)
        .build(theme);
    let words = if isnt_one {
        form::said(theme, "Not an emoji", theme.p.red_text)
    } else {
        form::note(theme, "Press ⌃⌘Space for Emoji & Symbols.")
    };
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(el().w(theme.t.scaled(56.0)).shrink_by(0.0).child(field))
        .child(col().grow(1.0).min_w(0.0).child(words))
}

fn picture_field(sheet: &Sheet<'_>) -> El {
    let (theme, draft, pictures) = (sheet.theme, &sheet.state.draft, &sheet.state.pictures);
    let url = Field::new("Image address", &draft.picture_url)
        .placeholder("https://…")
        .role(TypeRole::Mono)
        .key("board-picture-url")
        .on_edit(|app: &mut AppState| &mut state(app).draft.picture_url)
        .on_submit(fetch_picture)
        .build(theme);
    let fetch = Button::secondary("Fetch")
        .key("fetch-picture")
        .busy(pictures.loading)
        .disabled(draft.picture_url.text.trim().is_empty())
        .on_press(fetch_picture)
        .build(theme);
    let choose = Button::secondary("Choose Image…")
        .key("choose-picture")
        .on_press(choose_picture)
        .build(theme);
    let words = pictures.error.as_ref().map_or_else(
        || {
            let formats = "PNG, JPEG, GIF or WebP up to 5 MB. GIFs animate.";
            form::note(theme, formats)
        },
        |why| form::refusal(theme, why),
    );
    col()
        .w_full()
        .gap(6.0)
        .child(row().child(choose))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(el().grow(1.0).min_w(0.0).child(url))
                .child(fetch),
        )
        .child(words)
}

/// The sheet can be gone, or open for another board, before the dialog is.
pub(super) fn choose_picture(app: &mut AppState, tx: &mut Tx) {
    let opened = state(app).ask();
    let kinds = ["png", "jpg", "jpeg", "gif", "webp"];
    let options = FileDialogOptions {
        title: "Choose an image for the board".to_owned(),
        filters: vec![("Images".to_owned(), kinds.map(str::to_owned).to_vec())],
        ..FileDialogOptions::default()
    };
    tx.open_file(
        options,
        move |app: &mut AppState, answer, tx| match answer {
            _ if !state(app).is_current(opened) => {}
            Ok(Some(file)) => read_picture(app, file, tx),
            Ok(None) => {}
            Err(why) => state(app).pictures.error = Some(Refused::because(why)),
        },
    );
}

pub(super) fn read_picture(app: &mut AppState, file: PathBuf, tx: &mut Tx) {
    get_picture(app, move || Outside::icon_file(&file), tx);
}

fn fetch_picture(app: &mut AppState, tx: &mut Tx) {
    let url = state(app).draft.picture_url.text.trim().to_owned();
    if url.is_empty() || state(app).pictures.loading {
        return;
    }
    let outside = Outside::of(app);
    get_picture(app, move || outside.icon(&url), tx);
}

fn get_picture(
    app: &mut AppState,
    get: impl FnOnce() -> Result<Vec<u8>, Refused> + Send + 'static,
    tx: &mut Tx,
) {
    let settings = state(app);
    settings.pictures.loading = true;
    settings.pictures.error = None;
    let asked = settings.ask();
    app.in_background(get, move |app, got, _| take_picture(app, asked, got), tx);
}

pub(super) fn take_picture(app: &mut AppState, asked: u64, got: Result<Vec<u8>, Refused>) {
    let handle = app.handle.clone();
    let state = state(app);
    if !state.is_current(asked) {
        return;
    }
    state.pictures.loading = false;
    match got {
        Ok(bytes) => {
            state.pictures.show(bytes.clone(), handle);
            state.draft.new_picture = Some(bytes);
        }
        Err(why) => state.pictures.error = Some(why),
    }
}

/// Reads the picture the board has.
pub(super) fn load_picture(app: &mut AppState, tx: &mut Tx) {
    let Some(name) = state(app).draft.picture.clone() else {
        return;
    };
    let Some(files) = app.engine().map(|engine| engine.files().clone()) else {
        return;
    };
    let asked = state(app).ask();
    let read = move || {
        let file = files.icon_path(&name).map_err(Refused::because)?;
        std::fs::read(file).map_err(Refused::because)
    };
    app.in_background(
        read,
        move |app, bytes, _| {
            let handle = app.handle.clone();
            let state = state(app);
            if !state.is_current(asked) || state.draft.new_picture.is_some() {
                return;
            }
            match bytes {
                Ok(bytes) => state.pictures.show(bytes, handle),
                Err(why) => state.pictures.error = Some(why),
            }
        },
        tx,
    );
}

// Linear.

/// Linear has to be connected first, in Settings.
fn connect(sheet: &Sheet<'_>) -> Option<El> {
    let theme = sheet.theme;
    let words = match &sheet.state.linear.connected {
        Some(Ok(false)) => "Connect Linear in Settings first.",
        Some(Err(why)) => return Some(form::refusal(theme, why)),
        _ => return None,
    };
    let open = Button::secondary("Open Settings…")
        .key("connect-linear")
        .on_press(|app: &mut AppState, tx| {
            app.run(Command::Settings(Some(Service::Linear)), tx);
        });
    Some(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(theme.text(words, TypeRole::Body, theme.p.amber_text))
            .child(el().grow(1.0))
            .child(open.build(theme)),
    )
}

pub(super) fn load_teams(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let settings = state(app);
    if settings.linear.loading || !settings.linear.teams.is_empty() {
        return;
    }
    if !settings.linear.is_connected() {
        return;
    }
    settings.linear.loading = true;
    settings.linear.error = None;
    let asked = settings.ask();
    app.in_background(
        move || outside.teams(),
        move |app, teams, tx| {
            let state = state(app);
            if !state.is_current(asked) {
                return;
            }
            state.linear.loading = false;
            match teams {
                Ok(teams) => state.linear.teams = teams,
                Err(why) => state.linear.error = Some(why),
            }
            let suggested = state.prefill().map(|prefill| prefill.team.clone());
            if let Some(team) = suggested.filter(|_| state.draft.team.is_none()) {
                choose_team(app, team.as_str(), tx);
            }
        },
        tx,
    );
}

fn choose_team(app: &mut AppState, id: &str, tx: &mut Tx) {
    let outside = Outside::of(app);
    let settings = state(app);
    settings.draft.project = None;
    settings.linear.projects.clear();
    let team = settings.linear.teams.iter().find(|t| t.id.as_str() == id);
    let Some(team) = team.cloned() else {
        settings.draft.team = None;
        return;
    };
    if settings.draft.name.text.is_empty() {
        settings.draft.name = TextEdit::new(&team.name);
    }
    settings.draft.team = Some(team.id.clone());
    let suggested = settings.prefill().filter(|own| own.team == team.id);
    let suggested = suggested.map(|own| Project {
        id: own.project.clone(),
        name: own.name.clone(),
        state: None,
    });
    settings.draft.project = suggested.as_ref().map(|own| own.id.clone());
    settings.linear.projects = suggested.iter().cloned().collect();
    settings.linear.loading = true;
    settings.linear.error = None;
    let asked = settings.ask();
    let of = team.id.clone();
    app.in_background(
        move || outside.projects(&team.id),
        move |app, projects, _| {
            let state = state(app);
            if !state.is_current(asked) || state.draft.team.as_ref() != Some(&of) {
                return;
            }
            state.linear.loading = false;
            match projects {
                Ok(mut projects) => {
                    // Linear lists only so many: the suggested one stays, even when it is past those.
                    let is_missing = |own: &Project| projects.iter().all(|p| p.id != own.id);
                    if let Some(own) = suggested.filter(is_missing) {
                        projects.insert(0, own);
                    }
                    state.linear.projects = projects;
                }
                Err(why) => state.linear.error = Some(why),
            }
        },
        tx,
    );
}

pub(super) fn linear(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> El {
    const ALL: &str = "All issues in the team";
    let (theme, state) = (sheet.theme, sheet.state);
    let link = sheet.board.and_then(|board| board.linear.as_ref());
    if let Some(link) = link {
        let team = theme.strong(&link.team_name, TypeRole::Body, theme.p.text);
        let project = link.project_name.as_deref().unwrap_or(ALL);
        let project = theme.text(project, TypeRole::Body, theme.p.text_dim);
        let failed = link.last_sync_error.as_deref();
        let rows = [
            form::labelled(theme, "Team", team),
            form::labelled(theme, "Project", project),
        ];
        let rows = rows.into_iter().chain(connect(sheet));
        let rows = rows.chain(failed.map(|why| form::trouble(theme, why)));
        return form::card(theme, "Linear", None, rows);
    }
    if let Some(connect) = connect(sheet) {
        return form::card(theme, "Linear", None, [connect]);
    }
    let linear = &state.linear;
    let mut teams = vec![(String::new(), "Choose…".to_owned())];
    let team = linear.teams.iter();
    teams.extend(team.map(|t| (t.id.to_string(), format!("{} ({})", t.name, t.key))));
    let chosen = state.draft.team.as_ref();
    let team = form::Menu {
        key: "linear-team",
        label: "Team",
        options: teams,
        current: chosen.map_or("", |id| id.as_str()),
        width: 260.0,
        enabled: !linear.teams.is_empty(),
    };
    let mut projects = vec![(String::new(), ALL.to_owned())];
    projects.extend(
        linear
            .projects
            .iter()
            .map(|p| (p.id.to_string(), p.name.clone())),
    );
    let project = form::Menu {
        key: "linear-project",
        label: "Project",
        options: projects,
        current: state.draft.project.as_ref().map_or("", |id| id.as_str()),
        width: 260.0,
        enabled: chosen.is_some(),
    };
    let choose_project = |app: &mut AppState, id: &str, _: &mut Tx| {
        self::state(app).draft.project = (!id.is_empty()).then(|| id.into());
    };
    let team = team.build(sheet.app, theme, layer, choose_team);
    let project = project.build(sheet.app, theme, layer, choose_project);
    let mut rows = vec![
        form::on_new("teams", load_teams),
        form::labelled(theme, "Team", team),
        form::labelled(theme, "Project", project),
    ];
    rows.extend(linear.loading.then(|| form::note(theme, "Asking Linear…")));
    rows.extend(linear.error.as_ref().map(|why| form::refusal(theme, why)));
    let words =
        "The board shows this team's issues. Pick a project to only show that project's issues.";
    rows.push(form::note(theme, words));
    form::card(theme, "Linear", None, rows)
}

pub(super) fn due_day(sheet: &Sheet<'_>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let is_day = draft.day().is_some();
    let day = Field::new("Due on", &draft.day)
        .placeholder("2026-12-31")
        .role(TypeRole::Mono)
        .key("due-day")
        .invalid(!is_day)
        .on_edit(|app: &mut AppState| &mut state(app).draft.day)
        .build(theme);
    let day = el().w(theme.t.scaled(120.0)).child(day);
    let area = form::area(
        theme,
        ("due-instructions", "Captain instructions (optional)"),
        &draft.day_instructions,
        4,
        |app| &mut state(app).draft.day_instructions,
    );
    let words = if sheet.shows_rex {
        "With instructions and an agent workspace below, a captain starts on the board. Leave it off to inherit the \
         last Due Today (or Misc) board's."
    } else {
        "With instructions and a T3 project below, a captain starts on the board. Leave the project off to inherit \
         the last Due Today (or Misc) board's."
    };
    let overdue = draft.overdue;
    let flip = move |app: &mut AppState, _: &mut Tx| state(app).draft.overdue = !overdue;
    let mut rows = Vec::from_iter(connect(sheet));
    rows.extend([
        form::on_new(&format!("day-{}", draft.day.text), |app, _| {
            state(app).draft.suggest();
        }),
        form::labelled(theme, "Due on", day),
    ]);
    if !is_day {
        rows.push(form::said(
            theme,
            "Write the day as year-month-day, like 2026-12-31.",
            theme.p.red_text,
        ));
    }
    rows.extend([
        form::toggle(
            theme,
            "due-overdue",
            "Include overdue tickets",
            overdue,
            flip,
        ),
        form::titled(theme, "Captain instructions (optional)", area),
        form::note(theme, words),
    ]);
    form::card(theme, "Due tickets", None, rows)
}

// Reviews and the captain.

pub(super) fn review(sheet: &Sheet<'_>) -> El {
    let theme = sheet.theme;
    let on = sheet.state.draft.is_review;
    let words = if on {
        "The board opens on a queue of GitHub PRs (the ones you're asked to review and the ones you wrote) with their \
         description, CI, files and comments, and a chat about the open one. Your cards stay under Cards in the \
         toolbar."
    } else {
        "Turn this on to use the board as a code review inbox. Works on a new board or an existing one."
    };
    let flip = move |app: &mut AppState, _: &mut Tx| state(app).draft.is_review = !on;
    let label = "Review pull requests on this board";
    let rows = [
        form::toggle(theme, "review-board", label, on, flip),
        form::note(theme, words),
    ];
    form::card(theme, "Pull request review", None, rows)
}

/// Whether a new Linear board gets its crew with it.
pub(super) fn new_captain(sheet: &Sheet<'_>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let (has_agents, on) = (draft.agents.on, draft.starts_captain);
    let words = match (has_agents, sheet.shows_rex, draft.agents.runtime) {
        (true, true, RuntimeKind::Rex) => {
            "Starts a captain you talk to and a minion that runs the board, in the Rex repo above."
        }
        (true, ..) => {
            "Starts a captain you talk to and a minion that runs the board, in the T3 project above."
        }
        (false, true, _) => "Hand cards to a coding agent workspace above to start a captain.",
        (false, false, _) => "Hand cards to a T3 Code project above to start a captain.",
    };
    let label = ("start-captain", "Start a captain on the new board");
    let flip = move |app: &mut AppState, _: &mut Tx| state(app).draft.starts_captain = !on;
    let rows = [
        form::toggle_if(theme, label, on, has_agents, flip),
        form::note(theme, words),
    ];
    form::card(theme, "Captain", None, rows)
}

pub(super) fn captain(sheet: &Sheet<'_>) -> El {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let captain = sheet.board.and_then(|board| board.captain.as_ref());
    let thread: Option<&CoordinatorThread> = captain.map(|captain| &captain.thread);
    let pane = thread.and_then(|thread| thread.rex.as_ref());
    let label = if pane.is_some() { "Pane" } else { "Thread" };
    let id = match (thread, pane) {
        (_, Some(pane)) => pane.block_id.to_string(),
        (Some(thread), None) => thread.thread_id.to_string(),
        (None, None) => "None".to_owned(),
    };
    let on = draft.notifies_captain;
    let words = match (thread, sheet.shows_rex) {
        (Some(_), _) => {
            "Tells the captain when a card's agent needs input, opens or merges a PR, finishes, or fails."
        }
        (None, true) => {
            "A Rex pane or T3 thread becomes the captain when it creates the board or calls clawban_set_mate."
        }
        (None, false) => {
            "A T3 thread becomes the captain when it creates the board or calls clawban_set_mate."
        }
    };
    let flip = move |app: &mut AppState, _: &mut Tx| state(app).draft.notifies_captain = !on;
    let tells = "Send agent updates to the captain";
    let area = form::area(
        theme,
        (
            "captain-instructions",
            "Instructions for this board's captain",
        ),
        &draft.instructions,
        4,
        |app| &mut state(app).draft.instructions,
    );
    let rows = [
        form::labelled(theme, label, mono_badge(theme, id, None)),
        form::toggle_if(theme, ("notify-captain", tells), on, thread.is_some(), flip),
        form::note(theme, words),
        divider(theme),
        form::titled(theme, "Instructions for this board's captain", area),
        form::note(
            theme,
            "Added to the global instructions in Settings. The captain re-reads them with every status check, so \
             edits reach a running captain.",
        ),
    ];
    let title = if pane.is_some() {
        "Captain"
    } else {
        "Captain thread"
    };
    form::card(theme, title, None, rows)
}

/// What a board shares with all the others, so it isn't looked for here in vain.
pub(super) fn elsewhere(sheet: &Sheet<'_>) -> El {
    let (theme, settings) = (sheet.theme, sheet.app.settings());
    let most = settings.missions.max_parallel_stages;
    let most = if most == 0 {
        "2 (standard)".to_owned()
    } else {
        most.to_string()
    };
    let own = sheet.board.and_then(|board| board.review.as_ref());
    let own = own.and_then(|review| review.actions.as_ref()).map(Vec::len);
    let all = settings.review.actions.as_ref().map(Vec::len);
    let actions = match all.or(own) {
        None | Some(0) => "None".to_owned(),
        Some(count) => counted(count, "action"),
    };
    let value = |words: String| theme.text(words, TypeRole::Body, theme.p.text);
    let rows = [
        form::labelled(theme, "Mission stages at the same time", value(most)),
        form::labelled(theme, "Review actions", value(actions)),
        row()
            .w_full()
            .child(open_settings("open-settings").build(theme)),
    ];
    let words = "These are the same for every board, so they are in Settings.";
    form::card(theme, "Missions and review actions", Some(words), rows)
}
