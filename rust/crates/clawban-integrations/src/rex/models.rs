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
    let mut allowed = Vec::new();
    let mut rest = args;
    while let [arg, after @ ..] = rest {
        rest = after;
        if arg.is_empty() || arg == "--" || arg.contains(['\0', '\n', '\r']) {
            continue;
        }
        match blocked(arg.trim(), after.first().map(|next| next.trim()), cli) {
            Blocked::No => allowed.push(arg.clone()),
            Blocked::Alone => {}
            Blocked::WithNext => rest = after.get(1..).unwrap_or_default(),
        }
    }
    allowed
}

enum Blocked {
    No,
    Alone,
    /// The next argument is its value.
    WithNext,
}

fn blocked(arg: &str, next: Option<&str>, cli: RexCli) -> Blocked {
    let (alone, with_next) = match cli {
        RexCli::Claude => (
            matches!(
                arg,
                "--dangerously-skip-permissions"
                    | "--allow-dangerously-skip-permissions"
                    | "--permission-mode=bypassPermissions"
            ) || arg.starts_with("--append-system-prompt-file=")
                || (arg == "--append-system-prompt-file" && next.is_none()),
            matches!(
                (arg, next),
                ("--permission-mode", Some("bypassPermissions"))
                    | ("--append-system-prompt-file", Some(_))
            ),
        ),
        RexCli::Codex => (
            matches!(
                arg,
                "--dangerously-bypass-approvals-and-sandbox"
                    | "--approve-for-me"
                    | "--dangerously-bypass-hook-trust"
                    | "-sdanger-full-access"
                    | "-s=danger-full-access"
                    | "--sandbox=danger-full-access"
                    | "-anever"
                    | "-a=never"
                    | "--ask-for-approval=never"
            ),
            matches!(
                (arg, next),
                ("-s" | "--sandbox", Some("danger-full-access"))
                    | ("-a" | "--ask-for-approval", Some("never"))
            ),
        ),
        RexCli::Agy => (
            arg == "--dangerously-skip-permissions" || arg.eq_ignore_ascii_case("--mode=auto"),
            arg.eq_ignore_ascii_case("--mode")
                && next.is_some_and(|next| next.eq_ignore_ascii_case("auto")),
        ),
    };
    match (alone, with_next) {
        (_, true) => Blocked::WithNext,
        (true, false) => Blocked::Alone,
        (false, false) => Blocked::No,
    }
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
