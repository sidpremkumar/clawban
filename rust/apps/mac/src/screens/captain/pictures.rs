//! What messages show of things outside them: pull requests, pictures and videos.
//! A thread of its own reads and decodes the files; what is asked for the first time is on its way.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime};

use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::pr::PrDetails;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_engine::query::View;
use clawban_engine::services::{Care, Patient};
use clawban_kit::chat::{Lookup, MediaState, PullRequestMark};
use clawban_kit::markdown::{Media, MediaKind, Source};
use rune::image::{ImageLimits, raster_rgba_contain, svg_rgba};
use rune::{AppHandle, Pixels};

use crate::platform::video;
use crate::screens::board::face::pr_state;
use crate::shell::state::AppState;

/// The most pixels a side is kept with. A picture in a chat is 640 points wide at most.
const SIDE: u32 = 1600;

const CANT_SHOW: &str = "can't be shown";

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
fn read(path: &Path, kind: MediaKind) -> Result<Found, String> {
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
    let (width, height, rgba) = decoded.map_err(|_| CANT_SHOW.to_owned())?;
    Ok(Picture {
        size: (width, height),
        rgba,
    })
}

/// What was in a file, and when it was written.
#[derive(Clone, Debug, PartialEq)]
pub struct Looked {
    written: Option<SystemTime>,
    pub read: Result<Found, String>,
}

fn written(path: &Path) -> Option<SystemTime> {
    let file = std::fs::metadata(path);
    file.and_then(|file| file.modified()).ok()
}

/// Reads a file, unless it is still the one written at `known`. Blocks.
pub fn look(path: &Path, kind: MediaKind, known: Option<SystemTime>) -> Option<Looked> {
    let written = written(path);
    if written.is_some() && written == known {
        return None;
    }
    let read = read(path, kind);
    Some(Looked { written, read })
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

/// How many pictures and videos' stills are held decoded, about 10 MB each at most. The Swift app holds 40 too.
const HELD: usize = 40;

/// A file to look at.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    location: String,
    kind: MediaKind,
    /// When it was written, if what was read then is still here: it is read again only when it changed.
    known: Option<SystemTime>,
}

/// Answers what is asked for until nobody can ask any more. A file that `look` panics over can't be shown, like any other
/// that doesn't decode: it is looked at again when it changed. The next one is read as ever.
fn answer(
    asked: &Receiver<Asked>,
    home: &Path,
    mut patient: Patient,
    look: impl Fn(&Path, MediaKind, Option<SystemTime>) -> Option<Looked>,
    mut hear: impl FnMut(String, Looked),
) {
    for Asked {
        location,
        kind,
        known,
    } in asked
    {
        let path = whole(&location, Some(home));
        let looked = patient.serve(|| look(&path, kind, known));
        let looked = looked.unwrap_or_else(|_| {
            Some(Looked {
                written: written(&path),
                read: Err(CANT_SHOW.to_owned()),
            })
        });
        if let Some(looked) = looked {
            hear(location, looked);
        }
    }
}

/// What is known of a file.
struct Known {
    state: MediaState,
    written: Option<SystemTime>,
    /// Its pixels were let go of. The rest stays, so that it keeps its room.
    is_let_go: bool,
}

const fn has_pixels(state: &MediaState) -> bool {
    matches!(
        state,
        MediaState::Ready { .. }
            | MediaState::Video {
                poster: Some(_),
                ..
            }
    )
}

fn without_pixels(state: &mut MediaState) {
    match state {
        MediaState::Ready { size, .. } => *state = MediaState::Loading { size: Some(*size) },
        MediaState::Video { poster, .. } => *poster = None,
        MediaState::Loading { .. } | MediaState::Unavailable(_) => {}
    }
}

/// The files the chats name. Of those read, the [`HELD`] that came on screen last keep their pixels. One that is built
/// is read while there is room; one that comes on screen is read in any case, and takes the oldest one's place. So
/// building a chat with more of them than fit never makes them push each other out for ever.
#[derive(Default)]
pub struct Pictures {
    files: HashMap<String, Known>,
    /// Those whose pixels are here, the last one on screen at the end.
    held: Vec<String>,
    /// The files each chat names. What no chat names is forgotten.
    named: RefCell<HashMap<ThreadId, HashMap<String, MediaKind>>>,
    /// On their way for the first time, or again after they were let go.
    asked: RefCell<HashSet<String>>,
    reader: Option<Sender<Asked>>,
    /// The pull requests messages may name, by address.
    pulls: HashMap<String, PullRequestMark>,
    /// Another one whenever something new was found, so that a message knows to be drawn again.
    pub version: u64,
}

impl Pictures {
    /// Starts the thread that reads. Without one every picture stays on its way. `care` writes down what panics.
    pub fn start(&mut self, handle: AppHandle<AppState>, home: PathBuf, care: &Arc<Care>) {
        if self.reader.is_some() {
            return;
        }
        let (send, asked) = channel::<Asked>();
        let patient = care.of("chat-pictures", Duration::ZERO);
        let read = move || {
            answer(&asked, &home, patient, look, |location, looked| {
                handle.update(move |app: &mut AppState, _| {
                    app.chats_mut().hear_picture(location, looked);
                });
            });
        };
        let started = thread::Builder::new()
            .name("chat-pictures".to_owned())
            .spawn(read);
        self.reader = started.is_ok().then_some(send);
    }

    /// Has a test read the files instead: it is told the location of each that is asked for.
    #[cfg(test)]
    pub fn read_by_test(&mut self) -> impl Fn() -> Vec<String> + use<> {
        let (send, asked) = channel();
        self.reader = Some(send);
        move || {
            asked
                .try_iter()
                .map(|asked: Asked| asked.location)
                .collect()
        }
    }

    pub fn hear(&mut self, location: String, looked: Looked) {
        self.asked.get_mut().remove(&location);
        self.held.retain(|held| *held != location);
        // Its chat may be gone by now.
        if !self.is_named(&location) {
            self.files.remove(&location);
            return;
        }
        let state = match looked.read {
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
        if has_pixels(&state) {
            if self.held.len() >= HELD {
                let oldest = self.held.remove(0);
                if let Some(file) = self.files.get_mut(&oldest) {
                    without_pixels(&mut file.state);
                    file.is_let_go = true;
                }
            }
            self.held.push(location.clone());
        }
        let known = Known {
            state,
            written: looked.written,
            is_let_go: false,
        };
        self.files.insert(location, known);
        self.version += 1;
    }

    fn is_named(&self, location: &str) -> bool {
        let named = self.named.borrow();
        named.values().any(|files| files.contains_key(location))
    }

    /// It came on screen: reads it unless it is here, and lets go of it after those that didn't.
    pub fn see(&mut self, media: &Media) {
        let location = media.source.location();
        if let Some(at) = self.held.iter().position(|held| held == location) {
            let seen = self.held.remove(at);
            self.held.push(seen);
        } else if matches!(media.source, Source::Local(_)) && self.is_wanted(location) {
            self.ask(location, media.kind);
        }
    }

    /// Whether it wasn't read yet, or was let go of.
    fn is_wanted(&self, location: &str) -> bool {
        self.files.get(location).is_none_or(|file| file.is_let_go)
    }

    fn ask(&self, location: &str, kind: MediaKind) {
        if let Some(reader) = &self.reader
            && self.asked.borrow_mut().insert(location.to_owned())
        {
            let _ = reader.send(Asked {
                location: location.to_owned(),
                kind,
                known: None,
            });
        }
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

    /// Looks whether the files that a chat names changed since they were read. One that was let go of is read when it
    /// comes on screen.
    pub fn look_again(&self, thread: &ThreadId) {
        let named = self.named.borrow();
        let (Some(reader), Some(named)) = (&self.reader, named.get(thread)) else {
            return;
        };
        for (location, kind) in named {
            if let Some(file) = self.files.get(location).filter(|file| !file.is_let_go) {
                let _ = reader.send(Asked {
                    location: location.clone(),
                    kind: *kind,
                    known: file.written,
                });
            }
        }
    }

    /// A chat was let go of, and what only it names goes with it.
    pub fn forget(&mut self, thread: &ThreadId) {
        let gone = self.named.get_mut().remove(thread).unwrap_or_default();
        for location in gone.into_keys() {
            if self.is_named(&location) {
                continue;
            }
            self.files.remove(&location);
            self.asked.get_mut().remove(&location);
            self.held.retain(|held| *held != location);
        }
    }

    /// The same for the messages of one chat.
    pub const fn in_chat<'a>(&'a self, thread: &'a ThreadId) -> InChat<'a> {
        InChat {
            pictures: self,
            thread,
        }
    }
}

/// What the messages of a chat ask.
#[derive(Clone, Copy)]
pub struct InChat<'a> {
    pictures: &'a Pictures,
    thread: &'a ThreadId,
}

impl InChat<'_> {
    fn name(&self, media: &Media) {
        let mut named = self.pictures.named.borrow_mut();
        let location = media.source.location();
        let files = named.get(self.thread);
        if files.is_none_or(|files| !files.contains_key(location)) {
            let files = named.entry(self.thread.clone()).or_default();
            files.insert(location.to_owned(), media.kind);
        }
    }
}

impl Lookup for InChat<'_> {
    fn pull_request(&self, url: &str) -> Option<PullRequestMark> {
        self.pictures.pulls.get(&address(url)).cloned()
    }

    fn media(&self, media: &Media) -> MediaState {
        let all = self.pictures;
        let location = media.source.location();
        if matches!(media.source, Source::Local(_)) {
            self.name(media);
            let taken = all.held.len() + all.asked.borrow().len();
            if taken < HELD && all.is_wanted(location) {
                all.ask(location, media.kind);
            }
        }
        if let Some(file) = all.files.get(location) {
            return file.state.clone();
        }
        match (&media.source, media.kind) {
            (Source::Local(_), MediaKind::Image) => MediaState::Loading { size: None },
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
    use crate::testing::{care_in_a_folder, services_log};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let pixels = vec![120_u8; (width * height * 4) as usize];
        rune::ClipboardImage::from_rgba(width, height, &pixels)
            .expect("a picture")
            .png()
            .to_vec()
    }

    fn size(looked: &Looked) -> (u32, u32) {
        match &looked.read {
            Ok(Found::Picture(picture)) => picture.size,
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
        let first = look(&shot, MediaKind::Image, None).unwrap();
        assert_eq!(size(&first), (64, 32));
        assert_eq!(look(&shot, MediaKind::Image, first.written), None);

        std::fs::write(&shot, png(120, 40)).unwrap();
        let later = std::fs::metadata(&shot).unwrap().modified().unwrap();
        let later = later + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&shot).unwrap();
        file.set_modified(later).unwrap();
        let second = look(&shot, MediaKind::Image, first.written).unwrap();
        assert_eq!(size(&second), (120, 40));

        let icon = folder.path().join("icon.svg");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="30" height="20" fill="green"/></svg>"#;
        std::fs::write(&icon, svg).unwrap();
        assert!(read(&icon, MediaKind::Image).is_ok());
        assert!(read(&folder.path().join("missing.png"), MediaKind::Image).is_err());
    }

    #[test]
    fn a_picture_whose_decoding_panics_cant_be_shown_and_the_next_one_is_read() {
        let (folder, care) = care_in_a_folder();
        let names = [
            "bad-1.png",
            "bad-2.png",
            "bad-3.png",
            "bad-4.png",
            "good.png",
        ];
        let (send, asked) = channel();
        for name in names {
            std::fs::write(folder.path().join(name), png(4, 2)).unwrap();
            let asked = Asked {
                location: format!("~/{name}"),
                kind: MediaKind::Image,
                known: None,
            };
            send.send(asked).unwrap();
        }
        drop(send);
        let mut heard = Vec::new();
        let picky = |path: &Path, kind, known| {
            assert!(path.ends_with("good.png"), "a broken picture");
            look(path, kind, known)
        };
        let patient = care.of("chat-pictures", Duration::ZERO);
        answer(&asked, folder.path(), patient, picky, |location, looked| {
            heard.push((location, looked));
        });
        assert_eq!(heard.len(), names.len(), "each is answered");
        let (good, bad) = heard.split_last().unwrap();
        for (location, looked) in bad {
            assert_eq!(looked.read, Err("can't be shown".to_owned()), "{location}");
            assert!(looked.written.is_some(), "not read again until it changes");
        }
        assert_eq!((good.0.as_str(), size(&good.1)), ("~/good.png", (4, 2)));
        let log = services_log(&folder);
        assert_eq!(log.len(), 4, "{log:?}");
        assert!(log[0].ends_with("chat-pictures panicked and goes on: a broken picture"));
        assert!(care.troubles().is_empty(), "it goes on");
    }

    #[test]
    fn a_path_under_the_users_folder_is_made_whole() {
        let home = Path::new("/home/demo");
        assert_eq!(whole("~/a.png", Some(home)), Path::new("/home/demo/a.png"));
        assert_eq!(whole("/tmp/a.png", Some(home)), Path::new("/tmp/a.png"));
    }

    /// Pictures whose reader is this test: what is asked waits here until it is answered.
    struct Desk {
        pictures: Pictures,
        asked: Receiver<Asked>,
    }

    fn shot(at: usize) -> Media {
        Media {
            kind: MediaKind::Image,
            alt: String::new(),
            source: Source::Local(format!("/shots/{at}.png")),
        }
    }

    fn thread(name: &str) -> ThreadId {
        ThreadId::new(name)
    }

    impl Desk {
        fn new() -> Self {
            let (send, asked) = channel();
            let pictures = Pictures {
                reader: Some(send),
                ..Pictures::default()
            };
            Self { pictures, asked }
        }

        fn waiting(&self) -> Vec<String> {
            let mut asked: Vec<_> = self.asked.try_iter().map(|asked| asked.location).collect();
            asked.sort();
            asked
        }

        /// Reads all that was asked, each a small picture. How many there were.
        fn answer(&mut self) -> usize {
            let asked: Vec<_> = self.asked.try_iter().collect();
            for asked in &asked {
                let read = decode(&png(4, 2), false).map(Found::Picture);
                let written = Some(SystemTime::UNIX_EPOCH);
                let looked = Looked { written, read };
                self.pictures.hear(asked.location.clone(), looked);
            }
            asked.len()
        }

        fn state(&self, of: &ThreadId, at: usize) -> MediaState {
            self.pictures.in_chat(of).media(&shot(at))
        }

        fn shows(&self, of: &ThreadId, at: usize) -> bool {
            matches!(self.state(of, at), MediaState::Ready { .. })
        }

        /// How many have their pixels here, counted from what is kept of each.
        fn decoded(&self) -> usize {
            let files = self.pictures.files.values();
            let decoded = files.filter(|file| has_pixels(&file.state)).count();
            assert_eq!(decoded, self.pictures.held.len());
            decoded
        }
    }

    #[test]
    fn of_a_hundred_pictures_the_last_ones_seen_are_held() {
        let (mut desk, chat) = (Desk::new(), thread("a"));
        for at in 0..100 {
            desk.state(&chat, at);
            desk.pictures.see(&shot(at));
            desk.answer();
            assert!(desk.decoded() <= HELD);
        }
        assert_eq!(desk.decoded(), HELD);
        assert!(!desk.shows(&chat, 59) && desk.shows(&chat, 60) && desk.shows(&chat, 99));
        // The oldest comes on screen again, which keeps it, and the next one takes the place after it.
        desk.pictures.see(&shot(60));
        desk.pictures.see(&shot(0));
        desk.answer();
        assert!(desk.shows(&chat, 60) && !desk.shows(&chat, 61));
    }

    #[test]
    fn a_picture_that_was_let_go_keeps_its_room_and_is_read_again_once_seen() {
        let (mut desk, chat) = (Desk::new(), thread("a"));
        for at in 0..=HELD {
            desk.state(&chat, at);
            desk.pictures.see(&shot(at));
            desk.answer();
        }
        let room = Some((4.0, 2.0));
        assert!(matches!(desk.state(&chat, 0), MediaState::Loading { size } if size == room));
        assert_eq!(desk.waiting(), [""; 0], "building it alone reads nothing");
        desk.pictures.see(&shot(0));
        desk.pictures.see(&shot(0));
        assert_eq!(desk.answer(), 1, "asked once");
        assert!(desk.shows(&chat, 0));
    }

    #[test]
    fn a_chat_with_more_pictures_than_fit_comes_to_rest() {
        let (mut desk, chat) = (Desk::new(), thread("a"));
        let build = |desk: &Desk| (0..70).for_each(|at| drop(desk.state(&chat, at)));
        build(&desk);
        for at in 60..70 {
            desk.pictures.see(&shot(at));
        }
        assert_eq!(desk.answer(), HELD + 10);
        // What came in has every message built again.
        build(&desk);
        assert_eq!(desk.waiting(), [""; 0]);
        assert_eq!(desk.decoded(), HELD);
        assert!((60..70).all(|at| desk.shows(&chat, at)));
    }

    #[test]
    fn a_chats_pictures_go_with_it_but_not_those_another_one_names() {
        let (mut desk, a, b) = (Desk::new(), thread("a"), thread("b"));
        for (chat, at) in [(&a, 1), (&a, 2), (&b, 2)] {
            desk.state(chat, at);
        }
        assert_eq!(desk.answer(), 2);
        desk.state(&a, 3);
        desk.pictures.forget(&a);
        assert_eq!(desk.decoded(), 1);
        assert_eq!(desk.pictures.files.len(), 1);
        assert!(desk.pictures.asked.borrow().is_empty());
        assert!(desk.shows(&b, 2));
        // The one that was on its way comes too late.
        assert_eq!(desk.answer(), 1);
        assert_eq!(desk.pictures.files.len(), 1);
        desk.pictures.forget(&b);
        assert!(desk.pictures.files.is_empty() && desk.pictures.held.is_empty());
        assert!(desk.pictures.named.borrow().is_empty());
    }

    #[test]
    fn only_the_files_of_the_chat_that_opens_are_looked_at_again() {
        let (mut desk, a, b) = (Desk::new(), thread("a"), thread("b"));
        desk.state(&a, 1);
        desk.state(&b, 2);
        desk.state(&b, 3);
        desk.answer();
        desk.pictures.look_again(&b);
        let asked: Vec<_> = desk.asked.try_iter().collect();
        assert!(asked.iter().all(|ask| ask.known.is_some()));
        assert_eq!(asked.len(), 2);
        desk.pictures.look_again(&b);
        assert_eq!(desk.waiting(), ["/shots/2.png", "/shots/3.png"]);
        desk.pictures.look_again(&thread("c"));
        assert_eq!(desk.waiting(), [""; 0]);
    }
}
