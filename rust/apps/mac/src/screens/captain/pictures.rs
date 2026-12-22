//! What messages show of things outside them: pull requests, and pictures. For those a thread of its own reads and decodes them; what is asked for the first time is on its way.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::SystemTime;

use clawban_domain::ids::BoardId;
use clawban_domain::pr::PrDetails;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_engine::query::View;
use clawban_kit::chat::{Lookup, MediaState, PullRequestMark};
use clawban_kit::markdown::{Media, MediaKind, Source};
use rune::image::{ImageLimits, raster_rgba_contain, svg_rgba};
use rune::{AppHandle, Pixels};

use crate::screens::board::face::pr_state;
use crate::shell::state::AppState;

/// The most pixels a side is kept with. A picture in a chat is 640 points wide at most.
const SIDE: u32 = 1600;

/// A picture as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub size: (u32, u32),
    rgba: Vec<u8>,
}

/// Reads and decodes a picture. Blocks.
pub fn read(path: &Path) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|_| "file not found".to_owned())?;
    let is_svg = path
        .extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("svg"));
    let decoded = if is_svg {
        svg_rgba(&bytes, SIDE / 2)
    } else {
        raster_rgba_contain(&bytes, SIDE, SIDE, ImageLimits::default())
    };
    let (width, height, rgba) = decoded.map_err(|_| "can't be shown".to_owned())?;
    Ok(Picture {
        size: (width, height),
        rgba,
    })
}

/// What the thread was asked for and when the file was written that it read then.
#[derive(Default)]
struct Files(HashMap<PathBuf, Option<SystemTime>>);

impl Files {
    /// The picture, unless it is the same file as the last time.
    fn read(&mut self, path: &Path) -> Option<Result<Picture, String>> {
        let written = std::fs::metadata(path)
            .and_then(|file| file.modified())
            .ok();
        if self.0.get(path) == Some(&written) {
            return None;
        }
        self.0.insert(path.to_owned(), written);
        Some(read(path))
    }
}

/// The user's folder, for a path that starts with `~/`.
fn whole(path: &str, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

/// The same for every way to write the address of a pull request.
pub(super) fn address(url: &str) -> String {
    PrId::parse(url).map_or_else(|| url.to_owned(), |id| id.url())
}

/// What is known about the pull requests of a board's cards: what GitHub says, else what the agent's runtime does.
pub fn pulls(view: &View, board: BoardId, known: &[PrDetails]) -> HashMap<String, PullRequestMark> {
    let agents = view.cards_on(board).filter_map(|card| card.agent.as_ref());
    let refs = agents.flat_map(|agent| &agent.pull_requests);
    let marks = refs.filter_map(|pr| {
        let details = known.iter().find(|pull| pull.url == pr.url);
        let state = shown_state((pr, details));
        let mark = PullRequestMark {
            state: pr_state(state),
            title: details.map(|pull| pull.title.clone()),
        };
        (state != ShownState::Unknown).then(|| (address(&pr.url), mark))
    });
    marks.collect()
}

#[derive(Default)]
pub struct Pictures {
    found: HashMap<String, MediaState>,
    asked: RefCell<HashSet<String>>,
    reader: Option<Sender<String>>,
    /// The pull requests messages may name, by address.
    pulls: HashMap<String, PullRequestMark>,
    /// Another one whenever something new was found, so that a message knows to be drawn again.
    pub version: u64,
}

impl Pictures {
    /// Starts the thread that reads. Without one every picture stays on its way.
    pub fn start(&mut self, handle: AppHandle<AppState>, home: PathBuf) {
        if self.reader.is_some() {
            return;
        }
        let (send, asked) = channel::<String>();
        let read = move || {
            let mut files = Files::default();
            for location in asked {
                if let Some(read) = files.read(&whole(&location, Some(&home))) {
                    handle.update(move |app: &mut AppState, _| {
                        app.chats_mut().hear_picture(location, read);
                    });
                }
            }
        };
        let started = thread::Builder::new()
            .name("chat-pictures".to_owned())
            .spawn(read);
        self.reader = started.is_ok().then_some(send);
    }

    pub fn hear(&mut self, location: String, read: Result<Picture, String>) {
        let state = match read {
            Ok(picture) => {
                let (width, height) = picture.size;
                #[expect(clippy::cast_precision_loss, reason = "a picture's size in points")]
                let size = (width as f32, height as f32);
                MediaState::Ready {
                    pixels: Pixels::from_rgba(width, height, picture.rgba),
                    size,
                }
            }
            Err(why) => MediaState::Unavailable(why),
        };
        self.found.insert(location, state);
        self.version += 1;
    }

    /// Whether the chat knows how this pull request is doing.
    pub fn knows(&self, url: &str) -> bool {
        self.pulls.contains_key(&address(url))
    }

    pub fn hear_pulls(&mut self, pulls: HashMap<String, PullRequestMark>) {
        if self.pulls != pulls {
            self.pulls = pulls;
            self.version += 1;
        }
    }

    /// Looks whether the files changed since they were read.
    pub fn look_again(&self) {
        if let Some(reader) = &self.reader {
            for location in self.asked.borrow().iter() {
                let _ = reader.send(location.clone());
            }
        }
    }
}

impl Lookup for Pictures {
    fn pull_request(&self, url: &str) -> Option<PullRequestMark> {
        self.pulls.get(&address(url)).cloned()
    }

    fn media(&self, media: &Media) -> MediaState {
        let location = media.source.location();
        if let Some(found) = self.found.get(location) {
            return found.clone();
        }
        match (&media.source, media.kind) {
            (Source::Local(_), MediaKind::Image) => {
                if let Some(reader) = &self.reader
                    && self.asked.borrow_mut().insert(location.to_owned())
                {
                    let _ = reader.send(location.to_owned());
                }
                MediaState::Loading
            }
            (_, MediaKind::Video) => MediaState::Video {
                poster: None,
                aspect: None,
                seconds: None,
                bytes: None,
            },
            // Nothing in a message makes this app call a server by itself.
            (Source::Remote(_), MediaKind::Image) => {
                MediaState::Unavailable("on the web, press to open".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let pixels = vec![120_u8; (width * height * 4) as usize];
        rune::ClipboardImage::from_rgba(width, height, &pixels)
            .expect("a picture")
            .png()
            .to_vec()
    }

    #[test]
    fn a_picture_is_read_again_only_when_its_file_changed() {
        let folder = tempfile::tempdir().unwrap();
        let shot = folder.path().join("shot.png");
        std::fs::write(&shot, png(64, 32)).unwrap();
        let mut files = Files::default();
        assert_eq!(files.read(&shot).unwrap().unwrap().size, (64, 32));
        assert_eq!(files.read(&shot), None);

        std::fs::write(&shot, png(120, 40)).unwrap();
        let later = std::fs::metadata(&shot).unwrap().modified().unwrap();
        let later = later + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&shot).unwrap();
        file.set_modified(later).unwrap();
        assert_eq!(files.read(&shot).unwrap().unwrap().size, (120, 40));

        let icon = folder.path().join("icon.svg");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="30" height="20" fill="green"/></svg>"#;
        std::fs::write(&icon, svg).unwrap();
        assert!(read(&icon).is_ok());
        assert!(read(&folder.path().join("missing.png")).is_err());
    }

    #[test]
    fn a_path_under_the_users_folder_is_made_whole() {
        let home = Path::new("/home/demo");
        assert_eq!(whole("~/a.png", Some(home)), Path::new("/home/demo/a.png"));
        assert_eq!(whole("/tmp/a.png", Some(home)), Path::new("/tmp/a.png"));
    }
}
