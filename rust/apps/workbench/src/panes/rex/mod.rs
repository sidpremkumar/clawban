//! Rex: a repo's worktrees and whether each can go, what installing the hook would change in each CLI's settings, and
//! how an agent's state follows its events. Only reads: nothing is installed and no worktree is removed from here.
//! Sample is all fixtures; Live is this Mac.

mod diff;
mod source;
mod view;

use clawban_domain::agent_runtime::RexCli;
use clawban_integrations::process::Tool;
use clawban_integrations::rex::RexError;
use clawban_integrations::rex::hooks::HookError;
use clawban_integrations::rex::import;
use clawban_integrations::rex::private_files::FileError;
use clawban_integrations::worktree::WorktreeError;
use rune::TextEdit;

use crate::command::{Command, Outcome};
use crate::pane::{Pane, Scene, Workbench};
use source::{Agent, PlanError, Plans, Player, Row};

pub const PANE: Pane = Pane {
    init: |states| states.insert(RexPane::sample()),
    view: view::view,
    commands: &[Command {
        name: "rex",
        about: "rex <repo folder>: its worktrees and why each stays, without changing any",
        run: print_worktrees,
    }],
    id: "rex",
    title: "Rex",
    scenes: SCENES,
};

const SCENES: &[Scene] = &[
    ("rex", |w| show(w, |_| {})),
    ("rex/hooks", |w| {
        show(w, |pane| pane.picked = Some(Picked::Hooks(RexCli::Claude)))
    }),
    ("rex/hooks-outdated", |w| {
        show(w, |pane| {
            pane.plans = source::outdated_plans();
            pane.picked = Some(Picked::Hooks(RexCli::Claude));
        });
    }),
    ("rex/worktree", |w| {
        show(w, |pane| pane.picked = Some(Picked::Worktree(2)))
    }),
    ("rex/telemetry", |w| show(w, |pane| pane.tab = Tab::Agents)),
    ("rex/telemetry-waiting", |w| {
        show(w, |pane| {
            pane.tab = Tab::Agents;
            for _ in 0..3 {
                pane.step();
            }
        });
    }),
    ("rex-missing", |w| {
        show(w, |pane| {
            pane.tab = Tab::Agents;
            pane.panes = Load::Done(Err(RexError::NotInstalled));
            pane.is_live = true;
        });
    }),
    ("rex/clove-missing", |w| {
        show(w, |pane| {
            pane.rows = Load::Done(Err(WorktreeError::NotInstalled(Tool::Clove)))
        });
    }),
    ("rex/config-unreadable", |w| {
        fail_hooks(w, |path| HookError::Unreadable {
            path,
            reason: "expected `,` or `}` at line 3".to_owned(),
        });
    }),
    ("rex/config-link", |w| {
        fail_hooks(w, |path| FileError::Unsafe(path).into())
    }),
];

/// What was asked of this Mac.
enum Load<T, E> {
    Idle,
    Loading,
    Done(Result<T, E>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Worktrees,
    Agents,
}

/// What the right side shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picked {
    /// The index of a row.
    Worktree(usize),
    Hooks(RexCli),
}

struct RexPane {
    is_live: bool,
    tab: Tab,
    /// The repo to look at when live.
    field: TextEdit,
    rows: Load<Vec<Row>, WorktreeError>,
    plans: Plans,
    picked: Option<Picked>,
    /// Live only.
    panes: Load<Vec<import::Pane>, RexError>,
    player: Player,
    agent: Agent,
    events: Vec<String>,
    is_playing: bool,
    /// Counts what was asked, so an answer to an earlier question is dropped.
    asked: u64,
}

impl RexPane {
    fn sample() -> Self {
        Self {
            is_live: false,
            tab: Tab::Worktrees,
            field: TextEdit::new(""),
            rows: Load::Done(Ok(source::sample_worktrees())),
            plans: source::sample_plans(),
            picked: None,
            panes: Load::Idle,
            player: Player::new(0),
            agent: Agent::default(),
            events: Vec::new(),
            is_playing: false,
            asked: 0,
        }
    }

    fn live() -> Self {
        Self {
            is_live: true,
            rows: Load::Idle,
            plans: source::live_plans(),
            ..Self::sample()
        }
    }

    /// Takes the next step of the sample stream.
    fn step(&mut self) {
        self.events.extend(self.player.step());
        self.agent = self.player.agent();
    }
}

/// Opens the pane on the sample after `change`.
fn show(w: &mut Workbench, change: impl FnOnce(&mut RexPane)) {
    w.open("rex");
    let mut pane = RexPane::sample();
    change(&mut pane);
    w.states.insert(pane);
}

/// Opens the pane where the settings of Claude Code can't be used.
fn fail_hooks(w: &mut Workbench, error: fn(std::path::PathBuf) -> HookError) {
    show(w, |pane| {
        pane.picked = Some(Picked::Hooks(RexCli::Claude));
        for (cli, plan) in &mut pane.plans {
            if *cli == RexCli::Claude {
                *plan = Err(error("/Users/alice/.claude/settings.json".into()).into());
            }
        }
    });
}

fn switch(w: &mut Workbench, is_live: bool) {
    let Some(old) = w
        .states
        .get::<RexPane>()
        .filter(|pane| pane.is_live != is_live)
    else {
        return;
    };
    let (tab, asked) = (old.tab, old.asked + 1);
    let new = if is_live {
        RexPane::live()
    } else {
        RexPane::sample()
    };
    w.states.insert(RexPane { tab, asked, ..new });
    open_tab(w, tab);
}

fn open_tab(w: &mut Workbench, tab: Tab) {
    let Some(pane) = w.states.get_mut::<RexPane>() else {
        return;
    };
    pane.tab = tab;
    if pane.is_live && tab == Tab::Agents {
        load_panes(w);
    }
}

/// Asks on a background thread, since each of these takes a while.
fn ask<T: Send + 'static>(
    w: &mut Workbench,
    question: impl FnOnce() -> T + Send + 'static,
    answered: impl FnOnce(&mut RexPane, T) + Send + 'static,
) {
    let handle = w.handle.clone();
    let (Some(pane), Some(handle)) = (w.states.get_mut::<RexPane>(), handle) else {
        return;
    };
    pane.asked += 1;
    let asked = pane.asked;
    let work = move || {
        let answer = question();
        handle.update(move |w, _| {
            let pane = w.states.get_mut::<RexPane>();
            if let Some(pane) = pane.filter(|pane| pane.asked == asked) {
                answered(pane, answer);
            }
        });
    };
    // Without a thread the pane goes on saying that it's loading, with its button there to try again.
    let _ = rune::task::spawn("rex", work);
}

/// Looks for the worktrees of the repo in the field.
fn load_worktrees(w: &mut Workbench) {
    let Some(pane) = w.states.get_mut::<RexPane>() else {
        return;
    };
    let repo = pane.field.text.trim().to_owned();
    (pane.rows, pane.picked) = (Load::Loading, None);
    ask(
        w,
        move || source::live_worktrees(&repo),
        |pane, rows| pane.rows = Load::Done(rows),
    );
}

fn load_panes(w: &mut Workbench) {
    if let Some(pane) = w.states.get_mut::<RexPane>() {
        pane.panes = Load::Loading;
    }
    ask(w, source::live_panes, |pane, panes| {
        pane.panes = Load::Done(panes)
    });
}

/// Plays the sample stream from the start, as fast as it was recorded.
fn play(w: &mut Workbench) {
    let handle = w.handle.clone();
    let Some(pane) = w.states.get_mut::<RexPane>() else {
        return;
    };
    pane.asked += 1;
    let asked = pane.asked;
    pane.player = Player::new(asked);
    (pane.agent, pane.events, pane.is_playing) = (Agent::default(), Vec::new(), true);
    let waits = pane.player.waits();
    let Some(handle) = handle else {
        return;
    };
    let work = move || {
        let last = waits.len();
        for (at, wait) in waits.into_iter().enumerate() {
            std::thread::sleep(wait);
            handle.update(move |w, _| {
                let pane = w.states.get_mut::<RexPane>();
                if let Some(pane) = pane.filter(|pane| pane.asked == asked) {
                    pane.step();
                    pane.is_playing = at + 1 < last;
                }
            });
        }
    };
    if let Err(error) = rune::task::spawn("rex-fixture", work) {
        pane.events.push(error.to_string());
        pane.is_playing = false;
    }
}

/// What went wrong, and what to do next.
struct Trouble {
    title: &'static str,
    next: String,
    /// The command to run or the file it is about, which can take more than a line.
    about: Option<String>,
}

impl Trouble {
    fn new(title: &'static str, next: impl Into<String>, about: Option<String>) -> Self {
        let next = next.into();
        Self { title, next, about }
    }
}

impl From<&WorktreeError> for Trouble {
    fn from(error: &WorktreeError) -> Self {
        match error {
            WorktreeError::NotInstalled(Tool::Clove) => {
                let next = "This repository makes its worktrees with it. Run:";
                let command = clawban_integrations::clove::INSTALL_COMMAND.to_owned();
                Self::new("Clove isn't installed", next, Some(command))
            }
            WorktreeError::NotInstalled(tool) => {
                let next = format!("Install {tool}, then try again.");
                Self::new("A tool is missing", next, None)
            }
            WorktreeError::BadRepo(path) => {
                let next = "Type the full path of a folder with a .git in it.";
                let path = path.display().to_string();
                Self::new("No repository there", next, Some(path))
            }
            other => {
                let next = "Try again, or look at the repository in a terminal.";
                Self::new(
                    "The worktrees can't be listed",
                    next,
                    Some(other.to_string()),
                )
            }
        }
    }
}

impl From<&RexError> for Trouble {
    fn from(error: &RexError) -> Self {
        match error {
            RexError::NotInstalled => {
                let next = "Install Rex.app, or update it if you have it, then try again.";
                Self::new("Rex isn't installed", next, None)
            }
            RexError::Failed(said) => {
                let next = "Open Rex.app, then try again.";
                Self::new("Rex isn't answering", next, Some(first_line(said)))
            }
            other => {
                let next = "An update of Rex.app or Clawban may help.";
                Self::new("Rex's answer can't be used", next, Some(other.to_string()))
            }
        }
    }
}

impl From<&HookError> for Trouble {
    fn from(error: &HookError) -> Self {
        let (title, next) = match error {
            HookError::File(FileError::Unsafe(path)) => {
                let next = "It's a link, or not yours. Put the file itself here:";
                let path = path.display().to_string();
                return Self::new("The settings aren't an ordinary file", next, Some(path));
            }
            HookError::File(FileError::Io { .. }) => (
                "The settings can't be opened",
                "Check who may read the file.",
            ),
            HookError::Unreadable { .. } => (
                "The settings can't be read",
                "Fix the file, then open this again.",
            ),
            HookError::Unexpected { .. } => (
                "The settings aren't as expected",
                "Add the hook by hand, or fix the entry.",
            ),
            HookError::Changed(_) => ("The settings just changed", "Open this again."),
        };
        Self::new(title, next, Some(error.to_string()))
    }
}

impl From<&PlanError> for Trouble {
    fn from(error: &PlanError) -> Self {
        match error {
            PlanError::Hook(error) => error.into(),
            PlanError::NoFolder(why) => {
                let next = "Set CLAWBAN_HOME to a folder of its own, or unset it.";
                Self::new("The hook has nowhere to write", next, Some(why.clone()))
            }
        }
    }
}

fn print_worktrees(args: &[String]) -> Outcome {
    let repo = args.first().ok_or("which repository? rex <repo folder>")?;
    let rows = source::live_worktrees(repo).map_err(|error| {
        let Trouble { title, next, about } = Trouble::from(&error);
        format!("{title}. {next} {}", about.unwrap_or_default())
    })?;
    for row in rows {
        let why = match row.kept_because.is_empty() {
            true => "can go".to_owned(),
            false => row.kept_because.join("; "),
        };
        println!(
            "{}\t{}\t{}\t{why}",
            row.branch,
            row.kind,
            view::size(row.bytes)
        );
    }
    Ok(())
}

/// One line, which the pane has room for.
fn first_line(said: &str) -> String {
    let line = said.lines().next().unwrap_or_default();
    line.chars().take(90).collect()
}

#[cfg(test)]
mod tests;
