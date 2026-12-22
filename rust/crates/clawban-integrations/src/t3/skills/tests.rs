use std::collections::HashMap;

use clawban_domain::search::mentions;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::t3::fixture::TestHome;

struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn named(name: &str, description: &str, extra: &str) -> String {
    format!("---\nname: {name}\ndescription: \"{description}\"\n{extra}---\n\n# Body\n")
}

fn described(description: &str) -> String {
    format!("---\ndescription: {description}\n---\n")
}

fn names(skills: &[Skill]) -> Vec<&str> {
    skills.iter().map(|skill| skill.name.as_str()).collect()
}

fn by_name(skills: &[Skill]) -> HashMap<&str, &Skill> {
    skills
        .iter()
        .map(|skill| (skill.name.as_str(), skill))
        .collect()
}

#[test]
fn finds_what_t3_offers() {
    let folder = Folder::new();
    folder.write(
        "cfg/skills/review/SKILL.md",
        &named("review", "User review", ""),
    );
    folder.write(
        "cfg/skills/hidden/SKILL.md",
        &named("hidden", "Internal", "user-invocable: false\n"),
    );
    folder.write(
        "cfg/skills/muted/SKILL.md",
        &named("muted", "Turned off", ""),
    );
    folder.write(
        "proj/.claude/skills/review/SKILL.md",
        &named("review", "Project review", ""),
    );
    folder.write(
        "proj/.claude/skills/deploy/SKILL.md",
        "# Deploy the app\n\nSteps.",
    );
    folder.write(
        "cfg/plugins/cache/good/.claude-plugin/plugin.json",
        r#"{"name":"goodtools"}"#,
    );
    folder.write(
        "cfg/plugins/cache/good/skills/lint/SKILL.md",
        &named("lint", "Lint things", ""),
    );
    folder.write(
        "cfg/plugins/cache/bad/skills/nope/SKILL.md",
        &named("nope", "Disabled", ""),
    );
    let plugins = folder.path("cfg/plugins/cache");
    let installed = json!({"version": 2, "plugins": {
        "good@market": [{"scope": "user", "installPath": plugins.join("good")}],
        "bad@market": [{"scope": "user", "installPath": plugins.join("bad")}],
    }});
    folder.write("cfg/plugins/installed_plugins.json", &installed.to_string());
    let settings = r#"{"enabledPlugins":{"good@market":true,"bad@market":false},"skillOverrides":{"muted":"off"}}"#;
    folder.write("cfg/settings.json", settings);
    folder.write(
        "cfg/commands/standup.md",
        "---\ndescription: Write my standup\n---\nDo it.",
    );
    folder.write("proj/.claude/commands/ship.md", "Ship the branch\n");
    folder.write(
        "proj/.claude/commands/review.md",
        "Shadowed by the user skill\n",
    );

    let discover = |config: &str, workspace: Option<&Path>| {
        SkillFolders {
            claude: &folder.path(config),
            home: folder.0.path(),
            workspace,
        }
        .discover(RuntimeKind::T3)
    };
    let project = folder.path("proj");
    let found = discover("cfg", Some(&project));
    assert_eq!(
        names(&found),
        ["review", "deploy", "goodtools:lint", "standup", "ship"]
    );
    let skill = |name: &str| by_name(&found)[name].clone();
    assert_eq!(
        skill("review").description,
        "User review",
        "the user's wins"
    );
    assert_eq!(skill("review").source, SkillSource::User);
    assert_eq!(skill("deploy").description, "Deploy the app");
    assert_eq!(skill("deploy").source, SkillSource::Project);
    assert_eq!(skill("goodtools:lint").source, SkillSource::Plugin);
    assert_eq!(skill("standup").kind, SkillKind::Command);
    assert_eq!(skill("standup").description, "Write my standup");
    assert_eq!(skill("ship").description, "Ship the branch");

    let anywhere = discover("cfg", None);
    assert_eq!(names(&anywhere), ["review", "goodtools:lint", "standup"]);
    assert!(discover("none", None).is_empty());
}

#[test]
fn a_plugin_only_offers_folders_inside_it_and_only_in_its_project() {
    let folder = Folder::new();
    folder.write(
        "outside/leak/SKILL.md",
        &named("leak", "Not the plugin's", ""),
    );
    folder.write(
        "plug/.claude-plugin/plugin.json",
        r#"{"skills":["./extra","../outside"]}"#,
    );
    folder.write("plug/extra/tidy/SKILL.md", &named("tidy", "Tidy up", ""));
    let project = folder.path("proj");
    let place =
        json!({"scope": "project", "projectPath": project, "installPath": folder.path("plug")});
    let installed = json!({"plugins": {"plug@market": [place]}});
    folder.write("cfg/plugins/installed_plugins.json", &installed.to_string());
    folder.write(
        "cfg/settings.json",
        r#"{"enabledPlugins":{"plug@market":true}}"#,
    );
    let discover = |workspace: &Path| {
        SkillFolders {
            claude: &folder.path("cfg"),
            home: folder.0.path(),
            workspace: Some(workspace),
        }
        .discover(RuntimeKind::T3)
    };
    assert_eq!(names(&discover(&project)), ["plug:tidy"]);
    assert!(discover(&folder.path("other")).is_empty());
}

#[test]
fn rex_looks_in_five_folders_and_the_first_of_a_name_wins() {
    let folder = Folder::new();
    let roots = [
        ("repo/.claude/skills", "from-project"),
        ("home/.claude/skills", "from-claude"),
        ("home/.agents/skills", "from-agents"),
        ("home/.gemini/config/skills", "from-gemini"),
        ("home/.codex/skills", "from-codex"),
    ];
    // `tier1` is in every folder, `tier2` in all but the first, and so on.
    for (tier, _) in roots.iter().enumerate() {
        for (root, description) in &roots[tier..] {
            folder.write(
                &format!("{root}/tier{}/SKILL.md", tier + 1),
                &described(description),
            );
        }
    }
    let hidden = "---\nuser-invocable: false\ndescription: nope\n---\n";
    folder.write("home/.claude/skills/hidden-skill/SKILL.md", hidden);
    let found = SkillFolders {
        claude: &folder.path("home/.claude"),
        home: &folder.path("home"),
        workspace: Some(&folder.path("repo")),
    }
    .discover(RuntimeKind::Rex);
    let from: Vec<_> = found
        .iter()
        .map(|skill| skill.description.as_str())
        .collect();
    assert_eq!(names(&found), ["tier1", "tier2", "tier3", "tier4", "tier5"]);
    assert_eq!(from, roots.map(|(_, description)| description));
    assert_eq!(found[0].source, SkillSource::Project);
}

#[test]
fn t3_leaves_out_what_only_other_clis_know() {
    let folder = Folder::new();
    folder.write(
        "home/.claude/skills/alpha/SKILL.md",
        &described("user-alpha"),
    );
    folder.write(
        "repo/.claude/skills/alpha/SKILL.md",
        &described("project-alpha"),
    );
    folder.write(
        "home/.codex/skills/codex-only/SKILL.md",
        &described("codex-only"),
    );
    let (claude, home, repo) = (
        folder.path("home/.claude"),
        folder.path("home"),
        folder.path("repo"),
    );
    let folders = SkillFolders {
        claude: &claude,
        home: &home,
        workspace: Some(&repo),
    };
    let t3 = folders.discover(RuntimeKind::T3);
    assert_eq!(names(&t3), ["alpha"]);
    assert_eq!(t3[0].description, "user-alpha");
    assert!(names(&folders.discover(RuntimeKind::Rex)).contains(&"codex-only"));
}

#[test]
fn the_config_folder_is_t3s_then_the_environments_then_the_usual_one() {
    let home = TestHome::new();
    let user = Path::new("/Users/sample");
    let dir = |variable| config_dir(&home.paths(), variable, user);
    assert_eq!(dir(None), user.join(".claude"));
    assert_eq!(dir(Some(" ")), user.join(".claude"));
    assert_eq!(dir(Some("~/work")), user.join("work"));
    let settings =
        json!({"providerInstances": {"claudeAgent": {"config": {"homePath": " /opt/claude "}}}});
    home.write("userdata/settings.json", &settings.to_string());
    assert_eq!(dir(Some("~/work")), Path::new("/opt/claude"));
}

fn skill(name: &str, description: &str) -> Skill {
    Skill {
        name: name.to_owned(),
        description: description.to_owned(),
        kind: SkillKind::Skill,
        source: SkillSource::User,
    }
}

#[test]
fn filters_by_name_then_description() {
    let skills = [
        skill("review", "Review a PR"),
        skill("pr-view", "Show"),
        skill("ship", "Push and open a PR"),
    ];
    let found = |query| -> Vec<&str> {
        let found = filter(&skills, query);
        found.iter().map(|skill| skill.name.as_str()).collect()
    };
    assert_eq!(found(""), ["review", "pr-view", "ship"]);
    assert_eq!(found("pr"), ["pr-view", "review", "ship"]);
    assert_eq!(found("REV"), ["review"]);
}

#[test]
fn finds_the_command_being_typed() {
    let token = |text, cursor| slash_token(text, cursor).map(|t| (t.range, t.query));
    assert_eq!(token("/rev", 4), Some((0..4, "rev")));
    assert_eq!(token("/", 1), Some((0..1, "")));
    assert_eq!(token("please /sh now", 10), Some((7..10, "sh")));
    assert_eq!(token("line\n/x", 7), Some((5..7, "x")));
    assert_eq!(token("🦞 /x", 7), Some((5..7, "x")));
    assert_eq!(token("a/b", 3), None, "not at the start of a word");
    assert_eq!(token("/usr/bin", 8), None, "a path");
    assert_eq!(token("/rev now", 8), None, "the cursor is past the word");
    assert_eq!(token("plain", 5), None);
    assert_eq!(token("/x", 0), None);
    assert_eq!(token("/x", 5), None);
}

#[test]
fn puts_the_picked_skill_in_the_text() {
    let pick = |text: &str, cursor| {
        let token = slash_token(text, cursor).unwrap();
        mentions::replace(text, token.range, "/review")
    };
    assert_eq!(pick("/rev", 4), ("/review ".to_owned(), 8));
    let doubled = pick("do /r this", 5);
    assert_eq!(
        doubled,
        ("do /review this".to_owned(), 11),
        "no doubled space"
    );
    let crab = "🦞 /review ".to_owned();
    assert_eq!(pick("🦞 /r", 7), (crab.clone(), crab.len()));
}
