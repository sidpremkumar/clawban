//! Matching and ranking for search across boards, cards, agents and settings, and for `@` mentions.

pub mod agents;
pub mod fuzzy;
pub mod mentions;
pub mod sessions;
pub mod settings;

#[cfg(test)]
mod tests;
