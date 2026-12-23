//! The agents at work or waiting on the user, over every board.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::needs_you::GENERIC_FAILURE;
use clawban_domain::ids::CardId;
use clawban_domain::pr::PrState;
use clawban_domain::time::Span;
use clawban_domain::yard::{AgentGroup, is_to_review};
use clawban_engine::command::CardCommand;
use clawban_engine::query::View;
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::icons;
use rune::{El, Icon, Key, KeyEvent, PopupItem, PopupMenu, Tx, el, icon, memo, row};

use super::listing::Agent;
use super::{Boards, fold, menus, pressable};
use crate::shell::command::{Command, PrSite};
use crate::shell::open;
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub fn rows(app: &AppState, (view, listing): Boards<'_>, theme: &Theme) -> Vec<El> {
    let groups = &listing.agents;
    let total: usize = groups.iter().map(|group| group.agents.len()).sum();
    if total == 0 {
        return Vec::new();
    }
    let is_folded = app.ui().collapsed.active_agents;
    let title = fold(
        theme,
        "Active Agents",
        total,
        is_folded,
        "Active agents across boards.",
    )
    .mt(6.0)
    .on_press(|app: &mut AppState, tx: &mut Tx| {
        app.fold(|c| c.active_agents = !c.active_agents, tx);
    });
    let mut rows = vec![title];
    let (now, look) = (app.now(), app.look().revision);
    for group in groups.iter().filter(|_| !is_folded) {
        rows.push(group_title(theme, group.group, group.agents.len()));
        rows.extend(group.agents.iter().filter_map(|each| {
            let agent = view.card(each.card)?.agent.as_ref()?;
            // The one thing a row says that the time changes.
            let ran = agent.status.is_active();
            let ran = ran.then(|| minutes(now.since(agent.started_at)));
            let version = (listing.revision, look, ran.clone());
            Some(memo(&each.key, version, || {
                #[cfg(test)]
                app.sidebar
                    .lists
                    .built
                    .set(app.sidebar.lists.built.get() + 1);
                agent_row(theme, view, (group.group, each), ran)
            }))
        }));
    }
    rows
}

fn group_title(theme: &Theme, group: AgentGroup, count: usize) -> El {
    let muted = theme.p.sidebar_muted;
    let clear = (group == AgentGroup::RecentlyFinished).then(|| {
        ring(theme, el())
            .key("clear-finished")
            .role("button")
            .label("Clear All")
            .help("Mark every finished run as seen")
            .focusable(true)
            .press_on_return()
            .on_press(|app: &mut AppState, tx: &mut Tx| {
                app.apply(CardCommand::MarkAllFinishesRead, tx);
            })
            .child(theme.text("Clear All", TypeRole::Micro, muted))
    });
    row()
        .key(format!("group-{}", group.title()))
        .w_full()
        .center_y()
        .gap(4.0)
        .px(8.0)
        .pt(7.0)
        .pb(2.0)
        .child(
            theme
                .text(group.title(), TypeRole::Micro, muted)
                .role("heading"),
        )
        .child(theme.text(count.to_string(), TypeRole::Mono, muted))
        .child(el().grow(1.0))
        .children(clear)
}

pub fn key(card: CardId) -> String {
    format!("agent-{card}")
}

/// The whole row's, with the button at its end.
pub fn row_key(card: CardId) -> String {
    format!("agent-row-{card}")
}

/// The open pull requests of an agent that has handed its work over.
pub fn to_review(view: &View, id: CardId) -> Vec<String> {
    let Some(card) = view.card(id) else {
        return Vec::new();
    };
    let Some(board) = view.board(card.board_id) else {
        return Vec::new();
    };
    let agent = card.agent.as_ref();
    // Missions have no say in it.
    let agent = agent.filter(|agent| is_to_review(card, agent, board.with(&[])));
    let open = agent.into_iter().flat_map(|a| &a.pull_requests);
    open.filter(|pr| pr.state == Some(PrState::Open))
        .map(|pr| pr.url.clone())
        .collect()
}

/// What stands for how an agent is doing.
pub fn symbol(agent: &CardAgent, is_your_turn: bool) -> &'static Icon {
    if agent.needs_input() {
        &icons::BUBBLE_QUESTION_FILL
    } else if is_your_turn {
        &icons::ARROW_REPLY
    } else if agent.status.is_active() {
        &icons::GEAR
    } else if agent.is_background_working() {
        &icons::HOURGLASS
    } else if agent.all_prs_done() {
        &icons::MERGE
    } else if agent.open_pr_count() > 0 {
        &icons::PULL_REQUEST
    } else if agent.status.is_finished_badly() {
        &icons::XMARK_OCTAGON_FILL
    } else {
        &icons::CHECK_CIRCLE_FILL
    }
}

/// Whole minutes: "<1m", "12m", "2h 5m".
fn minutes(span: Span) -> String {
    match span.as_seconds().max(0) {
        s if s < 60 => "<1m".to_owned(),
        s if s < 3600 => format!("{}m", s / 60),
        s => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
}

/// A click opens the agent's chat, or the pull request to review; the card is a right-click away.
fn agent_row(
    theme: &Theme,
    view: &View,
    (group, of): (AgentGroup, &Agent),
    time: Option<String>,
) -> El {
    let card = view.card(of.card);
    let Some((card, agent)) = card.and_then(|card| Some((card, card.agent.as_ref()?))) else {
        return el();
    };
    let p = &theme.p;
    let id = card.id;
    let has_failed = group == AgentGroup::Failed;
    let is_your_turn = group == AgentGroup::YourTurn;
    let urls = of.reviews.clone();
    let color = if has_failed {
        p.red_text
    } else if agent.needs_input() || is_your_turn {
        p.amber_text
    } else {
        p.sidebar_muted
    };
    let mark = if agent.is_working() {
        spinner(p.sidebar_muted.color(), theme.t.scaled(10.0), 1.5)
    } else {
        icon(
            symbol(agent, is_your_turn),
            theme.t.icon_size(TypeRole::Meta),
        )
        .color(color.color())
    };
    let state = agent.display_state(is_your_turn);
    let trailing = trailing(agent, !urls.is_empty(), id);
    let time = time.map(|time| {
        let time = theme.text(time, TypeRole::Mono, p.sidebar_muted);
        el().shrink_by(0.0)
            .group_opacity(1.0, if trailing.is_some() { 0.0 } else { 1.0 })
            .child(time)
    });
    let help = help(agent, urls.len(), has_failed);
    let open = pressable(theme, false)
        .key(key(id))
        .label(format!("{}, {state}", card.title))
        .help(help)
        .py(5.0)
        .on_press(move |app: &mut AppState, tx: &mut Tx| open_row(app, id, &urls, tx))
        .on_key(move |app: &mut AppState, ev: &KeyEvent, tx| {
            let is_menu =
                ev.key == Key::ContextMenu || (ev.key == Key::Function(10) && ev.mods.shift);
            if is_menu {
                menus::agent(app, id, key(id).into(), tx);
            }
            is_menu
        })
        .child(el().w(15.0).shrink_by(0.0).center().child(mark))
        .child(
            theme
                .text(&card.title, TypeRole::Body, p.sidebar_text)
                .truncate()
                .grow(1.0),
        )
        .children(time);
    let button = trailing.map(|button| {
        row()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center_y()
            .justify_end()
            .px(4.0)
            .child(el().group_opacity(0.0, 1.0).child(button.build(theme)))
    });
    el().key(row_key(id))
        .w_full()
        .hover_group()
        .on_secondary_press(move |app: &mut AppState, press, tx| {
            menus::agent(app, id, press.into(), tx);
        })
        .child(open)
        .children(button)
}

/// The button at the end of a row: the chat where a click opens a pull request, else the app the agent runs in.
fn trailing(agent: &CardAgent, has_reviews: bool, id: CardId) -> Option<Button> {
    let (icon, label, command) = if has_reviews && agent.can_chat() {
        (&icons::BUBBLE, "Open Chat", Command::OpenAgent(id))
    } else if open::can_open(agent) {
        let label = open::label(agent.effective_runtime());
        (&icons::OPEN_OUT, label, Command::OpenAgentApp(id))
    } else {
        return None;
    };
    Some(
        Button::icon(icon, label)
            .key(format!("agent-app-{id}"))
            .on_press(move |app: &mut AppState, tx| app.run(command.clone(), tx)),
    )
}

fn open_row(app: &mut AppState, id: CardId, urls: &[String], tx: &mut Tx) {
    let review = |url: &str| Command::OpenPullRequest {
        url: url.to_owned(),
        on: PrSite::Linear,
    };
    match urls {
        [] => app.run(Command::OpenAgent(id), tx),
        [url] => app.run(review(url), tx),
        urls => {
            let items = urls.iter().map(|url| PopupItem::new(url, pr_name(url)));
            let menu = PopupMenu::new().items(items);
            tx.popup_menu(menu, key(id), move |app: &mut AppState, picked, tx| {
                if let Some(url) = picked {
                    app.run(review(url), tx);
                }
            });
        }
    }
}

/// "web-app #42".
fn pr_name(url: &str) -> String {
    match clawban_domain::pr::link::PrLink::parse(url) {
        Some(pr) => format!("{} #{}", pr.repo, pr.number),
        None => url.to_owned(),
    }
}

fn help(agent: &CardAgent, reviews: usize, has_failed: bool) -> String {
    let (name, short) = match agent.effective_runtime() {
        RuntimeKind::T3 => ("T3 Code", "T3"),
        RuntimeKind::Rex => ("Rex", "Rex"),
    };
    let action = match reviews {
        1 => "Open the PR in Linear".to_owned(),
        n if n > 1 => format!("Choose which of {n} open PRs to open in Linear"),
        _ if agent.can_chat() => "Open the agent's chat (right-click for more)".to_owned(),
        _ if !open::can_open(agent) => "Show on the board".to_owned(),
        _ => format!("Open in {name} (right-click to show it on the board)"),
    };
    if has_failed {
        let why = agent.failure.as_deref().unwrap_or(GENERIC_FAILURE);
        return format!("{why}\n{action}");
    }
    match &agent.background_work {
        Some(work) if agent.is_background_working() => {
            format!("{short}: Waiting · {work}\n{action}")
        }
        _ => action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_timed_in_whole_minutes() {
        let said = [0, 59, 60, 725, 7500].map(|s| minutes(Span::seconds(s)));
        assert_eq!(said, ["<1m", "<1m", "1m", "12m", "2h 5m"]);
    }

    #[test]
    fn a_pull_request_is_named_by_its_repo_and_number() {
        let name = pr_name("https://github.com/acme/widgets/pull/42/files");
        assert_eq!(name, "widgets #42");
    }
}
