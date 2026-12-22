//! Who was asked for a review and what each said, and asking someone else.

use clawban_engine::outbound::GitHubAct;
use clawban_integrations::github::review::{Person, ReviewState, Reviewer, ReviewerName};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Field};
use rune::{El, Icon, PopupItem, PopupMenu, ScrollSpec, TextEdit, Tx, col, row};

use super::parts::{Page, avatar};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The button that opens the panel, and the panel's field.
pub const ASK: &str = "review-ask";
pub const ASK_FIELD: &str = "review-ask-field";
/// How many people the panel lists.
const LISTED: usize = 40;

fn look(theme: &Theme, review: Option<ReviewState>) -> (&'static Icon, ThemeColor, &'static str) {
    let p = &theme.p;
    match review {
        Some(ReviewState::Approved) => (&icons::CHECK_CIRCLE_FILL, p.green, "approved"),
        Some(ReviewState::ChangesRequested) => {
            (&icons::ALERT_CIRCLE_FILL, p.red_text, "asked for changes")
        }
        Some(ReviewState::Commented) => (&icons::BUBBLE_TEXT, p.text_dim, "commented"),
        Some(ReviewState::Dismissed) => (&icons::MINUS, p.text_faint, "review dismissed"),
        Some(ReviewState::Pending) | None => (&icons::CLOCK, p.amber_text, "asked to review"),
    }
}

pub fn view(page: &Page<'_>) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let none = page
        .detail
        .reviewers
        .is_empty()
        .then(|| theme.text("none yet", TypeRole::Meta, p.text_faint));
    let is_open = page.pull.asking.is_some();
    let pr = page.pr.clone();
    let ask = Button::icon(&icons::PLUS, "Ask someone to review")
        .key(ASK)
        .selected(is_open)
        .on_press(move |app: &mut AppState, tx| {
            let asking = &mut app.pull_mut(&pr).asking;
            if asking.take().is_none() {
                *asking = Some(TextEdit::default());
                app.read_people(&pr.repo, tx);
                tx.focus_when_shown(ASK_FIELD, true);
            }
        });
    let chips = page.detail.reviewers.iter().map(|who| chip(page, who));
    let people = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .flex_wrap()
        .child(theme.text("Reviewers", TypeRole::Micro, p.text_faint))
        .children(chips)
        .children(none)
        .child(ask.build(theme));
    let panel = page.pull.asking.as_ref().map(|edit| panel(page, edit));
    col().w_full().gap(6.0).child(people).children(panel)
}

fn chip(page: &Page<'_>, reviewer: &Reviewer) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let (icon, ink, words) = look(theme, reviewer.review);
    let (name, face, is_team) = match &reviewer.who {
        ReviewerName::Person(person) => (&person.login, avatar(theme, Some(person), 15.0), false),
        ReviewerName::Team(team) => {
            let mark = glyph(theme, &icons::PEOPLE, TypeRole::Micro, p.text_dim);
            (team, mark, true)
        }
    };
    let said = format!("{name}: {words}");
    let is_asked = reviewer.review.is_none();
    let (pressed, pr) = (name.clone(), page.pr.clone());
    let key = format!("reviewer-{name}");
    let anchor = key.clone();
    let mut chip = ring(theme, row())
        .key(key)
        .label(said.clone())
        .help(said)
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(p.card.color())
        .border(1.0, p.hairline.color())
        .child(face)
        .child(
            theme
                .text(name, TypeRole::Meta, p.text)
                .truncate()
                .max_w(160.0),
        )
        .child(glyph(theme, icon, TypeRole::Micro, ink));
    if is_team {
        // GitHub takes no request for a team here, so there is nothing to choose.
        return chip.role("text");
    }
    chip = chip
        .role("button")
        .focusable(true)
        .press_on_return()
        .on_press(move |_: &mut AppState, tx: &mut Tx| {
            let menu = reviewer_menu(is_asked);
            let (login, pr) = (pressed.clone(), pr.clone());
            tx.popup_menu(
                menu,
                anchor.as_str(),
                move |app: &mut AppState, picked, tx| match picked {
                    Some("ask") => app.ask_for_review(&pr, &login, tx),
                    Some("remove") => {
                        let what = GitHubAct::RemoveReviewers {
                            pr: pr.clone(),
                            logins: vec![login.clone()],
                        };
                        app.act_on_pull(&pr, what, |_, _| {}, tx);
                    }
                    Some("profile") => {
                        app.open_link_outside(&format!("https://github.com/{login}"), tx);
                    }
                    _ => {}
                },
            );
        });
    chip
}

fn reviewer_menu(is_asked: bool) -> PopupMenu {
    let ask = if is_asked {
        "Ask Again"
    } else {
        "Re-request Review"
    };
    let mut menu = PopupMenu::new().item(PopupItem::new("ask", ask));
    if is_asked {
        menu = menu.item(PopupItem::new("remove", "Remove the Request").destructive(true));
    }
    menu.separator()
        .item(PopupItem::new("profile", "Open Profile"))
}

/// Who the panel offers: whoever isn't asked yet and didn't write it.
fn matches<'a>(page: &'a Page<'_>, query: &str) -> Option<Vec<&'a Person>> {
    let people = page.app.reviews()?.people.get(&page.pr.repo)?.as_ref()?;
    let query = query.trim().to_lowercase();
    let author = page
        .detail
        .summary
        .author
        .as_ref()
        .map(|author| &author.login);
    let is_asked = |person: &Person| {
        let who = page.detail.reviewers.iter();
        who.filter(|r| r.review.is_none())
            .any(|r| matches!(&r.who, ReviewerName::Person(asked) if asked.login == person.login))
    };
    let fits = |person: &&Person| {
        !is_asked(person)
            && Some(&person.login) != author
            && person.login.to_lowercase().contains(&query)
    };
    Some(people.iter().filter(fits).take(LISTED).collect())
}

fn panel(page: &Page<'_>, edit: &TextEdit) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let people = matches(page, &edit.text);
    let words = match &people {
        None => Some("Reading who can review…".to_owned()),
        Some(people) if people.is_empty() => Some(format!(
            "No one matches. Press return to ask “{}” anyway.",
            edit.text.trim()
        )),
        Some(_) => None,
    };
    let words = words.map(|words| {
        theme
            .text(words, TypeRole::Meta, p.text_faint)
            .role("status")
            .wrap()
            .padding(6.0)
    });
    let (edits, leaves, asks) = (page.pr.clone(), page.pr.clone(), page.pr.clone());
    let hint = format!(
        "Search {} people, or type a GitHub login",
        page.pr.repo.name()
    );
    let field = Field::new("Search people", edit)
        .key(ASK_FIELD)
        .placeholder(hint)
        .on_edit(move |app: &mut AppState| {
            let asking = &mut app.pull_mut(&edits).asking;
            asking.get_or_insert_with(TextEdit::default)
        })
        .on_escape(move |app: &mut AppState, tx| {
            app.pull_mut(&leaves).asking = None;
            tx.focus(ASK, true);
        })
        .on_submit(move |app: &mut AppState, tx| {
            let typed = app
                .pull_mut(&asks)
                .asking
                .as_ref()
                .map(|edit| edit.text.clone());
            app.ask_for_review(&asks, &typed.unwrap_or_default(), tx);
        });
    let person = |person: &&Person| {
        let (login, pr) = (person.login.clone(), page.pr.clone());
        ring(theme, row())
            .key(format!("ask-{login}"))
            .role("button")
            .label(format!("Ask {login} for a review"))
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| app.ask_for_review(&pr, &login, tx))
            .w_full()
            .center_y()
            .gap(8.0)
            .px(6.0)
            .py(4.0)
            .radius(radius::SM)
            .hover_fill(p.selection_fill.color())
            .child(avatar(theme, Some(person), 18.0))
            .child(theme.text(&person.login, TypeRole::Body, p.text).truncate())
    };
    let list = people.unwrap_or_default();
    col()
        .w(300.0)
        .gap(8.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.hairline_strong.color())
        .role("group")
        .label("Ask for a review")
        .child(
            theme
                .text("Ask for a review", TypeRole::Title, p.text)
                .role("heading"),
        )
        .child(field.build(theme))
        .child(
            col()
                .key("review-ask-people")
                .w_full()
                .max_h(200.0)
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .gap(1.0)
                        .children(list.iter().map(person))
                        .children(words),
                ),
        )
}

impl AppState {
    /// Asks someone, by the login the user picked or typed.
    pub(super) fn ask_for_review(
        &mut self,
        pr: &clawban_domain::pr::ids::PrId,
        login: &str,
        tx: &mut Tx,
    ) {
        let login = login.trim().trim_matches('@');
        if login.is_empty() || login.contains(' ') {
            return;
        }
        if self.pull_mut(pr).asking.take().is_some() {
            tx.focus(ASK, true);
        }
        let what = GitHubAct::RequestReviewers {
            pr: pr.clone(),
            logins: vec![login.to_owned()],
        };
        self.act_on_pull(pr, what, |_, _| {}, tx);
    }
}
