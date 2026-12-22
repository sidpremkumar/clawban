//! What the demo's sheets find outside Clawban. All of it is made up.

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::column::{LinearState, LinearStateKind};
use clawban_domain::board::workspace::T3Project;
use clawban_domain::card::Priority;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::threads::ThreadSummary;
use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::Label;
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::clove::Layout;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::model::{
    IssueDetail, IssueHit, MyProject, Project, Team, WorkflowState,
};
use clawban_integrations::rex::import::Pane;
use clawban_integrations::t3::models::{Model, Provider};

use super::outside::Threads;
use super::readiness::{Item, Readiness};
use super::repos::{RepoFacts, Tree, Workspaces};
use clawban_engine::demo::NOW as DEMO_NOW;

fn team() -> Team {
    Team {
        id: "team-trl".into(),
        key: "TRL".to_owned(),
        name: "Trailhead".to_owned(),
    }
}

fn detail(number: u32, title: &str, state: &str, kind: LinearStateKind) -> IssueDetail {
    IssueDetail {
        id: format!("issue-{number}").as_str().into(),
        identifier: format!("TRL-{number}"),
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::Medium,
        url: format!("https://linear.app/trailhead/issue/TRL-{number}"),
        updated_at: Some(DEMO_NOW),
        due: None,
        state: LinearState {
            id: format!("state-{state}").as_str().into(),
            name: state.to_owned(),
            kind,
        },
        team: team(),
        project: None,
        labels: Vec::new(),
        parent: None,
        assignee: None,
        comments: Vec::new(),
    }
}

fn issues() -> Vec<IssueDetail> {
    use LinearStateKind::{Backlog, Started, Unstarted};
    vec![
        detail(
            301,
            "Elevation chart jumps on short trails",
            "Todo",
            Unstarted,
        ),
        detail(302, "Trail search ignores accents", "In Progress", Started),
        detail(303, "Share a trail as a link", "Backlog", Backlog),
        detail(
            304,
            "Trail photos load twice on slow networks",
            "Todo",
            Unstarted,
        ),
    ]
}

pub fn search(term: &str) -> Vec<IssueHit> {
    let term = term.to_lowercase();
    let found = issues();
    let found = found
        .into_iter()
        .filter(|i| i.title.to_lowercase().contains(&term));
    let hit = |issue: IssueDetail| IssueHit {
        id: issue.id,
        identifier: issue.identifier,
        title: issue.title,
        state: Some(issue.state.name),
        team: Some(issue.team.id),
        project: None,
    };
    found.map(hit).collect()
}

pub fn issue(reference: &str) -> Result<IssueDetail, LinearError> {
    let mut all = issues().into_iter();
    all.find(|i| i.identifier == reference)
        .ok_or_else(|| LinearError::NoIssue(reference.to_owned()))
}

pub fn due() -> Vec<IssueDetail> {
    issues().into_iter().take(3).collect()
}

pub fn teams() -> Vec<Team> {
    let mobile = Team {
        id: "team-mob".into(),
        key: "MOB".to_owned(),
        name: "Mobile".to_owned(),
    };
    vec![mobile, team()]
}

pub fn projects() -> Vec<Project> {
    let project = |id: &str, name: &str, state: &str| Project {
        id: id.into(),
        name: name.to_owned(),
        state: Some(state.to_owned()),
    };
    vec![
        project("project-offline", "Offline maps", "started"),
        project("project-old", "First release", "completed"),
        project("project-share", "Sharing", "planned"),
    ]
}

/// The projects a demo suggests a captain for.
pub fn my_projects() -> Vec<MyProject> {
    let project = |(id, name): (&str, &str)| MyProject {
        id: id.into(),
        name: name.to_owned(),
        url: Some(format!("https://linear.app/example/project/{id}")),
        teams: vec![team()],
    };
    let all = [
        ("project-offline", "Offline maps"),
        ("project-billing", "Billing revamp"),
        ("project-onboarding", "Onboarding checklist"),
    ];
    all.map(project).into()
}

pub fn t3_projects() -> Vec<T3Project> {
    let project = |id: &str, title: &str| T3Project {
        id: id.into(),
        title: title.to_owned(),
        workspace_root: format!("~/code/{title}"),
    };
    vec![
        project("demo", "trailhead"),
        project("demo-site", "website"),
    ]
}

fn ago(minutes: i64) -> Option<Timestamp> {
    Some(DEMO_NOW - Span::minutes(minutes))
}

pub fn threads() -> Threads {
    let thread = |id: &str, title: &str, project: &str, status, minutes| ThreadSummary {
        id: id.into(),
        title: title.to_owned(),
        status,
        link: None,
        project_id: Some(project.into()),
        pull_requests: Vec::new(),
        settled: false,
        created_at: ago(minutes + 30),
        updated_at: ago(minutes),
        parent: None,
    };
    Threads {
        projects: t3_projects(),
        threads: vec![
            thread(
                "demo-import-1",
                "Try the new tile server",
                "demo",
                AgentStatus::Running,
                4,
            ),
            thread(
                "demo-import-2",
                "Rewrite the landing page",
                "demo-site",
                AgentStatus::Completed,
                55,
            ),
            ThreadSummary {
                settled: true,
                ..thread(
                    "demo-import-3",
                    "Why is the build slow?",
                    "demo",
                    AgentStatus::Idle,
                    1500,
                )
            },
        ],
        errors: Vec::new(),
    }
}

pub fn panes() -> Vec<Pane> {
    let pane = |number: u32, session: &str, label: &str, cli, folder: &str| Pane {
        session: format!("session:{number:08}").as_str().into(),
        session_label: session.to_owned(),
        window: format!("window:{number:08}").as_str().into(),
        window_label: "main".to_owned(),
        block: format!("block:{number:08}").as_str().into(),
        block_label: Some(label.to_owned()),
        creator: None,
        cli,
        cwd: Some(format!("/demo/{folder}")),
    };
    vec![
        pane(
            1,
            "Trailhead",
            "Fix the map cache",
            RexCli::Claude,
            "trailhead",
        ),
        pane(
            2,
            "Trailhead",
            "Review the importer",
            RexCli::Codex,
            "trailhead",
        ),
        pane(3, "Website", "New footer", RexCli::Agy, "website"),
    ]
}

pub fn workspaces() -> Workspaces {
    let model = |slug: &str, name: &str| Model {
        slug: slug.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        hidden: false,
        options: Vec::new(),
    };
    let provider = |id: &str, name: &str, models| Provider {
        id: id.to_owned(),
        name: name.to_owned(),
        models,
    };
    let claude = vec![
        model("claude-opus", "Claude Opus"),
        model("claude-sonnet", "Claude Sonnet"),
    ];
    Workspaces {
        is_installed: true,
        projects: t3_projects(),
        providers: vec![
            provider("claudeAgent", "Claude", claude),
            provider("codex", "Codex", vec![model("gpt-codex", "GPT Codex")]),
        ],
        error: None,
    }
}

pub fn repo_facts() -> RepoFacts {
    let branches = ["develop", "main", "release/2.4"];
    RepoFacts {
        is_repo: true,
        default_branch: Some("main".to_owned()),
        branches: branches.map(str::to_owned).to_vec(),
        layout: Layout::Clove,
        has_clove: true,
    }
}

pub fn labels() -> Vec<Label> {
    let label = |name: &str, color: &str, description: &str| Label {
        name: name.to_owned(),
        color: HexColor::parse(color),
        description: description.to_owned(),
    };
    vec![
        label("ai-generated", "#5E6AD2", "Written by an agent"),
        label("bug", "#D73A4A", "Something isn't working"),
        label("maps", "#F2C94C", "Tiles, routes and markers"),
        label("needs-design", "#A855F7", ""),
    ]
}

/// One that can go, one nobody's card has, and three that stay.
pub fn trees() -> Vec<Tree> {
    let tree = |branch: &str, clove: bool, tracked: bool, megabytes: u64, kept: Option<&str>| {
        let folder = branch.replace('/', "-");
        let root = if clove {
            "trailhead.clove"
        } else {
            "trailhead.worktrees"
        };
        Tree {
            path: format!("/demo/{root}/{folder}").into(),
            branch: Some(branch.to_owned()),
            is_clove: clove,
            is_tracked: tracked,
            bytes: Some(megabytes * 1_000_000),
            head: Some("41e8ac73f785".to_owned()),
            kept: kept.map(str::to_owned),
            candidate: None,
        }
    };
    vec![
        tree("feat/offline-tiles", true, true, 88, None),
        tree("fix/photo-upload", true, false, 118, None),
        tree(
            "chore/old-scheduler",
            false,
            true,
            33,
            Some("PR closed without merge"),
        ),
        tree(
            "feat/share-links",
            false,
            true,
            49,
            Some("2 uncommitted changes"),
        ),
        tree(
            "ops/hotfix",
            false,
            true,
            30,
            Some("Worktree is locked (active release)"),
        ),
    ]
}

pub fn states() -> Vec<WorkflowState> {
    use LinearStateKind::{Backlog, Completed, Started, Unstarted};
    let kinds = [
        ("Backlog", Backlog, "#95A2B3"),
        ("Todo", Unstarted, "#8E8E93"),
        ("In Progress", Started, "#F2C94C"),
        ("In Review", Started, "#22C55E"),
        ("Done", Completed, "#5E6AD2"),
    ];
    let states = (0_u32..).zip(kinds);
    let state = |(at, (name, kind, color)): (u32, (&str, _, &str))| WorkflowState {
        state: LinearState {
            id: format!("state-{name}").as_str().into(),
            name: name.to_owned(),
            kind,
        },
        position: f64::from(at),
        color: HexColor::parse(color),
    };
    states.map(state).collect()
}

/// Whose Linear the demo is connected to.
pub const VIEWER: &str = "Robin Example";
pub const GRAFANA: &str = "Connected to Trailhead: 3 queryable datasource(s)";

pub fn readiness() -> Readiness {
    use clawban_integrations::rex::hooks::HookStatus;
    let path = |cli: RexCli, path: Option<&str>| (cli, path.map(str::to_owned));
    Readiness {
        cli: Item::Ok("v1.4.0 (API rev 41)".to_owned()),
        server: Item::Ok("Running (2 sessions) · Rex.app connected".to_owned()),
        clove: Item::Optional(
            "Not installed (optional — Rex falls back to git worktree).".to_owned(),
        ),
        agents: vec![
            path(RexCli::Claude, Some("~/.local/bin/claude")),
            path(RexCli::Codex, Some("/opt/homebrew/bin/codex")),
            path(RexCli::Agy, None),
        ],
        hooks: vec![
            (RexCli::Claude, Ok(HookStatus::Installed)),
            (RexCli::Codex, Ok(HookStatus::Untrusted)),
            (RexCli::Agy, Ok(HookStatus::NotInstalled)),
        ],
    }
}

/// T3 Code with one of its own themes on.
pub fn t3_theme() -> clawban_integrations::theme_sync::T3Theme {
    clawban_integrations::theme_sync::T3Theme {
        id: Some("iris".to_owned()),
        ..Default::default()
    }
}
