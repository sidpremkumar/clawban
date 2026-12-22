//! What messages show of things outside them: pull requests, pictures and videos.
//! A thread of its own reads and decodes the files; what is asked for the first time is on its way.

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

use crate::platform::video;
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

impl Picture {
    #[expect(clippy::cast_precision_loss, reason = "a picture's size in points")]
    const fn points(&self) -> (f32, f32) {
        (self.size.0 as f32, self.size.1 as f32)
    }
}

/// A video before it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub still: Option<Picture>,
    pub seconds: Option<f64>,
    pub bytes: u64,
}

/// What was in a file that a message names.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Picture(Picture),
    Video(Video),
}

/// Reads and decodes a file. Blocks.
pub fn read(path: &Path, kind: MediaKind) -> Result<Found, String> {
    match kind {
        MediaKind::Image => {
            let bytes = std::fs::read(path).map_err(|_| "file not found".to_owned())?;
            let is_svg = path
                .extension()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("svg"));
            decode(&bytes, is_svg).map(Found::Picture)
        }
        MediaKind::Video => read_video(path).map(Found::Video),
    }
}

fn read_video(path: &Path) -> Result<Video, String> {
    let file = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file);
    let file = file.ok_or("video file missing")?;
    let video = video::read(path).ok_or("can't play this format here")?;
    Ok(Video {
        still: video.still.and_then(|png| decode(&png, false).ok()),
        seconds: video.seconds,
        bytes: file.len(),
    })
}

fn decode(bytes: &[u8], is_svg: bool) -> Result<Picture, String> {
    let decoded = if is_svg {
        svg_rgba(bytes, SIDE / 2)
    } else {
        raster_rgba_contain(bytes, SIDE, SIDE, ImageLimits::default())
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
    /// What is in it, unless it is the same file as the last time.
    fn read(&mut self, path: &Path, kind: MediaKind) -> Option<Result<Found, String>> {
        let written = std::fs::metadata(path)
            .and_then(|file| file.modified())
            .ok();
        if self.0.get(path) == Some(&written) {
            return None;
        }
        self.0.insert(path.to_owned(), written);
        Some(read(path, kind))
    }
}

/// The user's folder, for a path that starts with `~/`.
pub(super) fn whole(path: &str, home: Option<&Path>) -> PathBuf {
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

/// A file's path, and what the message says it is.
type Asked = (String, MediaKind);

#[derive(Default)]
pub struct Pictures {
    found: HashMap<String, MediaState>,
    asked: RefCell<HashSet<Asked>>,
    reader: Option<Sender<Asked>>,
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
        let (send, asked) = channel::<Asked>();
        let read = move || {
            let mut files = Files::default();
            for (location, kind) in asked {
                if let Some(read) = files.read(&whole(&location, Some(&home)), kind) {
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

    pub fn hear(&mut self, location: String, read: Result<Found, String>) {
        let state = match read {
            Ok(Found::Picture(picture)) => {
                let (width, height) = picture.size;
                let size = picture.points();
                MediaState::Ready {
                    pixels: Pixels::from_rgba(width, height, picture.rgba),
                    size,
                }
            }
            Ok(Found::Video(video)) => {
                // The still is turned the way the video is shown, so it has its shape.
                let aspect = video.still.as_ref().map(|still| {
                    let (width, height) = still.points();
                    width / height
                });
                let poster = video.still.map(|still| {
                    let (width, height) = still.size;
                    Pixels::from_rgba(width, height, still.rgba)
                });
                MediaState::Video {
                    aspect,
                    poster,
                    seconds: video.seconds,
                    bytes: Some(video.bytes),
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
            for asked in self.asked.borrow().iter() {
                let _ = reader.send(asked.clone());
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
        let asked = (location.to_owned(), media.kind);
        if matches!(media.source, Source::Local(_))
            && let Some(reader) = &self.reader
            && self.asked.borrow_mut().insert(asked.clone())
        {
            let _ = reader.send(asked);
        }
        match (&media.source, media.kind) {
            (Source::Local(_), MediaKind::Image) => MediaState::Loading,
            // It can be played whatever is known of it.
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

    fn size(read: Option<Result<Found, String>>) -> (u32, u32) {
        match read {
            Some(Ok(Found::Picture(picture))) => picture.size,
            other => panic!("{other:?}"),
        }
    }

    // `ChatVideoInfoTests.swift`

    #[test]
    fn a_videos_still_shape_length_and_size_are_read() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../docs/getting-started.mp4"
        );
        let video = read_video(Path::new(path)).unwrap();
        assert!(video.seconds.unwrap() > 1.0, "{:?}", video.seconds);
        assert_eq!(video.bytes, std::fs::metadata(path).unwrap().len());
        let still = video.still.unwrap();
        assert!(still.size.0 <= 1280 && still.size.1 <= 1280);
        let (width, height) = still.points();
        assert!(width / height > 0.5, "{:?}", still.size);
        // It is a picture, and not black all over.
        assert!(still.rgba.chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]));
    }

    #[test]
    fn a_video_that_is_missing_or_cannot_be_played_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let not_one = folder.path().join("words.mp4");
        std::fs::write(&not_one, "not really a video").unwrap();
        let why = |name: &str| read_video(&folder.path().join(name)).unwrap_err();
        assert_eq!(why("words.mp4"), "can't play this format here");
        assert_eq!(why("gone.mp4"), "video file missing");
    }

    #[test]
    fn a_picture_is_read_again_only_when_its_file_changed() {
        let folder = tempfile::tempdir().unwrap();
        let shot = folder.path().join("shot.png");
        std::fs::write(&shot, png(64, 32)).unwrap();
        let mut files = Files::default();
        assert_eq!(size(files.read(&shot, MediaKind::Image)), (64, 32));
        assert_eq!(files.read(&shot, MediaKind::Image), None);

        std::fs::write(&shot, png(120, 40)).unwrap();
        let later = std::fs::metadata(&shot).unwrap().modified().unwrap();
        let later = later + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&shot).unwrap();
        file.set_modified(later).unwrap();
        assert_eq!(size(files.read(&shot, MediaKind::Image)), (120, 40));

        let icon = folder.path().join("icon.svg");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="30" height="20" fill="green"/></svg>"#;
        std::fs::write(&icon, svg).unwrap();
        assert!(read(&icon, MediaKind::Image).is_ok());
        assert!(read(&folder.path().join("missing.png"), MediaKind::Image).is_err());
    }

    #[test]
    fn a_path_under_the_users_folder_is_made_whole() {
        let home = Path::new("/home/demo");
        assert_eq!(whole("~/a.png", Some(home)), Path::new("/home/demo/a.png"));
        assert_eq!(whole("/tmp/a.png", Some(home)), Path::new("/tmp/a.png"));
    }
}
