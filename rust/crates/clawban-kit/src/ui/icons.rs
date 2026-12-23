//! The app's icons, drawn for it on a 16-point grid and named like the SF Symbols the Swift app shows, because boards
//! are saved with those names. SF Symbols themselves may not be shipped in a font or as pictures.

use rune::{El, Icon, icon};

use crate::theme::{Theme, ThemeColor};
use crate::tokens::TypeRole;

macro_rules! body {
    (line $d:literal) => {
        concat!(
            r#"<path d=""#,
            $d,
            r#"" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#
        )
    };
    (solid $d:literal) => {
        concat!(r#"<path d=""#, $d, r#"" fill="currentColor" fill-rule="evenodd"/>"#)
    };
}

/// Each icon is `NAME "sf.name"` and its paths: `line` is stroked, `solid` is filled with its inner shapes cut out.
macro_rules! icons {
    ($($id:ident $name:literal $($kind:ident $d:literal)+;)+) => {
        $(pub static $id: Icon = Icon { name: $name, view: 16.0, body: concat!($(body!($kind $d)),+) };)+

        /// Every icon.
        pub static ALL: &[&Icon] = &[$(&$id),+];
    };
}

icons! {
    // Marks
    CHECKMARK "checkmark" line "M3 8.6l3.2 3.2L13 4.6";
    XMARK "xmark" line "M4 4l8 8M12 4l-8 8";
    PLUS "plus" line "M8 3v10M3 8h10";
    MINUS "minus" line "M3 8h10";
    ELLIPSIS "ellipsis" solid "M2.2 8a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0zM6.8 8a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0zM11.4 8a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0z";
    AT "at" line "M10.6 8a2.6 2.6 0 1 0-5.2 0a2.6 2.6 0 1 0 5.2 0zM10.6 5.6V9.2a1.7 1.7 0 0 0 3.4 0V8a6 6 0 1 0-2.4 4.8";
    EXCLAMATION "exclamationmark" line "M8 2.8v6.4M8 12.8v.1";

    // Chevrons and arrows
    CHEVRON_RIGHT "chevron.right" line "M6 3.5L10.5 8L6 12.5";
    CHEVRON_LEFT "chevron.left" line "M10 3.5L5.5 8L10 12.5";
    CHEVRON_DOWN "chevron.down" line "M3.5 6L8 10.5L12.5 6";
    CHEVRON_UP "chevron.up" line "M3.5 10L8 5.5L12.5 10";
    CHEVRON_UP_DOWN "chevron.up.chevron.down" line "M5 6L8 3l3 3M5 10l3 3l3-3";
    ARROW_UP "arrow.up" line "M8 13V3M4 7l4-4l4 4";
    ARROW_DOWN "arrow.down" line "M8 3v10M4 9l4 4l4-4";
    ARROW_LEFT "arrow.left" line "M13 8H3M7 4L3 8l4 4";
    ARROW_RIGHT "arrow.right" line "M3 8h10M9 4l4 4l-4 4";
    ARROW_UP_RIGHT "arrow.up.right" line "M4.5 11.5l7-7M5.5 4.5h6v6";
    ARROW_CLOCKWISE "arrow.clockwise" line "M13 8a5 5 0 1 1-1.6-3.7M12.6 1.8v3h-3";
    ARROW_COUNTERCLOCKWISE "arrow.counterclockwise" line "M3 8a5 5 0 1 0 1.6-3.7M3.4 1.8v3h3";
    ARROW_TURN_DOWN_RIGHT "arrow.turn.down.right" line "M3 3v4a2 2 0 0 0 2 2h8M10 6l3 3l-3 3";
    ARROW_UTURN_LEFT "arrow.uturn.backward" line "M6 3L3 6l3 3M3 6h6.5a3.5 3.5 0 0 1 0 7H7";
    ARROW_REPLY "arrowshape.turn.up.left.fill" solid "M6.8 2.6v2.9c4.2.2 6.7 2.9 7 7.7c-1.6-2.3-3.7-3.3-7-3.3v2.9L1.8 7.7z";
    ARROW_CYCLE "arrow.triangle.2.circlepath" line "M2.8 7.2a5.3 5.3 0 0 1 9.6-2.2M13.2 8.8a5.3 5.3 0 0 1-9.6 2.2M12.8 2.4v2.8H10M3.2 13.6v-2.8H6";
    OPEN_OUT "arrow.up.right.square" line "M7 3H4.5A1.5 1.5 0 0 0 3 4.5v7A1.5 1.5 0 0 0 4.5 13h7a1.5 1.5 0 0 0 1.5-1.5V9M7.5 8.5L13 3M9.5 3H13v3.5";
    COLUMN_NARROW "arrow.right.and.line.vertical.and.arrow.left" line "M8 2.5v11M1.5 8h4M3.8 6l2 2l-2 2M14.5 8h-4M12.2 6l-2 2l2 2";
    COLUMN_WIDEN "arrow.left.and.line.vertical.and.arrow.right" line "M8 2.5v11M5.5 8h-4M3.5 6l-2 2l2 2M10.5 8h4M12.5 6l2 2l-2 2";

    // Git
    PULL_REQUEST "arrow.triangle.pull" line "M4.3 5.6v4.8M2.7 4a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM2.7 12a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM10.1 12a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM11.7 10.4V6a2 2 0 0 0-2-2H8M9.6 2.2L7.8 4l1.8 1.8";
    MERGE "arrow.triangle.merge" line "M4.3 5.6v4.8M2.7 4a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM2.7 12a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM10.1 8.6a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM4.5 5.6c.5 2 2.4 3 5.6 3";
    BRANCH "arrow.triangle.branch" line "M4.3 5.6v4.8M2.7 4a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM2.7 12a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM10.1 4a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0zM11.7 5.6c0 2.6-2.4 2.8-4.6 3c-1.7.1-2.8.5-2.8 1.8";

    // States
    CHECK_CIRCLE "checkmark.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM5.4 8.2l1.8 1.8l3.5-3.8";
    CHECK_CIRCLE_FILL "checkmark.circle.fill" solid "M8 1.4a6.6 6.6 0 1 0 0 13.2a6.6 6.6 0 1 0 0-13.2zM4.7 8.3l1-1l1.5 1.5l3.1-3.4l1 1l-4.1 4.4z";
    XMARK_CIRCLE "xmark.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM6 6l4 4M10 6l-4 4";
    XMARK_CIRCLE_FILL "xmark.circle.fill" solid "M8 1.4a6.6 6.6 0 1 0 0 13.2a6.6 6.6 0 1 0 0-13.2zM5.2 6.2l1-1L8 7l1.8-1.8l1 1L9 8l1.8 1.8l-1 1L8 9l-1.8 1.8l-1-1L7 8z";
    ALERT_CIRCLE_FILL "exclamationmark.circle.fill" solid "M8 1.4a6.6 6.6 0 1 0 0 13.2a6.6 6.6 0 1 0 0-13.2zM7.2 4.2h1.6v5H7.2zM7.2 10.4h1.6V12H7.2z";
    XMARK_OCTAGON_FILL "xmark.octagon.fill" solid "M5.3 1.5h5.4l3.8 3.8v5.4l-3.8 3.8H5.3l-3.8-3.8V5.3zM5.2 6.2l1-1L8 7l1.8-1.8l1 1L9 8l1.8 1.8l-1 1L8 9l-1.8 1.8l-1-1L7 8z";
    ALERT_OCTAGON_FILL "exclamationmark.octagon.fill" solid "M5.3 1.5h5.4l3.8 3.8v5.4l-3.8 3.8H5.3l-3.8-3.8V5.3zM7.2 4.2h1.6v5H7.2zM7.2 10.4h1.6V12H7.2z";
    WARNING "exclamationmark.triangle" line "M8 2.4L14.3 13.2H1.7zM8 6.4v3.2M8 11.3v.1";
    WARNING_FILL "exclamationmark.triangle.fill" solid "M7.1 2a1 1 0 0 1 1.8 0l6 10.9a1 1 0 0 1-.9 1.5H2a1 1 0 0 1-.9-1.5zM7.2 5.8h1.6v4H7.2zM7.2 11h1.6v1.6H7.2z";
    INFO "info.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM8 7.4v3.6M8 5v.1";
    INFO_FILL "info.circle.fill" solid "M8 1.4a6.6 6.6 0 1 0 0 13.2a6.6 6.6 0 1 0 0-13.2zM7.2 6.9h1.6v4.6H7.2zM7.2 4.2h1.6v1.6H7.2z";
    QUESTION "questionmark.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM6.3 6.4a1.7 1.7 0 1 1 2.4 1.5c-.5.3-.7.6-.7 1.2M8 11.2v.1";
    CIRCLE_DOT "largecircle.fill.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12z" solid "M8 5a3 3 0 1 0 0 6a3 3 0 1 0 0-6z";
    CIRCLE "circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12z";
    SQUARE "square" line "M4.5 2.7h7a1.8 1.8 0 0 1 1.8 1.8v7a1.8 1.8 0 0 1-1.8 1.8h-7a1.8 1.8 0 0 1-1.8-1.8v-7a1.8 1.8 0 0 1 1.8-1.8z";
    CHECK_SQUARE_FILL "checkmark.square.fill" solid "M4.4 2h7.2A2.4 2.4 0 0 1 14 4.4v7.2a2.4 2.4 0 0 1-2.4 2.4H4.4A2.4 2.4 0 0 1 2 11.6V4.4A2.4 2.4 0 0 1 4.4 2zM4.7 8.3l1-1l1.5 1.5l3.1-3.4l1 1l-4.1 4.4z";
    SEAL_FILL "checkmark.seal.fill" solid "M8 1l1.9 1.4l2.4-.1l.6 2.3l1.9 1.4l-.9 2.2l.9 2.2l-1.9 1.4l-.6 2.3l-2.4-.1L8 15.4L6.1 14l-2.4.1l-.6-2.3L1.2 10.4l.9-2.2l-.9-2.2l1.9-1.4l.6-2.3l2.4.1zM4.7 8.3l1-1l1.5 1.5l3.1-3.4l1 1l-4.1 4.4z";
    HOURGLASS "hourglass" line "M4 2.5h8M4 13.5h8M5 2.5v2c0 1.8 3 2.2 3 3.5s-3 1.7-3 3.5v2M11 2.5v2c0 1.8-3 2.2-3 3.5s3 1.7 3 3.5v2";
    CLOCK "clock" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM8 4.8V8l2.2 1.4";
    CALENDAR "calendar" line "M3.8 3.5h8.4a1.3 1.3 0 0 1 1.3 1.3v7.4a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V4.8a1.3 1.3 0 0 1 1.3-1.3zM2.5 6.7h11M5.3 2v2.6M10.7 2v2.6";

    // Controls
    PLAY "play.fill" solid "M4.5 2.7a.8.8 0 0 1 1.2-.7l8 5.3a.8.8 0 0 1 0 1.4l-8 5.3a.8.8 0 0 1-1.2-.7z";
    PAUSE "pause.fill" solid "M4 2.8h2.8v10.4H4zM9.2 2.8H12v10.4H9.2z";
    STOP "stop.fill" solid "M4.5 3h7A1.5 1.5 0 0 1 13 4.5v7a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 11.5v-7A1.5 1.5 0 0 1 4.5 3z";
    SEARCH "magnifyingglass" line "M7 2.5a4.5 4.5 0 1 0 0 9a4.5 4.5 0 1 0 0-9zM10.3 10.3l3.4 3.4";
    SLIDERS "slider.horizontal.3" line "M2.5 4.5h5M10.5 4.5h3M2.5 11.5h3M8.5 11.5h5M7.5 4.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0zM5.5 11.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0z";
    PENCIL "pencil" line "M3 13l.7-3L10.8 2.9a1.3 1.3 0 0 1 1.9 0l.4.4a1.3 1.3 0 0 1 0 1.9L6 12.3zM9.6 4.1l2.3 2.3";
    TRASH "trash" line "M2.8 4.3h10.4M6 4.3V2.8h4v1.5M4 4.3l.6 9.2h6.8l.6-9.2M6.7 6.8l.2 4.2M9.3 6.8l-.2 4.2";
    COPY "doc.on.doc" line "M6.5 5.5h5a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zM3.5 10.5v-7a1 1 0 0 1 1-1h5";
    LINK "link" line "M6.8 9.2a2.5 2.5 0 0 0 3.5 0l2.3-2.3a2.5 2.5 0 0 0-3.5-3.5l-.9.9M9.2 6.8a2.5 2.5 0 0 0-3.5 0L3.4 9.1a2.5 2.5 0 0 0 3.5 3.5l.9-.9";
    PAPERCLIP "paperclip" line "M12.8 7.3l-5 5a2.9 2.9 0 0 1-4.1-4.1l5.3-5.3a2 2 0 0 1 2.8 2.8l-5.2 5.2a1 1 0 0 1-1.4-1.4l4.6-4.6";
    MIC "mic" line "M8 2.2a2.2 2.2 0 0 0-2.2 2.2v3.4a2.2 2.2 0 1 0 4.4 0V4.4A2.2 2.2 0 0 0 8 2.2zM3.8 7.6a4.2 4.2 0 0 0 8.4 0M8 11.8v2.2M5.8 14h4.4";
    MIC_FILL "mic.fill" solid "M8 1.8a2.5 2.5 0 0 0-2.5 2.5v3.5a2.5 2.5 0 1 0 5 0V4.3A2.5 2.5 0 0 0 8 1.8z" line "M3.8 7.6a4.2 4.2 0 0 0 8.4 0M8 11.8v2.2M5.8 14h4.4";
    EYE "eye" line "M1.5 8C3 5.3 5.3 4 8 4s5 1.3 6.5 4c-1.5 2.7-3.8 4-6.5 4S3 10.7 1.5 8zM6.2 8a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0z";
    EYE_SLASH "eye.slash" line "M6.5 4.2A7 7 0 0 1 8 4c2.7 0 5 1.3 6.5 4a9 9 0 0 1-1.9 2.3M4.2 5.1A9 9 0 0 0 1.5 8C3 10.7 5.3 12 8 12a7 7 0 0 0 2.5-.5M2.8 2.8l10.4 10.4";
    LOCK_FILL "lock.fill" solid "M4.5 6.5V5a3.5 3.5 0 0 1 7 0v1.5a1.3 1.3 0 0 1 1 1.3v4.4a1.3 1.3 0 0 1-1.3 1.3H4.8a1.3 1.3 0 0 1-1.3-1.3V7.8a1.3 1.3 0 0 1 1-1.3zM6 6.5h4V5a2 2 0 0 0-4 0z";
    KEY_FILL "key.fill" solid "M10.3 1.5a4.2 4.2 0 1 1-1.3 8.1L7.8 10.8H6.3v1.5H4.8v1.7H1.7V11.2L6.3 6.5A4.2 4.2 0 0 1 10.3 1.5zM10.2 4.2a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0-2.6 0z";
    FILTER "line.3.horizontal.decrease" line "M2.5 4.5h11M4.5 8h7M6.5 11.5h3";
    SPLIT "rectangle.split.2x1" line "M3.3 3h9.4a1.3 1.3 0 0 1 1.3 1.3v7.4a1.3 1.3 0 0 1-1.3 1.3H3.3A1.3 1.3 0 0 1 2 11.7V4.3A1.3 1.3 0 0 1 3.3 3zM8 3v10";

    // Things
    BUBBLE "bubble.left" line "M4 2.8h8a1.7 1.7 0 0 1 1.7 1.7v4.8A1.7 1.7 0 0 1 12 11H7.5l-3 2.7V11H4a1.7 1.7 0 0 1-1.7-1.7V4.5A1.7 1.7 0 0 1 4 2.8z";
    BUBBLE_FILL "bubble.left.fill" solid "M4 2.2h8a2.3 2.3 0 0 1 2.3 2.3v4.8a2.3 2.3 0 0 1-2.3 2.3H7.7L4 15v-3.4a2.3 2.3 0 0 1-2.3-2.3V4.5A2.3 2.3 0 0 1 4 2.2z";
    BUBBLE_TEXT "text.bubble" line "M4 2.8h8a1.7 1.7 0 0 1 1.7 1.7v4.8A1.7 1.7 0 0 1 12 11H7.5l-3 2.7V11H4a1.7 1.7 0 0 1-1.7-1.7V4.5A1.7 1.7 0 0 1 4 2.8zM5.2 5.7h5.6M5.2 8.2h3.6";
    BUBBLE_QUESTION_FILL "questionmark.bubble.fill" solid "M4 2.2h8a2.3 2.3 0 0 1 2.3 2.3v4.8a2.3 2.3 0 0 1-2.3 2.3H7.7L4 15v-3.4a2.3 2.3 0 0 1-2.3-2.3V4.5A2.3 2.3 0 0 1 4 2.2zM5.9 5.7a2.1 2.1 0 1 1 2.8 2v.5H7.3V7.3C7.3 6.7 8.8 6.7 8.8 5.7a.8.8 0 0 0-1.6 0zM7.2 9.1h1.6v1.3H7.2z";
    TERMINAL "terminal" line "M3.5 2.8h9a1.5 1.5 0 0 1 1.5 1.5v7.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.7V4.3a1.5 1.5 0 0 1 1.5-1.5zM4.7 5.7L7 8l-2.3 2.3M8.3 10.3h3";
    CODE "chevron.left.forwardslash.chevron.right" line "M4.7 4.5L1.5 8l3.2 3.5M11.3 4.5L14.5 8l-3.2 3.5M9.3 3L6.7 13";
    DOCUMENT "doc.text" line "M4.3 2h5l3.2 3.2v7.5a1.3 1.3 0 0 1-1.3 1.3H4.8a1.3 1.3 0 0 1-1.3-1.3V2.8A.8.8 0 0 1 4.3 2zM9.2 2v3.4h3.3M5.7 8.3h4.6M5.7 10.8h4.6";
    FOLDER "folder" line "M2 12V4.2A1.2 1.2 0 0 1 3.2 3h2.9l1.5 1.7h5.2A1.2 1.2 0 0 1 14 5.9V12a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 12z";
    PHOTO "photo" line "M3.3 3h9.4A1.3 1.3 0 0 1 14 4.3v7.4a1.3 1.3 0 0 1-1.3 1.3H3.3A1.3 1.3 0 0 1 2 11.7V4.3A1.3 1.3 0 0 1 3.3 3zM2.3 11.5L6 7.8l2.8 2.8l1.9-1.8l3 2.8M9.9 6a.9.9 0 1 0 1.8 0a.9.9 0 1 0-1.8 0z";
    VIDEO "video" line "M3 4.2h6a1.3 1.3 0 0 1 1.3 1.3v5A1.3 1.3 0 0 1 9 11.8H3a1.3 1.3 0 0 1-1.3-1.3v-5A1.3 1.3 0 0 1 3 4.2zM10.3 7.3l4-2.3v6l-4-2.3";
    VIDEO_SLASH "video.slash" line "M6 4.2h3a1.3 1.3 0 0 1 1.3 1.3v2.9M10.3 11.3A1.3 1.3 0 0 1 9 11.8H3a1.3 1.3 0 0 1-1.3-1.3v-5A1.3 1.3 0 0 1 2.7 4.2M10.3 7.3l4-2.3v6l-2.3-1.3M2.5 2.5l11 11";
    TRAY "tray" line "M2.2 9L4 3.5h8L13.8 9v2.7a1.3 1.3 0 0 1-1.3 1.3h-9a1.3 1.3 0 0 1-1.3-1.3zM2.2 9h3.3a2.5 2.5 0 0 0 5 0h3.3";
    TAG "tag" line "M2.5 3.3v4.2l6 6a1 1 0 0 0 1.4 0l3.6-3.6a1 1 0 0 0 0-1.4l-6-6H3.3a.8.8 0 0 0-.8.8zM5 5.3v.1";
    FLAG "flag" line "M3.5 14V2.5M3.5 3c3-1.5 5.5 1.5 9 0v6.5c-3.5 1.5-6-1.5-9 0";
    FLAG_FILL "flag.fill" solid "M2.8 1.8h1.4v.6c2.7-.9 5.2 1.3 8.7 0v7.5c-3.5 1.4-5.9-.9-8.7 0V14.3H2.8z";
    MISSION "scope" line "M8 3a5 5 0 1 0 0 10a5 5 0 1 0 0-10zM8 1.2v4.2M8 10.6v4.2M1.2 8h4.2M10.6 8h4.2";
    PEOPLE "person.2" line "M6 7.8a2.4 2.4 0 1 0 0-4.8a2.4 2.4 0 1 0 0 4.8zM1.8 13c0-2.2 1.7-3.6 4.2-3.6s4.2 1.4 4.2 3.6M10.6 3.2a2.3 2.3 0 0 1 0 4.4M12 9.7c1.4.5 2.2 1.7 2.2 3.3";
    GLOBE "globe" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM2 8h12M8 2c-3.4 3.4-3.4 8.6 0 12M8 2c3.4 3.4 3.4 8.6 0 12";
    STOP_CIRCLE "stop.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM6.2 6.2h3.6v3.6H6.2z";
    SHIELD_FILL "checkmark.shield.fill" solid "M8 1.4l5.4 2v4.2c0 3.2-2.1 5.6-5.4 7c-3.3-1.4-5.4-3.8-5.4-7V3.4zM7.2 10.6l4-4.2l-1-1l-3 3.1l-1.5-1.5l-1 1z";
    PERSON "person.crop.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM5.9 6.6a2.1 2.1 0 1 0 4.2 0a2.1 2.1 0 1 0-4.2 0zM4 12.4c.8-1.6 2.2-2.2 4-2.2s3.2.6 4 2.2";
    HAND_RAISED "hand.raised.fill" solid "M7.3 1.2a.9.9 0 0 1 1.8 0V6.8h.5V2.2a.9.9 0 0 1 1.7 0v5.3h.5V4a.8.8 0 0 1 1.6 0v6.2c0 2.9-1.9 4.8-4.7 4.8c-2.2 0-3.4-.9-4.4-2.8L2.4 9.1c-.5-1 .8-1.8 1.5-.9l1.2 1.6V2.5a.9.9 0 0 1 1.7 0v4.3h.5z";
    PERSON_DASHED "person.crop.circle.dashed" line "M8 2.2a5.8 5.8 0 0 1 2.6.6M12.6 4.4a5.8 5.8 0 0 1 1.1 2.5M13.7 9.1a5.8 5.8 0 0 1-1.1 2.5M5.4 2.8a5.8 5.8 0 0 0-2 1.6M2.3 6.9a5.8 5.8 0 0 0 0 2.2M3.4 11.6a5.8 5.8 0 0 0 9.2 0M6.1 6.7a1.9 1.9 0 1 0 3.8 0a1.9 1.9 0 1 0-3.8 0zM4.8 11.6c.8-1 1.9-1.4 3.2-1.4s2.4.4 3.2 1.4";
    PIN "pin" line "M5.6 2.5h4.8M6.4 2.5v4L4.3 9.3h7.4L9.6 6.5v-4M8 9.3v4.4";
    PIN_FILL "pin.fill" solid "M5 1.8h6v1.4h-.7v3.1l2.2 2.8v.9H8.7v3.8L8 14.6l-.7-.8V10H3.5v-.9l2.2-2.8V3.2H5z";
    CLOUD_UP "icloud.and.arrow.up" line "M5.6 11.6H4.7a2.7 2.7 0 0 1-.3-5.4a3.8 3.8 0 0 1 7.3-.6a3 3 0 0 1-.2 6h-1M8 13.8V8.2M6 10l2-2l2 2";
    CLOUD_SLASH "icloud.slash" line "M5 5a3.8 3.8 0 0 1 6.7.6a3 3 0 0 1 1.5 5M10.6 11.9H4.7a2.7 2.7 0 0 1-.3-5.4M2.5 2.5l11 11.3";
    PRIORITY_URGENT "exclamationmark.square.fill" solid "M4 1.8h8A2.2 2.2 0 0 1 14.2 4v8a2.2 2.2 0 0 1-2.2 2.2H4A2.2 2.2 0 0 1 1.8 12V4A2.2 2.2 0 0 1 4 1.8zM7.2 4.2h1.6v5H7.2zM7.2 10.4h1.6V12H7.2z";
    PRIORITY_HIGH "chart.bar.fill" solid "M2 9h3v4.5H2zM6.5 5.8h3v7.7h-3zM11 2.5h3v11h-3z";
    PRIORITY_MEDIUM "chart.bar" line "M2.6 9.6h2v3.2h-2zM7 6.4h2v6.4H7zM11.4 3.2h2v9.6h-2z";
    PRIORITY_LOW "chart.bar.xaxis" line "M2 13.3h12M4 10.5v-1.7M8 10.5V9.6M12 10.5V9.6";
    CIRCLE_DASHED "circle.dashed" line "M6.6 2.2a6 6 0 0 1 2.8 0M11.9 3.5a6 6 0 0 1 1.7 2.3M13.9 8.6a6 6 0 0 1-1 2.8M10.8 13.3a6 6 0 0 1-2.8.7M5.2 13.3A6 6 0 0 1 3 11.3M2.1 8.6a6 6 0 0 1 .3-2.8";
    SPARKLES "sparkles" solid "M6.5 3l1.2 3.3L11 7.5L7.7 8.7L6.5 12L5.3 8.7L2 7.5l3.3-1.2zM12 1.5l.6 1.7l1.7.6l-1.7.6L12 6.1l-.6-1.7l-1.7-.6l1.7-.6zM11.8 10.5l.5 1.4l1.4.5l-1.4.5l-.5 1.4l-.5-1.4l-1.4-.5l1.4-.5z";
    BOLT "bolt.fill" solid "M9.2 1L3 9h4.2L6.3 15L13 6.5H8.5z";
    BRAIN "brain" line "M8 3.5v9.5M8 3.7a1.9 1.9 0 0 0-3.7.5A2.2 2.2 0 0 0 2.8 7.6A2.3 2.3 0 0 0 4 11.3A2.1 2.1 0 0 0 8 12M8 3.7a1.9 1.9 0 0 1 3.7.5a2.2 2.2 0 0 1 1.5 3.4a2.3 2.3 0 0 1-1.2 3.7A2.1 2.1 0 0 1 8 12";
    GAUGE "gauge.with.dots.needle.67percent" line "M3.5 12.3a6 6 0 1 1 9 0M8 9.2l2.6-3.3M7.2 9.5a.8.8 0 1 0 1.6 0a.8.8 0 1 0-1.6 0z";
    GEAR "gearshape" line "M8 5.7a2.3 2.3 0 1 0 0 4.6a2.3 2.3 0 1 0 0-4.6zM6.9 1.8h2.2l.4 1.7l1.2.7l1.7-.5l1.1 1.9l-1.3 1.2v1.4l1.3 1.2l-1.1 1.9l-1.7-.5l-1.2.7l-.4 1.7H6.9l-.4-1.7l-1.2-.7l-1.7.5l-1.1-1.9l1.3-1.2V7.8L2.5 6.6l1.1-1.9l1.7.5l1.2-.7z";
    PALETTE "paintpalette" line "M8 2.3c-3.4 0-6 2.4-6 5.7s2.6 5.7 5.5 5.7c1.7 0 1.5-1.3 1.2-2.1c-.4-1 .3-1.8 1.3-1.8h1.7c1.5 0 2.3-1 2.3-2.3c0-3-2.6-5.2-6-5.2zM5 8v.1M6.3 5.2v.1M9.7 5.2v.1";
    ROBOT "cpu" line "M4.8 3.8h6.4a1 1 0 0 1 1 1v6.4a1 1 0 0 1-1 1H4.8a1 1 0 0 1-1-1V4.8a1 1 0 0 1 1-1zM6.5 6.5h3v3h-3zM6 1.8v2M10 1.8v2M6 12.2v2M10 12.2v2M1.8 6h2M1.8 10h2M12.2 6h2M12.2 10h2";
    SAILBOAT "sailboat" line "M7.3 2v8H2.5zM9 4.5V10h4.5zM2 12h12l-1.5 2h-9z";
    BOARD "square.grid.3x1.below.line.grid.1x2" line "M2.5 3.3h11M2.5 6.5h2.8v6.2H2.5zM6.6 6.5h2.8v6.2H6.6zM10.7 6.5h2.8v6.2h-2.8z";
    STACK "rectangle.on.rectangle" line "M5.5 5.5h7a1 1 0 0 1 1 1v5.5a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1V6.5a1 1 0 0 1 1-1zM2.5 10V4a1 1 0 0 1 1-1h7.5";
    SEND "paperplane.fill" solid "M14.8 1.2L1.2 6.3l4.7 2.5l5.2-4.3l-4.2 5.2l2.5 4.9z";
    SHARE "square.and.arrow.up" line "M8 9.8V1.8M5 4.8l3-3l3 3M5 6.2H4a1.2 1.2 0 0 0-1.2 1.2v4.9A1.2 1.2 0 0 0 4 13.5h8a1.2 1.2 0 0 0 1.2-1.2V7.4A1.2 1.2 0 0 0 12 6.2h-1";
    SQUARE_DOWN "square.and.arrow.down" line "M8 2v7.5M5 6.7l3 3l3-3M5 5H4a1.2 1.2 0 0 0-1.2 1.2v6.1A1.2 1.2 0 0 0 4 13.5h8a1.2 1.2 0 0 0 1.2-1.2V6.2A1.2 1.2 0 0 0 12 5h-1";

    // Board icons a person can pick (`boardSymbols`)
    HOUSE "house" line "M2.5 7.5L8 2.8l5.5 4.7M4 6.5v6.7h8V6.5M6.7 13.2V9.5h2.6v3.7";
    CART "cart" line "M1.8 2.8h1.7l1.7 7.5h6.8l1.5-5.5H4M5 13a.9.9 0 1 0 1.8 0a.9.9 0 1 0-1.8 0zM10.2 13a.9.9 0 1 0 1.8 0a.9.9 0 1 0-1.8 0z";
    CHECKLIST "checklist" line "M2.2 4.5l1.1 1.1l2-2.3M2.2 11l1.1 1.1l2-2.3M8 4.7h5.8M8 11.2h5.8";
    HAMMER "hammer" line "M8.7 6.3l-6 6.2a.9.9 0 0 0 1.3 1.3l6.1-6M6.5 3.2c2-1.2 4.2-.8 5.6.7l.2 1.6l1.5 1.3l-1.9 1.9l-1.5-1.5l-1.3-.2l-1.6-1.6c-.2-1.2-.5-1.7-1-2.2z";
    WRENCH "wrench.and.screwdriver" line "M9.8 5.2a3 3 0 0 1 4-2.7l-1.9 1.9l.3 1.4l1.4.3l1.9-1.9M9.9 5.9L3 12.8M10.9 7.9L4.3 14.3A1.4 1.4 0 0 1 2.3 12.4L9 6M2 2l3.7 3.7M10 10l3.5 3.5";
    BRIEFCASE "briefcase" line "M3.2 5h9.6A1.2 1.2 0 0 1 14 6.2v5.6a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.8V6.2A1.2 1.2 0 0 1 3.2 5zM5.7 5V3h4.6v2M2 8.5h12";
    BOOK "book" line "M8 4.3C6.5 3.2 4.5 3 2.3 3.2v9C4.5 12 6.5 12.2 8 13.3c1.5-1.1 3.5-1.3 5.7-1.1v-9C11.5 3 9.5 3.2 8 4.3zM8 4.3v9";
    DUMBBELL "dumbbell" line "M5.5 8h5M3.7 4.5h1.8v7H3.7zM10.5 4.5h1.8v7h-1.8zM2 6.3v3.4M14 6.3v3.4";
    LEAF "leaf" line "M13.5 2.8C7 2.3 3.2 4.8 3.2 8.7a4 4 0 0 0 4.3 4c4.5 0 6.3-4.2 6-9.9zM2.5 14c1-3.5 3.3-5.7 6.8-7";
    CAR "car" line "M2.3 8.2l1.5-3.9A1.2 1.2 0 0 1 5 3.5h6a1.2 1.2 0 0 1 1.2.8l1.5 3.9v4.3h-1.9v-1.3H4.2v1.3H2.3zM2.5 7.7h11M4.5 9.5h.7M10.8 9.5h.7";
    GIFT "gift" line "M2.2 5.3h11.6v2.7H2.2zM3.2 8h9.6v5.5H3.2zM8 5.3v8.2M8 5.3C5 5.3 4.3 2.3 6 2.3C7.3 2.3 8 5.3 8 5.3zM8 5.3c3 0 3.7-3 2-3C8.7 2.3 8 5.3 8 5.3z";
    AIRPLANE "airplane" solid "M14.8 8c0-.7-.8-1.2-1.8-1.2H9.9L6.2 1.2H4.7l1.7 5.6H3.7L2.3 5.2H1.2L2 8l-.8 2.8h1.1l1.4-1.6h2.7l-1.7 5.6h1.5l3.7-5.6H13c1 0 1.8-.5 1.8-1.2z";
    DOLLAR "dollarsign.circle" line "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM9.9 6.1C9.6 5.4 8.9 5.1 8 5.1c-1.1 0-1.9.5-1.9 1.4c0 2 3.9 1 3.9 3c0 .9-.8 1.4-2 1.4c-1 0-1.7-.4-2-1.1M8 4v8";
    HEART "heart" line "M8 13.3C4.5 10.8 2.2 8.7 2.2 6.2A3 3 0 0 1 8 5a3 3 0 0 1 5.8 1.2c0 2.5-2.3 4.6-5.8 7.1z";
    BOX "shippingbox" line "M8 1.8l5.7 3v6.4L8 14.2l-5.7-3V4.8zM2.3 4.8L8 7.9l5.7-3.1M8 7.9v6.3M5.1 3.3l5.7 3.1";
    SERVER "server.rack" line "M3.5 2.5h9a1 1 0 0 1 1 1V7a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1zM3.5 8h9a1 1 0 0 1 1 1v3.5a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM5 5.2h.1M5 10.8h.1M8 5.2h3M8 10.8h3";
    FLASK "flask" line "M6 2.2h4M6.6 2.2v4L3 12.1a1.1 1.1 0 0 0 1 1.7h8a1.1 1.1 0 0 0 1-1.7L9.4 6.2v-4M4.9 9.6h6.2";
    BULB "lightbulb" line "M5.8 11.3C5.8 9.8 4 9 4 6.3a4 4 0 0 1 8 0c0 2.7-1.8 3.5-1.8 5zM6.2 13.8h3.6";
    STAR "star" line "M8 2l1.8 3.8l4.2.5l-3.1 2.9l.8 4.1L8 11.3l-3.7 2l.8-4.1L2 6.3l4.2-.5z";
    PLACEHOLDER "square.dashed" line "M2.7 5.5V4.2a1.5 1.5 0 0 1 1.5-1.5h1.3M10.5 2.7h1.3a1.5 1.5 0 0 1 1.5 1.5v1.3M13.3 10.5v1.3a1.5 1.5 0 0 1-1.5 1.5h-1.3M5.5 13.3H4.2a1.5 1.5 0 0 1-1.5-1.5v-1.3";
}

/// The symbols a board can have, in the order the picker shows them.
pub const BOARD_SYMBOLS: [&str; 22] = [
    "house",
    "cart",
    "checklist",
    "hammer",
    "wrench.and.screwdriver",
    "briefcase",
    "book",
    "dumbbell",
    "leaf",
    "car",
    "gift",
    "airplane",
    "dollarsign.circle",
    "heart",
    "sparkles",
    "shippingbox",
    "chevron.left.forwardslash.chevron.right",
    "terminal",
    "server.rack",
    "flag",
    "lightbulb",
    "star",
];

/// The icon for an SF Symbol's name: itself, else its plain or filled form, else a dashed square.
pub fn named(name: &str) -> &'static Icon {
    let find = |name: &str| ALL.iter().copied().find(|icon| icon.name == name);
    find(name)
        .or_else(|| find(name.strip_suffix(".fill")?))
        .or_else(|| find(&format!("{name}.fill")))
        .unwrap_or(&PLACEHOLDER)
}

/// An icon at the size of the text it stands beside.
pub fn glyph(theme: &Theme, icon_: &'static Icon, role: TypeRole, color: ThemeColor) -> El {
    icon(icon_, theme.t.icon_size(role))
        .color(color.color())
        .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_board_symbol_is_drawn_and_names_are_unique() {
        for symbol in BOARD_SYMBOLS {
            assert_eq!(named(symbol).name, symbol);
        }
        let mut seen = HashSet::new();
        assert!(ALL.iter().all(|icon| seen.insert(icon.name)));
    }

    #[test]
    fn a_missing_form_falls_back_to_the_other_one() {
        assert_eq!(named("bolt").name, "bolt.fill");
        assert_eq!(named("sailboat.fill").name, "sailboat");
        assert_eq!(named("scope").name, MISSION.name);
        assert_eq!(named("square.and.arrow.up").name, SHARE.name);
        assert_eq!(named("no.such.symbol").name, "square.dashed");
    }
}
