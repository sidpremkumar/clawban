//! What an agent waits for, answered in the chat: a question, an approval or a secret.
//!
//! A form takes the composer's place, because a message doesn't answer a request. [`RequestForm`] is what has been
//! typed and picked so far; [`request_form`] draws it.

mod state;
mod view;

pub use state::{
    Approval, ApprovalOption, FormReply, Question, QuestionOption, Request, RequestForm,
    SecretPrompt,
};
pub use view::{FormActions, request_form};
