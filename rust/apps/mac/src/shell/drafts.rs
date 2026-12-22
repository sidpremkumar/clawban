//! What the user has typed or attached and not sent or saved yet. It is only in memory, so an update that nobody asked for
//! waits for it.

use rune::TextEdit;

use super::dialogs::Dialog;
use super::route::Route;
use super::state::AppState;
use crate::screens;

/// The screens that keep what is typed while they are off show. A sheet's is dropped with it.
const KEEPING: [Route; 5] = [
    Route::Captain,
    Route::Bridge,
    Route::Missions,
    Route::Card,
    Route::PrReview,
];

pub fn is_typed(edit: &TextEdit) -> bool {
    !edit.text.trim().is_empty()
}

impl AppState {
    /// Whether something typed or attached would be lost if the app ended now.
    pub fn has_open_draft(&self) -> bool {
        let sheet = self.sheet.iter().map(|sheet| sheet.route);
        let is_kept = sheet
            .chain(KEEPING)
            .any(|route| (screens::at(route).has_draft)(self));
        let is_naming = matches!(self.dialog, Some(Dialog::Section(_)));
        is_kept || (is_naming && is_typed(&self.section_name)) || self.quick_add.has_draft()
    }
}

#[cfg(test)]
#[path = "drafts_tests.rs"]
mod tests;
