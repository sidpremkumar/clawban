//! Tells the triage what the user looks at: an item isn't notified about while the captain raises it in the open chat.

use clawban_engine::notify::OnShow;
use rune::{El, el};

use crate::shell::state::AppState;

/// Whether the user looks at the app at all. S18 brings the window's own word for it; until then it is taken to be so.
const fn is_in_front(_: &AppState) -> bool {
    true
}

fn on_show(app: &AppState) -> OnShow {
    let is_seen = is_in_front(app);
    OnShow {
        board: app.selected.filter(|_| is_seen),
        card: app.card.filter(|_| is_seen),
    }
}

fn tell(app: &AppState) {
    if let Some(desk) = app.engine().and_then(clawban_engine::engine::Engine::services) {
        desk.triage.shows(on_show(app));
    }
}

/// Part of what is shown in the panel: it is built anew, and tells, whenever what is on show changes.
pub fn teller(app: &AppState) -> El {
    let what = on_show(app);
    el().key(format!("on-show-{:?}-{:?}", what.board, what.card))
        .on_mount(|app: &mut AppState, _| tell(app))
        .on_unmount(|app: &mut AppState, _| tell(app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Rig;

    #[test]
    fn it_is_the_board_and_the_open_card() {
        let mut rig = Rig::new();
        let board = rig.board("Trailhead");
        rig.update(|app, _| app.selected = Some(board));
        let card = rig.app().view().unwrap().cards_on(board).next().unwrap().id;
        assert_eq!(on_show(rig.app()), OnShow { board: Some(board), card: None });
        rig.update(|app, _| app.card = Some(card));
        assert_eq!(on_show(rig.app()).card, Some(card));
    }
}
