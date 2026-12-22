//! `clawban_canvas_png`: a canvas, or one part of it, as a picture in a file and perhaps on a pull request.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use clawban_domain::board::Board;
use clawban_domain::board::canvas::Canvas;
use clawban_domain::board::canvas_data::CanvasBoardData;
use clawban_domain::pr::PrDetails;
use clawban_domain::pr::ids::PrId;
use clawban_engine::for_mcp::{
    DataRoot, Day, GitHubAct, GitHubDone, Picture, Placement, private_files,
};
use clawban_engine::outbound;
use clawban_engine::ports::{CanvasPicture, CanvasTheme};
use serde::{Deserialize, Serialize};

use super::canvases::canvas_on;
use super::lookup::given;
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError, reason};
use crate::profile::Kind;

const WIDTHS: RangeInclusive<u32> = 320..=2400;
const WIDTH: u32 = 1100;
const SCALES: RangeInclusive<u32> = 1..=3;
const SCALE: u32 = 2;

const WHAT_NEXT: &str = "To add it to a PR as a file, write it with `path` inside your worktree, commit it, and link it \
                         with a relative path. To show it inline in the PR page, call this tool again with `pr` (the \
                         same picture is stored once). To see it yourself, open the path.";

pub(super) struct DrawCanvas;

#[derive(Deserialize)]
pub(super) struct DrawArgs {
    board: Option<String>,
    id: Option<String>,
    path: Option<String>,
    selector: Option<String>,
    width: Option<f64>,
    scale: Option<f64>,
    theme: Option<String>,
    pr: Option<String>,
    placement: Option<String>,
    caption: Option<String>,
    alt: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Drawn {
    path: String,
    canvas: String,
    width: u32,
    height: u32,
    pixel_width: u32,
    pixel_height: u32,
    bytes: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    posted: Option<PostedTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    post_error: Option<String>,
}

#[derive(Serialize)]
struct PostedTo {
    pr: String,
    placement: &'static str,
    url: String,
    markdown: String,
}

/// The number in `range` that was asked for; what is behind its point doesn't count.
fn within(range: RangeInclusive<u32>, asked: f64) -> Option<u32> {
    let mut range = range;
    range.find(|number| f64::from(*number) == asked.trunc())
}

impl Ask<'_> {
    /// What GitHub last said about the pull requests of the board's cards.
    pub(super) fn known_pulls(&self, board: &Board) -> Vec<PrDetails> {
        let cards = self.view.all_cards().on(board.id);
        let desk = self.engine.services();
        desk.map_or_else(Vec::new, |desk| desk.monitor.known_pulls(cards))
    }

    /// Where the picture goes: to `path`, else to a new file among Clawban's own.
    fn picture_file(&self, path: Option<&str>, canvas: &Canvas) -> Result<PathBuf, Refusal> {
        if let Some(path) = given(path) {
            let path = self.in_home(path);
            if !path.is_absolute() {
                return Err(Refusal::RelativePicture);
            }
            let is_png = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            return is_png.then_some(path).ok_or(Refusal::PictureNotPng);
        }
        let at: String = self.engine.now().to_string();
        let at: String = at.chars().take(19).filter(|c| *c != ':').collect();
        let name = format!("canvas-{}-v{}-{at}.png", canvas.id, canvas.version);
        Ok(self.engine.root().path().join("renders").join(name))
    }

    /// A dev build stays out of the shipped app's folder, however `file` leads there.
    fn may_keep_at(&self, file: &Path) -> Result<(), Refusal> {
        match self.build {
            Kind::Dev => DataRoot::new(file)
                .map(drop)
                .map_err(|_| Refusal::PictureElsewhere),
            Kind::Release => Ok(()),
        }
    }

    fn board_data(&self, board: &Board) -> String {
        let zone = &*self.engine.ports().zone;
        let cards = self.view.all_cards().on(board.id);
        let pulls = self.known_pulls(board);
        let day_of = |at| Day::of(at, zone).to_string();
        CanvasBoardData::new(board, cards, &pulls, day_of, self.engine.now()).json()
    }
}

impl Tool for DrawCanvas {
    type Args = DrawArgs;
    type Output = Drawn;

    fn run(args: DrawArgs, ask: &Ask<'_>) -> Result<Answer<Drawn>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let canvas = canvas_on(board, args.id.as_deref())?;
        let title = &canvas.title;
        let html = ask.engine.files().canvas_page(&canvas.id);
        let html = html.map_err(|why| Refusal::PageUnread(title.clone(), why.to_string()))?;
        if html.is_empty() {
            return Err(Refusal::EmptyCanvas(title.clone()).into());
        }
        let width = args
            .width
            .map_or(Some(WIDTH), |width| within(WIDTHS, width));
        let scale = args
            .scale
            .map_or(Some(SCALE), |scale| within(SCALES, scale));
        let theme = given(args.theme.as_deref()).map(str::to_lowercase);
        let picture = CanvasPicture {
            canvas: canvas.id.clone(),
            html,
            board_json: ask.board_data(board),
            queries: canvas.queries.clone(),
            width: width.ok_or(Refusal::PictureWidth)?,
            scale: scale.ok_or(Refusal::PictureScale)?,
            theme: match theme.as_deref() {
                Some("light") => CanvasTheme::Light,
                Some("dark") => CanvasTheme::Dark,
                _ => CanvasTheme::App,
            },
            selector: given(args.selector.as_deref()).map(str::to_owned),
        };
        let placement =
            given(args.placement.as_deref()).map_or(Some(Placement::Comment), Placement::parse);
        let placement = placement.ok_or(Refusal::PicturePlacement)?;
        let pr = given(args.pr.as_deref()).map(|pr| PrId::parse(pr).ok_or(Refusal::PictureOnWhat));
        let pr = pr.transpose()?;
        let file = ask.picture_file(args.path.as_deref(), canvas)?;
        ask.may_keep_at(&file)?;

        let drawn = ask.engine.ports().canvases.png(&picture);
        let drawn = drawn.map_err(|why| Refusal::CanvasNotDrawn(ask.quote(&reason(&why))))?;
        // Drawing takes a while, in which a folder can have become a link.
        ask.may_keep_at(&file)?;
        let written = if given(args.path.as_deref()).is_some() {
            private_files::write_in_shared_folder(&file, &drawn.png)
        } else {
            private_files::write(&file, &drawn.png)
        };
        written.map_err(|why| Refusal::PictureNotKept(file.display().to_string(), reason(&why)))?;

        let part = picture.selector.as_ref();
        let part = part.map_or_else(String::new, |part| format!("\"{part}\" of "));
        let mut said = format!(
            "Drew {part}canvas \"{title}\" (version {}) as a {}×{} picture ({}×{} pixels, {} KB): {}",
            canvas.version,
            drawn.width,
            drawn.height,
            drawn.pixel_width,
            drawn.pixel_height,
            drawn.png.len() / 1000,
            file.display()
        );
        if drawn.truncated {
            said += &format!(
                "\nThe page is taller than {} pixels, so the bottom is cut off. Use `selector` to draw the part you need.",
                CanvasPicture::MAX_HEIGHT
            );
        }
        let mut data = Drawn {
            path: file.display().to_string(),
            canvas: canvas.id.to_string(),
            width: drawn.width,
            height: drawn.height,
            pixel_width: drawn.pixel_width,
            pixel_height: drawn.pixel_height,
            bytes: drawn.png.len(),
            truncated: drawn.truncated,
            posted: None,
            post_error: None,
        };
        let Some(pr) = pr else {
            return Ok(Answer::Fenced(format!("{said}\n{WHAT_NEXT}"), data));
        };
        let post = GitHubAct::PostImage {
            pr: pr.clone(),
            picture: Picture {
                png: drawn.png.into(),
                name: title.clone(),
                alt: given(args.alt.as_deref()).unwrap_or(title).to_owned(),
                caption: args.caption,
            },
            placement,
        };
        // The picture is there whatever comes of this, so what goes wrong here is said and not refused.
        let desk = ask.desk().map_err(|why| reason(&why));
        let done = desk.and_then(|desk| {
            desk.tools
                .out
                .change_github(&post)
                .map_err(|why| reason(&why))
        });
        match done {
            Ok(outbound::Answer::DryRun) => {
                said += &format!(
                    "\nThis is a dry run, so the picture is saved but wasn't put on {pr}."
                );
            }
            Ok(outbound::Answer::Done(GitHubDone::Posted(posted))) => {
                let place = match placement {
                    Placement::Comment => "a new comment",
                    Placement::Description => "part of the description",
                };
                said += &format!(
                    "\nPut it on {pr} as {place}. Markdown for it, to reuse anywhere on this PR: {}",
                    posted.markdown
                );
                data.posted = Some(PostedTo {
                    pr: pr.to_string(),
                    placement: placement.as_str(),
                    url: posted.url,
                    markdown: posted.markdown,
                });
            }
            Ok(outbound::Answer::Done(_)) => said += &format!("\nPut it on {pr}."),
            Err(why) => {
                said += &format!(
                    "\nThe picture is saved, but it was NOT put on {pr}: {}.",
                    ask.quote(&why)
                );
                data.post_error = Some(why);
            }
        }
        Ok(Answer::Fenced(said, data))
    }
}
