//! The traits through which the engine reaches the outside world. Each has a fake in [`fakes`].

pub mod fakes;
mod later;
mod lookups;
mod outside;
mod this_mac;

pub use later::{AtOnce, Later, OnThread, Work};
pub use lookups::{Lookups, PictureError, T3Transcripts};
pub use outside::Outside;
pub use this_mac::{ThisMac, ThisMacParts};

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeRegistry;
use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::{BoardId, CanvasId, CardId, MissionId};
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::Clock;
use clawban_integrations::linear::dates::LocalTime;
use clawban_store::secrets::SecretFile;

use crate::tokens::Tokens;

/// What the engine needs from outside. There are no globals: whoever makes an engine passes these in.
#[derive(Clone)]
pub struct Ports {
    pub clock: Arc<dyn Clock>,
    /// The user's time zone.
    pub zone: Arc<dyn LocalTime>,
    pub secrets: Arc<dyn Secrets>,
    pub notifier: Arc<dyn Notifier>,
    pub sounds: Arc<dyn SoundPlayer>,
    pub opener: Arc<dyn Opener>,
    /// The runtimes this build knows. Whether Rex may be used comes from the settings.
    pub runtimes: RuntimeRegistry,
    pub canvases: Arc<dyn CanvasRenderer>,
    pub clis: Arc<dyn CliRegistration>,
    /// The tokens for T3's server and for agents in Rex. Everybody who needs them shares these.
    pub tokens: Option<Arc<Tokens>>,
    /// What the services look at and act on. Without it, as in a demo, they only look after the engine's own files.
    pub outside: Option<Arc<dyn Outside>>,
    /// Lists to choose from. The screens and the tools share it.
    pub lookups: Arc<dyn Lookups>,
    /// Reads the canvases' pages.
    pub later: Arc<dyn Later>,
}

/// The user's keys. [`SecretSource::get`] can't say that they can't be read; [`Self::read`] does.
pub trait Secrets: SecretSource + Send + Sync {
    /// The key, or `None` when the user hasn't set it.
    fn read(&self, key: SecretKey) -> Result<Option<Redacted<String>>, PortError>;
    /// Keeps a key, or forgets it with `None`. Keys that can't be read are never replaced.
    fn save(&self, key: SecretKey, value: Option<&Redacted<String>>) -> Result<(), PortError>;
}

impl Secrets for SecretFile {
    fn read(&self, key: SecretKey) -> Result<Option<Redacted<String>>, PortError> {
        Self::read(self, key).map_err(|why| PortError(why.to_string()))
    }

    fn save(&self, key: SecretKey, value: Option<&Redacted<String>>) -> Result<(), PortError> {
        let saved = match value {
            Some(value) => self.set(key, value),
            None => self.remove(key),
        };
        saved.map_err(|why| PortError(why.to_string()))
    }
}

/// Something outside failed; its own words, fit to show the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PortError(pub String);

/// Where a click on a notification goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Board(BoardId),
    Inbox(BoardId),
    Card(CardId),
    Mission(MissionId),
}

impl Target {
    /// The link the click follows.
    pub const fn link(self) -> DeepLink {
        match self {
            // The board's captain is who speaks for it.
            Self::Board(id) => DeepLink::Captain(id),
            Self::Inbox(id) => DeepLink::Inbox(id),
            Self::Card(id) => DeepLink::Card(id),
            Self::Mission(id) => DeepLink::Mission(id),
        }
    }
}

/// A notification for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// Posting another one with the same id replaces it.
    pub id: String,
    pub title: String,
    pub body: String,
    pub target: Option<Target>,
    /// The card to point at after the click, when `target` opens something else.
    pub card: Option<CardId>,
    pub sound: bool,
}

/// Shows notifications and the app's badge.
pub trait Notifier: Send + Sync {
    fn post(&self, notification: &Notification) -> Result<(), PortError>;
    /// Takes back notifications that no longer matter.
    fn clear(&self, ids: &[String]);
    /// The number on the app's icon; 0 takes it away.
    fn set_badge(&self, count: usize);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// An agent finished.
    Finished,
    /// Something waits on the user.
    NeedsYou,
    /// What the user tried can't be done.
    Refused,
}

/// Plays Clawban's sounds.
pub trait SoundPlayer: Send + Sync {
    fn play(&self, sound: Sound);
}

/// What can be opened outside Clawban.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Openable {
    /// In the browser, or in whatever app takes such links.
    Url(String),
    File(PathBuf),
    /// Selects the file in the file manager.
    Reveal(PathBuf),
    /// An app, by its bundle id, with a link to open in it.
    App {
        bundle_id: String,
        url: Option<String>,
    },
}

/// Opens links, files and apps.
pub trait Opener: Send + Sync {
    fn open(&self, what: &Openable) -> Result<(), PortError>;
    /// Whether an app with this bundle id is on the machine.
    fn has_app(&self, bundle_id: &str) -> bool;
}

/// The colours a canvas is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasTheme {
    /// The app's.
    #[default]
    App,
    Light,
    /// The app's when that is a dark one.
    Dark,
}

/// A canvas to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasPicture {
    pub canvas: CanvasId,
    /// The page as it was published.
    pub html: String,
    /// What the page reads as `clawban.board`:
    /// [`CanvasBoardData::json`](clawban_domain::board::canvas_data::CanvasBoardData::json).
    pub board_json: String,
    /// What the page may ask Grafana, by name: [`Lookups::grafana_run`].
    pub queries: BTreeMap<String, CanvasQuery>,
    /// In CSS pixels, which the page is laid out at. The height is the page's own, up to [`Self::MAX_HEIGHT`].
    pub width: u32,
    /// Pixels of the picture for each CSS pixel.
    pub scale: u32,
    pub theme: CanvasTheme,
    /// Draws only the first element this CSS selector matches.
    pub selector: Option<String>,
}

impl CanvasPicture {
    /// A page is cut off below this many CSS pixels.
    pub const MAX_HEIGHT: u32 = 10_000;
}

/// A canvas as a picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnCanvas {
    pub png: Vec<u8>,
    /// In CSS pixels.
    pub width: u32,
    pub height: u32,
    /// In pixels of the PNG.
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// The page was taller than [`CanvasPicture::MAX_HEIGHT`], so its bottom is missing.
    pub truncated: bool,
}

/// Draws a canvas's page as a picture. It takes a web view, so the app brings it.
pub trait CanvasRenderer: Send + Sync {
    /// The page as a PNG, once its queries have answered. Blocks until it is drawn.
    fn png(&self, picture: &CanvasPicture) -> Result<DrawnCanvas, PortError>;
}

/// An agent CLI that can be told about Clawban's MCP server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AgentCli {
    Claude,
    Codex,
    Agy,
}

impl AgentCli {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Agy];

    /// What the user calls it. T3 Code reads Claude Code's settings.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "T3 Code / Claude Code",
            Self::Codex => "Codex",
            Self::Agy => "Antigravity (agy)",
        }
    }
}

/// Whether an agent CLI knows Clawban's MCP server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliStatus {
    /// The CLI isn't on this machine.
    NotInstalled,
    NotRegistered,
    /// It points at another copy of the bridge, or at one that moved.
    Outdated,
    Registered,
}

/// Registers the MCP bridge with agent CLIs. The calls run those CLIs, so make them off the UI thread.
pub trait CliRegistration: Send + Sync {
    fn status(&self, cli: AgentCli) -> Result<CliStatus, PortError>;
    fn register(&self, cli: AgentCli) -> Result<(), PortError>;
    fn unregister(&self, cli: AgentCli) -> Result<(), PortError>;
}
