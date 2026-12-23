//! The handoff a coordinator writes for the session that takes over from it, and whether it will do.

use std::fmt;
use std::path::PathBuf;

use clawban_domain::coordinator::HandoffDigest;
use clawban_domain::ids::{BoardId, CanvasId, MissionId, ThreadId};
use clawban_domain::time::{Span, Timestamp};
use clawban_store::files::Files;

use crate::command::Seat;
use crate::crew::Place;
use crate::engine::Engine;
use crate::query::View;

/// How old a digest may be.
pub const MAX_AGE: Span = Span::hours(2);
/// How far ahead of our clock a digest may be dated.
const CLOCK_SLACK: Span = Span::minutes(5);
/// The lines a digest's `Session:` header may be in.
const HEADER_LINES: usize = 17;
/// Stands for the session that wrote a file without saying which it is.
const UNATTRIBUTED: &str = "unattributed-file";

/// What a digest has to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Goal,
    CurrentState,
    OpenItems,
    NextAction,
    Blockers,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::Goal,
        Self::CurrentState,
        Self::OpenItems,
        Self::NextAction,
        Self::Blockers,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Goal => "Goal",
            Self::CurrentState => "Current state",
            Self::OpenItems => "Open items",
            Self::NextAction => "Next action",
            Self::Blockers => "Blockers",
        }
    }

    /// The headings that count as this section.
    const fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::Goal => &["goal", "objective"],
            Self::CurrentState => &["current state", "state", "status", "where things stand"],
            Self::OpenItems => &[
                "open items",
                "open work",
                "in progress",
                "remaining",
                "open",
            ],
            Self::NextAction => &["next action", "next step", "next steps", "next"],
            Self::Blockers => &["blockers", "blocked", "risks", "waiting on"],
        }
    }

    /// The section a line starts, and what the line already says of it.
    fn of_heading(line: &str) -> Option<(Self, &str)> {
        let line = line.trim();
        let is_marked = ["#", "**", "__"].iter().any(|mark| line.starts_with(mark));
        let words = line.trim_start_matches(|c: char| "#-*•".contains(c) || c.is_whitespace());
        let words = words.trim_start_matches("__");
        for section in Self::ALL {
            for alias in section.aliases() {
                let Some(rest) = strip_words(words, alias) else {
                    continue;
                };
                // The bold may end before the colon or after it.
                let rest = rest.trim_start_matches("**").trim_start_matches("__");
                let said = [":", " —", " -"].iter().find_map(|m| rest.strip_prefix(m));
                if let Some(said) = said {
                    return Some((section, said.trim_matches(|c| "*_".contains(c)).trim()));
                }
                // "In progress" by itself is as likely to be what a section says.
                let is_named = alias.eq_ignore_ascii_case(section.label());
                if rest.trim().is_empty() && (is_marked || is_named) {
                    return Some((section, ""));
                }
            }
        }
        None
    }
}

/// `text` without the words it starts with, in any case.
fn strip_words<'t>(text: &'t str, words: &str) -> Option<&'t str> {
    let (start, rest) = text.split_at_checked(words.len())?;
    start.eq_ignore_ascii_case(words).then_some(rest)
}

/// The sections `text` doesn't have, or has nothing under.
pub fn missing_sections(text: &str) -> Vec<Section> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((section, said)) = Section::of_heading(line) else {
            continue;
        };
        let next = lines.iter().skip(at + 1).find(|line| !line.is_empty());
        let is_followed =
            next.is_some_and(|next| !next.starts_with('#') && Section::of_heading(next).is_none());
        if !said.is_empty() || is_followed {
            found.push(section);
        }
    }
    let all = Section::ALL.into_iter();
    all.filter(|section| !found.contains(section)).collect()
}

/// The session a digest says wrote it.
pub fn session_of(text: &str) -> Option<ThreadId> {
    text.lines().take(HEADER_LINES).find_map(|line| {
        let line = line.replace("**", "").replace('`', "");
        let names = [
            "session:",
            "session_id:",
            "session id:",
            "digest_session_id:",
        ];
        let session = names
            .iter()
            .find_map(|name| strip_words(line.trim(), name))?;
        let session = session.trim();
        (!session.is_empty()).then(|| ThreadId::new(session))
    })
}

/// The words of a canvas, with a line for each block.
pub fn text_of(html: &str) -> String {
    const BLOCKS: [&str; 11] = [
        "br", "p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6",
    ];
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some((before, tag)) = rest.split_once('<') {
        text.push_str(before);
        let Some((tag, after)) = tag.split_once('>') else {
            text.push('<');
            rest = tag;
            break;
        };
        let name = tag.trim_start_matches('/');
        let name = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
        let is_block = name.is_some_and(|n| BLOCKS.iter().any(|b| b.eq_ignore_ascii_case(n)));
        text.push(if is_block { '\n' } else { ' ' });
        rest = after;
    }
    text.push_str(rest);
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Whether a session has left a handoff that the next one can go on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Fresh {
        digest: HandoffDigest,
        text: String,
    },
    Missing,
    /// Another session wrote it.
    WrongSession(HandoffDigest),
    Stale {
        digest: HandoffDigest,
        age: Span,
    },
    Incomplete {
        digest: HandoffDigest,
        missing: Vec<Section>,
    },
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fresh { digest, .. } => write!(
                f,
                "Fresh handoff digest from live session {}",
                digest.session_id
            ),
            Self::Missing => f.write_str("No handoff digest written by this session yet."),
            Self::WrongSession(digest) => write!(
                f,
                "Latest digest was written by an older session ({}), not the live session.",
                digest.session_id
            ),
            Self::Stale { age, .. } => {
                let minutes = (age.as_seconds() / 60).max(1);
                f.write_str("Latest digest is ")?;
                match minutes {
                    120.. => write!(f, "{}h {}m", minutes / 60, minutes % 60)?,
                    _ => write!(f, "{minutes}m")?,
                }
                f.write_str(" old (must be within 2h).")
            }
            Self::Incomplete { missing, .. } => {
                let names: Vec<_> = missing.iter().map(|section| section.label()).collect();
                write!(
                    f,
                    "Digest is missing required sections: {}.",
                    names.join(", ")
                )
            }
        }
    }
}

/// Where coordinators leave their digests.
#[derive(Clone, Debug)]
pub struct Digests<'a> {
    /// A folder with a file for each board.
    pub folder: PathBuf,
    pub files: &'a Files,
}

impl<'a> Digests<'a> {
    /// Those of the engine's data folder.
    pub fn of(engine: &'a Engine) -> Self {
        Self {
            folder: engine.root().path().join("digests"),
            files: engine.files(),
        }
    }

    /// The file a board's coordinators write to.
    pub fn file(&self, board: BoardId) -> PathBuf {
        self.folder.join(format!("{board}.md"))
    }

    /// Judges the digest of `live`, the thread that has the seat. A mission changing says nothing about its handoff:
    /// only who wrote the digest and when counts.
    pub fn check(&self, view: &View, place: &Place<'_>, live: &ThreadId, now: Timestamp) -> Status {
        let Some((digest, text)) = self.best(view, place, live) else {
            return Status::Missing;
        };
        if digest.session_id != *live {
            return Status::WrongSession(digest);
        }
        let age = now.since(digest.written_at);
        if age > MAX_AGE || digest.written_at.since(now) > CLOCK_SLACK {
            let age = age.max(Span::seconds(0));
            return Status::Stale { digest, age };
        }
        let missing = missing_sections(&text);
        if missing.is_empty() {
            Status::Fresh { digest, text }
        } else {
            Status::Incomplete { digest, missing }
        }
    }

    /// The newest digest `live` wrote, or else the newest there is.
    fn best(
        &self,
        view: &View,
        place: &Place<'_>,
        live: &ThreadId,
    ) -> Option<(HandoffDigest, String)> {
        let stored = place.handoff();
        let noted = stored.and_then(|digest| {
            let text = self.read(view, place, &digest.path_or_canvas_id)?;
            Some((digest.clone(), text))
        });
        let found = noted.into_iter().chain(self.on_disk(place, stored));
        found.max_by_key(|(digest, _)| (digest.session_id == *live, digest.written_at))
    }

    /// The board's file, whoever wrote it.
    fn on_disk(
        &self,
        place: &Place<'_>,
        stored: Option<&HandoffDigest>,
    ) -> Option<(HandoffDigest, String)> {
        let file = self.file(place.board.id);
        let written_at: Timestamp = std::fs::metadata(&file).ok()?.modified().ok()?.into();
        let text = filled(std::fs::read_to_string(&file).ok()?)?;
        let path = file.to_string_lossy().into_owned();
        let known = stored.filter(|stored| stored.path_or_canvas_id == path);
        let (session_id, written_at) = match (session_of(&text), known) {
            (Some(session), _) => (session, written_at),
            (None, Some(known)) => (known.session_id.clone(), written_at.max(known.written_at)),
            (None, None) => (ThreadId::new(UNATTRIBUTED), written_at),
        };
        let digest = HandoffDigest {
            session_id,
            written_at,
            path_or_canvas_id: path,
        };
        Some((digest, text))
    }

    /// What is at the place a digest was noted: a mission's notes, a canvas, or a file in our folder.
    fn read(&self, view: &View, place: &Place<'_>, at: &str) -> Option<String> {
        if let Some(mission) = at.strip_prefix("mission-notes:") {
            let id: MissionId = mission.parse().ok()?;
            let missions = view.missions_on(place.board.id);
            let mission = missions.iter().find(|m| m.id == id)?;
            return filled(mission.notes.clone()?);
        }
        let canvas = at.strip_prefix("canvas:").or_else(|| {
            let canvases = &place.board.canvases;
            canvases.iter().any(|c| c.id.as_str() == at).then_some(at)
        });
        if let Some(canvas) = canvas {
            let page = self.files.canvas_page(&CanvasId::new(canvas)).ok()?;
            return filled(text_of(&page));
        }
        // The path came from an agent, so it may only name a file in the folder, links followed.
        let path = std::fs::canonicalize(at).ok()?;
        let folder = std::fs::canonicalize(&self.folder).ok()?;
        if !path.starts_with(folder) {
            return None;
        }
        filled(std::fs::read_to_string(path).ok()?)
    }

    /// Asks the live session for a digest.
    pub fn request(&self, place: &Place<'_>, live: &ThreadId) -> String {
        let file = self.file(place.board.id);
        let file = file.display();
        let covering = "covering Goal, Current state, Open items, Next action, and Blockers.";
        let queued =
            "[Clawban] Context is high and you're queued for recycle: write a fresh handoff digest";
        match place.seat {
            Seat::MissionMate(_) => {
                let title = place.mission.map_or("this mission", |m| m.title.as_str());
                format!(
                    "{queued} for \"{title}\" in mission notes (`clawban_update_mission`), your mission canvas \
                     (`clawban_canvas_publish`), or `{file}` (with `Session: {live}`) {covering}"
                )
            }
            Seat::Captain | Seat::Minion => format!(
                "{queued} to `{file}` (include `Session: {live}`) or update the board canvas \
                 (`clawban_canvas_publish`) {covering}"
            ),
        }
    }
}

fn filled(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}
