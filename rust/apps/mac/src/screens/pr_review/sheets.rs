//! Adding a pull request by its link, what a review board searches for, and a new buddy.

use crate::screens::quick_task::controls::toggle;
use clawban_domain::board::review::{ReviewConfig, ReviewPr};
use clawban_domain::ids::{BoardId, BuddyId};
use clawban_domain::pr::ids::PrId;
use clawban_engine::command::{BoardCommand, ReviewEdit, SettingsCommand};
use clawban_integrations::github::GhError;
use clawban_integrations::github::review::linear::LinearReview;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Field, LoadingState, SheetChrome, counted};
use clawban_store::seed::Seed;
use clawban_store::settings::{ReviewAction, ReviewSettings};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, TextEdit, Tx, col, el, row};

use super::bar::symbol;
use super::board_form::{ActionRow, BoardForm};
use super::chat::NewBuddy;
use super::parts::{lit, long_field, semibold};
use super::queue::LIST;
use super::rules;
use super::state::Shown;
use crate::screens::settings::reviews::{BOTS, ICONS, SHELL_WARNING, feeds_a_shell, icon_name};
use crate::shell::sending::Sending;
use crate::shell::state::AppState;
use crate::shell::views::{over, ring};

pub const LINK: &str = "review-link";
const SEARCHES: &str = "review-searches";
pub const NAME: &str = "review-buddy-name";

const FACES: [&str; 10] = ["🧐", "🔍", "🦉", "🛡️", "🧪", "🐛", "🤖", "🦊", "🐙", "⚡️"];

const SEARCH_HELP: &str = "One GitHub search per line, in the pull request search syntax (is:pr is added for you). \
For example: review-requested:@me, repo:owner/name label:needs-review.";
const BOT_HELP: &str =
    "A count shows on each PR in the queue that has unresolved threads these bots opened.";
const ACTION_HELP: &str = "A button runs a shell command for the open PR, in your login shell, and shows how it went. \
Shared by every PR board on this Mac. Fill-ins (quoted for you): {url} {number} {repo} {owner} {name} {head} {base} \
{title}, or $PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE.";

#[derive(Default)]
pub struct AddPr {
    pub link: TextEdit,
    is_finding: bool,
    pub error: Option<String>,
}

pub enum Sheet {
    Add(AddPr),
    Settings(BoardForm),
    Buddy(Box<NewBuddy>),
}

impl Sheet {
    pub fn add() -> Self {
        Self::Add(AddPr::default())
    }

    pub fn buddy() -> Self {
        Self::Buddy(Box::default())
    }

    /// Whether something is typed in it that isn't saved.
    pub fn has_draft(&self) -> bool {
        match self {
            Self::Add(add) => !add.link.text.trim().is_empty(),
            Self::Settings(form) => form.is_changed(),
            Self::Buddy(new) => !new.name.text.trim().is_empty(),
        }
    }

    pub(super) const fn field(&self) -> &'static str {
        match self {
            Self::Add(_) => LINK,
            Self::Settings(_) => SEARCHES,
            Self::Buddy(_) => NAME,
        }
    }
}

/// What the typed link is.
enum Link {
    Pull(PrId),
    Linear(LinearReview),
}

impl AddPr {
    fn parsed(&self) -> Option<Link> {
        let text = self.link.text.trim();
        let pull = PrId::parse(text).map(Link::Pull);
        pull.or_else(|| LinearReview::parse(text).map(Link::Linear))
    }
}

/// The sheet that is open, in a window this `tall`.
pub fn view(app: &AppState, theme: &Theme, shown: &Shown, tall: f32) -> Option<El> {
    let sheet = app.reviews()?.sheets.get(&Some(shown.board))?;
    let (title, chrome, (width, height)) = match sheet {
        Sheet::Add(add) => (
            "Add a Pull Request",
            self::add(app, theme, shown, add),
            (460.0, 230.0),
        ),
        Sheet::Settings(form) => {
            let height = (tall - 80.0).clamp(300.0, 560.0);
            (
                "Review Board Settings",
                settings(app, theme, shown, form),
                (620.0, height),
            )
        }
        Sheet::Buddy(new) => (
            "New Review Buddy",
            buddy(app, theme, shown, new),
            (440.0, 250.0),
        ),
    };
    let panel = col()
        .key("review-sheet")
        .role("dialog")
        .label(title)
        .w(theme.t.scaled(width))
        .h(theme.t.scaled(height))
        .max_w_full()
        .max_h_full()
        .radius(radius::LG)
        .clip_rounded(radius::LG)
        .fill(theme.p.canvas.color())
        .border(1.0, theme.p.hairline_strong.color())
        .modal(false, AppState::drop_review_sheet)
        .child(chrome);
    Some(over(panel))
}

fn cancel() -> Button {
    Button::secondary("Cancel")
        .key("close-sheet")
        .on_press(|app: &mut AppState, tx: &mut Tx| app.close_review_sheet(tx))
}

fn amber(theme: &Theme, text: &str) -> El {
    theme
        .text(text, TypeRole::Meta, theme.p.amber_text)
        .role("status")
        .wrap()
        .max_w_full()
}

/// The pull requests of the board's cards that aren't pinned yet.
fn of_cards(app: &AppState, shown: &Shown) -> Vec<ReviewPr> {
    let view = app.view();
    let cards = view.iter().flat_map(|view| view.cards_on(shown.board));
    let mut all = rules::of_cards(cards);
    all.retain(|pr| !shown.config.pinned.contains(pr));
    all
}

fn add(app: &AppState, theme: &Theme, shown: &Shown, add: &AddPr) -> El {
    let parsed = add.parsed();
    let field = Field::new("Link to the pull request", &add.link)
        .key(LINK)
        .placeholder("https://github.com/owner/repo/pull/123")
        .role(TypeRole::Mono)
        .on_edit(|app: &mut AppState| {
            let add = app.adding();
            add.error = None;
            &mut add.link
        })
        .on_escape(|app: &mut AppState, tx| app.close_review_sheet(tx))
        .on_submit(AppState::add_typed_pull);
    let is_wrong = parsed.is_none() && !add.link.text.trim().is_empty();
    let error = add
        .error
        .as_deref()
        .or_else(|| is_wrong.then_some("That isn't a pull request link."));
    let cards = of_cards(app, shown);
    let from_cards = (!cards.is_empty()).then(|| {
        let words = format!(
            "Add the {} this board's cards opened",
            counted(cards.len(), "PR")
        );
        let button = Button::secondary(words)
            .key("review-add-cards")
            .on_press(move |app: &mut AppState, tx| app.pin_pulls(cards.clone(), tx));
        row().child(button.build(theme))
    });
    let body = col()
        .w_full()
        .gap(10.0)
        .padding(16.0)
        .child(field.build(theme))
        .children(error.map(|words| amber(theme, words)))
        .children(from_cards);
    let primary = Button::primary("Add")
        .key("review-add-link")
        .disabled(parsed.is_none() || add.is_finding)
        .on_press(AppState::add_typed_pull);
    let mut chrome = SheetChrome::new("Add a Pull Request", primary)
        .icon(&icons::PULL_REQUEST)
        .subtitle(
            "Paste a GitHub PR link (or owner/repo#123), or a Linear review link. It joins the queue even when no \
             search finds it.",
        )
        .cancel(cancel());
    if add.is_finding {
        let finding = LoadingState::Spinner("Looking for it on GitHub".to_owned());
        chrome = chrome.footer(finding.build(theme));
    }
    chrome.build(theme, body)
}

fn settings(app: &AppState, theme: &Theme, shown: &Shown, form: &BoardForm) -> El {
    let p = &theme.p;
    let heading = |text: &str| semibold(theme, text, TypeRole::Meta, p.text).role("heading");
    let help = |text: &str| {
        theme
            .text(text, TypeRole::Meta, p.text_dim)
            .wrap()
            .max_w_full()
    };
    let searches = long_field(
        theme,
        (SEARCHES, "Searches"),
        &form.searches,
        (4, 8),
        |app| &mut app.board_form().searches,
        AppState::save_review_settings,
    );
    let own = toggle(
        theme,
        "review-own",
        "Also show PRs I wrote when a search finds them".to_owned(),
        form.shows_own,
        |app, _| app.board_form().shows_own ^= true,
    );
    let on = &app.settings().review.bots;
    // One that was added by hand, in the file, can be taken out here too.
    let others = on
        .iter()
        .filter(|login| BOTS.iter().all(|(known, _)| known != login))
        .map(|login| (login.as_str(), login.as_str()));
    let bots = BOTS.into_iter().chain(others).map(|(login, name)| {
        let is_on = on.iter().any(|bot| bot == login);
        let flip = login.to_owned();
        let mut button = Button::secondary(name)
            .key(format!("review-bot-{login}"))
            .selected(is_on)
            .on_press(move |app: &mut AppState, tx| app.toggle_bot(&flip, tx));
        if is_on {
            button = button.tint(p.accent);
        }
        button.build(theme)
    });
    let hidden = shown.config.hidden.len();
    let hidden = (hidden > 0).then(|| {
        let words = format!("Show {} again", counted(hidden, "hidden PR"));
        let button = Button::secondary(words).key("review-show-hidden").on_press(
            |app: &mut AppState, tx| {
                app.edit_review(ReviewEdit::Hidden(Vec::new()), tx);
            },
        );
        row().child(button.build(theme))
    });
    let new = Button::secondary("Add")
        .key("review-action-add")
        .leading(&icons::PLUS)
        .help("Add a review bar button")
        .on_press(AppState::add_action_row);
    let rows = form.actions.iter().enumerate();
    let sections = col()
        .w_full()
        .gap(14.0)
        .padding(16.0)
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(heading("Searches"))
                .child(help(SEARCH_HELP))
                .child(searches),
        )
        .child(own)
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(heading("Flag unresolved comments from"))
                .child(row().w_full().gap(6.0).flex_wrap().children(bots))
                .child(help(BOT_HELP)),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(heading("Review bar buttons"))
                        .child(el().grow(1.0))
                        .child(new.build(theme)),
                )
                .child(help(ACTION_HELP))
                .children(rows.map(|(at, action)| action_row(theme, at, action))),
        )
        .children(hidden);
    let body = col()
        .key("review-settings-body")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(sections);
    let save = Button::primary("Save")
        .key("review-settings-save")
        .on_press(AppState::save_review_settings);
    SheetChrome::new("Review Board Settings", save)
        .icon(&icons::SLIDERS)
        .subtitle("What fills this board's queue, and the buttons in the review bar.")
        .cancel(cancel())
        .footer(stop(theme, form.asks_to_stop))
        .build(theme, body)
}

/// "Stop Using as a Review Board…", which asks once more in the same place.
fn stop(theme: &Theme, is_asking: bool) -> El {
    let p = &theme.p;
    if !is_asking {
        let button = Button::secondary("Stop Using as a Review Board…")
            .key("review-stop")
            .tint(p.red_text)
            .on_press(|app: &mut AppState, tx| {
                app.board_form().asks_to_stop = true;
                tx.focus_when_shown("review-stop-no", true);
            });
        return button.build(theme);
    }
    let words = "Turn this back into a regular board? The board's cards are untouched. Your PR list, searches and \
                 buttons are forgotten.";
    let yes = Button::secondary("Stop Using as a Review Board")
        .key("review-stop-yes")
        .tint(p.red_text)
        .on_press(AppState::stop_reviewing);
    let no =
        Button::secondary("Keep It")
            .key("review-stop-no")
            .on_press(|app: &mut AppState, tx| {
                app.board_form().asks_to_stop = false;
                tx.focus_when_shown("review-stop", true);
            });
    col()
        .role("alertdialog")
        .label("Turn this back into a regular board?")
        .shrink()
        .min_w(0.0)
        .max_w(theme.t.scaled(420.0))
        .gap(6.0)
        .child(
            theme
                .text(words, TypeRole::Meta, p.text)
                .wrap()
                .max_w_full(),
        )
        .child(
            row()
                .gap(6.0)
                .child(yes.build(theme))
                .child(no.build(theme)),
        )
}

fn action_row(theme: &Theme, at: usize, action: &ActionRow) -> El {
    let which = at + 1;
    let anchor = format!("review-action-icon-{at}");
    let (opens, removes) = (anchor.clone(), action.id.clone());
    let icon = Button::icon(
        symbol(action.symbol.as_deref()),
        format!("Icon of button {which}"),
    )
    .key(anchor)
    .help("Choose an icon")
    .on_press(move |_: &mut AppState, tx| {
        let items = ICONS.map(|name| PopupItem::new(name, icon_name(name)));
        let menu = PopupMenu::new().items(items);
        tx.popup_menu(menu, &opens, move |app: &mut AppState, picked, _| {
            let picked = picked.map(str::to_owned);
            if let Some(row) = app
                .board_form()
                .actions
                .get_mut(at)
                .filter(|_| picked.is_some())
            {
                row.symbol = picked;
            }
        });
    });
    let title = Field::new(format!("Label of button {which}"), &action.title)
        .key(format!("review-action-title-{at}"))
        .placeholder("Label")
        .on_edit(move |app: &mut AppState| &mut app.action_row(at).title);
    let command = Field::new(format!("Command of button {which}"), &action.command)
        .key(format!("review-action-command-{at}"))
        .placeholder("gh pr review {number} --repo {repo} --approve")
        .role(TypeRole::Mono)
        .on_edit(move |app: &mut AppState| &mut app.action_row(at).command);
    let remove = Button::icon(&icons::TRASH, format!("Remove button {which}"))
        .key(format!("review-action-remove-{at}"))
        .help("Remove button")
        .on_press(move |app: &mut AppState, _| {
            app.board_form().actions.retain(|row| row.id != removes);
        });
    let fields = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(icon.build(theme))
        .child(
            el().w(theme.t.scaled(120.0))
                .shrink_by(0.0)
                .child(title.build(theme)),
        )
        .child(el().grow(1.0).min_w(0.0).child(command.build(theme)))
        .child(remove.build(theme));
    let warning = feeds_a_shell(&action.command.text).then(|| amber(theme, SHELL_WARNING));
    col().w_full().gap(4.0).child(fields).children(warning)
}

fn buddy(app: &AppState, theme: &Theme, shown: &Shown, new: &NewBuddy) -> El {
    let view = app.view();
    let board = view.as_ref().and_then(|view| view.board(shown.board));
    let has_project = board.is_some_and(|board| board.t3.is_some());
    let is_starting = app.is_sending(&Sending::ReviewBuddy(shown.board));
    let repo = app.review_pull(shown).map(|pr| pr.repo.name().to_owned());
    let hint = format!(
        "Name, e.g. {} reviewer",
        repo.as_deref().unwrap_or("project")
    );
    let face = Field::new("Emoji", &new.emoji)
        .key("review-buddy-emoji")
        .on_edit(|app: &mut AppState| &mut app.new_buddy_mut().emoji)
        .on_escape(|app: &mut AppState, tx| app.close_review_sheet(tx));
    let name = Field::new("Name", &new.name)
        .key(NAME)
        .placeholder(hint)
        .on_edit(|app: &mut AppState| &mut app.new_buddy_mut().name)
        .on_escape(|app: &mut AppState, tx| app.close_review_sheet(tx))
        .on_submit(AppState::start_buddy);
    let faces = FACES.map(|face| {
        let is_on = new.emoji.text == face;
        lit(theme, ring(theme, el()), is_on)
            .key(format!("review-buddy-face-{face}"))
            .role("radio")
            .label(face)
            .checked(is_on)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                app.new_buddy_mut().emoji = TextEdit::new(face);
            })
            .padding(4.0)
            .radius(radius::SM)
            .child(theme.text(face, TypeRole::Body, theme.p.text))
    });
    let body = col()
        .w_full()
        .gap(12.0)
        .padding(16.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    el().w(theme.t.scaled(48.0))
                        .shrink_by(0.0)
                        .child(face.build(theme)),
                )
                .child(el().grow(1.0).min_w(0.0).child(name.build(theme))),
        )
        .child(
            row()
                .role("radiogroup")
                .label("Emoji")
                .gap(4.0)
                .children(faces),
        )
        .children(new.error.as_deref().map(|why| amber(theme, why)));
    let start = Button::primary("Start")
        .key("review-buddy-start")
        .busy(is_starting)
        .disabled(is_starting || !has_project || new.named().is_none())
        .on_press(AppState::start_buddy);
    let mut chrome = SheetChrome::new("New Review Buddy", start)
        .icon(&icons::PERSON)
        .subtitle(
            "A T3 thread you keep and name. It follows you from PR to PR. Creating it reviews nothing.",
        )
        .cancel(cancel());
    if !has_project {
        let words = "Link a T3 Code project in Board Settings first.";
        chrome = chrome.footer(amber(theme, words));
    }
    chrome.build(theme, body)
}

impl AppState {
    pub(super) fn open_review_sheet(&mut self, sheet: Sheet, tx: &mut Tx) {
        tx.focus_when_shown(sheet.field(), true);
        self.set_review_sheet(sheet);
    }

    /// Opens a sheet over the board on show.
    pub(super) fn set_review_sheet(&mut self, sheet: Sheet) {
        let board = self.selected;
        self.reviews_mut().sheets.insert(board, sheet);
    }

    fn drop_review_sheet(&mut self) {
        let board = self.selected;
        self.reviews_mut().sheets.remove(&board);
    }

    fn close_review_sheet(&mut self, tx: &mut Tx) {
        self.drop_review_sheet();
        tx.focus(LIST, false);
    }

    pub(super) fn open_review_settings(&mut self, tx: &mut Tx) {
        if let Some(form) = self.review_form() {
            self.open_review_sheet(Sheet::Settings(form), tx);
        }
    }

    /// The board's settings as they are now.
    pub(super) fn review_form(&self) -> Option<BoardForm> {
        let shown = self.review_board()?;
        let actions = rules::actions(self.settings().review.actions.as_ref(), &shown.config);
        let row = |action: ReviewAction| ActionRow {
            id: action.id,
            symbol: action.symbol,
            title: TextEdit::new(action.title),
            command: TextEdit::new(action.command),
        };
        Some(BoardForm::new(
            shown.config.queries.join("\n"),
            shown.config.shows_own,
            actions.into_iter().map(row).collect(),
        ))
    }

    /// The sheet on show, made into the kind the caller edits when it is another one.
    fn sheet_of(&mut self, is_it: fn(&Sheet) -> bool, make: fn() -> Sheet) -> &mut Sheet {
        let board = self.selected;
        let sheet = self.reviews_mut().sheets.entry(board).or_insert_with(make);
        if !is_it(sheet) {
            *sheet = make();
        }
        sheet
    }

    pub(super) fn adding(&mut self) -> &mut AddPr {
        match self.sheet_of(|sheet| matches!(sheet, Sheet::Add(_)), Sheet::add) {
            Sheet::Add(add) => add,
            _ => unreachable!("it was just made one"),
        }
    }

    /// The sheet that adds a pull request to this board, while it is open.
    fn adding_on(&mut self, board: BoardId) -> Option<&mut AddPr> {
        match self.reviews_mut().sheets.get_mut(&Some(board)) {
            Some(Sheet::Add(add)) => Some(add),
            _ => None,
        }
    }

    pub(super) fn board_form(&mut self) -> &mut BoardForm {
        let blank = || Sheet::Settings(BoardForm::new(String::new(), false, Vec::new()));
        match self.sheet_of(|sheet| matches!(sheet, Sheet::Settings(_)), blank) {
            Sheet::Settings(form) => form,
            _ => unreachable!("it was just made one"),
        }
    }

    pub(super) fn new_buddy(&self) -> Option<&NewBuddy> {
        match self.reviews()?.sheets.get(&self.selected) {
            Some(Sheet::Buddy(new)) => Some(new),
            _ => None,
        }
    }

    pub(super) fn new_buddy_mut(&mut self) -> &mut NewBuddy {
        match self.sheet_of(|sheet| matches!(sheet, Sheet::Buddy(_)), Sheet::buddy) {
            Sheet::Buddy(new) => new,
            _ => unreachable!("it was just made one"),
        }
    }

    /// The sheet for a new buddy of this board, while it is open.
    pub(super) fn new_buddy_on(&mut self, board: BoardId) -> Option<&mut NewBuddy> {
        match self.reviews_mut().sheets.get_mut(&Some(board)) {
            Some(Sheet::Buddy(new)) => Some(new),
            _ => None,
        }
    }

    fn action_row(&mut self, at: usize) -> &mut ActionRow {
        let actions = &mut self.board_form().actions;
        while actions.len() <= at {
            actions.push(blank_action());
        }
        &mut actions[at]
    }

    fn add_action_row(&mut self, tx: &mut Tx) {
        let actions = &mut self.board_form().actions;
        actions.push(blank_action());
        let at = actions.len() - 1;
        tx.focus_when_shown(format!("review-action-title-{at}"), true);
    }

    fn toggle_bot(&mut self, login: &str, tx: &mut Tx) {
        let mut review = self.settings().review.clone();
        if review.bots.iter().any(|bot| bot == login) {
            review.bots.retain(|bot| bot != login);
        } else {
            review.bots.push(login.to_owned());
        }
        self.apply(SettingsCommand::Review(Box::new(review)), tx);
    }

    /// Adds what is typed. A Linear link is looked up on GitHub first.
    pub(super) fn add_typed_pull(&mut self, tx: &mut Tx) {
        let Some(board) = self.selected else { return };
        let add = self.adding();
        if add.is_finding {
            return;
        }
        let link = match add.parsed() {
            Some(Link::Pull(pr)) => return self.pin_pulls(vec![pr.into()], tx),
            Some(Link::Linear(link)) => link,
            None => return,
        };
        add.is_finding = true;
        add.error = None;
        let done = move |app: &mut Self, found: Result<PrId, GhError>, tx: &mut Tx| {
            // The sheet can be gone by now, or another board on show.
            let Some(add) = app.adding_on(board) else {
                return;
            };
            add.is_finding = false;
            match found {
                Ok(pr) => app.pin_pulls_on(board, vec![pr.into()], tx),
                Err(why) => add.error = Some(why.to_string()),
            }
        };
        self.find_linear_pull(link, done, tx);
    }

    /// Adds pull requests to the queue by hand, and shows it when it is one.
    pub(crate) fn pin_pulls(&mut self, prs: Vec<ReviewPr>, tx: &mut Tx) {
        if let Some(shown) = self.review_board() {
            self.pin_pulls_on(shown.board, prs, tx);
        }
    }

    fn pin_pulls_on(&mut self, board: BoardId, prs: Vec<ReviewPr>, tx: &mut Tx) {
        let Some(config) = self.review_config(board) else {
            return;
        };
        let ReviewConfig {
            mut pinned,
            mut hidden,
            ..
        } = config;
        hidden.retain(|pr| !prs.contains(pr));
        let new: Vec<ReviewPr> = prs
            .iter()
            .filter(|pr| !pinned.contains(pr))
            .cloned()
            .collect();
        pinned.extend(new);
        self.edit_review_on(board, ReviewEdit::Pinned(pinned), tx);
        self.edit_review_on(board, ReviewEdit::Hidden(hidden), tx);
        let is_on_show = self.selected == Some(board);
        if is_on_show {
            self.close_review_sheet(tx);
        } else {
            self.reviews_mut().sheets.remove(&Some(board));
        }
        if let [only] = prs.as_slice()
            && let Some(pr) = rules::id_of(only)
        {
            if is_on_show {
                self.show_pull(&pr, tx);
            } else {
                self.edit_review_on(board, ReviewEdit::Selected(Some(pr.into())), tx);
            }
        }
    }

    pub(super) fn save_review_settings(&mut self, tx: &mut Tx) {
        let form = self.board_form();
        let lines = form.searches.text.lines().map(str::trim);
        let mut queries: Vec<String> = lines.filter(|l| !l.is_empty()).map(str::to_owned).collect();
        if queries.is_empty() {
            queries = ReviewConfig::default().queries;
        }
        let shows_own = form.shows_own;
        let kept = form.actions.iter().map(|row| ReviewAction {
            id: row.id.clone(),
            title: row.title.text.trim().to_owned(),
            symbol: row.symbol.clone(),
            command: row.command.text.trim().to_owned(),
        });
        let kept = kept.filter(|action| !action.title.is_empty() && !action.command.is_empty());
        let actions = Some(kept.collect());
        let review = ReviewSettings {
            actions,
            ..self.settings().review.clone()
        };
        self.apply(SettingsCommand::Review(Box::new(review)), tx);
        self.edit_review(ReviewEdit::Queries(queries), tx);
        self.edit_review(ReviewEdit::ShowsOwn(shows_own), tx);
        self.edit_review(ReviewEdit::Actions(None), tx);
        self.close_review_sheet(tx);
    }

    pub(super) fn stop_reviewing(&mut self, tx: &mut Tx) {
        if let Some(shown) = self.review_board() {
            self.drop_review_sheet();
            self.apply(BoardCommand::SetReviewBoard(shown.board, false), tx);
        }
    }
}

fn blank_action() -> ActionRow {
    let bytes = Seed::random().map_or([0; 16], |mut seed| seed.bytes());
    ActionRow {
        id: BuddyId::random_from(bytes).to_string(),
        symbol: None,
        title: TextEdit::default(),
        command: TextEdit::default(),
    }
}
