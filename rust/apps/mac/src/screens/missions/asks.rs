//! What is asked before a mission is cancelled, or goes on without what it waits for.

use clawban_domain::mission::cancel::CancelPreview;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::counted;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Tx, col, el, row};

use super::parts::small;
use super::state::Ask;
use crate::screens::settings::form;
use crate::shell::state::AppState;
use crate::shell::views;

const WIDTH: f32 = 440.0;

struct Words {
    title: String,
    yes: &'static str,
    no: &'static str,
    is_destructive: bool,
}

/// Whether there is something to lie over the panel.
pub fn is_open(app: &AppState) -> bool {
    let ask = app.missions().and_then(|own| own.ask);
    ask.zip(app.view())
        .is_some_and(|(ask, view)| view.mission(ask.mission()).is_some())
}

/// What lies over the panel, or nothing.
pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    let ask = app.missions()?.ask?;
    let view = app.view()?;
    let (board, mission) = view.mission(ask.mission())?;
    let p = &theme.p;
    let title = &mission.title;
    let (words, body) = match ask {
        Ask::Cancel {
            delete_unstarted, ..
        } => {
            let cards = view.all_cards().on(board.id);
            let preview = CancelPreview::new(mission, cards, board);
            let words = Words {
                title: format!("Cancel \"{title}\"?"),
                yes: "Cancel mission",
                no: "Keep mission",
                is_destructive: true,
            };
            (words, cancel(theme, &preview, delete_unstarted))
        }
        Ask::ApproveAnyway(_) => {
            let count = mission.stages.len();
            let body = format!(
                "The minion hasn't finished vetting rev {} yet. Approving now creates {} and \
                 freezes the plan without waiting for the 5-lens verdict.",
                mission.plan_revision.unwrap_or(1),
                counted(count, "stage card")
            );
            let words = Words {
                title: format!("Approve \"{title}\" before the 5-lens review finishes?"),
                yes: "Approve anyway",
                no: "Cancel",
                is_destructive: false,
            };
            (words, theme.text(body, TypeRole::Body, p.text).wrap())
        }
        Ask::FinishAnyway(_) => {
            let body = "The mission closes and its tab goes away. Nothing is merged.";
            let words = Words {
                title: format!("Finish \"{title}\" without every check passing?"),
                yes: "Finish anyway",
                no: "Cancel",
                is_destructive: false,
            };
            (words, theme.text(body, TypeRole::Body, p.text).wrap())
        }
    };
    let mut yes = Button::primary(words.yes)
        .key("mission-ask-yes")
        .on_press(AppState::answer_mission_ask);
    if words.is_destructive {
        yes = yes.tint(p.red);
    }
    let close = |app: &mut AppState, _: &mut Tx| app.missions_mut().ask = None;
    let no = Button::secondary(words.no)
        .key("mission-ask-no")
        .on_press(close);
    let heading = theme
        .text(&words.title, TypeRole::Title, p.text)
        .role("heading")
        .wrap();
    let panel = col()
        .key("mission-ask")
        .role("alertdialog")
        .label(words.title.clone())
        .w_full()
        .max_w(WIDTH)
        .padding(16.0)
        .gap(10.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(12.0, 40.0, ThemeColor::rgba(0.0, 0.0, 0.0, 0.4).color())
        .modal(false, |app: &mut AppState| app.missions_mut().ask = None)
        .child(heading)
        .child(body)
        .child(
            row()
                .w_full()
                .pt(6.0)
                .gap(8.0)
                .child(el().grow(1.0))
                .child(no.build(theme))
                .child(yes.build(theme)),
        );
    Some(views::over(panel).px(16.0))
}

fn cancel(theme: &Theme, preview: &CancelPreview, deletes: bool) -> El {
    let p = &theme.p;
    let about = "The mission closes and its tab goes away. Its cards stay on the board, no longer part of a mission, \
                 and its mate is told to stop.";
    let left = left_alone(preview).map(|words| {
        row()
            .w_full()
            .gap(6.0)
            .child(glyph(
                theme,
                &icons::WARNING_FILL,
                TypeRole::Meta,
                p.amber_text,
            ))
            .child(small(theme, words, p.amber_text).shrink().min_w(0.0))
    });
    let count = preview.unstarted.len();
    let delete = (count > 0).then(|| {
        let label = format!("Delete {}", counted(count, "unstarted card"));
        let mut about = "Cards no agent has worked on. Cards with an agent, a branch or a PR, hands-off cards and \
                         Done cards are never deleted."
            .to_owned();
        if preview.unstarted_in_linear > 0 {
            about.push_str(" Deleting archives their Linear issues.");
        }
        let flip = |app: &mut AppState, _: &mut Tx| {
            if let Some(Ask::Cancel {
                delete_unstarted, ..
            }) = &mut app.missions_mut().ask
            {
                *delete_unstarted ^= true;
            }
        };
        col()
            .w_full()
            .gap(3.0)
            .child(form::toggle(
                theme,
                "mission-delete-unstarted",
                &label,
                deletes,
                flip,
            ))
            .child(small(theme, about, p.text_dim).pl(20.0))
    });
    col()
        .w_full()
        .gap(10.0)
        .child(theme.text(about, TypeRole::Body, p.text).wrap())
        .children(left)
        .children(delete)
}

/// "2 agents are running and 1 PR is open on its cards. …" `None` when nothing goes on.
fn left_alone(preview: &CancelPreview) -> Option<String> {
    let (agents, prs) = (preview.running.len(), preview.open_prs);
    let are = |count, one: &str, many: &str| {
        (count > 0).then(|| {
            let words = if count == 1 { one } else { many };
            format!("{count} {words}")
        })
    };
    let parts = [
        are(agents, "agent is running", "agents are running"),
        are(prs, "PR is open", "PRs are open"),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        return None;
    }
    let them = if agents + prs == 1 { "it" } else { "them" };
    let verb = match (agents, prs) {
        (0, _) => "close",
        (_, 0) => "stop",
        _ => "stop or close",
    };
    Some(format!(
        "{} on its cards. Cancelling leaves {them} alone; {verb} {them} yourself.",
        parts.join(" and ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_on_is_named_and_left_to_the_user() {
        let of = |agents: usize, open_prs| {
            left_alone(&CancelPreview {
                running: vec![String::new(); agents],
                open_prs,
                ..CancelPreview::default()
            })
        };
        assert_eq!(of(0, 0), None);
        assert_eq!(
            of(1, 0).as_deref(),
            Some("1 agent is running on its cards. Cancelling leaves it alone; stop it yourself.")
        );
        assert_eq!(
            of(0, 2).as_deref(),
            Some("2 PRs are open on its cards. Cancelling leaves them alone; close them yourself.")
        );
        assert_eq!(
            of(2, 1).as_deref(),
            Some(
                "2 agents are running and 1 PR is open on its cards. Cancelling leaves them alone; stop or close them \
                 yourself."
            )
        );
    }
}
