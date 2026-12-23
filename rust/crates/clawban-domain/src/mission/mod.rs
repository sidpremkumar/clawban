//! Missions: phases, stages, plans and the rules that move them on (docs/missions.md).
//!
//! A mission is planned with the user, one decision at a time, then built as cards, one pull request per stage. It
//! changes only through [`step::step`]: the caller feeds it a [`step::MissionEvent`] and runs the [`step::Effect`]s
//! that come back. Everything else here is either a stored type or a pure question about one.
//!
//! The mission's coordinator is its mission mate; the board's is the captain.

/// A closed set of names stored in saved data and passed by tools: the enum, its names, and every value in order.
macro_rules! named_enum {
    ($(#[$doc:meta])* pub enum $name:ident { $($(#[$variant_doc:meta])* $variant:ident = $raw:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Serialize, ::serde::Deserialize,
        )]
        pub enum $name { $($(#[$variant_doc])* #[serde(rename = $raw)] $variant),+ }

        impl $name {
            /// Every value, in order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The name it is saved and passed as.
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $raw),+ }
            }

            /// The value saved or passed as `name`.
            pub fn parse(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.as_str() == name)
            }
        }
    };
}

pub mod acceptance;
pub mod amendment;
pub mod brief;
pub mod build;
pub mod cancel;
pub mod checks;
pub mod dag;
pub mod decisions;
pub mod digest;
pub mod dispatch;
pub mod linear;
pub mod mates;
pub mod model;
pub mod notes;
pub mod phase;
pub mod plan;
pub mod proof;
pub mod review;
pub mod scope;
pub mod scoping;
pub mod site;
pub mod step;
pub mod strings;
mod text;
pub mod validator;

#[cfg(test)]
mod tests;

pub use model::Mission;
pub use phase::MissionPhase;
pub use step::{Effect, MissionEvent, step};
pub use strings::refusals::MissionError;
