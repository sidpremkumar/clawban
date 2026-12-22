//! The files that go with a message.

use rune::{Pixels, SurfaceFit, Tx, col, el, icon, row};

use super::view::Shared;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{TypeRole, radius};
use crate::ui::icons;

/// The side of a file's picture.
const SIDE: f32 = 52.0;

/// A file that goes with a message.
#[derive(Clone)]
pub struct Attachment {
    pub name: String,
    /// The picture itself, once it is read. Any other file has its icon here.
    pub picture: Option<Pixels>,
    pub is_image: bool,
}

pub(super) fn attachments<S: 'static>(
    theme: &Theme,
    files: &[Attachment],
    shared: &Shared<S>,
) -> rune::El {
    let files = files
        .iter()
        .enumerate()
        .map(|(at, file)| attachment(theme, at, file, shared));
    row()
        .key("composer-files")
        .role("list")
        .label("Files to send")
        .w_full()
        .gap(8.0)
        .pt(5.0)
        .pr(5.0)
        .scroll_x()
        .children(files)
}

fn attachment<S: 'static>(
    theme: &Theme,
    at: usize,
    file: &Attachment,
    shared: &Shared<S>,
) -> rune::El {
    let p = &theme.p;
    let placeholder = if file.is_image {
        &icons::PHOTO
    } else {
        &icons::DOCUMENT
    };
    let content = match (&file.picture, file.is_image) {
        (Some(pixels), true) => el().size(SIDE, SIDE).pixels_fit(pixels, SurfaceFit::Fill),
        (None, true) => {
            let glyph = icon(placeholder, theme.t.icon_size(TypeRole::Title));
            el().size(SIDE, SIDE)
                .center()
                .child(glyph.color(p.text_faint.color()))
        }
        (picture, false) => {
            let glyph = match picture {
                Some(pixels) => el().size(28.0, 28.0).pixels_fit(pixels, SurfaceFit::Fit),
                None => icon(placeholder, 24.0).color(p.text_dim.color()),
            };
            let name = theme.text(&*file.name, TypeRole::Micro, p.text_dim);
            col()
                .size(SIDE, SIDE)
                .center()
                .gap(2.0)
                .px(3.0)
                .child(glyph)
                .child(name.truncate_middle().max_w(SIDE - 6.0))
        }
    };
    let open = shared.clone();
    let picture = el()
        .key(format!("composer-file-{at}"))
        .role("button")
        .label(format!("Open {}", file.name))
        .size(SIDE, SIDE)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .border(1.0, p.hairline_strong.color())
        .focusable(true)
        .press_on_return()
        .help(file.name.clone())
        .on_press(move |s: &mut S, tx: &mut Tx| (open.open_file)(s, at, tx))
        .child(content);
    let remove = shared.clone();
    let cross = icon(&icons::XMARK, 8.0).color(ThemeColor::WHITE.color());
    let remove = el()
        .key(format!("composer-remove-{at}"))
        .role("button")
        .label(format!("Remove {}", file.name))
        .size(16.0, 16.0)
        .center()
        .radius(8.0)
        .fill(ThemeColor::BLACK.faded(0.75))
        .hover_group()
        .focusable(true)
        .press_on_return()
        .help("Remove file")
        .on_press(move |s: &mut S, tx: &mut Tx| (remove.remove_file)(s, at, tx))
        .child(cross);
    el().role("listitem")
        .label(file.name.clone())
        .size(SIDE, SIDE)
        .shrink_by(0.0)
        .child(theme.ring(picture))
        .child(theme.ring(remove).pin(None, Some(-5.0), Some(-5.0), None))
}
