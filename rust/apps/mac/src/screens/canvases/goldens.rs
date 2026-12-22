//! Pictures of what stands around a page, on the demo's boards. The page itself needs a window; the kit's web view tests
//! draw it.

use crate::screens::captain::goldens::{DOCKED, check_in, check_window};

macro_rules! goldens {
    ($($name:ident => $file:literal);+ $(;)?) => {
        $(#[test]
        fn $name() {
            check_in("mac/canvases", $file, concat!("canvases/", $file), DOCKED);
        })+
    };
}

goldens! {
    a_canvas_among_others => "page";
    the_only_canvas => "one";
    no_canvas => "none";
    a_canvas_without_its_page => "unreadable";
    linking_a_studio_page => "link";
    before_a_canvas_is_deleted => "delete";
    a_canvas_and_a_page_in_the_chat => "chat";
}

#[test]
fn the_boards_canvas_beside_its_chat() {
    check_window("mac/canvases", "yard", "canvases/yard", (1280, 800));
}

#[test]
fn a_missions_canvas_in_its_workbench() {
    check_window(
        "mac/canvases",
        "workbench",
        "canvases/workbench",
        (1280, 800),
    );
}
