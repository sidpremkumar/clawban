//! The installed app's first start on the Swift app's boards: the work, what is said about it, and the way to the backup.

use clawban_engine::ports::Openable;
use clawban_kit::ui::counted;
use clawban_store::takeover::Takeover;
use rune::Tx;

use super::state::{AppState, Phase};

/// What the user hears once it is done.
pub fn words(done: &Takeover) -> String {
    let report = &done.boards;
    let imported = [
        (report.boards.imported, "board"),
        (report.cards.imported, "card"),
        (report.missions.imported, "mission"),
    ];
    let [boards, cards, missions] = imported.map(|(count, what)| counted(count, what));
    let mut words = format!("{boards}, {cards} and {missions} came across");
    if let Some(preferences) = &done.preferences {
        let count = preferences.imported.len();
        words += &format!(", with {} you had changed", counted(count, "setting"));
    }
    words += ".";
    let unread = done.preferences.as_ref().map_or(0, |p| p.unreadable.len());
    let left_out = report.dropped() + unread;
    if left_out > 0 {
        words += &format!(
            " {} couldn't be read. The backup's folder has the list.",
            counted(left_out, "value")
        );
    }
    words
        + "\n\nYour old data wasn't changed, and there is a backup of it with a note on how to go back. Help → Show \
             Backup from Before This Version finds it again."
}

impl AppState {
    /// Takes the Swift app's boards over on another thread, if they are waiting.
    pub fn take_over(&mut self, tx: &mut Tx) {
        let Phase::TakingOver(locked) = &mut self.phase else {
            return;
        };
        let Some(locked) = locked.take() else { return };
        let place = self.place.clone();
        self.in_background(
            move || place.take_over(locked).map(Box::new),
            |app, session, tx| {
                app.enter(match session {
                    Ok(session) => Phase::Ready(session),
                    Err(why) => Phase::Failed(why),
                });
                app.settle(tx);
                app.open_pending(tx);
            },
            tx,
        );
    }

    /// Whether there is a backup of the Swift app's data.
    pub const fn has_backup(&self) -> bool {
        matches!(&self.phase, Phase::Ready(session) if session.backup.is_some())
    }

    /// Shows the backup in Finder.
    pub fn show_backup(&mut self, tx: &mut Tx) {
        let Phase::Ready(session) = &self.phase else {
            return;
        };
        if let Some(folder) = session.backup.clone() {
            self.open_on_mac(&Openable::Reveal(folder), tx);
        }
    }
}

#[cfg(test)]
mod tests;
