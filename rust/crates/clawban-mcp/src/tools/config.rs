//! Making boards, setting them up and deleting them.

use std::collections::BTreeMap;

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::LinearLink;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::{
    ByRole, RexCliChoice, RexWorkspace, T3Workspace, ThreadModel,
};
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::model::is_branch_name;
use clawban_engine::command::{
    BoardCommand, BoardDraft, BoardField, ColumnsDraft, Command, CommandError, CoordinatorCommand,
};
use clawban_engine::for_mcp::{is_valid_model, resolve};
use clawban_engine::outbound::{self, ProjectDraft};
use serde::Deserialize;

use super::args::{Labels, given_null};
use super::lookup::{given, is_same};
use super::refusal::Refusal;
use super::show::BoardInfo;
use super::{Answer, Ask, Tool, ToolError, dry_run, icon, outside};

impl Ask<'_> {
    /// `said`, and the board as it is now, with the prose on it fenced.
    pub(super) fn board_now(
        &self,
        board: BoardId,
        said: String,
    ) -> Result<Answer<BoardInfo>, ToolError> {
        let view = self.engine.view();
        let board = view.board(board).ok_or(CommandError::BoardGone)?;
        Ok(Answer::Fenced(said, BoardInfo::of(board, &view)))
    }

    /// The repo `name` means, among those the user registered, set up for a board.
    fn repo(&self, name: &str) -> Result<RexWorkspace, Refusal> {
        let settings = self.engine.settings();
        let repos = &settings.rex.local_repos;
        let path = self.in_home(name);
        let real = path.canonicalize().unwrap_or(path);
        let found = repos
            .iter()
            .find(|r| std::path::Path::new(&r.path) == real || is_same(&r.title, name));
        let repo = found.ok_or_else(|| {
            let all = repos.iter().map(|r| format!("{} ({})", r.title, r.path));
            let all = all.collect::<Vec<_>>().join(", ");
            let all = if all.is_empty() {
                all
            } else {
                format!(" Registered: {all}.")
            };
            Refusal::UnknownRepo(name.to_owned(), all)
        })?;
        Ok(RexWorkspace {
            repo_title: repo.title.clone(),
            base_branch: repo.default_branch.clone(),
            use_clove: repo.uses_clove,
            ..RexWorkspace::new(repo.path.clone())
        })
    }
}

pub(super) fn cli(name: &str) -> Result<RexCli, Refusal> {
    match name.to_lowercase().as_str() {
        "claude" => Ok(RexCli::Claude),
        "codex" => Ok(RexCli::Codex),
        "agy" => Ok(RexCli::Agy),
        _ => Err(Refusal::Cli(name.to_owned())),
    }
}

/// The CLI and model for a session in Rex: what the caller names, else the board's usual, else the user's.
pub(super) fn rex_choice(
    named: Option<&str>,
    model: Option<&str>,
    usual: Option<&RexCliChoice>,
    default: RexCli,
) -> Result<RexCliChoice, Refusal> {
    let named = given(named).map(cli).transpose()?;
    let model = given(model);
    if let Some(model) = model.filter(|m| !is_valid_model(m)) {
        return Err(Refusal::ModelSlug(model.to_owned()));
    }
    Ok(RexCliChoice {
        cli: named.or(usual.map(|u| u.cli)).unwrap_or(default),
        model: model
            .map(str::to_owned)
            .or_else(|| usual.and_then(|u| u.model.clone())),
    })
}

pub(super) struct CreateBoard;

#[derive(Deserialize)]
pub(super) struct NewBoardArgs {
    name: Option<String>,
    kind: Option<String>,
    icon_emoji: Option<String>,
    icon_image_url: Option<String>,
    pr_labels: Option<Labels>,
    models: Option<BTreeMap<String, Option<ModelArg>>>,
    auto_move_cards: Option<bool>,
    move_to_review_on_finish: Option<bool>,
    start_mate: Option<bool>,
    #[serde(flatten)]
    rex: RexArgs,
    base_branch: Option<String>,
    t3_project: Option<String>,
    linear_team: Option<String>,
    linear_project_id: Option<String>,
    create_linear_project: Option<NewProject>,
    make_me_mate: Option<bool>,
    mate_thread_id: Option<String>,
    mate_instructions: Option<String>,
}

/// A Linear project to make for the board.
#[derive(Deserialize)]
struct NewProject {
    name: Option<String>,
    description: Option<String>,
}

/// The team a new board mirrors, and its workflow.
struct Mirrored {
    link: LinearLink,
    columns: ColumnsDraft,
    /// Still to be made. The board is only for this one then.
    new: Option<ProjectDraft>,
}

impl NewBoardArgs {
    /// The T3 project its agents work in, when they are to.
    fn t3(&self, ask: &Ask<'_>) -> Result<Option<T3Workspace>, Refusal> {
        let Some(project) = given(self.t3_project.as_deref()) else {
            return Ok(None);
        };
        let base = given(self.base_branch.as_deref());
        let mut t3 = T3Workspace::for_project(&ask.t3_project(project)?, None, base);
        t3.auto_move_cards = self.auto_move_cards.unwrap_or(true);
        t3.move_to_review_on_finish = self.move_to_review_on_finish == Some(true);
        Ok(Some(t3))
    }

    /// What the board mirrors. Makes nothing yet.
    fn linear(&self, ask: &Ask<'_>) -> Result<Mirrored, ToolError> {
        let linear = ask.linear()?;
        let team = outside::team(&linear, self.linear_team.as_deref())?;
        let new = self.create_linear_project.as_ref();
        let new = new.map(|new| {
            let name = given(new.name.as_deref()).ok_or(Refusal::NoProjectName)?;
            Ok::<_, Refusal>(ProjectDraft {
                name: name.to_owned(),
                description: new.description.clone(),
                teams: vec![team.id.clone()],
            })
        });
        let new = new.transpose()?;
        let project = given(self.linear_project_id.as_deref())
            .filter(|_| new.is_none())
            .map(|text| outside::project(&linear, &team, text))
            .transpose()?;
        let states = linear.states(&team.id).map_err(Refusal::from)?;
        let link = LinearLink {
            team_id: team.id,
            team_key: team.key,
            team_name: team.name,
            project_id: project.as_ref().map(|p| p.id.clone()),
            project_name: project.map(|p| p.name),
            last_synced_at: None,
            last_sync_error: None,
        };
        let columns = ColumnsDraft::Workflow(states);
        Ok(Mirrored { link, columns, new })
    }
}

/// Where a board's Rex agents work, and with what.
#[derive(Deserialize)]
pub(super) struct RexArgs {
    runtime: Option<String>,
    repo: Option<String>,
    cli: Option<String>,
    model: Option<String>,
}

impl RexArgs {
    /// The repo, when the board is to use Rex. `base` is the branch to start from, when it isn't the repo's own.
    pub(super) fn repo(
        &self,
        ask: &Ask<'_>,
        base: Option<&str>,
    ) -> Result<Option<RexWorkspace>, Refusal> {
        let runtime = given(self.runtime.as_deref()).map(str::to_lowercase);
        if !matches!(runtime.as_deref(), None | Some("t3" | "rex")) {
            return Err(Refusal::Runtime);
        }
        let repo = given(self.repo.as_deref());
        if runtime.as_deref() != Some("rex") && repo.is_none() {
            return Ok(None);
        }
        let settings = ask.engine.settings();
        if !settings.rex.enabled {
            return Err(Refusal::RexIsOff);
        }
        let mut rex = ask.repo(repo.ok_or(Refusal::NoRepo)?)?;
        if let Some(base) = given(base) {
            base.clone_into(&mut rex.base_branch);
        }
        if !is_branch_name(&rex.base_branch) {
            return Err(Refusal::BaseBranch(rex.base_branch));
        }
        let (cli, model) = (self.cli.as_deref(), self.model.as_deref());
        let choice = rex_choice(cli, model, None, settings.rex.default_cli.card)?;
        if given(cli).or(given(model)).is_some() {
            rex.models = Some(ByRole {
                captain: Some(choice.clone()),
                minion: Some(choice.clone()),
                agent: Some(choice),
            });
        }
        Ok(Some(rex))
    }
}

impl Tool for CreateBoard {
    type Args = NewBoardArgs;
    type Output = BoardInfo;

    fn run(args: NewBoardArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let name = given(args.name.as_deref()).ok_or(Refusal::NoName)?;
        let kind = args.kind.as_deref().unwrap_or("personal").to_lowercase();
        if !["personal", "linear"].contains(&kind.as_str()) {
            return Err(Refusal::Kind.into());
        }
        // All of it is looked at before anything is made, so a mistake leaves no board behind.
        let emoji = given(args.icon_emoji.as_deref());
        let address = given(args.icon_image_url.as_deref());
        if emoji.is_some() && address.is_some() {
            return Err(Refusal::TwoIcons.into());
        }
        let lookups = &ask.engine.ports().lookups;
        let image = address.map(|address| lookups.picture(address));
        let image = image.transpose().map_err(Refusal::from)?;
        let icon = emoji.map(icon::emoji).transpose()?;
        let models = ask.models(args.models.as_ref(), None)?;
        let mut rex = args.rex.repo(ask, args.base_branch.as_deref())?;
        if let Some(rex) = &mut rex {
            rex.auto_move_cards = args.auto_move_cards.unwrap_or(true);
            rex.move_to_review_on_finish = args.move_to_review_on_finish == Some(true);
        }
        let starts = args.start_mate == Some(true);
        let t3 = if rex.is_none() { args.t3(ask)? } else { None };
        let has_project = rex.is_some() || t3.is_some();
        if starts && !has_project {
            return Err(Refusal::StartNeedsProject.into());
        }
        let mut notes = Vec::new();
        let (linear, columns) = if kind == "linear" {
            let Mirrored {
                mut link,
                columns,
                new,
            } = args.linear(ask)?;
            // The last thing that can go wrong, as nothing takes a project back.
            if let Some(new) = new {
                let made = ask.desk()?.tools.out.create_project(&new);
                match made.map_err(|why| Refusal::ProjectNotMade(ask.why(&why)))? {
                    outbound::Answer::Done(project) => {
                        let at = project.url.map(|url| format!(" ({url})"));
                        let at = at.unwrap_or_default();
                        notes.push(format!("Created Linear project \"{}\"{at}.", project.name));
                        link.project_id = Some(project.id);
                        link.project_name = Some(project.name);
                    }
                    // Without the project the board would mirror the whole team.
                    outbound::Answer::DryRun => {
                        let would = format!(
                            "the Linear project \"{}\" and the board \"{name}\" for it would have been made",
                            new.name
                        );
                        return Ok(Answer::Said(dry_run(&would)));
                    }
                }
            }
            (Some(link), columns)
        } else {
            (None, ColumnsDraft::Project)
        };
        let is_linear = linear.is_some();

        let captain = given(args.mate_thread_id.as_deref())
            .or(ask.thread.map(|t| t.as_str()))
            .filter(|_| !starts && args.make_me_mate != Some(false));
        if let Some(thread) = captain {
            notes.push(format!("Captain thread: {thread}."));
        } else if !starts && args.make_me_mate != Some(false) {
            let unknown = "No captain set: the calling thread's id is unknown. Use clawban_set_mate with a thread_id.";
            notes.push(unknown.to_owned());
        }
        if !has_project {
            let unlinked = "No T3 project linked, so agents can't be started on its cards yet.";
            notes.push(unlinked.to_owned());
        }
        let labels = args.pr_labels.map(|l| l.names()).unwrap_or_default();
        let fields = vec![
            BoardField::Icon(icon),
            BoardField::Linear(linear),
            BoardField::T3(t3),
            BoardField::Rex(rex),
            BoardField::Models(models),
            BoardField::PrLabels(labels),
            BoardField::CaptainInstructions(args.mate_instructions),
        ];
        let draft = BoardDraft {
            name: name.to_owned(),
            columns,
            fields,
        };
        let made = ask
            .engine
            .apply(BoardCommand::Create(Box::new(draft)))?
            .made;
        let id = made.board().ok_or(CommandError::BoardGone)?;
        if let Some(thread) = captain {
            let captain = Captain::new(thread, ask.engine.now());
            let captain = Some(Box::new(captain));
            ask.engine
                .apply(CoordinatorCommand::SetCaptain(id, captain))?;
        }
        if let Some(image) = image {
            let image = image.bytes;
            let set = BoardCommand::SetIconImage { board: id, image };
            if let Err(why) = ask.engine.apply(set) {
                notes.push(format!("Couldn't save the icon image: {why}"));
            }
        }
        if is_linear && let Some(desk) = ask.engine.services() {
            desk.syncer.sync_now();
            notes.push("Its cards come with the first Linear sync, in a few seconds.".to_owned());
        }
        if starts {
            // The board is there by now, so what goes wrong is told along with it.
            let started = ask.start_crew(id);
            notes.push(started.unwrap_or_else(|why| {
                format!("The captain didn't start: {}", why.said(ask.fence))
            }));
        }
        let link = DeepLink::Board(id).markdown();
        let kind = if is_linear { "Linear" } else { "personal" };
        notes.insert(0, format!("Created board \"{name}\" ({kind}). {link}"));
        ask.board_now(id, notes.join("\n"))
    }
}

/// `"provider/model"`, or the two apart.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a model must be a string (\"provider/model\" or model name), {\"provider\", \"model\"}, or empty string."
)]
pub(super) enum ModelArg {
    Name(String),
    Apart {
        #[serde(default)]
        model: String,
        provider: Option<String>,
    },
}

impl Ask<'_> {
    /// The board's models after `asked`. One set to nothing goes back to what the settings say.
    fn models(
        &self,
        asked: Option<&BTreeMap<String, Option<ModelArg>>>,
        now: Option<ByRole<ThreadModel>>,
    ) -> Result<Option<ByRole<ThreadModel>>, Refusal> {
        let Some(asked) = asked else {
            return Ok(now);
        };
        // Before the rest, whose names say more.
        for key in asked.keys() {
            if !["all", "captain", "mate", "minion", "agent"].contains(&key.as_str()) {
                return Err(Refusal::ModelKey(key.clone()));
            }
        }
        let providers = self.engine.ports().lookups.t3_models();
        let mut models = now.unwrap_or_default();
        let choose = |key: &str, model: &Option<ModelArg>| {
            let (model, provider) = match model {
                None => return Ok(None),
                Some(ModelArg::Name(name)) => match given(Some(name)) {
                    None => return Ok(None),
                    Some(name) => (name, None),
                },
                Some(ModelArg::Apart { model, provider }) => {
                    let model = given(Some(model));
                    let model = model.ok_or_else(|| Refusal::ModelWithoutName(key.to_owned()))?;
                    (model, given(provider.as_deref()))
                }
            };
            let found = resolve(model, provider, &providers);
            found
                .map(Some)
                .map_err(|why| Refusal::Model(key.to_owned(), why))
        };
        if let Some(model) = asked.get("all") {
            let model = choose("all", model)?;
            models = ByRole {
                captain: model.clone(),
                minion: model.clone(),
                agent: model,
            };
        }
        // "mate" is the captain's name on the wire, and counts when both are there.
        if let Some(model) = asked.get("mate").or_else(|| asked.get("captain")) {
            models.captain = choose("mate", model)?;
        }
        if let Some(model) = asked.get("minion") {
            models.minion = choose("minion", model)?;
        }
        if let Some(model) = asked.get("agent") {
            models.agent = choose("agent", model)?;
        }
        let has_any = models.captain.is_some() || models.minion.is_some() || models.agent.is_some();
        Ok(has_any.then_some(models))
    }
}

pub(super) struct UpdateBoard;

#[derive(Deserialize)]
pub(super) struct BoardArgs {
    board: Option<String>,
    name: Option<String>,
    t3_project: Option<String>,
    base_branch: Option<String>,
    auto_move_cards: Option<bool>,
    move_to_review_on_finish: Option<bool>,
    models: Option<BTreeMap<String, Option<ModelArg>>>,
    #[serde(default, deserialize_with = "given_null")]
    mate_instructions: Option<Option<String>>,
    notify_mate: Option<bool>,
    auto_settle_on_done: Option<bool>,
}

/// The board's T3 project, which `key` is a setting of.
fn linked<'t>(
    t3: &'t mut Option<T3Workspace>,
    key: &'static str,
) -> Result<&'t mut T3Workspace, Refusal> {
    t3.as_mut().ok_or(Refusal::NeedsProject(key))
}

impl Tool for UpdateBoard {
    type Args = BoardArgs;
    type Output = BoardInfo;

    fn run(args: BoardArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        let mut changed = Vec::new();
        let mut commands: Vec<Command> = Vec::new();
        let edit = |field| Command::from(BoardCommand::Edit(board.id, field));
        if let Some(name) = &args.name {
            let name = given(Some(name)).ok_or(Refusal::EmptyName)?;
            commands.push(BoardCommand::Rename(board.id, name.to_owned()).into());
            changed.push("name");
        }
        let mut t3 = board.t3.clone();
        let base = given(args.base_branch.as_deref());
        if let Some(project) = given(args.t3_project.as_deref()) {
            let project = ask.t3_project(project)?;
            let detected = || {
                let lookups = &ask.engine.ports().lookups;
                lookups.default_branch(&project.workspace_root)
            };
            // Another project keeps the board's settings, as they are about the board.
            let before = t3.take();
            let base = base.map(str::to_owned);
            let base = base.or_else(|| before.as_ref().map(|t| t.base_branch.clone()));
            let base = base.or_else(detected);
            let new = T3Workspace::for_project(&project, None, base.as_deref());
            t3 = Some(match before {
                Some(before) => T3Workspace {
                    project_id: new.project_id,
                    project_title: new.project_title,
                    workspace_root: new.workspace_root,
                    base_branch: new.base_branch,
                    ..before
                },
                None => new,
            });
            changed.push("t3_project");
        } else if let Some(base) = base {
            base.clone_into(&mut linked(&mut t3, "base_branch")?.base_branch);
            changed.push("base_branch");
        }
        if let Some(on) = args.auto_move_cards {
            linked(&mut t3, "auto_move_cards")?.auto_move_cards = on;
            changed.push("auto_move_cards");
        }
        if let Some(on) = args.move_to_review_on_finish {
            linked(&mut t3, "move_to_review_on_finish")?.move_to_review_on_finish = on;
            changed.push("move_to_review_on_finish");
        }
        if t3 != board.t3 {
            commands.push(edit(BoardField::T3(t3)));
        }
        if args.models.is_some() {
            let models = ask.models(args.models.as_ref(), board.models.clone())?;
            commands.push(edit(BoardField::Models(models)));
            changed.push("models");
        }
        if let Some(text) = args.mate_instructions {
            commands.push(edit(BoardField::CaptainInstructions(text)));
            changed.push("mate_instructions");
        }
        if let Some(on) = args.notify_mate {
            commands.push(edit(BoardField::NotifyCaptain(on)));
            changed.push("notify_mate");
        }
        if let Some(on) = args.auto_settle_on_done {
            commands.push(edit(BoardField::AutoSettleOnDone(on)));
            changed.push("auto_settle_on_done");
        }
        if changed.is_empty() {
            return Err(Refusal::NothingToUpdate.into());
        }
        ask.engine.apply_all(commands)?;
        let view = ask.engine.view();
        let now = view.board(board.id).ok_or(CommandError::BoardGone)?;
        let link = DeepLink::Board(now.id).markdown();
        let said = format!("Updated \"{}\" ({}). {link}", now.name, changed.join(", "));
        Ok(Answer::Fenced(said, BoardInfo::of(now, &view)))
    }
}

pub(super) struct DeleteBoard;

#[derive(Deserialize)]
pub(super) struct DeleteArgs {
    board: Option<String>,
    confirm_name: Option<String>,
}

impl Tool for DeleteBoard {
    type Args = DeleteArgs;
    type Output = ();

    fn run(args: DeleteArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        if args.confirm_name.as_deref().map(str::trim) != Some(&board.name) {
            return Err(Refusal::ConfirmName(board.name.clone()).into());
        }
        if board.linear.is_some() {
            return Err(Refusal::LinearBoard(board.name.clone()).into());
        }
        let mut cards = ask.view.cards_on(board.id);
        let is_busy =
            |c: &&clawban_domain::card::Card| c.agent.as_ref().is_some_and(|a| a.is_live());
        if let Some(busy) = cards.find(is_busy) {
            return Err(Refusal::AgentAtWork(busy.title.clone()).into());
        }
        let count = ask.view.cards_on(board.id).count();
        ask.engine.apply(BoardCommand::Delete(board.id))?;
        let said = format!("Deleted board \"{}\" and its {count} card(s).", board.name);
        Ok(Answer::Said(said))
    }
}

pub(super) struct SetPrLabels;

#[derive(Deserialize)]
pub(super) struct LabelArgs {
    board: Option<String>,
    labels: Option<Labels>,
}

impl Tool for SetPrLabels {
    type Args = LabelArgs;
    type Output = BoardInfo;

    fn run(args: LabelArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        let labels = args.labels.ok_or(Refusal::NoLabels)?.names();
        let said = if labels.is_empty() {
            format!("PRs on \"{}\" won't be labelled any more.", board.name)
        } else {
            format!(
                "New agent PRs on \"{}\" will be labelled {}. PRs already open keep their labels; the user can label \
                 them with Label existing PRs in Board Settings.",
                board.name,
                labels.join(", ")
            )
        };
        let labels = BoardField::PrLabels(labels);
        ask.engine.apply(BoardCommand::Edit(board.id, labels))?;
        let link = DeepLink::Board(board.id).markdown();
        ask.board_now(board.id, format!("{said} {link}"))
    }
}
