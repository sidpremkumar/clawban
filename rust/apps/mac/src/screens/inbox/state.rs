//! What of the inbox is unfolded. What is typed into its forms is kept with the Bridge's, which has the same ones.

use crate::shell::state::AppState;

#[derive(Debug, Default)]
pub struct Inbox {
    /// The tray over the captain's chat.
    pub is_open: bool,
    /// The resolved items in the tab.
    pub shows_resolved: bool,
    /// The tab shows the message board instead of what waits on the user.
    pub shows_posts: bool,
}

impl AppState {
    pub fn inbox(&self) -> Option<&Inbox> {
        self.screens.get()
    }

    pub fn inbox_mut(&mut self) -> &mut Inbox {
        let Some(inbox) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        inbox
    }
}
