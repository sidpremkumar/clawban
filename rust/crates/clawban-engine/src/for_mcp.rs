//! What `clawban-mcp` needs from the store and the integrations. It may import only the domain and the engine, so the
//! engine passes these on. There is no logic here, and nothing else goes in without the engine owner's say.

pub use crate::outbound::{GitHubAct, GitHubDone};
pub use clawban_integrations::github::labels::LabelSource;
pub use clawban_integrations::github::pictures::{Picture, Placement, Posted};
pub use clawban_integrations::grafana::{Datasource, GrafanaError, QueryResult};
pub use clawban_integrations::http::images::ImageError;
pub use clawban_integrations::linear::LinearError;
pub use clawban_integrations::linear::dates::Day;
pub use clawban_integrations::linear::due_today::Workspace;
pub use clawban_integrations::linear::model::{IssueDetail, Project, Team, WorkflowState};
pub use clawban_integrations::linear::oauth::OAuthError;
pub use clawban_integrations::process::{
    FakeRunner, Invocation, Output, ProcessError, ProcessRunner, Tool,
};
pub use clawban_integrations::rex::client::{Inspection, RexError};
pub use clawban_integrations::rex::hooks::{Edit, HookError, apply, json_edit, read, unreadable};
pub use clawban_integrations::rex::models::is_valid_model;
pub use clawban_integrations::rex::runtime::{PaneRole, Programs, TokenOwner};
pub use clawban_integrations::t3::cli::CliError;
pub use clawban_integrations::t3::command::{Answer, Answers, RequestId};
pub use clawban_integrations::t3::db::DbError;
pub use clawban_integrations::t3::db::failures::suggested_fix;
pub use clawban_integrations::t3::db::queue::Push;
pub use clawban_integrations::t3::db::state::ThreadSnapshot;
pub use clawban_integrations::t3::models::{ModelError, resolve};
pub use clawban_integrations::t3::paths::T3Paths;
pub use clawban_integrations::t3::requests::{
    AnswerError, Form, PendingRequest, Question, QuestionOption, Questions, Response,
};
pub use clawban_integrations::t3::server::ServerError;
pub use clawban_integrations::t3::skills::config_dir_in_t3;
pub use clawban_integrations::t3::ws::WsError;
pub use clawban_store::paths::DataRoot;

/// Files only the user may read, never written or read through a link.
pub mod private_files {
    pub use clawban_integrations::rex::private_files::{read, write, write_in_shared_folder};
}
