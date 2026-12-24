//! The window around the screens: what is on show, the sidebar, the toolbar, history, dialogs and toasts.

pub mod after_panic;
pub mod command;
pub mod dialogs;
pub mod dictation;
mod dispatch;
pub mod drafts;
pub mod history;
pub mod integrations;
pub mod kept;
pub mod open;
pub mod origin;
pub mod paste;
pub mod popover;
pub mod route;
pub mod scenes;
#[allow(dead_code, reason = "S18's board keeps its place with these")]
pub mod scroll;
pub mod sending;
pub mod sidebar;
pub mod state;
pub mod states;
pub mod t3_gate;
pub mod takeover;
pub mod toolbar;
pub mod views;
mod visible;

#[cfg(test)]
mod background_tests;
#[cfg(test)]
mod goldens;
#[cfg(test)]
mod outside_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_menu_tests;
#[cfg(test)]
mod visible_tests;
