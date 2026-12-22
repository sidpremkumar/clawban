//! What Rex, its hook and the app say to each other: the payloads agents give `clawban-rex-hook`, the state files it
//! writes and the app reads, and the events `rex events --json` prints.
//!
//! Must not import any other workspace crate, and depends only on `serde` and `serde_json`: the hook binary
//! links this and has to start in a few milliseconds.

pub mod event;
pub mod id;
pub mod payload;
pub mod state;
mod text;

/// Names the agent whose pane a process runs in. Clawban sets it when it starts the pane.
pub const AGENT_VARIABLE: &str = "CLAWBAN_AGENT_ID";
/// Names the block (pane) a process runs in. Rex sets it.
pub const BLOCK_VARIABLE: &str = "REX_BLOCK";

/// The coding agent CLI that called the hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
    /// Antigravity.
    Agy,
}

impl Provider {
    /// The provider named by the hook's `--provider`, in any case.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "agy" => Some(Self::Agy),
            _ => None,
        }
    }

    /// Its name on the hook's command line and in state files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
        }
    }
}
