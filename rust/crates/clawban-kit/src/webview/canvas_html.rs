//! Wraps a canvas's HTML for display: a Content-Security-Policy that blocks every network request, the app's theme as
//! CSS, and the `window.clawban` runtime. The text under `assets/` is the Swift app's (`CanvasHTML.swift` and
//! `CanvasFlow.swift`), copied as it is; `{{name}}` marks where Swift interpolates a value.

use std::path::{Path, PathBuf};

use crate::theme::Palette;

/// Nothing may load from the network. Scripts and styles must be in the page itself; pictures may be `data:` URLs.
pub const CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
    img-src data: blob:; font-src data:; media-src data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'";

const CSS: &str = include_str!("assets/canvas.css");
const FLOW_CSS: &str = include_str!("assets/flow.css");
const RUNTIME: &str = include_str!("assets/runtime.js");
const FLOW: &str = include_str!("assets/flow.js");
const READABLE: &str = include_str!("assets/readable.js");

/// The document a canvas is shown as: locked down, themed, with the `clawban` runtime.
pub fn document(html: &str, palette: &Palette) -> String {
    let head = format!(
        "{}{VIEWPORT}<style id=\"clawban-theme\">{}</style><script id=\"clawban-runtime\">{}</script>{}",
        policy(),
        css(palette),
        runtime(palette),
        readable(),
    );
    inject(&head, html)
}

/// A page an agent drew in the chat: its own styling, with only the network block added.
pub fn plain_document(html: &str) -> String {
    inject(&policy(), html)
}

/// Where a page drawn in the chat is kept in `folder`. The id comes with the transcript, so only a plain name counts:
/// `None` for one that could lead out of the folder.
pub fn stored_page(folder: &Path, id: &str) -> Option<PathBuf> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (!id.is_empty() && id.chars().all(is_plain)).then(|| folder.join(format!("{id}.html")))
}

/// A page an agent drew for an Inbox item: themed and tightened for the tray, without the runtime.
pub fn inbox_document(html: &str, palette: &Palette) -> String {
    let head = format!(
        "{}{VIEWPORT}<style id=\"clawban-theme\">{}body{{padding:8px 10px 10px;max-width:none}}</style>{}",
        policy(),
        css(palette),
        readable(),
    );
    inject(&head, html)
}

const VIEWPORT: &str = "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">";

fn policy() -> String {
    format!(
        "<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">"
    )
}

/// Switches text coloured for the other theme to a readable ink.
fn readable() -> String {
    format!(
        "<script id=\"clawban-readable\">{}</script>",
        READABLE.trim_end()
    )
}

pub fn css(p: &Palette) -> String {
    let (scheme, ink) = if p.dark {
        ("dark", "255,255,255")
    } else {
        ("light", "0,0,0")
    };
    let subtle = format!("rgba({ink},.{})", if p.dark { "07" } else { "06" });
    let bar = format!("rgba({ink},.{})", if p.dark { "08" } else { "09" });
    fill(
        CSS,
        &[
            ("scheme", scheme),
            ("subtle", &subtle),
            ("barBg", &bar),
            ("column", &p.column.css()),
            ("card", &p.card.css()),
            ("cardHover", &p.card_hover.css()),
            ("hairline", &p.hairline.css()),
            ("hairlineStrong", &p.hairline_strong.css()),
            ("text", &p.text.css()),
            ("textDim", &p.text_dim.css()),
            ("textFaint", &p.text_faint.css()),
            ("accent", &p.accent.css()),
            ("codeBackground", &p.code_background.css()),
            ("blue", &p.blue.css()),
            ("indigo", &p.indigo.css()),
            ("amber", &p.amber.css()),
            ("amberText", &p.amber_text.css()),
            ("green", &p.green.css()),
            ("purple", &p.purple.css()),
            ("red", &p.red.css()),
            ("redText", &p.red_text.css()),
            ("cyan", &p.cyan.css()),
            ("flowCss", FLOW_CSS.trim_end()),
        ],
    )
}

pub fn runtime(p: &Palette) -> String {
    let series = p.chart().map(|color| format!("'{color}'")).join(",");
    fill(RUNTIME, &[("palette", &series), ("flow", FLOW.trim_end())])
}

/// Replaces each `{{name}}`. Asset files end in a newline that the Swift literals don't have.
pub(super) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.trim_end().to_owned();
    for (name, value) in values {
        text = text.replace(&format!("{{{{{name}}}}}"), value);
    }
    text
}

/// Puts `head` first in the page's `<head>`, so the policy is in force before anything of the page's own.
///
/// A browser ignores a policy that isn't in the real `<head>`, so the page's own tag is used only when nothing but a
/// doctype, comments and a plain `<html>` tag come before it. Any other page is wrapped whole, after our head.
fn inject(head: &str, html: &str) -> String {
    match place(html) {
        Place::InHead(at) => format!("{}{head}{}", &html[..at], &html[at..]),
        Place::AfterHtmlTag(at) => {
            format!("{}<head>{head}</head>{}", &html[..at], &html[at..])
        }
        Place::Around => {
            format!("<!doctype html><html><head>{head}</head><body>{html}</body></html>")
        }
    }
}

#[derive(Debug, PartialEq)]
enum Place {
    InHead(usize),
    AfterHtmlTag(usize),
    Around,
}

fn place(html: &str) -> Place {
    let mut at = 0;
    let mut after_html = None;
    loop {
        at += html[at..].len() - html[at..].trim_ascii_start().len();
        let rest = &html[at..];
        if let Some(end) = tag(rest, "head") {
            return Place::InHead(at + end);
        } else if let Some(end) = tag(rest, "html").filter(|_| after_html.is_none()) {
            at += end;
            after_html = Some(at);
        } else if let Some(end) = comment(rest) {
            at += end;
        } else if let Some(end) = doctype(rest).filter(|_| after_html.is_none()) {
            at += end;
        } else {
            return after_html.map_or(Place::Around, Place::AfterHtmlTag);
        }
    }
}

/// The length of a `<name ...>` start tag at the start of `text`, if every attribute is `name`, `name=word` or `name="value"`.
/// Browsers read odder tags in ways a short parser would get wrong.
fn tag(text: &str, name: &str) -> Option<usize> {
    let open = text.get(..name.len() + 1)?;
    if !open.starts_with('<') || !open[1..].eq_ignore_ascii_case(name) {
        return None;
    }
    let mut rest = &text[open.len()..];
    loop {
        let trimmed = rest.trim_ascii_start();
        if let Some(after) = trimmed.strip_prefix('>') {
            return Some(text.len() - after.len());
        }
        if trimmed.len() == rest.len() {
            return None;
        }
        let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':');
        let value = trimmed.trim_start_matches(is_name);
        if value.len() == trimmed.len() {
            return None;
        }
        rest = match value.strip_prefix("=\"") {
            Some(quoted) => {
                let end = quoted.find(['"', '<', '>'])?;
                quoted[end..].strip_prefix('"')?
            }
            // `lang=en`; anything odder after the `=` ends in the check for a space or `>` above.
            None => value
                .strip_prefix('=')
                .map_or(value, |bare| bare.trim_start_matches(is_name)),
        };
    }
}

fn comment(text: &str) -> Option<usize> {
    let body = text.strip_prefix("<!--")?;
    let end = body.find("-->")?;
    // `<!-->`, `<!--->` and `--!>` end a comment early.
    let early = body.starts_with('>') || body.starts_with("->") || body[..end].contains("--!>");
    (!early).then_some("<!--".len() + end + "-->".len())
}

fn doctype(text: &str) -> Option<usize> {
    const OPEN: &str = "<!doctype";
    text.get(..OPEN.len())?
        .eq_ignore_ascii_case(OPEN)
        .then(|| text.find('>'))?
        .map(|end| end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Appearance, DEFAULT_ID, ThemeDefinition};

    #[test]
    fn the_head_goes_first_in_the_pages_own_head() {
        assert_eq!(
            inject("H", "<p>x</p>"),
            "<!doctype html><html><head>H</head><body><p>x</p></body></html>"
        );
        assert_eq!(
            inject("H", "<HTML lang=en><p>x"),
            "<HTML lang=en><head>H</head><p>x"
        );
        assert_eq!(
            inject(
                "H",
                "<!DOCTYPE html>\n<!-- a --><html>\n<head data-a><title>t</title>"
            ),
            "<!DOCTYPE html>\n<!-- a --><html>\n<head data-a>H<title>t</title>"
        );
    }

    #[test]
    fn a_head_the_browser_would_not_use_is_not_trusted() {
        for page in [
            "<header>a</header>",
            "<p>a</p><header>b</header>",
            "<!-- <head> --><script>x</script>",
            "<!--> <script>x</script> <head> -->",
            "<!-- --!><script>x</script><head>-->",
            "<script>x</script><head></head>",
            "<html data-a=\"<head>\"><script>x</script>",
            "<html data-a='>'><head>",
            "<html a=b\" c=\"><head>\">",
            "<html/><head>",
            "héad <head>",
            "",
        ] {
            assert_eq!(place(page), Place::Around, "{page}");
            assert!(
                inject("H", page).starts_with("<!doctype html><html><head>H</head>"),
                "{page}"
            );
        }
    }

    #[test]
    fn every_document_starts_with_the_policy() {
        let light = &Palette::LIGHT;
        for page in [
            document("<p>x</p>", light),
            plain_document("<p>x</p>"),
            inbox_document("<p>x</p>", light),
        ] {
            let policy = page.find(CSP).expect("the policy is in the page");
            assert!(!page[..policy].contains("<script") && !page[..policy].contains("<style"));
        }
    }

    #[test]
    fn helpers_use_theme_colors() {
        let classic = runtime(&Palette::CLASSIC);
        assert!(!classic.contains("rgba(255,255,255"));
        assert!(!classic.contains("#1D1D22"));
        let (dark, light) = (&Palette::CLASSIC, &Palette::LIGHT);
        assert!(document("<p>x</p>", light).contains("clawban-readable"));
        assert!(inbox_document("<p>x</p>", light).contains("clawban-readable"));
        assert!(runtime(dark).contains(&dark.blue.css()));
        assert!(runtime(light).contains(&light.blue.css()));
        assert_ne!(dark.chart(), light.chart());
    }

    fn themed(id: &str, appearance: Appearance) -> Palette {
        ThemeDefinition::find(id).unwrap().palette(appearance)
    }

    #[test]
    fn a_page_has_the_design_tokens_and_the_themes_charts() {
        let dark = themed(DEFAULT_ID, Appearance::Dark);
        let light = themed(DEFAULT_ID, Appearance::Light);
        let sheet = css(&dark);
        for rule in [
            ".card{background:var(--panel);border:1px solid var(--line);border-radius:8px;",
            ".kpi{background:var(--panel);border:1px solid var(--line);border-radius:8px;",
            "font-variant-numeric:tabular-nums",
            ".badge{display:inline-block;font-size:11px;font-weight:600;padding:1px 7px;border-radius:4px;",
        ] {
            assert!(sheet.contains(rule), "{rule}");
        }
        assert_eq!(dark.chart()[0], dark.blue.css());
        assert_eq!(dark.chart()[2], dark.amber.css());
        assert_ne!(dark.chart(), light.chart());
        let page = document("<div class=\"card\">hi</div>", &dark);
        assert!(page.contains(&format!("var PAL=['{}'", dark.chart()[0])));
    }

    #[test]
    fn a_page_is_drawn_in_the_active_theme() {
        for (appearance, scheme, accent) in [
            (Appearance::Dark, "color-scheme:dark", "--accent:#9D7DF2"),
            (Appearance::Light, "color-scheme:light", "--accent:#7253B9"),
        ] {
            let sheet = css(&themed("iris", appearance));
            assert!(sheet.contains(scheme) && sheet.contains(accent));
        }
    }

    #[test]
    fn a_theme_cannot_put_its_own_css_or_script_into_a_page() {
        let hostile = |role: &str| match role {
            "canvas" => Some("#111;}</style><script>alert(1)</script>"),
            "accent" => Some("'];alert(1);//"),
            "warning" => Some("orange);evil("),
            _ => None,
        };
        let palette = Palette::from_t3_colors("hostile", "Hostile", Appearance::Dark, hostile);
        let page = document("<p>safe</p>", &palette);
        assert!(!page.contains("alert(1)") && !page.contains("evil("));
    }

    #[test]
    fn no_placeholder_is_left_in() {
        let page = document("<p>x</p>", &Palette::CLASSIC);
        assert!(!page.contains("{{"), "{:?}", page.find("{{"));
    }

    #[test]
    fn the_runtime_offers_what_pages_are_told_to_use() {
        let js = runtime(&Palette::CLASSIC);
        for name in [
            "board:",
            "onBoard:",
            "query:",
            "live:",
            "fmt:",
            "skeleton:",
            "cb.chart.bar",
            "cb.diagram",
        ] {
            assert!(js.contains(name), "{name}");
        }
    }

    #[test]
    fn a_stored_pages_id_cannot_leave_its_folder() {
        let of = |id| stored_page(Path::new("/pages"), id);
        assert_eq!(of("abc-123_x").unwrap(), Path::new("/pages/abc-123_x.html"));
        for id in ["../../etc/passwd", "/etc/passwd", "..", "a.b", "a/b", ""] {
            assert_eq!(of(id), None, "{id}");
        }
    }
}
