//! Pictures of the inbox in each of its states.

use crate::screens::captain::goldens::{DOCKED, check_in};

macro_rules! goldens {
    ($($name:ident => $file:literal, $scene:literal);+ $(;)?) => {
        $(#[test]
        fn $name() {
            check_in("mac/inbox", $file, $scene, DOCKED);
        })+
    };
}

goldens! {
    an_agent_and_an_item => "one", "inbox/one";
    an_empty_inbox => "empty", "inbox/empty";
    an_item_in_each_state => "full", "inbox/full";
    resolved_items => "resolved", "inbox/resolved";
    the_message_board => "posts", "inbox/posts";
    the_tray => "tray", "inbox/tray";
    the_open_tray => "tray-open", "inbox/tray-open";
}
