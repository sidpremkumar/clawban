//! Wraps a canvas's HTML for display: a Content-Security-Policy that blocks every network request, the app's theme as
//! CSS, and the `window.clawban` runtime. The text under `assets/` is the Swift app's (`CanvasHTML.swift` and
//! `CanvasFlow.swift`), copied as it is; `{{name}}` marks where Swift interpolates a value.

use crate::theme::Palette;

/// Nothing may load from the network. Scripts and styles must be in the page itself; pictures may be `data:` URLs.
/// What a page can do without a request is turned off where its web view is made, in `page`.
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

/// Ours is always the whole `<head>`, so the policy is in force before anything of the page's own. The page is never
/// searched for a place to put it. A page that brings its own document is folded into ours by the browser: its `<html>`
/// and `<body>` add their attributes, its `<head>` tag is ignored, and its styles, title and scripts apply from the body.
fn inject(head: &str, html: &str) -> String {
    format!("<!doctype html><html><head>{head}</head><body>{html}</body></html>")
}

/// Pages that have led a wrapper to put the policy in the wrong place.
#[cfg(test)]
pub(super) const PAGES: [&str; 8] = [
    "<header>Title</header><p>body</p>",
    "<HEADER class=\"x\">Title</HEADER><p>body</p>",
    "<!doctype html><html lang=\"en\"><head><title>t</title><style>p{color:red}</style></head><body class=\"b\"><p>x</p></body></html>",
    "<!-- <head> --><p>real content</p>",
    "<!--><p>x</p><head> -->",
    "<html data-a='>'><head></head>",
    "just some text, no tags",
    "<htmlx><headline>Hi</headline></htmlx>",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Appearance, DEFAULT_ID, ThemeDefinition};

    #[test]
    fn the_policy_is_there_once_and_first_whatever_the_page() {
        let policy = format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">");
        let start = format!("<!doctype html><html><head><meta charset=\"utf-8\">{policy}");
        let light = &Palette::LIGHT;
        for page in PAGES {
            for shown in [
                document(page, light),
                plain_document(page),
                inbox_document(page, light),
            ] {
                assert!(shown.starts_with(&start), "{page}");
                assert_eq!(shown.matches(&policy).count(), 1, "{page}");
                assert!(shown.ends_with(&format!("</head><body>{page}</body></html>")));
            }
            let canvas = document(page, light);
            assert_eq!(canvas.matches("id=\"clawban-runtime\"").count(), 1);
            assert!(!plain_document(page).contains("clawban-runtime"));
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
}
