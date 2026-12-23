use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

const CLAUDE: &str = include_str!("../../../fixtures/rex/configs/claude-settings.json");
const CODEX: &str = include_str!("../../../fixtures/rex/configs/codex-hooks.json");
const CODEX_CONFIG: &str = include_str!("../../../fixtures/rex/configs/codex-config.toml");
const AGY: &str = include_str!("../../../fixtures/rex/configs/agy-hooks.json");
const HOOK: &str = "/Applications/My Clawban.app/Contents/MacOS/clawban-rex-hook";
/// The one of the installed Swift app. The sample settings have its entries, as that app writes them.
const SHIPPED: &str = "/Applications/Clawban.app/Contents/MacOS/clawban-rex-hook";
const STATE: &str = "/Users/sam/Library/Application Support/Clawban-RuneDev/rex-state";
const CLIS: [RexCli; 3] = [RexCli::Claude, RexCli::Codex, RexCli::Agy];

/// A home folder of its own, with the sample settings in it.
struct Home {
    _folder: tempfile::TempDir,
    files: ConfigFiles,
    installer: HookInstaller,
}

impl Home {
    fn empty() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let files = ConfigFiles::in_home(&folder.path().canonicalize().unwrap());
        for file in [&files.claude_settings, &files.codex_hooks, &files.agy_hooks] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        Self {
            _folder: folder,
            installer: HookInstaller::new(files.clone(), HOOK, STATE),
            files,
        }
    }

    fn with_samples() -> Self {
        let home = Self::empty();
        fs::write(&home.files.claude_settings, CLAUDE).unwrap();
        fs::write(&home.files.codex_hooks, CODEX).unwrap();
        fs::write(&home.files.codex_config, CODEX_CONFIG).unwrap();
        fs::write(&home.files.agy_hooks, AGY).unwrap();
        home
    }

    /// Notes in `config.toml` that Codex trusts the hooks at these positions: `group` for `Stop`, which has one hook more
    /// than the other events in the samples.
    fn trust(&self, group: usize) -> String {
        let notes: Vec<String> = ["user_prompt_submit", "permission_request", "stop"]
            .iter()
            .map(|event| {
                let file = self.files.codex_hooks.display();
                let others = group.saturating_sub(1);
                let group = if *event == "stop" { group } else { others };
                format!("\n[hooks.state.\"{file}:{event}:{group}:0\"]\ntrusted_hash = \"sha256:abc\" # codex\n")
            })
            .collect();
        notes.concat()
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// The lines of `after` that aren't in `before`, given that nothing else differs.
fn added(before: &str, after: &str) -> Vec<String> {
    let mut old = before.lines().peekable();
    let mut added = Vec::new();
    for line in after.lines() {
        // The line before an addition may gain a comma, and nothing else.
        if old
            .next_if(|old| *old == line || format!("{old},") == line)
            .is_none()
        {
            added.push(line.trim().to_owned());
        }
    }
    assert_eq!(old.next(), None, "a line went missing");
    added
}

#[test]
fn installing_adds_lines_and_uninstalling_restores_every_byte() {
    let home = Home::with_samples();
    for (cli, before) in CLIS.into_iter().zip([CLAUDE, CODEX, AGY]) {
        let path = home.files.hooks_of(cli);
        assert_eq!(home.installer.status(cli), Ok(HookStatus::NotInstalled));
        assert_eq!(home.installer.install(cli), Ok(true));
        let after = fs::read_to_string(path).unwrap();
        let added = added(before, &after);
        let command = json_edit::quoted(&home.installer.command(cli));
        let commands = added.iter().filter(|line| line.contains(&command)).count();
        assert_eq!(commands, events(cli).len().max(2), "{added:#?}");
        assert_ne!(home.installer.status(cli), Ok(HookStatus::NotInstalled));

        assert_eq!(
            home.installer.install(cli),
            Ok(false),
            "twice changes nothing"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), after);

        assert_eq!(home.installer.uninstall(cli), Ok(true));
        assert_eq!(fs::read_to_string(path).unwrap(), before);
        assert_eq!(home.installer.uninstall(cli), Ok(false));
    }
    assert_eq!(
        fs::read_to_string(&home.files.codex_config).unwrap(),
        CODEX_CONFIG
    );
}

#[test]
fn claude_keeps_other_hooks_and_the_files_are_private() {
    let home = Home::empty();
    let path = &home.files.claude_settings;
    let other = "/Users/sam/.agentic-workflow/hook.sh";
    let before = format!(
        "{{\n  \"theme\" : \"dark\",\n  \"hooks\" : {{\n    \"Stop\" : [\n      {{ \"matcher\" : \"\", \"hooks\" : [ {{ \"type\" : \"command\", \"command\" : \"{other}\" }} ] }}\n    ]\n  }}\n}}"
    );
    fs::write(path, &before).unwrap();
    home.installer.install(RexCli::Claude).unwrap();
    let backup = backup_of(path);
    assert_eq!((mode(path), mode(&backup)), (0o600, 0o600));
    assert_eq!(fs::read_to_string(&backup).unwrap(), before);

    let root = json_edit::parse(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(root.get("theme").and_then(Node::text), Some("dark"));
    let stop = root
        .get("hooks")
        .unwrap()
        .get("Stop")
        .unwrap()
        .items()
        .unwrap();
    let commands: Vec<_> = stop
        .iter()
        .flat_map(hooks_of)
        .map(|h| h.get("command").unwrap().text().unwrap())
        .collect();
    assert_eq!(
        commands,
        [
            other,
            &format!("'{HOOK}' --provider claude --state-dir '{STATE}'")
        ]
    );

    // A second install after the backup was made leaves the backup as it is.
    home.installer.uninstall(RexCli::Claude).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    assert_eq!(fs::read_to_string(&backup).unwrap(), before);
}

/// The lines that run the shipped app's hook.
fn shipped_lines(text: &str) -> Vec<&str> {
    let ours = |line: &&str| line.contains(SHIPPED);
    text.lines().filter(ours).collect()
}

#[test]
fn the_command_always_says_where_to_write() {
    let files = ConfigFiles::in_home(Path::new("/Users/sam"));
    let installer = HookInstaller::new(files, "/Apps/it's/clawban-rex-hook", "/tmp/a b");
    for (cli, name) in CLIS.into_iter().zip(["claude", "codex", "agy"]) {
        assert_eq!(
            installer.command(cli),
            format!(r"'/Apps/it'\''s/clawban-rex-hook' --provider {name} --state-dir '/tmp/a b'")
        );
    }
}

#[test]
fn the_shipped_apps_entries_stay_byte_for_byte_and_are_not_ours() {
    let home = Home::with_samples();
    for (cli, before) in CLIS.into_iter().zip([CLAUDE, CODEX, AGY]) {
        let path = home.files.hooks_of(cli);
        let theirs = shipped_lines(before);
        assert_eq!(theirs.len(), events(cli).len());
        // With the shipped app's alone, there is nothing of ours to find or take out.
        assert_eq!(home.installer.status(cli), Ok(HookStatus::NotInstalled));
        assert_eq!(home.installer.plan_uninstall(cli), Ok(Vec::new()));

        let plan = home.installer.plan_install(cli).unwrap();
        assert!(plan.iter().all(|edit| edit.path == path));
        for line in added(before, &plan[0].after) {
            assert!(!line.contains(SHIPPED), "{line}");
        }
        apply(&plan).unwrap();
        let after = fs::read_to_string(path).unwrap();
        assert_eq!(shipped_lines(&after), theirs);
        assert_eq!(after.matches(HOOK).count(), events(cli).len());
        assert_eq!(after.matches("--state-dir").count(), events(cli).len());

        home.installer.uninstall(cli).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), before);
        // The name of the shipped app's own backup stays free.
        let mut theirs = path.as_os_str().to_owned();
        theirs.push(".clawban.bak");
        assert!(!Path::new(&theirs).exists());
    }
}

#[test]
fn only_the_very_program_is_ours() {
    let ours = Ours(quoted(Path::new(HOOK)));
    let is_ours = |command: &str| {
        let hook = format!(r#"{{"command":{}}}"#, json_edit::quoted(command));
        ours.is(&json_edit::parse(&hook).unwrap())
    };
    for command in [
        format!("'{HOOK}'"),
        format!("'{HOOK}' --provider claude"),
        format!("'{HOOK}' --provider codex --state-dir '/elsewhere'"),
    ] {
        assert!(is_ours(&command), "{command}");
    }
    for command in [
        format!("'{SHIPPED}' --provider claude"),
        "clawban-rex-hook --provider claude".to_owned(),
        // Names ours, but runs something else.
        format!("/bin/wrap '{HOOK}' --provider claude"),
        format!("'{SHIPPED}' --state-dir '{HOOK}'"),
        format!("'{HOOK}'-old --provider claude"),
        format!("'{HOOK}'\\''s' --provider claude"),
        format!("'{HOOK}2' --provider claude"),
    ] {
        assert!(!is_ours(&command), "{command}");
    }
}

#[test]
fn a_new_state_folder_changes_only_the_command() {
    let home = Home::with_samples();
    let moved = HookInstaller::new(home.files.clone(), HOOK, "/tmp/a b");
    for cli in CLIS {
        home.installer.install(cli).unwrap();
        let path = home.files.hooks_of(cli);
        let before = fs::read_to_string(path).unwrap();
        assert_eq!(moved.status(cli), Ok(HookStatus::Outdated));
        assert_eq!(moved.install(cli), Ok(true));
        assert_ne!(moved.status(cli), Ok(HookStatus::Outdated));
        let old = json_edit::quoted(&home.installer.command(cli));
        let new = json_edit::quoted(&moved.command(cli));
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            before.replace(&old, &new)
        );
    }
}

/// What the Swift app's own installer wrote, run on a sample home folder. The app at that path is this one after an update.
#[test]
fn hooks_the_swift_app_installed_are_outdated_until_installed_again() {
    const WRITTEN: [&str; 3] = [
        include_str!("../../../fixtures/rex/swift-written/claude-settings.json"),
        include_str!("../../../fixtures/rex/swift-written/codex-hooks.json"),
        include_str!("../../../fixtures/rex/swift-written/agy-hooks.json"),
    ];
    let home = Home::empty();
    let updated = HookInstaller::new(home.files.clone(), SHIPPED, STATE);
    for (cli, written) in CLIS.into_iter().zip(WRITTEN) {
        let path = home.files.hooks_of(cli);
        fs::write(path, written).unwrap();
        assert_eq!(updated.status(cli), Ok(HookStatus::Outdated), "{cli:?}");
        assert_eq!(updated.install(cli), Ok(true), "{cli:?}");
        assert_ne!(updated.status(cli), Ok(HookStatus::Outdated), "{cli:?}");
        // The same entries, which now say where to write.
        let swifts = json_edit::quoted(&format!("'{SHIPPED}' --provider {}", cli_name(cli)));
        let ours = json_edit::quoted(&updated.command(cli));
        let expected = written.replace(&swifts, &ours);
        assert_ne!(expected, written, "{cli:?}");
        assert_eq!(fs::read_to_string(path).unwrap(), expected, "{cli:?}");
    }
}

/// The installer's status for a CLI whose settings are as installed, but for `change`. Codex trusts everything.
fn status_after(cli: RexCli, change: impl Fn(&str) -> String) -> HookStatus {
    let home = Home::with_samples();
    home.installer.install(cli).unwrap();
    fs::write(&home.files.codex_config, home.trust(1) + &home.trust(2)).unwrap();
    assert_eq!(home.installer.status(cli), Ok(HookStatus::Installed));

    let path = home.files.hooks_of(cli);
    let installed = fs::read_to_string(path).unwrap();
    fs::write(path, change(&installed)).unwrap();
    let status = home.installer.status(cli).unwrap();
    if status == HookStatus::Outdated {
        assert_eq!(home.installer.install(cli), Ok(true), "{cli:?}");
        assert_eq!(fs::read_to_string(path).unwrap(), installed, "{cli:?}");
        assert_eq!(home.installer.status(cli), Ok(HookStatus::Installed));
    }
    status
}

#[test]
fn an_entry_without_a_state_folder_is_outdated_until_installed_again() {
    let told = format!(" --state-dir '{STATE}'");
    for cli in CLIS {
        let none = status_after(cli, |text| text.replace(&told, ""));
        assert_eq!(none, HookStatus::Outdated, "{cli:?}");
        // One event that says nothing is enough.
        let one = status_after(cli, |text| text.replacen(&told, "", 1));
        assert_eq!(one, HookStatus::Outdated, "{cli:?}");
    }
}

#[test]
fn an_entry_with_another_state_folder_or_cli_is_outdated_until_installed_again() {
    for cli in CLIS {
        let moved = status_after(cli, |text| text.replace(STATE, "/elsewhere/rex-state"));
        assert_eq!(moved, HookStatus::Outdated, "{cli:?}");
        let flag = format!("'{HOOK}' --provider {}", cli_name(cli));
        let other = format!("'{HOOK}' --provider other");
        let other = status_after(cli, |text| text.replace(&flag, &other));
        assert_eq!(other, HookStatus::Outdated, "{cli:?}");
    }
}

#[test]
fn a_hook_missing_from_an_event_is_outdated() {
    for cli in CLIS {
        let home = Home::empty();
        home.installer.install(cli).unwrap();
        let path = home.files.hooks_of(cli);
        let without = fs::read_to_string(path)
            .unwrap()
            .replace("\"Stop\"", "\"Other\"");
        fs::write(path, without).unwrap();
        assert_eq!(home.installer.status(cli), Ok(HookStatus::Outdated));
        home.installer.install(cli).unwrap();
        assert_ne!(home.installer.status(cli), Ok(HookStatus::Outdated));
    }
}

#[test]
fn copies_of_the_hook_are_reduced_to_one() {
    let home = Home::empty();
    let hook = format!(r#"{{"type":"command","command":"'{HOOK}' --provider claude"}}"#);
    let other = format!(r#"{{"type":"command","command":"'{SHIPPED}' --provider claude"}}"#);
    let text = format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{hook},{other}]}},{hook}]}}}}"#);
    let path = &home.files.claude_settings;
    fs::write(path, text).unwrap();
    home.installer.install(RexCli::Claude).unwrap();
    let after = fs::read_to_string(path).unwrap();
    assert_eq!(after.matches(HOOK).count(), 4, "one an event: {after}");
    assert!(
        after.contains(&format!(r#""Stop":[{{"hooks":[{other}]}}, {{"#)),
        "{after}"
    );
    home.installer.uninstall(RexCli::Claude).unwrap();
    let left = format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{other}]}}]}}}}"#);
    assert_eq!(fs::read_to_string(path).unwrap(), left);
}

#[test]
fn antigravity_groups_of_other_copies_are_left_alone() {
    let home = Home::empty();
    let path = &home.files.agy_hooks;
    let theirs = format!(
        r#""{AGY_GROUP}":{{"Stop":[{{"type":"command","command":"'/Other.app/clawban-rex-hook'"}}]}}"#
    );
    let before = format!("{{{theirs}}}");
    fs::write(path, &before).unwrap();
    home.installer.install(RexCli::Agy).unwrap();
    let after = fs::read_to_string(path).unwrap();
    assert!(after.starts_with(&format!("{{{theirs}, ")), "{after}");
    assert!(after.contains(&format!("\"{AGY_GROUP}-2\"")), "{after}");
    assert_eq!(
        home.installer.status(RexCli::Agy),
        Ok(HookStatus::Installed)
    );
    assert_eq!(home.installer.install(RexCli::Agy), Ok(false));
    home.installer.uninstall(RexCli::Agy).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), before);

    // Somebody else's hook in our group stays too, and two groups of ours become one.
    let ours = format!(r#"{{"type":"command","command":"'{HOOK}' --provider agy"}}"#);
    let mine = r#"{"type":"command","command":"/bin/mine"}"#;
    let shared = format!(r#"{{"{AGY_GROUP}":{{"Stop":[{ours},{mine}]}},"b":{{"Stop":[{ours}]}}}}"#);
    fs::write(path, shared).unwrap();
    home.installer.install(RexCli::Agy).unwrap();
    let after = fs::read_to_string(path).unwrap();
    assert_eq!(after.matches(HOOK).count(), 2, "{after}");
    home.installer.uninstall(RexCli::Agy).unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!(r#"{{"{AGY_GROUP}":{{"Stop":[{mine}]}}}}"#)
    );
}

#[test]
fn codex_hooks_count_once_the_user_trusts_them() {
    let home = Home::empty();
    let status = || home.installer.status(RexCli::Codex);
    home.installer.install(RexCli::Codex).unwrap();
    let root = json_edit::parse(&fs::read_to_string(&home.files.codex_hooks).unwrap()).unwrap();
    for event in ["UserPromptSubmit", "PermissionRequest", "Stop"] {
        assert!(root.get("hooks").unwrap().get(event).is_some(), "{event}");
    }
    assert_eq!(status(), Ok(HookStatus::Untrusted));
    let config = &home.files.codex_config;
    fs::write(config, home.trust(0)).unwrap();
    assert_eq!(status(), Ok(HookStatus::Installed));
    fs::write(config, home.trust(0) + "enabled = false\n").unwrap();
    assert_eq!(status(), Ok(HookStatus::Untrusted));
    fs::write(config, "not toml").unwrap();
    assert!(matches!(status(), Err(HookError::Unreadable { .. })));
}

#[test]
fn removing_codex_hooks_takes_their_trust_and_leaves_the_rest() {
    let home = Home::with_samples();
    home.installer.install(RexCli::Codex).unwrap();
    // The shipped app's hooks come before ours, and trust in them is not trust in ours.
    let with_theirs = CODEX_CONFIG.to_owned() + &home.trust(1);
    fs::write(&home.files.codex_config, &with_theirs).unwrap();
    assert_eq!(
        home.installer.status(RexCli::Codex),
        Ok(HookStatus::Untrusted)
    );
    fs::write(
        &home.files.codex_config,
        with_theirs.clone() + &home.trust(2),
    )
    .unwrap();
    assert_eq!(
        home.installer.status(RexCli::Codex),
        Ok(HookStatus::Installed)
    );
    home.installer.uninstall(RexCli::Codex).unwrap();
    let left = fs::read_to_string(&home.files.codex_config).unwrap();
    assert_eq!(left.trim_end(), with_theirs.trim_end());

    // Notes in the middle of the file go too, with the lines around them as they were.
    let middle = format!("# first\n{}\n# last\n[z]\na = 1 # one\n", home.trust(1));
    let keys: Vec<String> = codex_trust::trusted(&middle).unwrap().into_iter().collect();
    assert_eq!(keys.len(), 3);
    assert_eq!(
        codex_trust::without(&middle, &keys).unwrap(),
        "# first\n\n# last\n[z]\na = 1 # one\n"
    );
}

#[test]
fn links_and_broken_files_are_refused_and_left_alone() {
    let home = Home::empty();
    let path = &home.files.agy_hooks;
    let real = path.with_file_name("real.json");
    fs::write(&real, "{}").unwrap();
    symlink(&real, path).unwrap();
    let refused = home.installer.install(RexCli::Agy);
    assert!(
        matches!(refused, Err(HookError::File(FileError::Unsafe(_)))),
        "{refused:?}"
    );
    fs::remove_file(&real).unwrap();
    assert!(
        home.installer.install(RexCli::Agy).is_err(),
        "nor through a link to nothing"
    );
    assert!(!real.exists());

    let path = &home.files.claude_settings;
    for (text, is_bad_json) in [
        ("{\"a\": 1,}", true),
        ("[]", true),
        ("{\"hooks\": []}", false),
        ("{\"hooks\": {\"Stop\": 5}}", false),
    ] {
        fs::write(path, text).unwrap();
        let refused = home.installer.install(RexCli::Claude).unwrap_err();
        assert_eq!(
            matches!(refused, HookError::Unreadable { .. }),
            is_bad_json,
            "{refused}"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }
}

#[test]
fn hooks_accept_a_link_above_a_files_folder_but_not_a_linked_folder() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap();
    let elsewhere = home.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    for link in [".claude", ".codex", ".gemini"] {
        symlink(&elsewhere, home.join(link)).unwrap();
    }
    let files = ConfigFiles::in_home(&home);
    let installer = HookInstaller::new(files.clone(), HOOK, STATE);
    let is_refused = |error| matches!(error, Some(HookError::File(FileError::Unsafe(_))));
    for cli in [RexCli::Claude, RexCli::Codex] {
        assert!(is_refused(installer.install(cli).err()), "{cli:?}");
    }
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    installer.install(RexCli::Agy).unwrap();
    let written = fs::read_to_string(elsewhere.join("config/hooks.json")).unwrap();
    assert!(written.contains(HOOK));
    // Who calls `read` instead accepts no link at all.
    assert!(is_refused(read(&files.agy_hooks).err()));
}

#[test]
fn a_folder_that_is_missing_is_made_for_the_user_alone() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap();
    let files = ConfigFiles::in_home(&home);
    let installer = HookInstaller::new(files.clone(), HOOK, STATE);
    installer.install(RexCli::Agy).unwrap();
    for folder in [home.join(".gemini"), home.join(".gemini/config")] {
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{folder:?}");
    }
}

#[test]
fn a_file_that_changed_since_the_plan_is_not_written_over() {
    let home = Home::with_samples();
    let plan = home.installer.plan_install(RexCli::Claude).unwrap();
    assert_eq!(
        fs::read_to_string(&home.files.claude_settings).unwrap(),
        CLAUDE,
        "only a plan"
    );
    fs::write(&home.files.claude_settings, "{}").unwrap();
    assert!(matches!(apply(&plan), Err(HookError::Changed(_))));
    assert_eq!(
        fs::read_to_string(&home.files.claude_settings).unwrap(),
        "{}"
    );
}

#[test]
fn a_missing_or_empty_file_becomes_a_new_one() {
    let home = Home::empty();
    let path = &home.files.agy_hooks;
    home.installer.install(RexCli::Agy).unwrap();
    let new = fs::read_to_string(path).unwrap();
    assert!(
        new.starts_with("{\n  \"clawban-rune:rex\": {\n    \"PreInvocation\": [\n"),
        "{new}"
    );
    assert!(!backup_of(path).exists());
    fs::write(path, "\n").unwrap();
    home.installer.install(RexCli::Agy).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), new);
}
