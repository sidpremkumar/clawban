//! What the board settings sheet has filled in, and what saving it changes. Nothing here draws or asks anything.

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::column::{Column, ColumnRole};
use clawban_domain::board::workspace::{
    ByRole, RexCliChoice, RexWorkspace, T3Project, T3Workspace, ThreadModel,
};
use clawban_domain::board::{Board, BoardIcon, PERSONAL_COLUMNS};
use clawban_domain::card::Card;
use clawban_domain::color::HexColor;
use clawban_domain::ids::{BoardId, ColumnId, LinearProjectId, LinearTeamId};
use clawban_domain::pr::labels;
use clawban_engine::command::{BoardCommand, BoardField, ColumnField, Command};
use clawban_engine::sync::suggest::Prefill;
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::due_today;
use clawban_integrations::rex::models::is_valid_model;
use clawban_store::settings::Settings;
use rune::TextEdit;

/// What a new board is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Personal,
    Linear,
    DueDay,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconKind {
    #[default]
    Symbol,
    Emoji,
    Image,
}

/// A column as the sheet leaves it.
#[derive(Clone)]
pub struct ColumnDraft {
    /// The column of the board it is; `None` for a new one.
    pub was: Option<Column>,
    /// Tells it from the others while they move.
    pub key: usize,
    pub name: TextEdit,
    pub role: ColumnRole,
    pub custom: Option<HexColor>,
    pub hidden: bool,
}

impl ColumnDraft {
    fn new(key: usize, name: &str, role: ColumnRole) -> Self {
        Self {
            was: None,
            key,
            name: TextEdit::new(name),
            role,
            custom: None,
            hidden: false,
        }
    }

    fn of(key: usize, column: &Column) -> Self {
        Self {
            custom: column.custom_color_hex,
            hidden: column.hidden,
            was: Some(column.clone()),
            ..Self::new(key, &column.name, column.role)
        }
    }

    /// The colour Linear gave it.
    pub fn synced(&self) -> Option<HexColor> {
        self.was.as_ref().and_then(Column::synced_color)
    }

    fn id(&self) -> Option<ColumnId> {
        self.was.as_ref().map(|column| column.id)
    }
}

/// A Rex role's CLI and model. Without a CLI, Settings has it.
#[derive(Clone, Default)]
pub struct RoleDraft {
    pub cli: Option<RexCli>,
    pub model: TextEdit,
}

impl RoleDraft {
    fn of(choice: Option<&RexCliChoice>) -> Self {
        let model = choice.and_then(|choice| choice.model.as_deref());
        Self {
            cli: choice.map(|choice| choice.cli),
            model: TextEdit::new(model.unwrap_or_default()),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.cli.is_none() || is_valid_optional_model(&self.model.text)
    }

    fn choice(&self) -> Option<RexCliChoice> {
        let model = Some(self.model.text.trim()).filter(|m| !m.is_empty() && is_valid_model(m));
        Some(RexCliChoice {
            cli: self.cli?,
            model: model.map(str::to_owned),
        })
    }
}

/// Nothing leaves the CLI its own default.
pub fn is_valid_optional_model(slug: &str) -> bool {
    let slug = slug.trim();
    slug.is_empty() || is_valid_model(slug)
}

/// Where the board's cards go to work.
#[derive(Clone)]
pub struct Agents {
    pub on: bool,
    pub runtime: RuntimeKind,
    pub project: Option<T3Project>,
    pub repo: Option<String>,
    pub base: TextEdit,
    pub worktrees: bool,
    pub moves_cards: bool,
    pub moves_to_review: bool,
    pub settles: bool,
    /// Rex makes its worktrees with Clove.
    pub rex_clove: bool,
    pub approves_steps: bool,
    pub removes_clean: bool,
    /// T3 makes the repo's worktrees with Clove, once changed here. It is the repo's setting, not the board's.
    pub t3_clove: Option<bool>,
    pub models: ByRole<ThreadModel>,
    pub card: RoleDraft,
    pub captain: RoleDraft,
    pub minion: RoleDraft,
    session_name: Option<String>,
}

impl Agents {
    fn new(runtime: RuntimeKind) -> Self {
        Self {
            on: false,
            runtime,
            project: None,
            repo: None,
            base: TextEdit::new("main"),
            worktrees: true,
            moves_cards: true,
            moves_to_review: false,
            settles: true,
            rex_clove: true,
            approves_steps: false,
            removes_clean: false,
            t3_clove: None,
            models: ByRole::default(),
            card: RoleDraft::default(),
            captain: RoleDraft::default(),
            minion: RoleDraft::default(),
            session_name: None,
        }
    }

    fn of(board: &Board, runtime: RuntimeKind) -> Self {
        let mut agents = Self::new(runtime);
        agents.settles = board.auto_settle_on_done;
        agents.models = board.models.clone().unwrap_or_default();
        agents.work_in(board.t3.as_ref(), board.rex.as_ref());
        if let Some(rex) = &board.rex {
            agents.session_name.clone_from(&rex.session_name);
        }
        agents
    }

    /// Takes over where a board's agents work, and how.
    fn work_in(&mut self, t3: Option<&T3Workspace>, rex: Option<&RexWorkspace>) {
        if let Some(rex) = rex {
            self.on = true;
            self.runtime = RuntimeKind::Rex;
            self.repo = Some(rex.repo_path.clone());
            self.base = TextEdit::new(&rex.base_branch);
            self.moves_cards = rex.auto_move_cards;
            self.moves_to_review = rex.move_to_review_on_finish;
            self.worktrees = !rex.project_folder;
            self.rex_clove = rex.use_clove;
            self.approves_steps = rex.approve_clove_steps;
            self.removes_clean = rex.auto_remove_clean_worktree;
            let models = rex.models.as_ref();
            self.captain = RoleDraft::of(models.and_then(|m| m.captain.as_ref()));
            self.minion = RoleDraft::of(models.and_then(|m| m.minion.as_ref()));
            self.card = RoleDraft::of(models.and_then(|m| m.agent.as_ref()));
        } else if let Some(t3) = t3 {
            self.on = true;
            self.runtime = RuntimeKind::T3;
            self.project = Some(T3Project {
                id: t3.project_id.clone(),
                title: t3.project_title.clone(),
                workspace_root: t3.workspace_root.clone(),
            });
            self.base = TextEdit::new(&t3.base_branch);
            self.moves_cards = t3.auto_move_cards;
            self.moves_to_review = t3.move_to_review_on_finish;
            self.worktrees = !t3.project_folder;
        }
    }

    /// Lets go of a project that T3 doesn't have, so the user picks another.
    pub fn keep_to(&mut self, projects: &[T3Project]) {
        let is_known = |own: &T3Project| projects.iter().any(|project| project.id == own.id);
        if self.runtime == RuntimeKind::T3 && self.project.as_ref().is_some_and(|p| !is_known(p)) {
            self.project = None;
            self.on = false;
        }
    }

    /// The folder its agents work in or beside.
    pub fn folder(&self) -> Option<&str> {
        match self.runtime {
            RuntimeKind::Rex => self.repo.as_deref(),
            RuntimeKind::T3 => self.project.as_ref().map(|p| p.workspace_root.as_str()),
        }
    }

    /// The branch new worktrees are cut from.
    fn base(&self) -> String {
        let typed = self.base.text.trim();
        if typed.is_empty() { "main" } else { typed }.to_owned()
    }

    fn t3(&self) -> Option<T3Workspace> {
        let project = self.project.as_ref()?;
        (self.on && self.runtime == RuntimeKind::T3).then(|| T3Workspace {
            base_branch: self.base(),
            auto_move_cards: self.moves_cards,
            move_to_review_on_finish: self.moves_to_review,
            project_folder: !self.worktrees,
            ..T3Workspace::for_project(project, None, None)
        })
    }

    fn rex(&self, settings: &Settings) -> Option<RexWorkspace> {
        let path = self.repo.as_deref().filter(|path| !path.is_empty())?;
        if !self.on || self.runtime != RuntimeKind::Rex {
            return None;
        }
        let new = RexWorkspace::new(path);
        let known = settings.rex.local_repos.iter().find(|r| r.path == path);
        Some(RexWorkspace {
            repo_title: known.map_or(new.repo_title.clone(), |repo| repo.title.clone()),
            base_branch: self.base(),
            auto_move_cards: self.moves_cards,
            move_to_review_on_finish: self.moves_to_review,
            project_folder: !self.worktrees,
            use_clove: self.rex_clove,
            approve_clove_steps: self.approves_steps,
            auto_remove_clean_worktree: self.removes_clean,
            session_name: self.session_name.clone(),
            models: self.rex_models(),
            ..new
        })
    }

    fn rex_models(&self) -> Option<ByRole<RexCliChoice>> {
        let models = ByRole {
            captain: self.captain.choice(),
            minion: self.minion.choice(),
            agent: self.card.choice(),
        };
        (models != ByRole::default()).then_some(models)
    }

    /// The models of T3 threads: a board on Rex has none.
    fn t3_models(&self) -> Option<ByRole<ThreadModel>> {
        let counts = !self.on || self.runtime == RuntimeKind::T3;
        (counts && self.models != ByRole::default()).then(|| self.models.clone())
    }

    fn is_complete(&self) -> bool {
        match self.runtime {
            _ if !self.on => true,
            RuntimeKind::T3 => self.project.is_some(),
            RuntimeKind::Rex => {
                let roles = [&self.card, &self.captain, &self.minion];
                self.repo.as_ref().is_some_and(|path| !path.is_empty())
                    && roles.iter().all(|role| role.is_valid())
            }
        }
    }
}

#[derive(Clone)]
pub struct Draft {
    /// The board it changes; `None` makes one.
    pub board: Option<BoardId>,
    pub kind: Kind,
    pub name: TextEdit,
    /// The name a day board got by itself. It follows the day until the user types another.
    suggested: Option<String>,

    pub icon: IconKind,
    pub symbol: String,
    pub emoji: TextEdit,
    /// The board's saved picture.
    pub picture: Option<String>,
    /// One picked or downloaded here. It is saved with the rest.
    pub new_picture: Option<Vec<u8>>,
    pub picture_url: TextEdit,

    pub team: Option<LinearTeamId>,
    pub project: Option<LinearProjectId>,

    pub day: TextEdit,
    pub overdue: bool,
    pub day_instructions: TextEdit,

    pub is_review: bool,
    pub agents: Agents,
    /// With commas between, as they are typed where they can't be picked.
    pub labels: TextEdit,

    /// A new Linear board gets a captain and a minion once it is made.
    pub starts_captain: bool,
    pub notifies_captain: bool,
    pub instructions: TextEdit,

    pub columns: Vec<ColumnDraft>,
    next_key: usize,
}

impl Draft {
    /// A new board, filled in for the user's day.
    pub fn new(settings: &Settings, today: Day) -> Self {
        let columns = PERSONAL_COLUMNS.iter().enumerate();
        let runtime = if settings.rex.enabled {
            RuntimeKind::Rex
        } else {
            RuntimeKind::T3
        };
        Self {
            board: None,
            kind: Kind::Personal,
            name: TextEdit::default(),
            suggested: None,
            icon: IconKind::Symbol,
            symbol: "checklist".to_owned(),
            emoji: TextEdit::default(),
            picture: None,
            new_picture: None,
            picture_url: TextEdit::default(),
            team: None,
            project: None,
            day: TextEdit::new(today.to_string()),
            overdue: false,
            day_instructions: TextEdit::new(&settings.due_today.instructions),
            is_review: false,
            agents: Agents::new(runtime),
            labels: TextEdit::default(),
            starts_captain: false,
            notifies_captain: true,
            instructions: TextEdit::default(),
            columns: columns
                .map(|(key, (name, role))| ColumnDraft::new(key, name, *role))
                .collect(),
            next_key: PERSONAL_COLUMNS.len(),
        }
    }

    /// A new board for a suggested project, whose captain starts once it is made.
    pub fn filled(prefill: &Prefill, settings: &Settings, today: Day) -> Self {
        let mut new = Self::new(settings, today);
        new.kind = Kind::Linear;
        new.name = TextEdit::new(&prefill.name);
        new.starts_captain = true;
        let (t3, rex) = (prefill.t3.as_ref(), prefill.rex.as_ref());
        new.agents.work_in(t3, rex);
        new
    }

    /// The board as it is.
    pub fn of(board: &Board, settings: &Settings, today: Day) -> Self {
        let new = Self::new(settings, today);
        let (icon, emoji, picture) = match &board.icon {
            None => (IconKind::Symbol, "", None),
            Some(BoardIcon::Emoji(emoji)) => (IconKind::Emoji, emoji.as_str(), None),
            Some(BoardIcon::Image { file_name }) => (IconKind::Image, "", Some(file_name.clone())),
        };
        let columns = board.columns.iter().enumerate();
        let instructions = board.captain_instructions.as_deref();
        Self {
            board: Some(board.id),
            kind: if board.linear.is_some() {
                Kind::Linear
            } else {
                Kind::Personal
            },
            name: TextEdit::new(&board.name),
            icon,
            symbol: board.symbol.clone(),
            emoji: TextEdit::new(emoji),
            picture,
            is_review: board.review.is_some(),
            agents: Agents::of(board, new.agents.runtime),
            labels: TextEdit::new(board.pr_labels.join(", ")),
            notifies_captain: board.notify_captain,
            instructions: TextEdit::new(instructions.unwrap_or_default()),
            columns: columns.map(|(key, c)| ColumnDraft::of(key, c)).collect(),
            next_key: board.columns.len(),
            ..new
        }
    }

    pub const fn is_new(&self) -> bool {
        self.board.is_none()
    }

    pub fn day(&self) -> Option<Day> {
        self.day.text.trim().parse().ok()
    }

    /// Names a day board after its day and gives it the calendar, unless the user chose otherwise.
    pub fn suggest(&mut self) {
        if !self.is_new() || self.kind != Kind::DueDay {
            return;
        }
        let is_plain = match self.icon {
            IconKind::Symbol => true,
            IconKind::Emoji => self.emoji.text.is_empty(),
            IconKind::Image => false,
        };
        if is_plain {
            self.icon = IconKind::Emoji;
            self.emoji = TextEdit::new(due_today::ICON);
        }
        let is_own = !self.name.text.is_empty() && Some(&self.name.text) != self.suggested.as_ref();
        let Some(day) = self.day().filter(|_| !is_own) else {
            return;
        };
        let name = due_today::board_name(&day.to_string());
        self.name = TextEdit::new(&name);
        self.suggested = Some(name);
    }

    /// Whether everything that has to be filled in is. `linear` is whether Linear is connected.
    pub fn can_save(&self, linear: bool) -> bool {
        let kind = match self.kind {
            _ if !self.is_new() => true,
            Kind::Personal => true,
            Kind::Linear => linear && self.team.is_some(),
            Kind::DueDay => linear && self.day().is_some(),
        };
        let named = self.columns.iter().all(|c| !c.name.text.trim().is_empty());
        let columns = self.kind != Kind::Personal || (named && !self.columns.is_empty());
        kind && columns && !self.name.text.trim().is_empty() && self.agents.is_complete()
    }

    pub fn add_column(&mut self) {
        let column = ColumnDraft::new(self.next_key, "New column", ColumnRole::Todo);
        self.next_key += 1;
        self.columns.push(column);
    }

    /// Moves a column one place, if there is one on that side.
    pub fn move_column(&mut self, at: usize, step: isize) {
        let to = at.checked_add_signed(step);
        if let Some(to) = to.filter(|to| *to.max(&at) < self.columns.len()) {
            self.columns.swap(at, to);
        }
    }

    pub fn set_labels(&mut self, picked: &[String]) {
        self.labels = TextEdit::new(picked.join(", "));
    }

    pub fn labels(&self) -> Vec<String> {
        labels::normalize(self.labels.text.split(','))
    }

    fn icon(&self) -> Option<BoardIcon> {
        match self.icon {
            IconKind::Symbol => None,
            IconKind::Emoji => emoji(&self.emoji.text).map(BoardIcon::Emoji),
            IconKind::Image => {
                let file_name = self.picture.clone()?;
                Some(BoardIcon::Image { file_name })
            }
        }
    }

    /// What a new board starts with. The rest is given to it once it is there.
    pub fn new_fields(&self, settings: &Settings) -> Vec<BoardField> {
        let (t3, rex) = (self.agents.t3(), self.agents.rex(settings));
        let has_workspace = t3.is_some() || rex.is_some();
        let mut fields = vec![
            BoardField::Symbol(self.symbol.clone()),
            BoardField::Icon(self.icon()),
            BoardField::AutoSettleOnDone(self.agents.settles),
        ];
        if t3.is_some() {
            fields.push(BoardField::Models(self.agents.t3_models()));
        }
        if has_workspace {
            fields.push(BoardField::PrLabels(self.labels()));
        }
        fields.extend([BoardField::T3(t3), BoardField::Rex(rex)]);
        fields
    }

    /// What a day board's captain and agents get.
    pub fn day_request(&self, settings: &Settings) -> Option<due_today::Request> {
        let t3 = self.agents.t3().map(due_today::Workspace::T3);
        let rex = self.agents.rex(settings).map(due_today::Workspace::Rex);
        let is_t3 = t3.is_some();
        Some(due_today::Request {
            include_overdue: self.overdue,
            name: Some(self.name.text.trim().to_owned()),
            instructions: Some(self.day_instructions.text.clone()),
            models: if is_t3 {
                self.agents.models.clone()
            } else {
                ByRole::default()
            },
            rex_models: rex
                .as_ref()
                .and_then(|_| self.agents.rex_models())
                .unwrap_or_default(),
            workspace: t3.or(rex),
            ..due_today::Request::new(self.day()?)
        })
    }

    pub fn new_columns(&self) -> Vec<(String, ColumnRole)> {
        let columns = self.columns.iter();
        columns.map(|c| (c.name.text.clone(), c.role)).collect()
    }

    /// What changes the board into what the sheet says, as one step. The board may have changed since the sheet
    /// opened: only what the sheet shows is set.
    pub fn changes(&self, board: &Board, settings: &Settings) -> Vec<Command> {
        let id = board.id;
        let mut commands: Vec<BoardCommand> = Vec::new();
        if self.name.text.trim() != board.name {
            commands.push(BoardCommand::Rename(id, self.name.text.clone()));
        }
        let mut fields = vec![
            BoardField::Symbol(self.symbol.clone()),
            BoardField::NotifyCaptain(self.notifies_captain),
            BoardField::CaptainInstructions(Some(self.instructions.text.clone())),
            BoardField::AutoSettleOnDone(self.agents.settles),
            BoardField::T3(self.agents.t3()),
            BoardField::Rex(self.agents.rex(settings)),
            BoardField::Models(self.agents.t3_models()),
            BoardField::PrLabels(self.labels()),
        ];
        if self.icon() != board.icon && self.picture_to_save().is_none() {
            fields.push(BoardField::Icon(self.icon()));
        }
        commands.extend(
            fields
                .into_iter()
                .map(|field| BoardCommand::Edit(id, field)),
        );
        commands.extend(self.column_changes(board));
        if self.is_review != board.review.is_some() {
            commands.push(BoardCommand::SetReviewBoard(id, self.is_review));
        }
        commands.into_iter().map(Command::from).collect()
    }

    fn column_changes(&self, board: &Board) -> Vec<BoardCommand> {
        let id = board.id;
        let ids =
            |columns: &[ColumnDraft]| -> Vec<_> { columns.iter().map(ColumnDraft::id).collect() };
        let mut commands = Vec::new();
        if board.linear.is_none() {
            let columns = self.columns.iter();
            let columns = columns
                .map(|c| (c.id(), c.name.text.clone(), c.role))
                .collect();
            commands.push(BoardCommand::SetColumns { board: id, columns });
        } else {
            let was: Vec<_> = board.columns.iter().map(|c| Some(c.id)).collect();
            let order = ids(&self.columns);
            if was != order {
                let shown: Vec<_> = order.iter().copied().flatten().collect();
                let moves = shown.iter().enumerate();
                commands.extend(moves.map(|(index, column)| BoardCommand::MoveColumn {
                    board: id,
                    column: *column,
                    index,
                    shown: Some(shown.clone()),
                }));
            }
        }
        for draft in &self.columns {
            let Some(was) = &draft.was else { continue };
            let edit = |field| BoardCommand::EditColumn {
                board: id,
                column: was.id,
                field,
            };
            if draft.custom != was.custom_color_hex {
                let color = draft.custom.map(|color| color.to_string());
                commands.push(edit(ColumnField::Color(color)));
            }
            if draft.hidden != was.hidden {
                commands.push(edit(ColumnField::Hidden(draft.hidden)));
            }
        }
        commands
    }

    /// The colours of the columns that are only just made, which had no id to set them by.
    pub fn new_colors(&self, board: &Board) -> Vec<Command> {
        let columns = self.columns.iter().zip(&board.columns);
        let new = columns.filter(|(draft, _)| draft.was.is_none() && draft.custom.is_some());
        let colors = new.map(|(draft, column)| BoardCommand::EditColumn {
            board: board.id,
            column: column.id,
            field: ColumnField::Color(draft.custom.map(|color| color.to_string())),
        });
        colors.map(Command::from).collect()
    }

    /// The picture that is to become the board's icon.
    pub fn picture_to_save(&self) -> Option<&Vec<u8>> {
        let picture = self.new_picture.as_ref();
        picture.filter(|_| self.icon == IconKind::Image)
    }
}

/// Rex shows for whoever turned it on, and on a board that has it.
pub fn shows_rex(settings: &Settings, board: Option<&Board>) -> bool {
    settings.rex.enabled || board.is_some_and(|board| board.rex.is_some())
}

/// Whether agents or coordinators of the board run, so another runtime wouldn't reach them.
pub fn has_live_agents<'a>(board: &Board, cards: impl IntoIterator<Item = &'a Card>) -> bool {
    let is_live = |card: &Card| card.agent.as_ref().is_some_and(|agent| agent.is_live());
    board.captain.is_some() || board.minion.is_some() || cards.into_iter().any(is_live)
}

pub const fn settle_label(runtime: RuntimeKind, shows_rex: bool) -> &'static str {
    match runtime {
        RuntimeKind::Rex if shows_rex => "Settle Rex panes when cards move to Done",
        _ => "Settle T3 threads when cards move to Done",
    }
}

/// The last emoji typed, so typing another replaces the one there. `None` when what is there isn't one.
pub fn emoji(text: &str) -> Option<String> {
    const JOINER: char = '\u{200D}';
    let mut last = String::new();
    let mut flags = 0;
    for letter in text.trim().chars() {
        let is_flag = ('\u{1F1E6}'..='\u{1F1FF}').contains(&letter);
        flags = if is_flag { flags + 1 } else { 0 };
        let goes_on = matches!(letter, JOINER | '\u{FE0E}' | '\u{FE0F}' | '\u{20E3}')
            || ('\u{1F3FB}'..='\u{1F3FF}').contains(&letter)
            || ('\u{E0020}'..='\u{E007F}').contains(&letter)
            || last.ends_with(JOINER)
            || (is_flag && flags % 2 == 0);
        if !goes_on {
            last.clear();
        }
        last.push(letter);
    }
    let is_picture = |c: char| matches!(c, '\u{A9}' | '\u{AE}' | '\u{203C}'..='\u{3299}' | '\u{1F000}'..='\u{1FAFF}');
    let is_emoji = last.chars().any(|c| is_picture(c) || c == '\u{20E3}');
    is_emoji.then_some(last)
}
