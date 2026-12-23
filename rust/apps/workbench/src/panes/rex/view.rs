//! What the Rex pane looks like.

use clawban_domain::agent_runtime::RexCli;
use clawban_integrations::rex::cli_name;
use clawban_integrations::rex::hooks::HookStatus;
use clawban_integrations::rex::telemetry::HookState;
use clawban_integrations::worktree::state::State;
use rune::{Cx, El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, Kit, ListRow, SegmentedControl, TextInput};

use super::diff::Line;
use super::source::{Plan, Row};
use super::{Load, Picked, RexPane, Tab, Trouble};
use super::{load_panes, load_worktrees, open_tab, play, switch};
use crate::empty_state::empty_state;
use crate::pane::Workbench;

pub fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(pane) = w.states.get::<RexPane>() else {
        return empty_state(k, "Nothing to show", "The pane has no state.", None);
    };
    let body = match pane.tab {
        Tab::Worktrees => row()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(20.0)
            .child(lists(pane, k))
            .child(detail(pane, k)),
        Tab::Agents if pane.is_live => live_panes(pane, k),
        Tab::Agents => sample_agent(pane, k),
    };
    col()
        .key("rex-pane")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(14.0)
        .child(controls(pane, k))
        .child(body)
}

fn controls(pane: &RexPane, k: &Kit) -> El {
    let tabs = SegmentedControl::new(&["Worktrees and hooks", "Agents"], Some(pane.tab as usize))
        .segment_key(0, "tab-worktrees")
        .segment_key(1, "tab-agents")
        .label("Section")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| {
            open_tab(w, if i == 0 { Tab::Worktrees } else { Tab::Agents });
        })
        .build(k);
    let mode = SegmentedControl::new(&["Live", "Sample"], Some(usize::from(!pane.is_live)))
        .segment_key(0, "live")
        .segment_key(1, "sample")
        .label("Source")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| switch(w, i == 0))
        .build(k);
    row()
        .key("controls")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(tabs)
        .child(col().grow(1.0))
        .child(mode)
}

/// The worktrees, and below them the CLIs with a hook.
fn lists(pane: &RexPane, k: &Kit) -> El {
    let worktrees = match &pane.rows {
        Load::Idle => vec![faint("Type a repository's folder to see its worktrees.", k)],
        Load::Loading => vec![faint("Looking…", k).key("looking")],
        Load::Done(Err(_)) => vec![faint("They can't be listed.", k)],
        Load::Done(Ok(rows)) if rows.is_empty() => vec![faint("It has no worktrees.", k)],
        Load::Done(Ok(rows)) => {
            let rows = rows.iter().enumerate();
            rows.map(|(i, row)| worktree(i, row, pane.picked, k))
                .collect()
        }
    };
    let total = match &pane.rows {
        Load::Done(Ok(rows)) => {
            let bytes = rows.iter().filter_map(|row| row.bytes).sum();
            format!("Worktrees · {} · {}", rows.len(), size(Some(bytes)))
        }
        _ => "Worktrees".to_owned(),
    };
    let hooks = pane.plans.iter().map(|(cli, plan)| {
        let cli = *cli;
        let (label, variant) = match plan {
            Ok(Plan { status, .. }) => match status {
                HookStatus::Installed => ("Installed", BadgeVariant::Success),
                HookStatus::Outdated => ("Outdated", BadgeVariant::Warning),
                HookStatus::Untrusted => ("Not trusted yet", BadgeVariant::Warning),
                HookStatus::NotInstalled => ("Not installed", BadgeVariant::Subtle),
            },
            Err(_) => ("Can't be used", BadgeVariant::Danger),
        };
        let file = plan
            .as_ref()
            .map(|plan| plan.file.clone())
            .unwrap_or_default();
        ListRow::new(title_of(cli))
            .key(format!("hooks-{}", cli_name(cli)))
            .description(file)
            .trailing(Badge::new(label).variant(variant).build(k))
            .selected(pane.picked == Some(Picked::Hooks(cli)))
            .on_press(move |w: &mut Workbench| pick(w, Picked::Hooks(cli)))
            .build(k)
    });
    let field = pane.is_live.then(|| {
        let field = TextInput::new(&pane.field)
            .label("Repository folder")
            .placeholder("~/dev/web-app")
            .on_edit_opt(|w: &mut Workbench| {
                w.states.get_mut::<RexPane>().map(|pane| &mut pane.field)
            })
            .on_submit(|w: &mut Workbench, _: &mut Tx| load_worktrees(w))
            .build(k)
            .key("repo");
        let show = Button::new("Show").on_press(|w: &mut Workbench, _: &mut Tx| load_worktrees(w));
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(field)
            .child(show.build(k).key("show"))
    });
    scrolling("lists")
        .w(380.0)
        .gap(4.0)
        .children(field)
        .child(heading(total, k))
        .children(worktrees)
        .child(col().h(10.0))
        .child(heading("Hooks", k))
        .children(hooks)
}

fn worktree(i: usize, worktree: &Row, picked: Option<Picked>, k: &Kit) -> El {
    let (label, variant) = state(worktree);
    let badge = Badge::new(label).variant(variant).build(k);
    let trailing = row()
        .gap(8.0)
        .center_y()
        .child(faint(size(worktree.bytes), k))
        .child(badge);
    ListRow::new(worktree.branch.clone())
        .key(format!("worktree-{i}"))
        .description(
            worktree
                .card
                .clone()
                .unwrap_or_else(|| "No card".to_owned()),
        )
        .trailing(trailing)
        .selected(picked == Some(Picked::Worktree(i)))
        .on_press(move |w: &mut Workbench| pick(w, Picked::Worktree(i)))
        .build(k)
}

fn state(row: &Row) -> (&'static str, BadgeVariant) {
    match &row.state {
        State::Creating { .. } => ("Being made", BadgeVariant::Accent),
        State::Ready if row.kept_because.is_empty() => ("Can go", BadgeVariant::Success),
        State::Ready => ("Kept", BadgeVariant::Subtle),
        State::InUse => ("In use", BadgeVariant::Accent),
        State::Sweeping { .. } => ("Being removed", BadgeVariant::Warning),
        State::Removed => ("Removed", BadgeVariant::Subtle),
        State::Failed(_) => ("Failed", BadgeVariant::Danger),
    }
}

fn pick(w: &mut Workbench, picked: Picked) {
    if let Some(pane) = w.states.get_mut::<RexPane>() {
        pane.picked = Some(picked);
    }
}

fn detail(pane: &RexPane, k: &Kit) -> El {
    match pane.picked {
        None => match &pane.rows {
            Load::Done(Err(error)) => trouble(&error.into(), None, k),
            _ => empty_state(
                k,
                "Nothing selected",
                "Pick a worktree or a CLI on the left.",
                None,
            ),
        },
        Some(Picked::Worktree(i)) => match &pane.rows {
            Load::Done(Ok(rows)) if i < rows.len() => worktree_detail(&rows[i], k),
            _ => empty_state(k, "It's gone", "Pick another one on the left.", None),
        },
        Some(Picked::Hooks(cli)) => match pane.plans.iter().find(|(each, _)| *each == cli) {
            Some((_, Ok(plan))) => plan_detail(cli, plan, k),
            Some((_, Err(error))) => trouble(&error.into(), None, k),
            None => empty_state(k, "Nothing to show", "Pick another one on the left.", None),
        },
    }
}

fn worktree_detail(worktree: &Row, k: &Kit) -> El {
    let why = match worktree.kept_because.is_empty() {
        true => vec![plain(
            "Its pull request is merged and nothing changed since, so a sweep would remove it.",
            k,
        )],
        false => {
            let reasons = worktree.kept_because.iter();
            reasons
                .map(|reason| plain(format!("•  {reason}"), k))
                .collect()
        }
    };
    let title = match worktree.kept_because.is_empty() {
        true => "Can go",
        false => "Kept because",
    };
    scrolling("detail")
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .child(big(worktree.branch.clone(), k))
        .child(faint(
            format!("{} · {}", worktree.kind, size(worktree.bytes)),
            k,
        ))
        .child(mono(worktree.path.clone(), k).wrap())
        .child(heading(title, k))
        .children(why)
}

fn plan_detail(cli: RexCli, plan: &Plan, k: &Kit) -> El {
    let what = match (plan.lines.is_empty(), plan.is_new) {
        (true, _) => "Installing would change nothing.".to_owned(),
        (false, true) => format!(
            "Installing would make {}. Nothing is written from here.",
            plan.file
        ),
        (false, false) if plan.status == HookStatus::Outdated => format!(
            "The hook in {} isn't as this app installs it now. Installing would repair it. Nothing is written from here.",
            plan.file
        ),
        (false, false) => format!(
            "Installing would add this to {}. Nothing is written from here.",
            plan.file
        ),
    };
    let lines = plan.lines.iter().map(|line| {
        let (sign, words, colour) = match line {
            Line::Same(line) => (" ", line.clone(), k.c.text_muted),
            Line::Added(line) => ("+", line.clone(), k.c.success.fg),
            Line::Removed(line) => ("−", line.clone(), k.c.danger.fg),
            Line::Skipped(count) => ("…", format!("{count} lines as they were"), k.c.text_faint),
        };
        row()
            .w_full()
            .gap(8.0)
            .child(mono(sign, k).color(colour).w(12.0))
            .child(
                mono(words.replace('\t', "    "), k)
                    .color(colour)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            )
    });
    scrolling("detail")
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .child(big(title_of(cli), k))
        .child(faint(what, k).wrap())
        .child(col().key("diff").w_full().children(lines))
}

/// The agent of the sample stream, and what was heard of it so far.
fn sample_agent(pane: &RexPane, k: &Kit) -> El {
    let (label, variant) = match pane.agent.state {
        None => ("Not started", BadgeVariant::Subtle),
        Some(HookState::Running) => ("Working", BadgeVariant::Accent),
        Some(HookState::Waiting) => ("Waiting", BadgeVariant::Warning),
        Some(HookState::Completed) => ("Finished", BadgeVariant::Success),
        Some(HookState::Failed) => ("Failed", BadgeVariant::Danger),
    };
    let message = pane.agent.message.clone();
    let agent = ListRow::new("Fix the login page")
        .key("agent")
        .description(message.unwrap_or_else(|| "Claude Code in Rex".to_owned()))
        .trailing(
            Badge::new(label)
                .variant(variant)
                .build(k)
                .key("agent-state"),
        )
        .build(k);
    let name = if pane.is_playing {
        "Playing…"
    } else {
        "Play fixture"
    };
    let play = Button::new(name)
        .on_press(|w: &mut Workbench, _: &mut Tx| play(w))
        .build(k)
        .key("play");
    let heard = match pane.events.is_empty() {
        true => vec![faint("Nothing yet.", k)],
        false => {
            let events = pane.events.iter().enumerate();
            events
                .map(|(i, event)| mono(event.clone(), k).key(format!("event-{i}")))
                .collect()
        }
    };
    scrolling("agents")
        .w_full()
        .grow(1.0)
        .gap(10.0)
        .child(row().w_full().gap(10.0).child(play))
        .child(agent)
        .child(heading("Events", k))
        .children(heard)
}

fn live_panes(pane: &RexPane, k: &Kit) -> El {
    let again = || {
        Button::new("Try again")
            .on_press(|w: &mut Workbench, _: &mut Tx| load_panes(w))
            .build(k)
            .key("retry")
    };
    match &pane.panes {
        Load::Idle | Load::Loading => empty_state(k, "Loading", "Asking Rex what is open.", None),
        Load::Done(Err(error)) => trouble(&error.into(), Some(again()), k),
        Load::Done(Ok(panes)) if panes.is_empty() => empty_state(
            k,
            "Nothing is open in Rex",
            "Open a pane there, then try again.",
            Some(again()),
        ),
        Load::Done(Ok(panes)) => {
            let rows = panes.iter().map(|pane| {
                ListRow::new(pane.title().to_owned())
                    .key(pane.block.to_string())
                    .description(
                        pane.cwd
                            .clone()
                            .unwrap_or_else(|| pane.session_label.clone()),
                    )
                    .trailing(Badge::new(title_of(pane.cli)).build(k))
                    .build(k)
            });
            scrolling("agents")
                .w_full()
                .grow(1.0)
                .gap(4.0)
                .children(rows)
        }
    }
}

const fn title_of(cli: RexCli) -> &'static str {
    match cli {
        RexCli::Claude => "Claude Code",
        RexCli::Codex => "Codex",
        RexCli::Agy => "Antigravity",
    }
}

/// What it is about goes below the shared state's one line, where it can wrap.
fn trouble(trouble: &Trouble, action: Option<El>, k: &Kit) -> El {
    let about = trouble.about.clone();
    let about = about.map(|about| mono(about, k).key("about").wrap());
    let below = col()
        .max_w(400.0)
        .gap(12.0)
        .center()
        .children(about)
        .children(action);
    empty_state(k, trouble.title, trouble.next.clone(), Some(below))
}

/// A size in the units Finder uses.
pub fn size(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return "Size unknown".to_owned();
    };
    let (unit, name) = match bytes {
        0..1_000_000 => (1e3, "KB"),
        1_000_000..1_000_000_000 => (1e6, "MB"),
        _ => (1e9, "GB"),
    };
    let amount = bytes as f64 / unit;
    match name {
        "GB" => format!("{amount:.1} {name}"),
        _ => format!("{amount:.0} {name}"),
    }
}

fn big(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .key("detail-title")
        .role("heading")
        .font(k.ty.body_medium)
        .color(k.c.text_base)
        .wrap()
}

fn heading(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
}

fn plain(words: impl Into<String>, k: &Kit) -> El {
    text(words.into()).font(k.ty.ui).color(k.c.text_base).wrap()
}

fn faint(words: impl Into<String>, k: &Kit) -> El {
    text(words.into()).font(k.ty.small).color(k.c.text_faint)
}

fn mono(words: impl Into<String>, k: &Kit) -> El {
    text(words.into()).font(k.ty.mono).color(k.c.text_muted)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
}
