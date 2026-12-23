//! The agent on a card: starting it, letting go of it and filing its thread away.

use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::{T3Workspace, ThreadModel};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::session::Workspace as WorksIn;
use clawban_engine::command::{CardCommand, CardField};
use clawban_engine::for_mcp::resolve;
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::monitor::start::{StartError, StartOptions};
use clawban_engine::outbound::{self, Asker};
use clawban_engine::services::Desk;
use serde::{Deserialize, Serialize};

use super::config::rex_choice;
use super::lookup::given;
use super::refusal::Refusal;
use super::show::CardInfo;
use super::{Answer, Ask, Tool, ToolError, dry_run, reason};

/// What a runtime is called to an agent.
pub(super) const fn app(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "T3",
        RuntimeKind::Rex => "Rex",
    }
}

impl Ask<'_> {
    /// What the agent is at. The background work it can wait on goes by the name the agent gave it.
    pub(super) fn state_of(&self, agent: &CardAgent) -> String {
        let state = agent.display_state(false);
        if agent.background_work.as_ref() == Some(&state) {
            return self.quote(&state);
        }
        state
    }

    /// What can reach agents.
    pub(super) fn desk(&self) -> Result<Arc<Desk>, Refusal> {
        self.engine.services().ok_or(Refusal::NoServices)
    }

    /// The card `card` means and its agent, when the caller may act on them.
    pub(super) fn card_agent(
        &self,
        card: Option<&str>,
        board: Option<&str>,
    ) -> Result<(&Card, &CardAgent), ToolError> {
        let card = self.card_in_scope(card, board)?;
        self.refuse_hands_off(card)?;
        let agent = card.agent.as_ref().ok_or_else(|| Refusal::NoAgent {
            title: card.title.clone(),
            link: DeepLink::Card(card.id).markdown(),
        })?;
        Ok((card, agent))
    }

    /// `said`, with the card as it is now.
    pub(super) fn card_now(&self, card: &Card, said: String) -> Result<Answer<CardInfo>, Refusal> {
        let info = CardInfo::now(card.id, &self.engine.view(), self);
        let info = info.ok_or(Refusal::CardWithoutBoard)?.without_notes();
        Ok(Answer::Fenced(said, info))
    }
}

pub(super) struct StartAgent;

#[derive(Deserialize)]
pub(super) struct StartArgs {
    card: Option<String>,
    board: Option<String>,
    instructions: Option<String>,
    worktree: Option<bool>,
    project: Option<String>,
    model: Option<String>,
    provider: Option<String>,
    cli: Option<String>,
    parent_ok: Option<bool>,
}

impl StartArgs {
    /// The model for a thread in T3.
    fn t3_model(&self, ask: &Ask<'_>) -> Result<Option<ThreadModel>, Refusal> {
        let provider = given(self.provider.as_deref());
        let Some(model) = given(self.model.as_deref()) else {
            return match provider {
                Some(_) => Err(Refusal::ProviderAlone),
                None => Ok(None),
            };
        };
        let known = ask.engine.ports().lookups.t3_models();
        Ok(Some(resolve(model, provider, &known)?))
    }
}

/// Why an agent on `card` doesn't start.
fn not_started(why: StartError, card: &Card, runtime: RuntimeKind, ask: &Ask<'_>) -> Refusal {
    let title = card.title.clone();
    match why {
        StartError::AlreadyStarting(_) => Refusal::AgentStarting(title),
        StartError::AlreadyRunning(_) => match &card.agent {
            Some(agent) => Refusal::AgentRunning {
                title,
                state: ask.state_of(agent),
                thread: agent.thread_id.clone(),
                app: app(agent.effective_runtime()),
            },
            // It has only just got one.
            None => Refusal::AgentStarting(title),
        },
        StartError::Refused(why) => Refusal::Start(why),
        StartError::NowhereToWork => Refusal::CardWithoutProject(title),
        StartError::Outbound(why) => Refusal::NotStarted(ask.why(&why), up(runtime)),
        StartError::Command(why) => Refusal::NotStarted(reason(&why), ""),
    }
}

/// What to check when a runtime didn't do as asked.
pub(super) const fn up(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => " Is T3 Code running?",
        RuntimeKind::Rex => "",
    }
}

/// A card as its subtasks' agents call it.
fn short(card: &Card) -> String {
    let issue = card.linear_issue().map(|issue| issue.identifier.clone());
    issue.unwrap_or_else(|| format!("\"{}\"", card.title))
}

impl Ask<'_> {
    /// Refuses to start an agent on a card whose subtasks do the work.
    fn refuse_parent(&self, card: &Card) -> Result<(), Refusal> {
        const SHOWN: usize = 6;
        let shown = self.view.board_columns(card.board_id, None);
        let relations = shown.and_then(|mut shown| shown.relations.remove(&card.id));
        let children = relations.map(|r| r.children).unwrap_or_default();
        let children: Vec<_> = children
            .iter()
            .filter_map(|id| self.view.card(*id))
            .collect();
        if children.is_empty() {
            return Ok(());
        }
        let names: Vec<_> = children.iter().take(SHOWN).map(|c| short(c)).collect();
        let mut names = names.join(", ");
        if children.len() > SHOWN {
            names += &format!(", and {} more", children.len() - SHOWN);
        }
        Err(Refusal::Parent {
            name: short(card),
            children: names,
            link: DeepLink::Card(card.id).markdown(),
        })
    }
}

impl Tool for StartAgent {
    type Args = StartArgs;
    type Output = CardInfo;

    fn run(args: StartArgs, ask: &Ask<'_>) -> Result<Answer<CardInfo>, ToolError> {
        let card = ask.card_in_scope(args.card.as_deref(), args.board.as_deref())?;
        ask.refuse_hands_off(card)?;
        let board = ask.view.board(card.board_id);
        let board = board.ok_or(Refusal::CardWithoutBoard)?;
        let desk = ask.desk()?;
        let runtime = card
            .effective_runtime()
            .unwrap_or_else(|| board.effective_runtime());
        let mut options = StartOptions {
            extra: args.instructions.clone().unwrap_or_default(),
            worktree: args.worktree,
            ..StartOptions::default()
        };
        let checked = desk.monitor.check_start(card.id, &options);
        checked.map_err(|why| not_started(why, card, runtime, ask))?;
        if args.parent_ok != Some(true) {
            ask.refuse_parent(card)?;
        }

        let works_in = WorksIn::of(card, Some(board));
        let rex = works_in.rex.filter(|_| runtime == RuntimeKind::Rex);
        let model = if let Some(rex) = rex {
            let usual = rex.models.as_ref().and_then(|by| by.agent.as_ref());
            let cli = ask.engine.settings().rex.default_cli.card;
            let choice = rex_choice(args.cli.as_deref(), args.model.as_deref(), usual, cli)?;
            options.rex = Some(choice);
            given(args.model.as_deref()).map(str::to_owned)
        } else {
            // Looked up before the project is saved, so a wrong model changes nothing.
            options.model = args.t3_model(ask)?;
            let model = options.model.as_ref();
            let model = model.map(|m| format!("{}/{}", m.provider, m.model));
            if let Some(project) = given(args.project.as_deref()) {
                let project = ask.t3_project(project)?;
                let lookups = &ask.engine.ports().lookups;
                let base = lookups.default_branch(&project.workspace_root);
                let own = T3Workspace::for_project(&project, board.t3.as_ref(), base.as_deref());
                let field = CardField::T3(Some(own));
                ask.engine.apply(CardCommand::Edit(card.id, vec![field]))?;
            } else if works_in.t3.is_none() {
                return Err(Refusal::NoProject {
                    title: card.title.clone(),
                    board: board.name.clone(),
                }
                .into());
            }
            if !ask.engine.ports().lookups.t3_installed() {
                return Err(Refusal::NoT3.into());
            }
            model
        };

        let started = desk.monitor.start_agent(card.id, &options);
        let (answer, _) = started.map_err(|why| not_started(why, card, runtime, ask))?;
        let title = &card.title;
        let link = DeepLink::Card(card.id).markdown();
        if answer == outbound::Answer::DryRun {
            let would = format!("an agent would have been started on \"{title}\"");
            return Ok(ask.card_now(card, format!("{} {link}", dry_run(&would)))?);
        }
        let view = ask.engine.view();
        let agent = view.card(card.id).and_then(|card| card.agent.as_ref());
        let thread = agent.map(|a| a.thread_id.to_string()).unwrap_or_default();
        let model = model.map_or_else(String::new, |model| format!(", model {model}"));
        let said = match rex {
            Some(_) => format!("Started a Rex agent on \"{title}\" ({thread}{model}). {link}"),
            None => format!("Started an agent on \"{title}\" (thread {thread}{model}). {link}"),
        };
        Ok(ask.card_now(card, said)?)
    }
}

/// The card whose agent a tool is about.
#[derive(Deserialize)]
pub(super) struct CardArgs {
    card: Option<String>,
    board: Option<String>,
}

pub(super) struct DetachAgent;

#[derive(Serialize)]
pub(super) struct Detached {
    card: String,
    detached_thread_id: String,
}

impl Tool for DetachAgent {
    type Args = CardArgs;
    type Output = Detached;

    fn run(args: CardArgs, ask: &Ask<'_>) -> Result<Answer<Detached>, ToolError> {
        let (card, agent) = ask.card_agent(args.card.as_deref(), args.board.as_deref())?;
        let detached = ask.desk()?.monitor.detach(card.id);
        let detached = detached.map_err(|why| Refusal::NotDetached(ask.why(&why)))?;
        let place = match agent.effective_runtime() {
            RuntimeKind::T3 => "T3 Code",
            RuntimeKind::Rex => "Rex",
        };
        let dry = match detached {
            outbound::Answer::Done(()) => "",
            outbound::Answer::DryRun => " This is a dry run, so its pane wasn't let go of.",
        };
        let said = format!(
            "Detached the agent (thread {}) from \"{}\". The session stays in {place}; Clawban no longer tracks it.{dry} {}",
            agent.thread_id,
            card.title,
            DeepLink::Card(card.id).markdown()
        );
        let detached = Detached {
            card: card.id.to_string(),
            detached_thread_id: agent.thread_id.to_string(),
        };
        Ok(Answer::Fenced(said, detached))
    }
}

pub(super) struct SettleThread;

#[derive(Deserialize)]
pub(super) struct SettleArgs {
    card: Option<String>,
    board: Option<String>,
    settled: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct Settled {
    card: String,
    thread_id: String,
    settled: bool,
}

impl Tool for SettleThread {
    type Args = SettleArgs;
    type Output = Settled;

    fn run(args: SettleArgs, ask: &Ask<'_>) -> Result<Answer<Settled>, ToolError> {
        let (card, agent) = ask.card_agent(args.card.as_deref(), args.board.as_deref())?;
        let settled = args.settled.unwrap_or(true);
        let is_rex = agent.effective_runtime() == RuntimeKind::Rex;
        let link = DeepLink::Card(card.id).markdown();
        if is_rex && !settled {
            const WHY: &str = "Rex panes cannot be unsettled; start or re-attach a pane instead.";
            return Err(ToolError::NotInRex {
                why: WHY,
                hint: WHY,
            });
        }
        if settled && agent.status.is_active() {
            return Err(Refusal::StillRunning(card.title.clone(), link).into());
        }
        let desk = ask.desk()?;
        let done = desk
            .monitor
            .set_settled(card.id, settled, Worktree::Keep, Asker::Tool);
        let (answer, _) = done.map_err(|why| Refusal::NotSettled {
            what: if settled { "settle" } else { "unsettle" },
            thread: agent.thread_id.clone(),
            why: ask.why(&why),
        })?;
        let what = if settled { "Settled" } else { "Unsettled" };
        let place = if is_rex { "Rex pane" } else { "T3 thread" };
        let title = &card.title;
        let is_dry = answer == outbound::Answer::DryRun;
        let said = if is_dry {
            let what = what.to_lowercase();
            dry_run(&format!(
                "the {place} for \"{title}\" would have been {what}"
            ))
        } else {
            format!("{what} the {place} for \"{title}\".")
        };
        let info = Settled {
            card: card.id.to_string(),
            thread_id: agent.thread_id.to_string(),
            // In a dry run it is as it was.
            settled: if is_dry { agent.settled } else { settled },
        };
        Ok(Answer::Fenced(format!("{said} {link}"), info))
    }
}
