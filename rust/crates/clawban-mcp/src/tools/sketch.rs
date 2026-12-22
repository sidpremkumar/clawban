//! Napkin sketches. An agent says what to draw, as a few blocks, and never writes markup: a flow is an interactive
//! diagram, and there are options side by side, checklists and sticky notes.
//!
//! What an agent wrote reaches the page escaped, or as data the page's own script reads. A block says what is wrong when it
//! can't be drawn; a part of one that makes no sense, such as an arrow to nowhere, is left out.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::args::lenient;
use super::page::escaped;
use super::refusal::Refusal;

const MAX_BLOCKS: usize = 8;
const MAX_NODES: usize = 40;
const MAX_HOPS: usize = 20;
const MAX_COLUMNS: usize = 4;
const MAX_POINTS: usize = 6;
const MAX_ITEMS: usize = 14;
/// Most characters of a label, a title or a note.
const WORDS: usize = 240;
/// Most characters of what a step of a walkthrough says or carries.
const SAID: usize = 400;
/// Most characters of what a click on a node shows.
const DETAIL: usize = 700;
const LEGEND: usize = 40;
/// How high a flow may be, in points.
const HEIGHTS: std::ops::RangeInclusive<f64> = 240.0..=900.0;

/// The shapes look drawn by hand; the text is the system's font, so it reads easily.
const STYLE: &str = include_str!("sketch.css");

/// Said to the agent right before it writes its reply.
pub(super) const AFTER_DRAWING: &str = include_str!("after_drawing.txt");

/// What to draw.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Sketch {
    #[serde(default, deserialize_with = "lenient")]
    title: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    subtitle: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    blocks: Option<Vec<Block>>,
}

/// One block. It has the fields of every kind, and `kind` says which count.
#[derive(Debug, Default, Deserialize)]
struct Block {
    #[serde(rename = "type", default, deserialize_with = "lenient")]
    kind: Option<String>,

    #[serde(default, deserialize_with = "lenient")]
    caption: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    direction: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    height: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    legend: Option<BTreeMap<String, Words>>,
    #[serde(default, deserialize_with = "lenient")]
    nodes: Option<Vec<Node>>,
    #[serde(default, deserialize_with = "lenient")]
    edges: Option<Vec<Edge>>,
    #[serde(default, deserialize_with = "lenient")]
    steps: Option<Vec<Hop>>,

    #[serde(default, deserialize_with = "lenient")]
    columns: Option<Vec<Column>>,
    #[serde(default, deserialize_with = "lenient")]
    items: Option<Vec<Item>>,

    #[serde(default, deserialize_with = "lenient")]
    text: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    tone: Option<String>,
}

/// Text, or something that isn't and is passed over.
#[derive(Debug, Deserialize)]
struct Words(#[serde(deserialize_with = "lenient")] Option<String>);

#[derive(Debug, Default, Deserialize)]
struct Node {
    #[serde(default, deserialize_with = "lenient")]
    id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    label: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    note: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    sub: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    detail: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    group: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    tone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Edge {
    #[serde(default, deserialize_with = "lenient")]
    from: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    to: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    label: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    dashed: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    live: Option<bool>,
}

/// One step of a walkthrough: along an arrow, or to a node.
#[derive(Debug, Default, Deserialize)]
struct Hop {
    #[serde(default, deserialize_with = "lenient")]
    from: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    to: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    node: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    say: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    payload: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Column {
    #[serde(default, deserialize_with = "lenient")]
    title: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    points: Option<Vec<Words>>,
    #[serde(default, deserialize_with = "lenient")]
    verdict: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    tone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Item {
    #[serde(default, deserialize_with = "lenient")]
    label: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    note: Option<String>,
}

/// A flow as the page's `clawban.diagram` takes it.
#[derive(Serialize)]
struct Diagram {
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<&'static str>,
    edges: Vec<Arrow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    legend: BTreeMap<String, String>,
    nodes: Vec<Shape>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    steps: Vec<Stop>,
}

#[derive(Serialize)]
struct Shape {
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    id: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sub: Option<String>,
}

#[derive(Serialize)]
struct Arrow {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dashed: bool,
    from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    live: bool,
    to: String,
}

#[derive(Serialize)]
struct Stop {
    #[serde(flatten)]
    at: At,
    #[serde(skip_serializing_if = "Option::is_none")]
    payload: Option<String>,
    say: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum At {
    Arrow { from: String, to: String },
    Node { node: String },
}

/// `text` without the space around it and cut to `limit`; `None` when that leaves nothing.
fn cut(text: Option<&String>, limit: usize) -> Option<String> {
    let text = text?.trim();
    (!text.is_empty()).then(|| text.chars().take(limit).collect())
}

fn words(text: Option<&String>) -> Option<String> {
    cut(text, WORDS)
}

/// The same, fit to put in the page.
fn shown(text: Option<&String>) -> Option<String> {
    words(text).map(|text| escaped(&text))
}

/// The colour of a node: one of the page's names, or a tone.
fn status(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "done" | "good" => "done",
        "running" => "running",
        "review" | "ask" => "review",
        "todo" => "todo",
        "blocked" | "bad" => "blocked",
        "warn" => "warn",
        _ => return None,
    })
}

fn tone(name: Option<&String>) -> &'static str {
    let name = name.map(|name| name.trim().to_lowercase());
    match name.as_deref() {
        Some("good") => " t-good",
        Some("warn") => " t-warn",
        Some("bad") => " t-bad",
        Some("ask") => " t-ask",
        _ => "",
    }
}

impl Sketch {
    pub(super) fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The page, without the theme around it.
    pub(super) fn html(&self) -> Result<String, Refusal> {
        let blocks = self.blocks.as_deref().unwrap_or_default();
        if blocks.is_empty() {
            return Err(Refusal::NothingToDraw);
        }
        let mut page = format!("<style>{STYLE}</style><div class=\"nk\">");
        if let Some(title) = shown(self.title.as_ref()) {
            let _ = write!(page, "<h1 class=\"nk-title\">{title}</h1>");
        }
        if let Some(subtitle) = shown(self.subtitle.as_ref()) {
            let _ = write!(page, "<p class=\"nk-sub\">{subtitle}</p>");
        }
        for (at, block) in blocks.iter().take(MAX_BLOCKS).enumerate() {
            let kind = block.kind.as_deref().unwrap_or_default();
            page += &match kind.to_lowercase().as_str() {
                "flow" => block.flow(at)?,
                "compare" => block.compare()?,
                "steps" => block.checklist()?,
                "note" => block.sticky(),
                _ => return Err(Refusal::UnknownBlock(kind.to_owned())),
            };
        }
        Ok(page + "</div>")
    }
}

impl Block {
    /// The page draws it. A plain list of the arrows is under it for whoever can't run the script.
    fn flow(&self, at: usize) -> Result<String, Refusal> {
        let diagram = self.diagram()?;
        let label = |id: &str| {
            let node = diagram.nodes.iter().find(|node| node.id == id);
            escaped(node.map_or(id, |node| &node.label))
        };
        let mut list = String::new();
        for arrow in &diagram.edges {
            let (from, to) = (label(&arrow.from), label(&arrow.to));
            let says = shown(arrow.label.as_ref()).map(|says| format!(" ({says})"));
            let says = says.unwrap_or_default();
            let _ = write!(list, "<li>{from} → {to}{says}</li>");
        }
        let data = serde_json::to_string(&diagram).map_err(|_| Refusal::FlowNotDrawn)?;
        // Without a "<" nothing in it can end the script, and these two end a line in older scripts.
        let data = data
            .replace('<', "\\u003c")
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let caption = shown(self.caption.as_ref());
        let caption = caption.map(|text| format!("<figcaption>{text}</figcaption>"));
        let caption = caption.unwrap_or_default();
        Ok(format!(
            "<figure class=\"nk-fig\"><div id=\"nkf{at}\"><ul class=\"nk-flow-fallback\">{list}</ul></div>\
             <script>(function(){{var s={data};if(window.clawban&&clawban.diagram)clawban.diagram('#nkf{at}',s)}})()\
             </script>{caption}</figure>"
        ))
    }

    fn diagram(&self) -> Result<Diagram, Refusal> {
        let given = self.nodes.as_deref().unwrap_or_default();
        if given.is_empty() {
            return Err(Refusal::FlowWithoutNodes);
        }
        let mut nodes: Vec<Shape> = Vec::new();
        for node in given.iter().take(MAX_NODES) {
            let label = words(node.label.as_ref());
            let Some(id) = words(node.id.as_ref()).or_else(|| label.clone()) else {
                continue;
            };
            if nodes.iter().any(|node| node.id == id) {
                continue;
            }
            let colours = [&node.status, &node.tone].into_iter().flatten();
            nodes.push(Shape {
                detail: cut(node.detail.as_ref(), DETAIL),
                group: words(node.group.as_ref()),
                label: label.unwrap_or_else(|| id.clone()),
                id,
                status: { colours }.find_map(|name| status(name)),
                sub: words(node.note.as_ref()).or_else(|| words(node.sub.as_ref())),
            });
        }
        let there = |id: Option<&String>| words(id).filter(|id| nodes.iter().any(|n| n.id == *id));
        let arrow = |from: Option<&String>, to: Option<&String>| {
            Some((there(from)?, there(to)?)).filter(|(from, to)| from != to)
        };
        let edges = self.edges.iter().flatten().filter_map(|edge| {
            let (from, to) = arrow(edge.from.as_ref(), edge.to.as_ref())?;
            Some(Arrow {
                dashed: edge.dashed == Some(true),
                from,
                label: words(edge.label.as_ref()),
                live: edge.live == Some(true),
                to,
            })
        });
        let hops = self.steps.iter().flatten().take(MAX_HOPS);
        let steps = hops.filter_map(|hop| {
            let along = arrow(hop.from.as_ref(), hop.to.as_ref());
            let along = along.map(|(from, to)| At::Arrow { from, to });
            let to_node = || there(hop.node.as_ref()).map(|node| At::Node { node });
            Some(Stop {
                say: cut(hop.say.as_ref(), SAID)?,
                at: along.or_else(to_node)?,
                payload: cut(hop.payload.as_ref(), SAID),
            })
        });
        let names = self.legend.iter().flatten();
        let legend = names.filter_map(|(name, Words(means))| {
            status(name)?;
            Some((name.clone(), cut(means.as_ref(), LEGEND)?))
        });
        let direction = self.direction.as_deref().unwrap_or_default().trim();
        Ok(Diagram {
            direction: direction.eq_ignore_ascii_case("tb").then_some("TB"),
            edges: edges.collect(),
            height: self.height.filter(|height| HEIGHTS.contains(height)),
            legend: legend.collect(),
            steps: steps.collect(),
            nodes,
        })
    }

    fn compare(&self) -> Result<String, Refusal> {
        let columns = self.columns.as_deref().unwrap_or_default();
        if columns.is_empty() {
            return Err(Refusal::CompareWithoutColumns);
        }
        let mut out = "<div class=\"nk-cols\">".to_owned();
        for column in columns.iter().take(MAX_COLUMNS) {
            let _ = write!(out, "<div class=\"nk-card{}\">", tone(column.tone.as_ref()));
            if let Some(title) = shown(column.title.as_ref()) {
                let _ = write!(out, "<h2>{title}</h2>");
            }
            let points = column.points.iter().flatten();
            let points = points.filter_map(|Words(point)| shown(point.as_ref()));
            let points = points.take(MAX_POINTS);
            let points: String = points.map(|point| format!("<li>{point}</li>")).collect();
            if !points.is_empty() {
                let _ = write!(out, "<ul>{points}</ul>");
            }
            if let Some(verdict) = shown(column.verdict.as_ref()) {
                let _ = write!(out, "<p class=\"nk-verdict\">{verdict}</p>");
            }
            out += "</div>";
        }
        Ok(out + "</div>")
    }

    fn checklist(&self) -> Result<String, Refusal> {
        let items = self.items.as_deref().unwrap_or_default();
        if items.is_empty() {
            return Err(Refusal::StepsWithoutItems);
        }
        let mut out = "<ol class=\"nk-steps\">".to_owned();
        for item in items.iter().take(MAX_ITEMS) {
            let Some(label) = shown(item.label.as_ref()) else {
                continue;
            };
            let status = item.status.as_deref().unwrap_or_default();
            let (status, mark) = match status.trim().to_lowercase().as_str() {
                "done" => ("done", "✓"),
                "doing" => ("doing", "…"),
                "blocked" => ("blocked", "✗"),
                _ => ("todo", " "),
            };
            let note = shown(item.note.as_ref()).map(|note| format!("<small>{note}</small>"));
            let note = note.unwrap_or_default();
            let _ = write!(
                out,
                "<li class=\"st-{status}\"><span class=\"nk-box\">{mark}</span><span>{label}{note}</span></li>"
            );
        }
        Ok(out + "</ol>")
    }

    fn sticky(&self) -> String {
        let text = shown(self.text.as_ref());
        let tone = tone(self.tone.as_ref());
        let sticky = text.map(|text| format!("<p class=\"nk-sticky{tone}\">{text}</p>"));
        sticky.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
