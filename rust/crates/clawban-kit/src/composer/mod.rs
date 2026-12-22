//! The message box: what is typed, the files that go with it, and send and stop.
//!
//! A draft is plain markdown, which is what the agent receives. The box shows a link to a card, a mission or a captain
//! as a pill, and gives lists and code their look as they are typed.

mod draft;
mod files;
mod markdown;
mod mention_hint;
mod view;

#[cfg(test)]
mod tests;

pub use draft::Draft;
pub use files::Attachment;
pub use markdown::{NewLine, code_blocks, smart_newline};
pub use mention_hint::mention_hint;
pub use view::{Composer, ComposerActions, ComposerKey, SendButton};
