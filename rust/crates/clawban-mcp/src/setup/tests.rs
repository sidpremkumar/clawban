use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;

use clawban_engine::for_mcp::{DataRoot, FakeRunner, Output, Programs};
use tempfile::TempDir;

use super::*;

const BRIDGE: &str = "/Applications/Clawban.app/Contents/MacOS/clawban-mcp-bridge";

/// A home folder of its own, where every CLI seems to be installed. No process ever starts.
struct Home {
    dir: TempDir,
    path: PathBuf,
    runner: Arc<FakeRunner>,
}

/// Whether every CLI is installed, or none.
struct Installed(bool);

impl Programs for Installed {
    fn locate(&self, tool: Tool) -> Option<PathBuf> {
        self.0.then(|| PathBuf::from(format!("/bin/{tool:?}")))
    }
}

impl Home {
    fn new() -> Self {
        Self::with(|_| Ok(Output::ok("")))
    }

    fn with(
        answer: impl Fn(&Invocation) -> Result<Output, ProcessError> + Send + Sync + 'static,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        let runner = Arc::new(FakeRunner::new(answer));
        Self { dir, path, runner }
    }

    fn setup(&self, bridge: &str) -> Setup {
        let profile = McpProfile::release(self.path.join("data"), bridge);
        let programs = Arc::new(Installed(true));
        Setup::new(&profile, &self.path, self.runner.clone(), programs)
    }

    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.path.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// The arguments and config folder of each `claude mcp` so far.
    fn claude_calls(&self) -> Vec<(String, Option<PathBuf>)> {
        let calls = self.runner.calls().into_iter();
        let calls = calls.filter(|c| c.args_text()[0] == "mcp");
        calls
            .map(|c| {
                let folder = c.env.iter().find(|(name, _)| *name == "CLAUDE_CONFIG_DIR");
                (c.args_text().join(" "), folder.map(|(_, v)| v.into()))
            })
            .collect()
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn backup(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".clawban-rune.bak");
    name.into()
}

#[test]
fn codex_is_told_once_and_everything_else_in_its_config_stays() {
    let home = Home::new();
    let old = r#"# Top comment with API settings
model = "gpt-5.4"
openai_api_key = "keep-me"

[hooks.state."/Users/sam/.codex/hooks.json:stop:0:0"]
trusted_hash = "sha256:abcdef"

[mcp_servers.other]
command = "/usr/local/bin/other-mcp" # keep comment
"#;
    let path = home.write(".codex/config.toml", old);
    let odd = r#"/Applications/Clawban "Dev"\Contents/MacOS/clawban-mcp-bridge"#;
    let setup = home.setup(odd);
    assert_eq!(
        setup.status(AgentCli::Codex).unwrap(),
        CliStatus::NotRegistered
    );
    setup.register(AgentCli::Codex).unwrap();
    let first = text(&path);
    assert!(first.starts_with(old), "{first}");
    assert!(first.contains("\n\n[mcp_servers.clawban]\n"), "{first}");
    assert_eq!(codex::command(&first).unwrap().unwrap(), odd);
    assert_eq!((mode(&path), mode(&backup(&path))), (0o600, 0o600));
    assert_eq!(text(&backup(&path)), old);
    assert_eq!(
        setup.status(AgentCli::Codex).unwrap(),
        CliStatus::Registered
    );
    setup.register(AgentCli::Codex).unwrap();
    assert_eq!(text(&path), first);

    let moved = home.setup(BRIDGE);
    assert_eq!(moved.status(AgentCli::Codex).unwrap(), CliStatus::Outdated);
    moved.register(AgentCli::Codex).unwrap();
    let now = text(&path);
    assert_eq!(now.matches("[mcp_servers.clawban]").count(), 1);
    assert_eq!(
        moved.status(AgentCli::Codex).unwrap(),
        CliStatus::Registered
    );
    assert_eq!(text(&backup(&path)), old, "the first one is kept");
    moved.unregister(AgentCli::Codex).unwrap();
    assert_eq!(text(&path), old);
    assert_eq!(
        moved.status(AgentCli::Codex).unwrap(),
        CliStatus::NotRegistered
    );
}

#[test]
fn a_quoted_codex_table_is_changed_in_place() {
    let old =
        "[mcp_servers.\"clawban\"]\nstartup_timeout_sec = 30\ncommand = \"/old/bridge\" # mine\n";
    let new = codex::with(old, "/new/bridge").unwrap();
    assert_eq!(new, old.replace("/old/", "/new/"));
}

#[test]
fn codex_configs_are_read_as_toml_whatever_their_form() {
    let in_a_string = r#"description = """
[mcp_servers.clawban]
command = "/fake/inside/multiline"
"""

[mcp_servers.clawban]
args = [
  "[not_a_table]"
]
command = """
/old/multiline/path
"""
"#;
    assert_eq!(
        codex::command(in_a_string).unwrap().as_deref(),
        Some("/old/multiline/path")
    );
    let new = codex::with(in_a_string, "/new/bridge").unwrap();
    assert!(new.contains("command = \"/fake/inside/multiline\""));
    assert!(new.contains("command = \"/new/bridge\""), "{new}");
    assert!(new.contains("\"[not_a_table]\"") && !new.contains("/old/"));

    let added = "model = \"gpt-5\"\n\n[mcp_servers.clawban]\ncommand = \"/bin/bridge\"\n";
    for ends in ["\n", "\r\n"] {
        let old = format!("model = \"gpt-5\"{ends}");
        assert_eq!(codex::with(&old, "/bin/bridge").unwrap(), added);
    }
    assert_eq!(
        codex::with("", "/b").unwrap(),
        "[mcp_servers.clawban]\ncommand = \"/b\"\n"
    );
    for (old, new) in [
        (
            "[mcp_servers]\nclawban.command = '/old/path'\n",
            "[mcp_servers]\nclawban.command = \"/new/path\"\n",
        ),
        (
            "mcp_servers.clawban.command = '/old/path'\n",
            "mcp_servers.clawban.command = \"/new/path\"\n",
        ),
    ] {
        assert_eq!(codex::with(old, "/new/path").unwrap(), new);
    }
    // Only its environment is set so far, and another server is there as dotted keys.
    for old in [
        "[mcp_servers.clawban.env]\nA = \"1\"\n",
        "mcp_servers.other.command = \"/other\"\n",
        "[mcp_servers]\nother.command = \"/other\"\n",
    ] {
        let new = codex::with(old, "/new/path").unwrap();
        assert_eq!(
            codex::command(&new).unwrap().as_deref(),
            Some("/new/path"),
            "{new}"
        );
        assert!(old.lines().all(|line| new.contains(line)), "{new}");
    }

    let inline = "[mcp_servers]\nclawban = { command = \"/old\" }\n";
    assert!(codex::with(inline, "/new").unwrap_err().contains("by hand"));
    assert_eq!(codex::without(inline).unwrap(), "[mcp_servers]\n");
    codex::with("not toml", "/new").unwrap_err();
    let spaced = "[mcp_servers.clawban]\n\"command\"  =  '/opt/bridge'\n";
    assert_eq!(
        codex::command(spaced).unwrap().as_deref(),
        Some("/opt/bridge")
    );
}

#[test]
fn antigravity_is_told_once_and_everything_else_in_its_config_stays() {
    let home = Home::new();
    let old = r#"{
  "mcpServers": {
    "linear": { "command": "/usr/local/bin/linear-mcp", "env": { "TOKEN": "keep-me" } }
  },
  "theme": "dark"
}"#;
    let path = home.write(".gemini/config/mcp_config.json", old);
    let setup = home.setup(BRIDGE);
    setup.register(AgentCli::Agy).unwrap();
    let first = text(&path);
    let (before, after) = old.split_once("\n  },").unwrap();
    let ours = format!(",\n    \"clawban\": {{\n      \"command\": \"{BRIDGE}\"\n    }}");
    assert_eq!(first, format!("{before}{ours}\n  }},{after}"));
    assert_eq!((mode(&path), mode(&backup(&path))), (0o600, 0o600));
    assert_eq!(text(&backup(&path)), old);
    assert_eq!(setup.status(AgentCli::Agy).unwrap(), CliStatus::Registered);
    setup.register(AgentCli::Agy).unwrap();
    assert_eq!(text(&path), first);
    setup.unregister(AgentCli::Agy).unwrap();
    assert_eq!(text(&path), old);

    let kept = r#"{"z": 1.50, "mcpServers": {"clawban": {"env": {}, "command": "/old"}}, "a": 1}"#;
    fs::write(&path, kept).unwrap();
    assert_eq!(setup.status(AgentCli::Agy).unwrap(), CliStatus::Outdated);
    setup.register(AgentCli::Agy).unwrap();
    assert_eq!(text(&path), kept.replace("/old", BRIDGE));

    for bad in [
        r#"{"mcpServers": []}"#,
        r#"{"mcpServers": {"clawban": 1}}"#,
        "[]",
        "{",
    ] {
        fs::write(&path, bad).unwrap();
        setup.register(AgentCli::Agy).unwrap_err();
        assert_eq!(text(&path), bad);
    }
}

#[test]
fn a_config_that_isnt_there_is_made_for_the_user_alone() {
    let home = Home::new();
    let setup = home.setup(BRIDGE);
    for (cli, file) in [
        (AgentCli::Codex, ".codex/config.toml"),
        (AgentCli::Agy, ".gemini/config/mcp_config.json"),
    ] {
        setup.unregister(cli).unwrap();
        let path = home.path.join(file);
        assert!(!path.exists());
        setup.register(cli).unwrap();
        assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
        assert!(!backup(&path).exists());
        assert_eq!(setup.status(cli).unwrap(), CliStatus::Registered);
    }
}

#[test]
fn a_config_that_is_a_link_is_refused() {
    let home = Home::new();
    let real = home.write("real.txt", "secret");
    let codex = home.path.join(".codex/config.toml");
    let agy = home.path.join(".gemini/config/mcp_config.json");
    for (link, to) in [(&codex, &real), (&agy, &home.path.join("nonexistent"))] {
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(to, link).unwrap();
    }
    let setup = home.setup(BRIDGE);
    for (cli, link) in [(AgentCli::Codex, codex), (AgentCli::Agy, agy)] {
        let why = setup.register(cli).unwrap_err().to_string();
        assert!(why.contains(link.to_str().unwrap()), "{why}");
        setup.status(cli).unwrap_err();
    }
    assert_eq!(text(&real), "secret");
}

#[test]
fn a_config_under_a_linked_folder_is_refused() {
    let home = Home::new();
    let outside = home.path.join("outside");
    fs::create_dir(&outside).unwrap();
    for (cli, link) in [(AgentCli::Agy, ".gemini"), (AgentCli::Codex, ".codex")] {
        let link = home.path.join(link);
        symlink(&outside, &link).unwrap();
        let refused = home.setup(BRIDGE).register(cli).unwrap_err();
        assert!(
            refused.to_string().contains(link.to_str().unwrap()),
            "{refused}"
        );
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn claude_is_told_in_t3s_config_and_in_the_users_own() {
    let home = Home::new();
    let t3 = r#"{"providerInstances": {"claudeAgent": {"config": {"homePath": " ~/.claude "}}}}"#;
    home.write(".t3/userdata/settings.json", t3);
    let setup = home.setup(BRIDGE);
    setup.register(AgentCli::Claude).unwrap();
    let remove = "mcp remove --scope user clawban".to_owned();
    let add = format!("mcp add --scope user clawban -- {BRIDGE}");
    // T3 names the folder, and with it named Claude keeps its config elsewhere than by default.
    let named = Some(home.path.join(".claude"));
    assert_eq!(
        home.claude_calls(),
        [
            (remove.clone(), named.clone()),
            (add.clone(), named.clone()),
            (remove.clone(), None),
            (add, None),
        ]
    );

    let entry =
        |command: &str| format!(r#"{{"mcpServers":{{"clawban":{{"command":"{command}"}}}}}}"#);
    let status = || setup.status(AgentCli::Claude).unwrap();
    assert_eq!(status(), CliStatus::NotRegistered);
    home.write(".claude/.claude.json", &entry(BRIDGE));
    assert_eq!(
        status(),
        CliStatus::NotRegistered,
        "the user's own is missing"
    );
    let calls = home.claude_calls().len();
    setup.unregister(AgentCli::Claude).unwrap();
    assert_eq!(home.claude_calls()[calls..], [(remove, named)]);
    home.write(".claude.json", &entry("/old/bridge"));
    assert_eq!(status(), CliStatus::Outdated);
    home.write(".claude.json", &entry(BRIDGE));
    assert_eq!(status(), CliStatus::Registered);
}

#[test]
fn what_claude_says_when_it_fails_is_passed_on() {
    let home = Home::with(|run| {
        let is_add = run.args_text().iter().any(|arg| arg == "add");
        Ok(if is_add {
            Output::failed(1, "no room\n")
        } else {
            Output::ok("")
        })
    });
    let why = home.setup(BRIDGE).register(AgentCli::Claude).unwrap_err();
    assert_eq!(why.to_string(), "Claude Code's default config: no room");

    let home = Home::with(|run| Err(ProcessError::NotInstalled(run.tool)));
    let setup = home.setup(BRIDGE);
    let why = setup.register(AgentCli::Claude).unwrap_err().to_string();
    assert!(why.contains("claude isn't installed"), "{why}");
}

#[test]
fn asking_how_the_clis_stand_starts_no_process() {
    let home = Home::new();
    let setup = home.setup(BRIDGE);
    for cli in AgentCli::ALL {
        assert_eq!(setup.status(cli).unwrap(), CliStatus::NotRegistered);
    }
    home.write(
        ".codex/config.toml",
        "[mcp_servers.clawban]\ncommand = \"/old\"\n",
    );
    assert_eq!(setup.status(AgentCli::Codex).unwrap(), CliStatus::Outdated);
    let setup = Setup {
        programs: Arc::new(Installed(false)),
        ..setup
    };
    for cli in AgentCli::ALL {
        assert_eq!(setup.status(cli).unwrap(), CliStatus::NotInstalled);
    }
    assert_eq!(home.runner.calls().len(), 0);
}

#[test]
fn a_dev_build_is_never_added_to_a_cli() {
    let home = Home::new();
    let root = DataRoot::new(home.path.join("data")).unwrap();
    let setup = Setup::new(
        &McpProfile::dev(&root, BRIDGE),
        &home.path,
        home.runner.clone(),
        Arc::new(Installed(true)),
    );
    let port: &dyn CliRegistration = &setup;
    for cli in AgentCli::ALL {
        for refused in [
            port.register(cli).unwrap_err(),
            port.unregister(cli).unwrap_err(),
            port.status(cli).unwrap_err(),
        ] {
            assert!(refused.0.contains("not a development build"), "{refused:?}");
        }
    }
    assert!(home.runner.calls().is_empty());
    assert_eq!(fs::read_dir(home.dir.path()).unwrap().count(), 0);
}

#[test]
fn a_bridge_no_config_can_name_is_refused() {
    let home = Home::new();
    for bridge in ["", "bridge", "/a\nb", "/a\0b"] {
        let refused = home.setup(bridge).register(AgentCli::Codex).unwrap_err();
        assert!(matches!(refused, SetupError::Bridge(_)), "{refused}");
    }
    assert!(!home.path.join(".codex").exists());
}
