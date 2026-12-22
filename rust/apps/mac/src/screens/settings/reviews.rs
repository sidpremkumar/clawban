//! Pull request reviews: how the merge button merges, the bots whose open threads are flagged, and the user's own buttons.

use clawban_domain::pr::action::{Context, expand};
use clawban_domain::pr::ids::PrId;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, Field, icons, rule};
use clawban_store::settings::{MergeMethod, ReviewAction, ReviewSettings};
use rune::{El, TextEdit, Tx, col, el, row};

use super::catalog::Section;
use super::group::change;
use super::{Shown, card, form, state, texts};
use crate::shell::state::AppState;

const METHODS: [(&str, MergeMethod, &str); 3] = [
    ("squash", MergeMethod::Squash, "Squash and merge"),
    ("merge", MergeMethod::Merge, "Create a merge commit"),
    ("rebase", MergeMethod::Rebase, "Rebase and merge"),
];

/// The bots there is a button for, by login.
pub(in crate::screens) const BOTS: [(&str, &str); 9] = [
    ("cursor", "Bugbot"),
    ("coderabbitai", "CodeRabbit"),
    ("copilot-pull-request-reviewer", "Copilot"),
    ("chatgpt-codex-connector", "Codex"),
    ("claude", "Claude"),
    ("greptile-apps", "Greptile"),
    ("gemini-code-assist", "Gemini"),
    ("sourcery-ai", "Sourcery"),
    ("graphite-app", "Graphite"),
];

/// The icons a button can have: those of the Swift app's list that the kit draws.
pub(in crate::screens) const ICONS: [&str; 13] = [
    "terminal",
    "checkmark.circle",
    "checkmark.seal.fill",
    "paperplane.fill",
    "play.fill",
    "arrow.triangle.merge",
    "arrow.triangle.branch",
    "arrow.clockwise",
    "sparkles",
    "bolt.fill",
    "flag",
    "star",
    "hammer",
];

/// What the commands can mention.
const FILL_INS: &str = "{url} {number} {repo} {owner} {name} {head} {base} {title}";

/// What is said of a command that [`feeds_a_shell`].
pub(in crate::screens) const SHELL_WARNING: &str =
    "This command hands a value to another shell, which will read it as code.";

/// A button as it is typed.
#[derive(Debug)]
struct Action {
    id: String,
    symbol: Option<String>,
    title: TextEdit,
    command: TextEdit,
}

impl Action {
    /// What is saved of it. A button without a name or a command isn't one yet.
    fn saved(&self) -> Option<ReviewAction> {
        let (title, command) = (self.title.text.trim(), self.command.text.trim());
        (!title.is_empty() && !command.is_empty()).then(|| ReviewAction {
            id: self.id.clone(),
            title: title.to_owned(),
            symbol: self.symbol.clone(),
            command: command.to_owned(),
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct Reviews {
    actions: Vec<Action>,
    /// What is saved of them.
    saved: Vec<ReviewAction>,
    /// Takes keys that come in for a button that was just removed.
    spare: TextEdit,
}

impl Reviews {
    /// Whether a button is only half typed, so that it isn't saved.
    pub fn has_draft(&self) -> bool {
        let mut actions = self.actions.iter();
        actions.any(|action| {
            let typed = [&action.title, &action.command];
            action.saved().is_none() && typed.iter().any(|field| !field.text.trim().is_empty())
        })
    }

    /// The buttons saved here, else those of the first review board that has its own.
    pub fn of(app: &AppState) -> Self {
        let from_board = || {
            let view = app.view()?;
            let mut boards = view.boards().into_iter();
            let own = boards.find_map(|board| board.review.as_ref()?.actions.clone())?;
            let own = own.into_iter().map(|a| ReviewAction {
                id: a.id,
                title: a.title,
                symbol: a.symbol,
                command: a.command,
            });
            Some(own.collect())
        };
        let kept = app.settings().review.actions.clone();
        let saved: Vec<_> = kept.or_else(from_board).unwrap_or_default();
        let actions = saved.iter().map(|action| Action {
            id: action.id.clone(),
            symbol: action.symbol.clone(),
            title: TextEdit::new(&action.title),
            command: TextEdit::new(&action.command),
        });
        Self {
            actions: actions.collect(),
            saved,
            spare: TextEdit::default(),
        }
    }

    fn title(&mut self, at: usize) -> &mut TextEdit {
        let action = self.actions.get_mut(at);
        action.map_or(&mut self.spare, |action| &mut action.title)
    }

    fn command(&mut self, at: usize) -> &mut TextEdit {
        let action = self.actions.get_mut(at);
        action.map_or(&mut self.spare, |action| &mut action.command)
    }

    fn add(&mut self) {
        let is_free = |id: &String| self.actions.iter().all(|action| action.id != *id);
        let mut ids = (1..).map(|number| format!("action-{number}"));
        let id = ids.find(is_free).unwrap_or_default();
        self.actions.push(Action {
            id,
            symbol: None,
            title: TextEdit::default(),
            command: TextEdit::default(),
        });
    }
}

/// Saves the buttons when they changed.
pub(super) fn save(app: &mut AppState, tx: &mut Tx) {
    let reviews = &mut state(app).reviews;
    let now: Vec<_> = reviews.actions.iter().filter_map(Action::saved).collect();
    if now == reviews.saved {
        return;
    }
    reviews.saved.clone_from(&now);
    change(app, tx, |g: &mut ReviewSettings| g.actions = Some(now));
}

/// Whether a command passes a value of the pull request to a second shell. The first one gets it as a variable, which is
/// only text to it.
pub(in crate::screens) fn feeds_a_shell(command: &str) -> bool {
    let Some(pr) = PrId::parse("https://github.com/owner/name/pull/1") else {
        return false;
    };
    let context = Context {
        pr,
        head: String::new(),
        base: String::new(),
        title: String::new(),
    };
    if expand(command, &context).text() == command {
        return false;
    }
    let is_end = |c: char| c.is_whitespace() || ";|&(){}`'\"$".contains(c);
    let mut words = command
        .split(is_end)
        .filter(|word| !word.is_empty())
        .peekable();
    while let Some(word) = words.next() {
        match word.rsplit('/').next().unwrap_or(word) {
            "eval" => return true,
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" => {
                while let Some(flag) = words.next_if(|next| next.starts_with('-')) {
                    if flag == "--command" || (!flag.starts_with("--") && flag.contains('c')) {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let (theme, review) = (shown.theme, &shown.settings.review);
    let chosen = METHODS.iter().find(|(_, m, _)| *m == review.merge_method);
    let merge = form::Menu {
        key: "merge-method",
        label: "Merge pull requests with",
        options: METHODS
            .map(|(id, _, name)| (id.to_owned(), name.to_owned()))
            .into(),
        current: chosen.map_or("", |(id, ..)| id),
        width: 210.0,
        enabled: true,
    };
    let merge = merge.build(shown.app, theme, layer, |app, id, tx| {
        if let Some((_, method, _)) = METHODS.iter().find(|(known, ..)| *known == id) {
            change(app, tx, |g: &mut ReviewSettings| g.merge_method = *method);
        }
    });
    let mut rows = vec![
        form::labelled(theme, "Merge pull requests with", merge),
        rule(theme),
        bots(shown),
        rule(theme),
    ];
    rows.extend(actions(shown, layer));
    card(shown, Section::Reviews, None, rows)
}

fn heading(shown: &Shown<'_>, words: &str) -> El {
    let theme = shown.theme;
    let font = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    theme.styled(words, font, theme.p.text).role("heading")
}

fn bots(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let on = &shown.settings.review.bots;
    // One that was added by hand, in the file, can be taken out here too.
    let others = on
        .iter()
        .filter(|login| BOTS.iter().all(|(known, _)| known != login))
        .map(|login| (login.as_str(), login.as_str()));
    let all = BOTS.into_iter().chain(others);
    let chips = all.map(|(login, name)| {
        let is_on = on.iter().any(|bot| bot == login);
        let flip = login.to_owned();
        Button::secondary(name)
            .key(format!("bot-{login}"))
            .selected(is_on)
            .on_press(move |app: &mut AppState, tx| {
                change(app, tx, |g: &mut ReviewSettings| {
                    let before = g.bots.len();
                    g.bots.retain(|bot| *bot != flip);
                    if g.bots.len() == before {
                        g.bots.push(flip.clone());
                        g.bots.sort();
                    }
                });
            })
            .build(theme)
    });
    let words =
        "A count shows on each PR in the queue that has unresolved threads these bots opened.";
    col()
        .key("review-bots")
        .role("group")
        .label("Flag unresolved comments from")
        .w_full()
        .gap(6.0)
        .child(heading(shown, "Flag unresolved comments from"))
        .child(row().w_full().flex_wrap().gap(6.0).children(chips))
        .child(form::note(theme, words))
}

fn actions(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let theme = shown.theme;
    let add = Button::secondary("Add")
        .key("add-action")
        .leading(&icons::PLUS)
        .on_press(|app: &mut AppState, tx| {
            let reviews = &mut state(app).reviews;
            reviews.add();
            let at = reviews.actions.len() - 1;
            tx.focus(format!("action-title-{at}"), false);
        });
    let title = row()
        .w_full()
        .center_y()
        .child(heading(shown, "Review bar buttons"))
        .child(el().grow(1.0))
        .child(add.build(theme));
    let words = format!(
        "A button runs a shell command for the open PR, in your login shell, and shows how it went. Shared by every PR \
         board on this Mac. Fill-ins (quoted for you): {FILL_INS}, or $PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME \
         $HEAD_BRANCH $BASE_BRANCH $PR_TITLE."
    );
    let mut rows = vec![title, form::note(theme, words)];
    let actions = shown.state.reviews.actions.iter().enumerate();
    rows.extend(actions.map(|(at, action)| action_row(shown, at, action, layer)));
    rows
}

fn action_row(shown: &Shown<'_>, at: usize, action: &Action, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let number = at + 1;
    let current = action.symbol.as_deref().unwrap_or(ICONS[0]);
    let mut names = ICONS.to_vec();
    if !names.contains(&current) {
        names.push(current);
    }
    let menu = form::Menu {
        key: &format!("action-icon-{at}"),
        label: &format!("Icon of button {number}"),
        options: names
            .iter()
            .map(|name| ((*name).to_owned(), icon_name(name)))
            .collect(),
        current,
        width: 104.0,
        enabled: true,
    };
    let menu = menu.build(shown.app, theme, layer, move |app, id, tx| {
        if let Some(action) = state(app).reviews.actions.get_mut(at) {
            action.symbol = Some(id.to_owned());
        }
        save(app, tx);
    });
    let title = Field::new(format!("Label of button {number}"), &action.title)
        .placeholder("Label")
        .key(format!("action-title-{at}"))
        .on_edit(move |app: &mut AppState| state(app).reviews.title(at));
    let command = Field::new(format!("Command of button {number}"), &action.command)
        .placeholder("gh pr review {number} --repo {repo} --approve")
        .role(TypeRole::Mono)
        .key(format!("action-command-{at}"))
        .on_edit(move |app: &mut AppState| state(app).reviews.command(at));
    let remove = Button::icon(icons::named("trash"), format!("Remove button {number}"))
        .key(format!("remove-action-{at}"))
        .help("Remove button")
        .on_press(move |app: &mut AppState, tx| {
            let actions = &mut state(app).reviews.actions;
            if at < actions.len() {
                actions.remove(at);
            }
            save(app, tx);
        });
    let fields = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(menu)
        .child(el().w(theme.t.scaled(110.0)).child(title.build(theme)))
        .child(el().grow(1.0).min_w(0.0).child(command.build(theme)))
        .child(remove.build(theme));
    let warning = feeds_a_shell(&action.command.text).then(|| form::trouble(theme, SHELL_WARNING));
    col()
        .key(format!("action-{}", action.id))
        .w_full()
        .gap(4.0)
        .child(fields)
        .children(warning)
        .child(texts::watch(&format!("title-{at}"), &action.title))
        .child(texts::watch(&format!("command-{at}"), &action.command))
}

/// "arrow.triangle.merge" as a menu shows it: "Merge".
pub(in crate::screens) fn icon_name(symbol: &str) -> String {
    let word = symbol.trim_end_matches(".fill").rsplit('.').next();
    let word = match (symbol, word) {
        ("checkmark.circle", _) => "Checkmark",
        ("paperplane.fill", _) => "Paper plane",
        ("arrow.clockwise", _) => "Again",
        (_, word) => word.unwrap_or(symbol),
    };
    let mut letters = word.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}
