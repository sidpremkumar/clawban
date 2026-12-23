//! What a chat says when sending went wrong, and the way out it offers.

/// Whose chat it is, so that starting afresh replaces the right thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Captain,
    Minion,
    MissionMate,
    Agent,
    PrChat,
    ReviewBuddy,
}

impl Role {
    /// "The captain waits for you".
    pub const fn name(self) -> &'static str {
        match self {
            Self::Captain => "captain",
            Self::Minion => "minion",
            Self::MissionMate => "mission mate",
            Self::Agent => "agent",
            Self::PrChat => "PR chat",
            Self::ReviewBuddy => "review buddy",
        }
    }

    const fn action(self, has_draft: bool) -> &'static str {
        match (self, has_draft) {
            (Self::Captain, true) => "New Captain & Send",
            (Self::Captain, false) => "Start New Captain",
            (Self::Minion, true) => "New Minion & Send",
            (Self::Minion, false) => "Start New Minion",
            (Self::MissionMate, true) => "New Mate & Send",
            (Self::MissionMate, false) => "Start New Mate",
            (Self::Agent, true) => "New Agent & Send",
            (Self::Agent, false) => "Start New Agent",
            (Self::PrChat, true) => "New Chat & Send",
            (Self::PrChat, false) => "Start New Chat",
            (Self::ReviewBuddy, true) => "New Buddy & Send",
            (Self::ReviewBuddy, false) => "New Buddy Session",
        }
    }

    const fn can_switch_thread(self) -> bool {
        matches!(self, Self::Captain | Self::Agent)
    }
}

/// What T3 says about a workspace it couldn't make again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissingWorkspace {
    pub thread: Option<String>,
    pub branch: Option<String>,
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    MissingWorkspace(MissingWorkspace),
    MissingThread,
    Other,
}

impl Problem {
    pub fn of(message: &str) -> Self {
        let lower = message.to_lowercase();
        let says = |words: &str| lower.contains(words);
        let has_any = |all: &[&str]| all.iter().any(|words| says(words));
        let no_workspace = has_any(&[
            "recreate the missing workspace",
            "could not recreate the worktree",
            "couldn't recreate the worktree",
        ]) || says("missing workspace")
            && has_any(&["thread", "worktree", "not sent"])
            || says("worktree") && has_any(&["does not exist", "no longer exists", "missing"]);
        if no_workspace {
            return Self::MissingWorkspace(MissingWorkspace::read(message.trim()));
        }
        let no_thread = has_any(&["no thread", "no longer available"])
            || says("thread") && has_any(&["not found", "does not exist"]);
        if no_thread {
            Self::MissingThread
        } else {
            Self::Other
        }
    }

    /// Only a fresh session helps.
    pub const fn needs_new_session(&self) -> bool {
        !matches!(self, Self::Other)
    }
}

impl MissingWorkspace {
    fn read(message: &str) -> Self {
        let after = |mark: &str| Some(message.split_once(mark)?.1.trim_start());
        let is_id = |c: char| c.is_ascii_alphanumeric() || ":_-".contains(c);
        let thread = after("of thread ").map(|rest| rest.split(|c| !is_id(c)).next());
        let branch = after("for branch ").and_then(|rest| {
            let quote = rest.chars().next().filter(|c| "'\"".contains(*c))?;
            rest[1..].split(quote).next()
        });
        let path = message
            .split_whitespace()
            .skip_while(|word| *word != "at")
            .nth(1);
        let path = path.filter(|path| path.starts_with('/'));
        let filled = |text: Option<&str>| text.filter(|t| !t.is_empty()).map(str::to_owned);
        Self {
            thread: filled(thread.flatten()),
            branch: filled(branch),
            path: filled(path.map(|path| path.trim_end_matches(['.', ',', ')']))),
        }
    }
}

/// What the toast says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub problem: Problem,
    pub title: String,
    pub detail: String,
    /// The button that starts afresh.
    pub start: Option<&'static str>,
    pub can_switch: bool,
}

/// What was being done when it went wrong, for errors that a fresh session doesn't help.
const PREFIXES: [&str; 5] = [
    "Couldn't change model",
    "Couldn't stop the agent",
    "Couldn't steer the message in",
    "Couldn't send the message now",
    "Couldn't remove the queued message",
];

pub fn notice(message: &str, role: Role, has_draft: bool, can_start: bool) -> Notice {
    let message = message.trim();
    let problem = Problem::of(message);
    let afresh = if can_start {
        format!(" Start a fresh {} to continue.", role.name())
    } else {
        String::new()
    };
    let (title, detail) = match &problem {
        Problem::MissingWorkspace(missing) => {
            let branch = missing.branch.as_ref();
            let branch = branch.map_or_else(String::new, |branch| format!(" for '{branch}'"));
            let what =
                format!("T3 couldn't recreate the worktree{branch}, so your message wasn't sent.");
            ("Workspace missing", what + &afresh)
        }
        Problem::MissingThread => (
            "Thread unavailable",
            format!("T3 can't find this thread anymore.{afresh}"),
        ),
        Problem::Other => {
            let split = PREFIXES.iter().find_map(|prefix| {
                let rest = message.strip_prefix(prefix)?.strip_prefix(':')?.trim();
                Some((*prefix, if rest.is_empty() { message } else { rest }))
            });
            let (title, detail) = split.unwrap_or(("Message not sent", message));
            (title, detail.to_owned())
        }
    };
    let is_lost = problem.needs_new_session();
    Notice {
        title: title.to_owned(),
        detail,
        start: (is_lost && can_start).then(|| role.action(has_draft)),
        can_switch: is_lost && role.can_switch_thread(),
        problem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_workspace_says_which_branch_and_path() {
        let raw = "Couldn't recreate the missing workspace of thread mcp:171c983f-55a4, so the message was not sent. \
                   Could not recreate the worktree for branch 't3/manage-board' at /home/demo/worktrees/web-app/t3-34.";
        let problem = Problem::of(raw);
        assert!(problem.needs_new_session());
        assert_eq!(
            problem,
            Problem::MissingWorkspace(MissingWorkspace {
                thread: Some("mcp:171c983f-55a4".to_owned()),
                branch: Some("t3/manage-board".to_owned()),
                path: Some("/home/demo/worktrees/web-app/t3-34".to_owned()),
            })
        );
    }

    #[test]
    fn a_missing_thread_is_told_from_the_rest() {
        assert_eq!(
            Problem::of("Thread mcp:abc not found"),
            Problem::MissingThread
        );
        let gone = "That thread is no longer available.";
        assert_eq!(Problem::of(gone), Problem::MissingThread);
        assert_eq!(Problem::of("T3 isn't running."), Problem::Other);
        assert!(!Problem::Other.needs_new_session());
    }

    #[test]
    fn the_words_fit_the_role_and_the_draft() {
        let raw = "Couldn't recreate the missing workspace of thread mcp:123, so the message was not sent. Could not \
                   recreate the worktree for branch 't3/manage-board' at /tmp/wt.";
        let captain = notice(raw, Role::Captain, true, true);
        assert_eq!(captain.title, "Workspace missing");
        assert_eq!(
            captain.detail,
            "T3 couldn't recreate the worktree for 't3/manage-board', so your message wasn't sent. Start a fresh captain \
             to continue."
        );
        assert_eq!(captain.start, Some("New Captain & Send"));
        assert!(captain.can_switch);

        let mate = notice(raw, Role::MissionMate, false, true);
        assert_eq!(
            (mate.start, mate.can_switch),
            (Some("Start New Mate"), false)
        );
        let pr = notice(raw, Role::PrChat, true, true);
        assert!(pr.detail.ends_with("Start a fresh PR chat to continue."));
        assert_eq!((pr.start, pr.can_switch), (Some("New Chat & Send"), false));
        let buddy = notice(raw, Role::ReviewBuddy, false, true);
        assert_eq!(
            (buddy.start, buddy.can_switch),
            (Some("New Buddy Session"), false)
        );

        let model = "Couldn't change model: Unknown model slug";
        let other = notice(model, Role::Captain, false, true);
        assert_eq!(other.problem, Problem::Other);
        assert_eq!(other.title, "Couldn't change model");
        assert_eq!(other.detail, "Unknown model slug");
        assert_eq!((other.start, other.can_switch), (None, false));
    }
}
