//! Pictures and videos in a chat. The app loads them; the kit draws what it has, and room for what it hasn't.

use rune::{El, Pixels, SurfaceFit, col, el, icon, row};

use super::context::{ChatCx, MediaState};
use super::model::ChatImage;
use crate::effects::spinner;
use crate::markdown::{Media, MediaKind};
use crate::theme::ThemeColor;
use crate::tokens::{MEDIUM, TypeRole, radius, tabular};
use crate::ui::icons;

/// What stands in for a picture until it is loaded.
const EMPTY: (f32, f32) = (220.0, 120.0);
/// The largest a video is in a message.
const VIDEO: (f32, f32) = (640.0, 400.0);

/// `size` made to fit in `most`, never larger than it is.
fn fitted(size: (f32, f32), most: (f32, f32)) -> (f32, f32) {
    let (w, h) = (size.0.max(1.0), size.1.max(1.0));
    let scale = (most.0 / w).min(most.1 / h).min(1.0);
    ((w * scale).round(), (h * scale).round())
}

fn within<S>(cx: &ChatCx<'_, S>, most: (f32, f32)) -> (f32, f32) {
    (most.0.min(cx.width), most.1)
}

/// How large a picture is drawn.
pub(super) fn image_size<S>(cx: &ChatCx<'_, S>, media: &Media, most: (f32, f32)) -> (f32, f32) {
    let most = within(cx, most);
    match cx.lookup.media(media) {
        MediaState::Ready { size, .. } | MediaState::Loading { size: Some(size) } => {
            fitted(size, most)
        }
        _ => (EMPTY.0.min(most.0), EMPTY.1.min(most.1)),
    }
}

pub(super) fn media_view<S: 'static>(cx: &ChatCx<'_, S>, media: &Media, most: (f32, f32)) -> El {
    let p = &cx.theme.p;
    let title = media.title();
    match cx.lookup.media(media) {
        MediaState::Ready { pixels, size } => {
            let size = fitted(size, within(cx, most));
            let help = format!("{title}: click to view full size");
            picture(cx, media, &pixels, size).help(help)
        }
        MediaState::Video {
            poster,
            aspect,
            seconds,
            bytes,
        } => {
            let details = [seconds.map(clock), bytes.filter(|n| *n > 0).map(file_size)];
            let caption = std::iter::once(title.to_owned()).chain(details.into_iter().flatten());
            let caption: Vec<String> = caption.collect();
            let most = (most.0.min(VIDEO.0), most.1.min(VIDEO.1));
            let size = video_size(aspect, within(cx, most));
            video(cx, media, poster.as_ref(), size).child(self::caption(cx, caption.join(" · ")))
        }
        MediaState::Unavailable(reason) => {
            let missing = match media.kind {
                MediaKind::Image => &icons::PHOTO,
                MediaKind::Video => &icons::VIDEO_SLASH,
            };
            let glyph = cx.theme.t.icon_size(TypeRole::Meta);
            let words = if media.alt.is_empty() || media.kind == MediaKind::Video {
                reason
            } else {
                format!("{}: {reason}", media.alt)
            };
            row()
                .center_y()
                .gap(5.0)
                .help(media.source.location())
                .child(
                    icon(missing, glyph)
                        .color(p.text_faint.color())
                        .a11y_hidden(),
                )
                .child(
                    cx.theme
                        .text(words, TypeRole::Meta, p.text_faint)
                        .truncate(),
                )
        }
        MediaState::Loading { .. } => {
            let (w, h) = image_size(cx, media, most);
            let face = el()
                .size(w, h)
                .shrink_by(0.0)
                .center()
                .role("img")
                .label(format!("{title}, loading"))
                .busy(true)
                .radius(radius::MD)
                .fill(p.card.color())
                .child(spinner(p.text_dim.color(), 14.0, 1.5));
            cx.sees_media(media, face)
        }
    }
}

/// Something with a picture on it that opens when it is pressed.
fn pressable<S: 'static>(cx: &ChatCx<'_, S>, media: &Media, size: (f32, f32)) -> El {
    let face = el()
        .size(size.0, size.1)
        .shrink_by(0.0)
        .self_start()
        .role("button")
        .radius(radius::MD)
        .focusable(true)
        .press_on_return()
        .on_press(cx.opens_media(media.clone()));
    cx.theme.ring(cx.sees_media(media, face))
}

fn picture<S: 'static>(cx: &ChatCx<'_, S>, media: &Media, pixels: &Pixels, size: (f32, f32)) -> El {
    pressable(cx, media, size)
        .label(media.title())
        .pixels(pixels)
        .child(outline(cx, radius::MD))
}

/// A hairline over a picture's own edge.
fn outline<S>(cx: &ChatCx<'_, S>, corner: f32) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(corner)
        .border(1.0, cx.theme.p.hairline_strong.color())
        .a11y_hidden()
}

/// The shape of a video, kept sane for the odd one.
fn video_size(aspect: Option<f32>, most: (f32, f32)) -> (f32, f32) {
    let aspect = aspect
        .filter(|a| a.is_finite())
        .unwrap_or(16.0 / 9.0)
        .clamp(0.45, 2.8);
    let width = most.0.min(most.1 * aspect);
    (width.round(), (width / aspect).round())
}

fn video<S: 'static>(
    cx: &ChatCx<'_, S>,
    media: &Media,
    poster: Option<&Pixels>,
    size: (f32, f32),
) -> El {
    let black = |alpha: f64| ThemeColor::BLACK.faded(alpha);
    let white = ThemeColor::WHITE;
    let play = el()
        .size(46.0, 46.0)
        .center()
        .radius(23.0)
        .fill(black(0.55))
        .group_fill(black(0.72))
        .group_scale(1.06)
        .border(0.75, white.faded(0.35))
        .child(icon(&icons::PLAY, 19.0).color(white.color()));
    let face = pressable(cx, media, size)
        .label(format!("Play {}", media.title()))
        .hover_group()
        .center()
        .clip_rounded(radius::MD);
    let face = match poster {
        Some(poster) => face.pixels_fit(poster, SurfaceFit::Fill),
        None => face.fill(cx.theme.p.card.color()),
    };
    face.child(play.a11y_hidden())
        .child(outline(cx, radius::MD))
}

fn caption<S>(cx: &ChatCx<'_, S>, words: String) -> El {
    let style = tabular(cx.theme.t.font_weight(TypeRole::Meta, MEDIUM));
    let words = cx
        .theme
        .styled(words, style, ThemeColor::WHITE)
        .truncate_middle();
    el().pin(Some(7.0), None, Some(7.0), Some(7.0))
        .a11y_hidden()
        .child(
            el().px(8.0)
                .py(4.0)
                .min_w(0.0)
                .radius(radius::SM)
                .fill(ThemeColor::BLACK.faded(0.55))
                .child(words),
        )
}

/// `1:42`, or `1:02:03`.
fn clock(seconds: f64) -> String {
    // A video's length is far from where these casts would lose anything, and `as` stops at the ends.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded and never negative"
    )]
    let total = seconds.round().max(0.0) as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `812 bytes`, `69 KB`, `6.9 MB`: in thousands, as Finder counts.
fn file_size(bytes: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "shown with one decimal")]
    let size = |unit: u64| bytes as f64 / unit as f64;
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", size(1_000)),
        1_000_000..1_000_000_000 => format!("{:.1} MB", size(1_000_000)),
        _ => format!("{:.2} GB", size(1_000_000_000)),
    }
}

/// The room a picture takes in the strip while it isn't here.
fn waiting(state: &MediaState, most: (f32, f32)) -> (f32, f32) {
    match state {
        MediaState::Loading { size: Some(size) } => fitted(*size, most),
        _ => (90.0, 70.0),
    }
}

/// The pictures sent with a message, small, in a row.
pub(super) fn image_strip<S: 'static>(
    cx: &ChatCx<'_, S>,
    images: &[ChatImage],
    at_end: bool,
) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let most = (160.0, 120.0);
    let thumbnails = images
        .iter()
        .map(|image| match cx.lookup.media(&image.media) {
            MediaState::Ready { pixels, size } => {
                picture(cx, &image.media, &pixels, fitted(size, most)).help(image.media.title())
            }
            state => pressable(cx, &image.media, waiting(&state, most))
                .label(image.media.title())
                .help(image.media.title())
                .child(outline(cx, radius::MD))
                .child(
                    col()
                        .w_full()
                        .center_y()
                        .justify_center()
                        .gap(3.0)
                        .px(4.0)
                        .child(icon(&icons::PHOTO, 14.0).color(p.text_faint.color()))
                        .child(
                            theme
                                .text(image.media.title(), TypeRole::Micro, p.text_faint)
                                .truncate(),
                        ),
                ),
        });
    let strip = row().flex_wrap().gap(6.0).children(thumbnails);
    let note = images.iter().any(|image| image.sent_as_path).then(|| {
        theme
            .text("sent as file path", TypeRole::Micro, p.text_faint)
            .help("The agent got the picture's path in the message, to open the file itself.")
    });
    let both = col().gap(3.0).child(strip).children(note);
    if at_end {
        both.items_end()
    } else {
        both.items_start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock() {
        assert_eq!(clock(42.0), "0:42");
        assert_eq!(clock(102.0), "1:42");
        assert_eq!(clock(3723.0), "1:02:03");
        assert_eq!(clock(-1.0), "0:00");
        assert_eq!(clock(f64::NAN), "0:00");
    }

    #[test]
    fn sizes_of_files() {
        let sizes = [812, 69_400, 6_940_000, 1_250_000_000].map(file_size);
        assert_eq!(sizes, ["812 bytes", "69 KB", "6.9 MB", "1.25 GB"]);
    }

    #[test]
    fn without_a_lookup_nothing_is_on_its_way_forever() {
        use crate::chat::{Lookup, NoLookup};
        use crate::markdown::Source;

        for (kind, says) in [
            (MediaKind::Image, "picture not shown here"),
            (MediaKind::Video, "Tour: video not shown here"),
        ] {
            let media = Media {
                kind,
                alt: "Tour".to_owned(),
                source: Source::Local("/tmp/tour".to_owned()),
            };
            let MediaState::Unavailable(reason) = NoLookup.media(&media) else {
                panic!("{kind:?} isn't unavailable");
            };
            assert_eq!(reason, says);
        }
    }

    #[test]
    fn a_picture_is_never_made_larger() {
        assert_eq!(fitted((100.0, 50.0), (760.0, 460.0)), (100.0, 50.0));
        assert_eq!(fitted((1520.0, 460.0), (760.0, 460.0)), (760.0, 230.0));
        assert_eq!(fitted((0.0, 0.0), (760.0, 460.0)), (1.0, 1.0));
    }

    #[test]
    fn an_odd_video_keeps_a_sane_shape() {
        assert_eq!(video_size(None, (640.0, 400.0)), (640.0, 360.0));
        assert_eq!(video_size(Some(0.1), (640.0, 400.0)), (180.0, 400.0));
        assert_eq!(video_size(Some(f32::NAN), (640.0, 400.0)), (640.0, 360.0));
    }
}
