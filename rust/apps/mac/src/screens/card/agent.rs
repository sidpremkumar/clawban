//! What the card's agent does, asks and said last, and the buttons for it.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::bridge::WaitingAgent;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::loop_guard::{LoopKind, LoopState};
use clawban_domain::card::needs_you::GENERIC_FAILURE;
use clawban_domain::ids::ThreadId;
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::ports::Openable;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, Tx, col, el, row};

use super::Shown;
use super::cta::{PrimaryCta, has_pending_request, is_fork_refusal, is_pane_gone};
use super::menu::has_worktree;
use super::parts::{callout, key, note};
use crate::screens::board::face;
use crate::screens::bridge::requests::shown_requests;
use crate::shell::command::Command;
use crate::shell::open;
use crate::shell::state::AppState;
use crate::shell::views::ring;

const PAUSED: &str =
    "Automated steering and nudges are paused until reset, passing checks, or a human reply.";
const WITH_CAPTAIN: &str = "The agent finished without opening a PR, and the board's captain (or minion) hears about \
    this card, so it goes first: it reads the agent and sends it on, settles it, or raises what you must decide in your \
    Inbox. It becomes your turn if the captain raises it or stops following up.";
/// The most of a reply and of a failure that is shown.
const REPLY: usize = 600;
const FAILURE: usize = 140;

pub fn view(shown: &Shown<'_>, agent: &CardAgent) -> Vec<El> {
    let badge = agent
        .loop_state
        .as_ref()
        .filter(|state| state.shows_badge());
    let is_rex = agent.effective_runtime() == RuntimeKind::Rex;
    let is_gone = is_rex && agent.status == AgentStatus::Missing;
    let mut blocks = Vec::new();
    blocks.extend(badge.map(|state| stuck(shown, state)));
    if has_pending_request(agent) {
        blocks.push(request(shown, agent));
    }
    if is_rex && agent.needs_input() {
        blocks.push(waits_in_rex(shown, agent));
    }
    if agent.status == AgentStatus::Failed || is_gone {
        blocks.push(failed(shown, agent, is_gone));
    }
    blocks.extend(opens(shown, agent));
    blocks.extend(finished(shown));
    blocks.extend(reply(shown, agent));
    blocks.extend(settle_error(shown, agent));
    blocks
}

const fn loop_icon(kind: LoopKind) -> &'static Icon {
    match kind {
        LoopKind::CiLoop => &icons::ARROW_CLOCKWISE,
        LoopKind::SteerLoop => &icons::PAUSE,
        LoopKind::AuthExpired => &icons::LOCK_FILL,
        LoopKind::MissingExe => &icons::TERMINAL,
        LoopKind::BadArgs => &icons::WARNING_FILL,
    }
}

fn stuck(shown: &Shown<'_>, state: &LoopState) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let (tint, ink) = if state.is_paused() {
        (p.red, p.red_text)
    } else {
        (p.amber, p.amber_text)
    };
    let badge = row()
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(tint.faded(0.14))
        .border(0.75, tint.faded(0.32))
        .child(glyph(theme, loop_icon(state.kind), TypeRole::Micro, ink))
        .child(theme.strong(state.badge_label(), TypeRole::Micro, ink));
    let noun = if state.bounce_count == 1 {
        "bounce"
    } else {
        "bounces"
    };
    let count = format!("{} {noun}", state.bounce_count);
    let is_primary = shown.is_filled(PrimaryCta::ResetLoop);
    let button = if is_primary {
        Button::primary("Reset Loop & Resume").tint(tint)
    } else {
        Button::secondary("Reset Loop & Resume").tint(ink)
    };
    let words = |text: &str, ink| theme.text(text, TypeRole::Meta, ink).wrap();
    let summary = state.summary.as_deref().filter(|text| !text.is_empty());
    callout(theme, tint)
        .key(key("loop", id))
        .child(
            row()
                .w_full()
                .center_y()
                .child(badge)
                .child(el().grow(1.0).min_w(4.0))
                .child(theme.text(count, TypeRole::Mono, p.text_dim)),
        )
        .children(summary.map(|text| words(text, p.text_dim)))
        .children(state.is_paused().then(|| words(PAUSED, p.text_faint)))
        .child(
            button
                .leading(&icons::ARROW_COUNTERCLOCKWISE)
                .key(shown.button_key("reset", PrimaryCta::ResetLoop))
                .help(
                    "Clear the loop circuit breaker, resolve its linked Inbox item, and resume automated steering",
                )
                .on_press(move |app: &mut AppState, tx: &mut Tx| app.reset_loop_from_card(id, tx))
                .build(theme)
                .w_full(),
        )
}

/// The approval, question or secret the agent in T3 waits for. Under a stuck loop it is folded away, so that only one
/// button is filled.
fn request(shown: &Shown<'_>, agent: &CardAgent) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let is_open = shown.asks();
    let form = is_open.then(|| form(shown, agent)).flatten();
    let form = col().w_full().children(form);
    if shown.cta == PrimaryCta::InlineRequest {
        return form;
    }
    let says = agent.waiting_request.as_ref().map_or_else(
        || "Pending agent request".to_owned(),
        |asked| format!("Pending request: {asked}"),
    );
    let arrow = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let fold = ring(theme, row())
        .key(key("request", id))
        .role("button")
        .label(says.clone())
        .help("This agent also has a pending request. Expand to answer it directly.")
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let panel = app.card_panel_mut(id);
            panel.request_open = !panel.request_open;
        })
        .w_full()
        .center_y()
        .gap(6.0)
        .px(9.0)
        .py(6.0)
        .radius(radius::MD)
        .fill(p.amber.faded(0.06))
        .border(1.0, p.amber.faded(0.28))
        .child(glyph(theme, arrow, TypeRole::Micro, p.amber_text).shrink_by(0.0))
        .child(
            theme
                .text(says, TypeRole::Meta, p.amber_text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            theme
                .text(
                    if is_open { "Hide" } else { "Show" },
                    TypeRole::Mono,
                    p.text_faint,
                )
                .shrink_by(0.0),
        );
    col().w_full().gap(6.0).child(fold).child(form)
}

fn is_open(app: &AppState, thread: &ThreadId) -> bool {
    app.bridge()
        .is_some_and(|bridge| bridge.requests.contains_key(thread))
}

/// The Bridge's form, and its state: an answer is given once, wherever it is typed.
fn form(shown: &Shown<'_>, agent: &CardAgent) -> Option<El> {
    let waiting = WaitingAgent::of(shown.detail.card)?;
    let requests = shown
        .app
        .bridge()
        .and_then(|bridge| bridge.requests.get(&waiting.thread_id));
    let (opens, closes) = (agent.thread_id.clone(), agent.thread_id.clone());
    let reads = el()
        .key(format!("card-asks-{}", agent.thread_id))
        .a11y_hidden()
        .on_mount(move |app: &mut AppState, tx: &mut Tx| {
            if !is_open(app, &opens) {
                app.toggle_requests(&opens, tx);
            }
        })
        // Nothing typed, a secret least of all, stays behind.
        .on_unmount(move |app: &mut AppState, tx: &mut Tx| {
            if is_open(app, &closes) {
                app.toggle_requests(&closes, tx);
            }
        });
    let shown = requests.map(|requests| shown_requests(shown.theme, &waiting, requests));
    Some(col().w_full().child(reads).children(shown))
}

fn waits_in_rex(shown: &Shown<'_>, agent: &CardAgent) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let button = if shown.is_filled(PrimaryCta::AnswerInRex) {
        Button::primary("Answer in Rex").tint(p.amber)
    } else {
        Button::secondary("Answer in Rex").tint(p.amber_text)
    };
    let says = agent
        .waiting_request
        .as_deref()
        .unwrap_or("Waiting for your input in Rex");
    let button = button
        .key(shown.button_key("answer", PrimaryCta::AnswerInRex))
        .disabled(!open::can_open(agent))
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenAgentApp(id), tx));
    callout(theme, p.amber).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(note(theme, &icons::HAND_RAISED, says, p.amber_text).shrink())
            .child(button.build(theme).label("Open waiting agent in Rex")),
    )
}

fn failed(shown: &Shown<'_>, agent: &CardAgent, is_gone: bool) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let why = if is_gone {
        "Rex pane no longer exists.".to_owned()
    } else {
        let why = agent.failure.as_deref().unwrap_or(GENERIC_FAILURE);
        why.chars().take(FAILURE).collect()
    };
    let block =
        col()
            .w_full()
            .gap(6.0)
            .child(note(theme, &icons::XMARK_OCTAGON_FILL, why, p.red_text));
    if agent.effective_runtime() != RuntimeKind::Rex {
        return block;
    }
    let restart = shown.detail.workspace.rex.is_some().then(|| {
        let button = if shown.is_filled(PrimaryCta::RestartInRex) {
            Button::primary("Restart in Rex").tint(p.amber)
        } else {
            Button::secondary("Restart in Rex").tint(p.amber_text)
        };
        button
            .key(shown.button_key("restart", PrimaryCta::RestartInRex))
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.start_agent(id, StartOptions::default(), tx);
            })
            .build(theme)
    });
    let folder = agent.worktree_path.clone().filter(|path| !path.is_empty());
    let folder = folder.map(|path| {
        Button::secondary("Open Worktree")
            .key(key("worktree", id))
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.open_on_mac(&Openable::File(path.clone().into()), tx);
            })
            .build(theme)
            .label("Open Rex worktree in Finder")
    });
    let detach = Button::secondary("Detach pane")
        .key(key("detach", id))
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.detach_agent(id, tx));
    block.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(6.0)
            .children(restart)
            .children(folder)
            .child(detach.build(theme)),
    )
}

/// "Open chat", and the way to the agent's own app.
fn opens(shown: &Shown<'_>, agent: &CardAgent) -> Option<El> {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let runtime = agent.effective_runtime();
    let label = open::label(runtime);
    let outside = move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenAgentApp(id), tx);
    let tier = |cta, label: &str| {
        if shown.is_filled(cta) {
            Button::primary(label)
        } else {
            Button::secondary(label)
        }
    };
    let line = row().w_full().center_y().gap(6.0);
    if agent.can_chat() {
        let chat = tier(PrimaryCta::OpenChat, "Open chat")
            .leading(&icons::BUBBLE_FILL)
            .key(shown.button_key("chat", PrimaryCta::OpenChat))
            .help("Open the agent's chat in the captain panel (Return)")
            .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenAgent(id), tx));
        let app = Button::icon(&icons::ARROW_UP_RIGHT, label)
            .key(key("app", id))
            .help(label)
            .disabled(!open::can_open(agent))
            .on_press(outside);
        return Some(
            line.child(chat.build(theme).grow(1.0))
                .child(app.build(theme)),
        );
    }
    if is_pane_gone(agent) {
        return None;
    }
    let cta = PrimaryCta::OpenExternal(runtime);
    let help = match runtime {
        RuntimeKind::Rex => "Focus this card's pane in Rex (Return)",
        RuntimeKind::T3 => "Open this card's thread in T3 Code (Return)",
    };
    let button = tier(cta, label)
        .leading(&icons::ARROW_UP_RIGHT)
        .key(shown.button_key("app", cta))
        .help(help)
        .disabled(!open::can_open(agent))
        .on_press(outside);
    Some(line.child(button.build(theme).grow(1.0)))
}

fn finished(shown: &Shown<'_>) -> Option<El> {
    let p = &shown.theme.p;
    let (says, help, ink) = if shown.is_turn {
        (
            "Finished without a PR — your turn.",
            face::YOUR_TURN,
            p.amber_text,
        )
    } else if shown.is_with_captain {
        (
            "Finished without a PR — the captain has it and will bring it to you if it needs you.",
            WITH_CAPTAIN,
            p.text_dim,
        )
    } else {
        return None;
    };
    Some(
        shown
            .theme
            .text(says, TypeRole::Meta, ink)
            .wrap()
            .help(help),
    )
}

fn reply(shown: &Shown<'_>, agent: &CardAgent) -> Option<El> {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let said = agent.last_message.as_deref().filter(|m| !m.is_empty())?;
    let said: String = said.chars().take(REPLY).collect();
    let is_open = shown.app.card_panel(id).is_some_and(|p| p.reply_open);
    let (lines, does) = if is_open {
        (12, "collapse")
    } else {
        (3, "expand")
    };
    Some(
        ring(theme, col())
            .key(key("reply", id))
            .role("button")
            .label("Latest agent reply")
            .description(said.clone())
            .help(format!("Latest reply — click to {does}"))
            .expanded(is_open)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                let panel = app.card_panel_mut(id);
                panel.reply_open = !panel.reply_open;
            })
            .w_full()
            .radius(radius::SM)
            .child(
                theme
                    .text(said, TypeRole::Body, theme.p.text_dim)
                    .wrap()
                    .max_lines(lines),
            ),
    )
}

/// Why the agent wasn't settled, and what else can be done.
fn settle_error(shown: &Shown<'_>, agent: &CardAgent) -> Option<El> {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let agents = shown.app.agents()?;
    let (_, why) = agents.settle_error.as_ref().filter(|(of, _)| *of == id)?;
    let is_busy = agents.settling == Some(id);
    let says = theme
        .styled(
            why,
            theme.t.font_weight(TypeRole::Meta, SEMIBOLD),
            theme.p.red_text,
        )
        .wrap()
        .selectable(true)
        .role("alert");
    let block = col()
        .w_full()
        .gap(6.0)
        .key(key("settle-error", id))
        .child(says);
    if agent.effective_runtime() != RuntimeKind::Rex {
        return Some(block);
    }
    let settle = |label: &str, name: &str, worktree: Worktree| {
        Button::secondary(label)
            .key(key(name, id))
            .disabled(is_busy)
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.settle_agent(id, true, worktree, tx);
            })
    };
    let mut buttons = Vec::new();
    if is_fork_refusal(why) {
        let keep = Worktree::Remove { keep_forks: true };
        let button = settle("Delete with --keep-forks", "keep-forks", keep);
        buttons.push(button.tint(theme.p.red_text));
    }
    let panes = agent.rex.as_ref().and_then(|rex| rex.pane_count);
    if panes.unwrap_or(1) <= 1 && has_worktree(agent) {
        let remove = Worktree::Remove { keep_forks: false };
        buttons.push(settle("Retry worktree removal", "retry-removal", remove));
        buttons.push(settle("Settle pane only", "settle-only", Worktree::Keep));
    }
    let detach = Button::secondary("Detach anyway")
        .key(key("detach-anyway", id))
        .disabled(is_busy)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.detach_agent(id, tx);
            if let Some(agents) = app.agents_mut() {
                agents.settle_error = None;
            }
        });
    buttons.push(detach);
    let buttons = buttons.into_iter().map(|button| button.build(theme));
    Some(block.child(row().w_full().flex_wrap().gap(6.0).children(buttons)))
}
