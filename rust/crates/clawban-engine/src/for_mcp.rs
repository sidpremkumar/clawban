//! What `clawban-mcp` needs from the store and the integrations. It may import only the domain and the engine, so the
//! engine passes these on. There is no logic here, and nothing else goes in without the engine owner's say.

pub use clawban_integrations::github::labels::LabelSource;
pub use clawban_integrations::linear::LinearError;
pub use clawban_integrations::linear::dates::Day;
pub use clawban_integrations::linear::model::{IssueDetail, Project, Team, WorkflowState};
pub use clawban_integrations::rex::client::Inspection;
pub use clawban_integrations::rex::runtime::{PaneRole, TokenOwner};
pub use clawban_integrations::t3::db::failures::suggested_fix;
pub use clawban_integrations::t3::models::{Provider, resolve};
pub use clawban_store::paths::DataRoot;

/// Files only the user may read, never written or read through a link.
pub mod private_files {
    pub use clawban_integrations::rex::private_files::{read, write};
}
