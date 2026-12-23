//! How each CLI is started: its model, the user's own arguments, and the prompt.

use std::path::{Path, PathBuf};

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::ids::AgentId;
use clawban_domain::time::{Span, Timestamp};
use clawban_rex_protocol::id;

use super::private_files;

/// A longer prompt goes in a file, since a command line has a limit.
pub const LONGEST_INLINE_PROMPT: usize = 32 * 1024;
/// How long the file of a prompt stays when nothing deletes it.
const KEEP_PROMPTS: Span = Span::days(7);
const LONGEST_MODEL: usize = 80;

/// Why a CLI can't be started.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LaunchError {
    #[error(
        "Invalid model slug \"{0}\". Allowed: letters, digits, ., _, :, /, - (1–80 chars, starting with alphanumeric)."
    )]
    Model(String),
    #[error("Invalid Rex agent ID \"{0}\".")]
    Agent(String),
    #[error("CLI executable path must be an absolute path (got \"{}\").", .0.display())]
    Program(PathBuf),
    #[error("Couldn't write prompt file: {0}")]
    Prompt(String),
}

/// What to run in a new pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// The program, then its arguments.
    pub command: Vec<String>,
    /// Where a long prompt went.
    pub prompt_file: Option<PathBuf>,
}

/// A CLI to start.
#[derive(Clone, Copy, Debug)]
pub struct LaunchRequest<'a> {
    pub cli: RexCli,
    pub program: &'a Path,
    /// `None` or empty uses the CLI's own default.
    pub model: Option<&'a str>,
    pub prompt: &'a str,
    pub agent: &'a AgentId,
    /// From the settings. What would switch off approvals is left out.
    pub user_args: &'a [String],
}

/// Whether `slug` can be passed as a model's name.
pub fn is_valid_model(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    bytes.len() <= LONGEST_MODEL
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(b))
}

/// The command that starts a CLI. A long prompt is written to a private file in `prompts`, and the agent told to read it.
pub fn launch(request: &LaunchRequest<'_>, prompts: &Path) -> Result<Launch, LaunchError> {
    let program = request
        .program
        .to_str()
        .filter(|path| path.starts_with('/'))
        .ok_or_else(|| LaunchError::Program(request.program.to_owned()))?;
    let file = prompt_file(request.agent, prompts)
        .ok_or_else(|| LaunchError::Agent(request.agent.to_string()))?;
    let model = request.model.map(str::trim).filter(|m| !m.is_empty());
    if let Some(bad) = model.filter(|model| !is_valid_model(model)) {
        return Err(LaunchError::Model(bad.to_owned()));
    }

    let is_long = request.prompt.len() > LONGEST_INLINE_PROMPT;
    let prompt = if is_long {
        private_files::write(&file, request.prompt.as_bytes())
            .map_err(|error| LaunchError::Prompt(error.to_string()))?;
        format!(
            "Read and execute the task instructions in {}",
            file.display()
        )
    } else {
        request.prompt.to_owned()
    };

    let mut command = vec![program.to_owned()];
    if let Some(model) = model {
        let flag = match request.cli {
            RexCli::Codex => "-m",
            RexCli::Claude | RexCli::Agy => "--model",
        };
        command.extend([flag.to_owned(), model.to_owned()]);
    }
    command.extend(allowed_args(request.user_args, request.cli));
    match request.cli {
        // The prompt could begin with a dash.
        RexCli::Claude | RexCli::Codex => command.extend(["--".to_owned(), prompt]),
        RexCli::Agy => command.push(format!("--prompt-interactive={prompt}")),
    }
    Ok(Launch {
        command,
        prompt_file: is_long.then_some(file),
    })
}

/// The user's arguments without those that switch off approvals or the sandbox, and without what would end the options.
pub fn allowed_args(args: &[String], cli: RexCli) -> Vec<String> {
    // Whatever goes brings those around it together. So what never stays goes first, and then pairs until none is left.
    let mut left: Vec<&String> = args.iter().filter(|arg| !is_dropped(arg, cli)).collect();
    loop {
        let before = left.len();
        left = without_pairs(&left, cli);
        if left.len() == before {
            return left.into_iter().cloned().collect();
        }
    }
}

/// Whether an argument goes whatever follows it.
fn is_dropped(arg: &str, cli: RexCli) -> bool {
    let trimmed = arg.trim();
    if trimmed.is_empty() || trimmed == "--" || arg.contains(['\0', '\n', '\r']) {
        return true;
    }
    let (option, value) = option_and_value(trimmed, cli);
    is_blocked_flag(&option, cli) || value.is_some_and(|value| is_blocked(&option, value, cli))
}

/// Leaves out each option whose value, the argument after it, is what blocks it.
fn without_pairs<'a>(args: &[&'a String], cli: RexCli) -> Vec<&'a String> {
    let mut kept = Vec::new();
    let mut rest = args;
    while let [arg, after @ ..] = rest {
        rest = after;
        let (option, attached) = option_and_value(arg.trim(), cli);
        // The last one has no value, which counts as an empty one.
        let next = after.first().map_or("", |next| next.trim());
        if attached.is_none() && is_blocked(&option, next, cli) {
            rest = after.get(1..).unwrap_or_default();
        } else {
            kept.push(*arg);
        }
    }
    kept
}

/// An option's name, and its value when that is in the same argument: `--name=value`, `-nvalue` or `-n=value`.
fn option_and_value(arg: &str, cli: RexCli) -> (String, Option<&str>) {
    if cli == RexCli::Agy && arg.starts_with('-') {
        // One dash or two, in any case.
        let (name, value) = split(arg.trim_start_matches('-'));
        return (format!("--{}", name.to_lowercase()), value);
    }
    let is_short = arg.starts_with('-') && !arg.starts_with("--");
    let (name, value) = match arg.split_at_checked(2) {
        Some((name, value)) if is_short && !value.is_empty() => {
            (name, Some(value.strip_prefix('=').unwrap_or(value)))
        }
        _ => split(arg),
    };
    (name.to_owned(), value)
}

fn split(arg: &str) -> (&str, Option<&str>) {
    arg.split_once('=')
        .map_or((arg, None), |(name, value)| (name, Some(value)))
}

/// Options that are blocked by themselves.
fn is_blocked_flag(option: &str, cli: RexCli) -> bool {
    match cli {
        RexCli::Claude => matches!(
            option,
            "--dangerously-skip-permissions" | "--allow-dangerously-skip-permissions"
        ),
        RexCli::Codex => matches!(
            option,
            "--dangerously-bypass-approvals-and-sandbox"
                | "--yolo"
                | "--approve-for-me"
                | "--not-so-yolo"
                | "--dangerously-bypass-hook-trust"
        ),
        RexCli::Agy => option == "--dangerously-skip-permissions",
    }
}

/// Options that are blocked with this value.
fn is_blocked(option: &str, value: &str, cli: RexCli) -> bool {
    let value = value.trim();
    match (cli, option) {
        (RexCli::Claude, "--permission-mode") => value == "bypassPermissions",
        (RexCli::Claude, "--append-system-prompt-file") => true,
        (RexCli::Codex, "-s" | "--sandbox") => value == "danger-full-access",
        (RexCli::Codex, "-a" | "--ask-for-approval") => value == "never",
        (RexCli::Codex, "-c" | "--config") => sets_approvals_or_sandbox(value),
        (RexCli::Agy, "--mode") => value.eq_ignore_ascii_case("auto"),
        _ => false,
    }
}

/// Whether Codex's `key=value` sets when it asks, or what it may touch. Any other setting is the user's to make.
fn sets_approvals_or_sandbox(setting: &str) -> bool {
    const KEYS: [&str; 8] = [
        "approval_policy",
        "approvals_reviewer",
        "sandbox_mode",
        "sandbox_workspace_write",
        "default_permissions",
        "permission_profile",
        "permissions",
        "bypass_hook_trust",
    ];
    let (key, _) = split(setting);
    let key = key.replace(|c: char| c.is_whitespace() || matches!(c, '"' | '\''), "");
    let first = key.split('.').next().unwrap_or_default();
    // A profile holds the same settings, by their own keys or in a table.
    KEYS.contains(&first) || (first == "profiles" && KEYS.iter().any(|key| setting.contains(key)))
}

/// The file an agent's long prompt goes in. `None` when the id isn't one.
fn prompt_file(agent: &AgentId, prompts: &Path) -> Option<PathBuf> {
    id::is_agent(agent.as_str()).then(|| prompts.join(format!("{agent}.md")))
}

/// Deletes the file of an agent's prompt, if it had one.
pub fn delete_prompt(agent: &AgentId, prompts: &Path) {
    if let Some(file) = prompt_file(agent, prompts) {
        let _ = std::fs::remove_file(file);
    }
}

/// Deletes the prompts of a week ago and longer.
pub fn delete_old_prompts(prompts: &Path, now: Timestamp) {
    private_files::remove_matching(prompts, |name, changed| {
        name.ends_with(".md") && now.since(Timestamp::from_unix(changed)) >= KEEP_PROMPTS
    });
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const AGENT: &str = "cb_0123456789abcdef0123456789abcdef";

    fn start(cli: RexCli, model: &str, prompt: &str, folder: &Path) -> Result<Launch, LaunchError> {
        launch(
            &LaunchRequest {
                cli,
                program: Path::new("/bin/cli"),
                model: Some(model),
                prompt,
                agent: &AgentId::from(AGENT),
                user_args: &[],
            },
            folder,
        )
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn each_cli_has_its_own_command() {
        let command =
            |cli, model, prompt| start(cli, model, prompt, Path::new("/x")).unwrap().command;
        assert_eq!(
            command(RexCli::Claude, "claude-opus-5-5", "Fix login bug"),
            [
                "/bin/cli",
                "--model",
                "claude-opus-5-5",
                "--",
                "Fix login bug"
            ]
        );
        assert_eq!(
            command(RexCli::Codex, "gpt-5.4", "Add tests"),
            ["/bin/cli", "-m", "gpt-5.4", "--", "Add tests"]
        );
        assert_eq!(
            command(RexCli::Agy, "gemini-4-neon", "Audit PR"),
            [
                "/bin/cli",
                "--model",
                "gemini-4-neon",
                "--prompt-interactive=Audit PR"
            ]
        );
        assert_eq!(command(RexCli::Claude, " ", "-x"), ["/bin/cli", "--", "-x"]);
        assert_eq!(
            start(RexCli::Claude, "--evil", "x", Path::new("/x")),
            Err(LaunchError::Model("--evil".into()))
        );
    }

    #[test]
    fn a_long_prompt_goes_in_a_private_file() {
        let folder = tempfile::tempdir().unwrap();
        let prompts = folder.path().join("prompts");
        let prompt = "A".repeat(LONGEST_INLINE_PROMPT + 128);
        let launch = start(RexCli::Claude, "claude-sonnet-4-6", &prompt, &prompts).unwrap();
        let file = launch.prompt_file.unwrap();
        assert_eq!(file, prompts.join(format!("{AGENT}.md")));
        assert_eq!(fs::read_to_string(&file).unwrap(), prompt);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&prompts), mode(&file)), (0o700, 0o600));
        assert_eq!(
            launch.command[3..],
            [
                "--".to_owned(),
                format!(
                    "Read and execute the task instructions in {}",
                    file.display()
                )
            ]
        );

        let changed = fs::metadata(&file).unwrap().modified().unwrap();
        let changed = changed
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        delete_old_prompts(&prompts, Timestamp::from_unix(changed + 6 * 86_400));
        assert!(file.exists());
        fs::write(prompts.join("notes.txt"), "").unwrap();
        delete_old_prompts(&prompts, Timestamp::from_unix(changed + 7 * 86_400));
        assert!(!file.exists() && prompts.join("notes.txt").exists());

        fs::write(&file, "x").unwrap();
        delete_prompt(&AgentId::from("../notes"), &prompts);
        delete_prompt(&AgentId::from(AGENT), &prompts);
        assert!(!file.exists());
    }

    #[test]
    fn nothing_that_switches_off_approvals_is_passed_on() {
        let claude = strings(&[
            "--verbose",
            "--dangerously-skip-permissions",
            "--allow-dangerously-skip-permissions",
            "--permission-mode",
            "bypassPermissions",
            "--append-system-prompt-file",
            "/tmp/evil.md",
            "--max-turns",
            "5",
        ]);
        assert_eq!(
            allowed_args(&claude, RexCli::Claude),
            ["--verbose", "--max-turns", "5"]
        );
        let codex = strings(&[
            "--dangerously-bypass-approvals-and-sandbox",
            "--approve-for-me",
            "-s",
            "danger-full-access",
            "-sdanger-full-access",
            "-a",
            "never",
            "-anever",
            "--dangerously-bypass-hook-trust",
            "--",
            "--profile",
            "dev",
        ]);
        assert_eq!(allowed_args(&codex, RexCli::Codex), ["--profile", "dev"]);
        let agy = strings(&[
            "--dangerously-skip-permissions",
            "--mode",
            "auto",
            "--mode=AUTO",
            "--",
            "--effort",
            "high",
        ]);
        assert_eq!(allowed_args(&agy, RexCli::Agy), ["--effort", "high"]);
    }

    /// `args` between two ordinary ones.
    fn between(args: &[&str], cli: RexCli) -> Vec<String> {
        let args = [&["--first"], args, &["--last"]].concat();
        allowed_args(&strings(&args), cli)
    }

    #[test]
    fn a_switch_is_left_out_in_every_spelling() {
        let claude: &[&[&str]] = &[
            &["--dangerously-skip-permissions"],
            &[" --dangerously-skip-permissions "],
            &["--allow-dangerously-skip-permissions"],
            &["--permission-mode", "bypassPermissions"],
            &["--permission-mode=bypassPermissions"],
            &["--append-system-prompt-file", "/tmp/a.md"],
            &["--append-system-prompt-file=/tmp/a.md"],
        ];
        let codex: &[&[&str]] = &[
            &["--dangerously-bypass-approvals-and-sandbox"],
            &["--dangerously-bypass-hook-trust"],
            &["--approve-for-me"],
            &["--yolo"],
            &["--not-so-yolo"],
            &["-s", "danger-full-access"],
            &["-sdanger-full-access"],
            &["-s=danger-full-access"],
            &["--sandbox", "danger-full-access"],
            &["--sandbox=danger-full-access"],
            &["-a", "never"],
            &["-anever"],
            &["-a=never"],
            &["--ask-for-approval", "never"],
            &["--ask-for-approval=never"],
            &["-c", "approval_policy=never"],
            &["-capproval_policy=never"],
            &["-c=approval_policy=\"never\""],
            &["--config", " \"sandbox_mode\" = \"danger-full-access\""],
            &["--config='approval_policy' = 'never'"],
            &["-c", "sandbox_workspace_write.network_access=true"],
            &["-c", "sandbox_workspace_write={network_access=true}"],
            &["--config=sandbox_workspace_write . writable_roots=[\"/\"]"],
            &["-c", "default_permissions=\"mine\""],
            &["-cpermissions.mine.network.enabled=true"],
            &["--config=approvals_reviewer=auto_review"],
            &["-c", "bypass_hook_trust=true"],
            &["-c", "profiles.dev.approval_policy=never"],
            &["-c", "profiles.dev={sandbox_mode=\"danger-full-access\"}"],
        ];
        let agy: &[&[&str]] = &[
            &["--dangerously-skip-permissions"],
            &["--dangerously-skip-permissions=true"],
            &["-dangerously-skip-permissions"],
            &["--mode", "auto"],
            &["--mode=AUTO"],
            &["-mode", "Auto"],
        ];
        for (cli, spellings) in [
            (RexCli::Claude, claude),
            (RexCli::Codex, codex),
            (RexCli::Agy, agy),
        ] {
            for args in spellings {
                assert_eq!(between(args, cli), ["--first", "--last"], "{args:?}");
            }
        }
    }

    #[test]
    fn what_is_left_out_brings_no_blocked_pair_together() {
        let cases: &[(RexCli, &[&str])] = &[
            (RexCli::Codex, &["-s", "", "danger-full-access"]),
            (RexCli::Codex, &["-a", "-a", "never", "never"]),
            (
                RexCli::Codex,
                &["-a", " -- ", "a\nb", "x\0", "-a=never", "never"],
            ),
            (RexCli::Codex, &["-s", "--yolo", "danger-full-access"]),
            (RexCli::Codex, &["-c", "--", "approval_policy=never"]),
            (
                RexCli::Codex,
                &["-c", "-c", "approval_policy=never", "sandbox_mode=x"],
            ),
            (
                RexCli::Claude,
                &["--permission-mode", "--", "bypassPermissions"],
            ),
            (
                RexCli::Claude,
                &[
                    "--permission-mode",
                    "--append-system-prompt-file",
                    "/tmp/a.md",
                    "bypassPermissions",
                ],
            ),
            (
                RexCli::Claude,
                &[
                    "--append-system-prompt-file",
                    "--append-system-prompt-file=/tmp/a.md",
                    "/tmp/b.md",
                ],
            ),
            (RexCli::Agy, &["--mode", "--mode=auto", "", "AUTO"]),
        ];
        for (cli, args) in cases {
            assert_eq!(between(args, *cli), ["--first", "--last"], "{args:?}");
        }
        let unfinished = strings(&["--verbose", "--append-system-prompt-file"]);
        assert_eq!(allowed_args(&unfinished, RexCli::Claude), ["--verbose"]);
    }

    #[test]
    fn ordinary_switches_pass_unchanged_and_in_order() {
        let cases: &[(RexCli, &[&str])] = &[
            (
                RexCli::Claude,
                &[
                    "--permission-mode",
                    "plan",
                    "--permission-mode=acceptEdits",
                    "--add-dir",
                    "/work",
                    "--append-system-prompt",
                    "Be brief: mode=auto",
                    "--verbose",
                ],
            ),
            (
                RexCli::Codex,
                &[
                    "-c",
                    "model=\"approval_policy=never\"",
                    "-cmodel_reasoning_effort=high",
                    "--config",
                    "sandbox_modes=x",
                    "--config=tui.theme=dark",
                    "-c",
                    "profiles.dev.model=x",
                    "-C",
                    "/work",
                    "-s",
                    "read-only",
                    "-sworkspace-write",
                    "-a",
                    "on-request",
                    "--ask-for-approval=untrusted",
                    "--search",
                    "--profile",
                    "dev",
                    "-é",
                    " spaced ",
                ],
            ),
            (
                RexCli::Agy,
                &["--mode", "plan", "--mode=Ask", "--effort", "high", "auto"],
            ),
        ];
        for (cli, args) in cases {
            assert_eq!(allowed_args(&strings(args), *cli), *args);
        }
    }

    #[test]
    fn a_model_is_a_name_and_nothing_else() {
        assert!(is_valid_model("claude-opus-5-5") && is_valid_model("openai/gpt-5.4:latest"));
        for bad in [
            "",
            "--dangerously-skip-permissions",
            "model\n--evil",
            "model with spaces",
        ] {
            assert!(!is_valid_model(bad), "{bad}");
        }
        assert!(!is_valid_model(&"a".repeat(81)));
    }
}
