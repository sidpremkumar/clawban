//! Ports that touch nothing and remember what they were asked, for tests, demos and the workbench.

mod linear;
mod lookups;
mod outside;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use clawban_domain::agent_runtime::RuntimeRegistry;
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, Span, SystemClock, Timestamp};
use clawban_integrations::linear::dates::UTC;

use super::{
    AgentCli, AtOnce, CanvasPicture, CanvasRenderer, CliRegistration, CliStatus, DrawnCanvas,
    Later, Notification, Notifier, Openable, Opener, Outside, PortError, Ports, Secrets, Sound,
    SoundPlayer, Work,
};

pub use crate::outbound::fakes::FakeHands;
pub use linear::SampleLinear;
pub use lookups::{FakeGrafana, FakeLookups, Meanwhile};
pub use outside::{Doing, Quiet};

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A mistake in Clawban's own code: something panics, once.
#[derive(Debug, Default)]
pub struct Bug(Mutex<Option<&'static str>>);

impl Bug {
    /// It waits for the next thing done that begins with `at`.
    pub fn plant(&self, at: &'static str) {
        *lock(&self.0) = Some(at);
    }

    pub(crate) fn strike(&self, doing: &str) {
        let mut planted = lock(&self.0);
        let is_here = planted.is_some_and(|at| doing.starts_with(at));
        let _ = planted.take_if(|_| is_here);
        drop(planted);
        assert!(!is_here, "a planted bug, at: {doing}");
    }
}

/// Keeps the work until it is told to do it.
#[derive(Default)]
pub struct HeldBack {
    work: Mutex<Vec<Work>>,
}

impl HeldBack {
    /// Does all there is, and says how much that was.
    pub fn catch_up(&self) -> usize {
        let work = std::mem::take(&mut *lock(&self.work));
        let done = work.len();
        work.into_iter().for_each(|work| work());
        done
    }
}

impl Later for HeldBack {
    fn run(&self, work: Work) {
        lock(&self.work).push(work);
    }
}

/// A clock that stands still until it is moved.
#[derive(Debug)]
pub struct FakeClock {
    now: Mutex<Timestamp>,
    start: Instant,
    passed: Mutex<Duration>,
    /// Strikes at "now".
    pub bug: Bug,
}

impl FakeClock {
    pub fn at(now: Timestamp) -> Self {
        Self {
            now: Mutex::new(now),
            start: SystemClock.instant(),
            passed: Mutex::default(),
            bug: Bug::default(),
        }
    }

    pub fn advance(&self, by: Span) {
        let mut now = lock(&self.now);
        *now = *now + by;
        *lock(&self.passed) += Duration::from_secs(u64::try_from(by.as_seconds()).unwrap_or(0));
    }

    /// The same, for less than a second.
    pub fn pass(&self, by: Duration) {
        let mut now = lock(&self.now);
        let millis = i64::try_from(by.as_millis()).unwrap_or(i64::MAX);
        *now = Timestamp::from_unix_millis(now.unix_millis().saturating_add(millis));
        *lock(&self.passed) += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        self.bug.strike("now");
        let millis = u64::try_from(lock(&self.now).unix_millis()).unwrap_or_default();
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn instant(&self) -> Instant {
        self.start + *lock(&self.passed)
    }
}

/// Secrets that were put in by hand.
#[derive(Default)]
pub struct FakeSecrets {
    all: Mutex<Vec<(SecretKey, String)>>,
    broken: Mutex<Option<PortError>>,
    /// Strikes at "read".
    pub bug: Bug,
}

impl FakeSecrets {
    /// From now on they can't be read, and this is why.
    pub fn fail(&self, why: &str) {
        *lock(&self.broken) = Some(PortError(why.to_owned()));
    }

    pub fn set(&self, key: SecretKey, value: &str) {
        let mut all = lock(&self.all);
        all.retain(|(k, _)| *k != key);
        all.push((key, value.to_owned()));
    }
}

impl SecretSource for FakeSecrets {
    fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
        if lock(&self.broken).is_some() {
            return None;
        }
        let all = lock(&self.all);
        let found = all.iter().find(|(k, _)| *k == key);
        found.map(|(_, value)| Redacted::new(value.clone()))
    }
}

impl Secrets for FakeSecrets {
    fn read(&self, key: SecretKey) -> Result<Option<Redacted<String>>, PortError> {
        self.bug.strike("read");
        let broken = lock(&self.broken).clone();
        broken.map_or_else(|| Ok(self.get(key)), Err)
    }

    fn save(&self, key: SecretKey, value: Option<&Redacted<String>>) -> Result<(), PortError> {
        self.read(key)?;
        lock(&self.all).retain(|(k, _)| *k != key);
        if let Some(value) = value {
            self.set(key, value.expose());
        }
        Ok(())
    }
}

/// What is on show and what the badge says.
#[derive(Debug, Default)]
pub struct FakeNotifier {
    posted: Mutex<Vec<Notification>>,
    badge: Mutex<usize>,
}

impl FakeNotifier {
    pub fn posted(&self) -> Vec<Notification> {
        lock(&self.posted).clone()
    }

    pub fn badge(&self) -> usize {
        *lock(&self.badge)
    }
}

impl Notifier for FakeNotifier {
    fn post(&self, notification: &Notification) -> Result<(), PortError> {
        let mut posted = lock(&self.posted);
        posted.retain(|n| n.id != notification.id);
        posted.push(notification.clone());
        Ok(())
    }

    fn clear(&self, ids: &[String]) {
        lock(&self.posted).retain(|n| !ids.contains(&n.id));
    }

    fn set_badge(&self, count: usize) {
        *lock(&self.badge) = count;
    }
}

/// The sounds that were asked for.
#[derive(Debug, Default)]
pub struct FakeSounds(Mutex<Vec<Sound>>);

impl FakeSounds {
    pub fn played(&self) -> Vec<Sound> {
        lock(&self.0).clone()
    }
}

impl SoundPlayer for FakeSounds {
    fn play(&self, sound: Sound) {
        lock(&self.0).push(sound);
    }
}

/// What was opened. No app is installed unless `apps` names it.
#[derive(Debug, Default)]
pub struct FakeOpener {
    pub apps: Vec<String>,
    opened: Mutex<Vec<Openable>>,
    /// Strikes at "open".
    pub bug: Bug,
}

impl FakeOpener {
    pub fn opened(&self) -> Vec<Openable> {
        lock(&self.opened).clone()
    }
}

impl Opener for FakeOpener {
    fn open(&self, what: &Openable) -> Result<(), PortError> {
        self.bug.strike("open");
        lock(&self.opened).push(what.clone());
        Ok(())
    }

    fn has_app(&self, bundle_id: &str) -> bool {
        self.apps.iter().any(|a| a == bundle_id)
    }
}

/// Draws every canvas as the same few bytes, 400 CSS pixels high, unless told to fail.
#[derive(Debug, Default)]
pub struct FakeCanvasRenderer {
    pub failure: Option<PortError>,
    /// Every page is taller than what is drawn.
    pub is_cut_off: bool,
    drawn: Mutex<Vec<CanvasPicture>>,
}

impl FakeCanvasRenderer {
    /// How every PNG file starts.
    pub const PNG: &'static [u8] = b"\x89PNG\r\n\x1a\n";

    pub fn drawn(&self) -> Vec<CanvasPicture> {
        lock(&self.drawn).clone()
    }
}

impl CanvasRenderer for FakeCanvasRenderer {
    fn png(&self, picture: &CanvasPicture) -> Result<DrawnCanvas, PortError> {
        lock(&self.drawn).push(picture.clone());
        match &self.failure {
            Some(failure) => Err(failure.clone()),
            None => Ok(DrawnCanvas {
                png: Self::PNG.to_vec(),
                width: picture.width,
                height: 400,
                pixel_width: picture.width * picture.scale,
                pixel_height: 400 * picture.scale,
                truncated: self.is_cut_off,
            }),
        }
    }
}

/// Agent CLIs that are installed as long as they have a status here.
#[derive(Debug, Default)]
pub struct FakeClis(Mutex<BTreeMap<AgentCli, CliStatus>>);

impl FakeClis {
    pub fn installed(clis: &[AgentCli]) -> Self {
        let all = clis.iter().map(|c| (*c, CliStatus::NotRegistered));
        Self(Mutex::new(all.collect()))
    }

    fn change(&self, cli: AgentCli, to: CliStatus) -> Result<(), PortError> {
        let mut all = lock(&self.0);
        let status = all.get_mut(&cli);
        *status.ok_or_else(|| PortError(format!("{cli:?} isn't installed")))? = to;
        Ok(())
    }
}

impl CliRegistration for FakeClis {
    fn status(&self, cli: AgentCli) -> Result<CliStatus, PortError> {
        let status = lock(&self.0).get(&cli).copied();
        Ok(status.unwrap_or(CliStatus::NotInstalled))
    }

    fn register(&self, cli: AgentCli) -> Result<(), PortError> {
        self.change(cli, CliStatus::Registered)
    }

    fn unregister(&self, cli: AgentCli) -> Result<(), PortError> {
        self.change(cli, CliStatus::NotRegistered)
    }
}

/// Every fake, kept so a test can look at them after they went into [`Ports`].
#[derive(Clone)]
pub struct Fakes {
    pub clock: Arc<FakeClock>,
    pub secrets: Arc<FakeSecrets>,
    pub notifier: Arc<FakeNotifier>,
    pub sounds: Arc<FakeSounds>,
    pub opener: Arc<FakeOpener>,
    pub runtimes: RuntimeRegistry,
    pub canvases: Arc<FakeCanvasRenderer>,
    pub clis: Arc<FakeClis>,
    pub outside: Option<Arc<dyn Outside>>,
    pub lookups: Arc<FakeLookups>,
    pub later: Arc<dyn Later>,
}

impl Fakes {
    pub fn at(now: Timestamp) -> Self {
        Self {
            clock: Arc::new(FakeClock::at(now)),
            secrets: Arc::default(),
            notifier: Arc::default(),
            sounds: Arc::default(),
            opener: Arc::default(),
            runtimes: RuntimeRegistry::default(),
            canvases: Arc::default(),
            clis: Arc::default(),
            outside: None,
            lookups: Arc::new(FakeLookups::sample()),
            later: Arc::new(AtOnce),
        }
    }

    /// The ports, in UTC.
    pub fn ports(&self) -> Ports {
        Ports {
            clock: self.clock.clone(),
            zone: Arc::new(UTC),
            secrets: self.secrets.clone(),
            notifier: self.notifier.clone(),
            sounds: self.sounds.clone(),
            opener: self.opener.clone(),
            runtimes: self.runtimes.clone(),
            canvases: self.canvases.clone(),
            clis: self.clis.clone(),
            tokens: None,
            outside: self.outside.clone(),
            lookups: self.lookups.clone(),
            later: self.later.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::CanvasTheme;

    const T0: Timestamp = Timestamp::from_unix(1_000_000);

    #[test]
    fn the_clock_moves_only_when_told() {
        let clock = FakeClock::at(T0);
        assert_eq!(Timestamp::from(clock.now()), T0);
        clock.advance(Span::minutes(5));
        assert_eq!(Timestamp::from(clock.now()), T0 + Span::minutes(5));
    }

    #[test]
    fn a_notification_is_replaced_and_cleared_by_its_id() {
        let fakes = Fakes::at(T0);
        let ports = fakes.ports();
        let note = |id: &str, body: &str| Notification {
            id: id.to_owned(),
            title: "Trailhead".to_owned(),
            body: body.to_owned(),
            target: None,
            card: None,
            sound: false,
        };
        for (id, body) in [("a", "one"), ("b", "two"), ("a", "three")] {
            ports.notifier.post(&note(id, body)).unwrap();
        }
        let bodies: Vec<_> = fakes
            .notifier
            .posted()
            .into_iter()
            .map(|n| n.body)
            .collect();
        assert_eq!(bodies, ["two", "three"]);
        ports.notifier.clear(&["b".to_owned()]);
        ports.notifier.set_badge(3);
        assert_eq!(
            (fakes.notifier.posted().len(), fakes.notifier.badge()),
            (1, 3)
        );
    }

    #[test]
    fn a_cli_is_registered_only_when_it_is_installed() {
        let clis = FakeClis::installed(&[AgentCli::Claude]);
        assert_eq!(clis.status(AgentCli::Claude), Ok(CliStatus::NotRegistered));
        clis.register(AgentCli::Claude).unwrap();
        assert_eq!(clis.status(AgentCli::Claude), Ok(CliStatus::Registered));
        clis.unregister(AgentCli::Claude).unwrap();
        assert_eq!(clis.status(AgentCli::Claude), Ok(CliStatus::NotRegistered));
        assert_eq!(clis.status(AgentCli::Codex), Ok(CliStatus::NotInstalled));
        clis.register(AgentCli::Codex).unwrap_err();
    }

    #[test]
    fn pictures_links_sounds_and_secrets_are_remembered() {
        let fakes = Fakes::at(T0);
        let ports = fakes.ports();
        let picture = CanvasPicture {
            canvas: "abc".into(),
            html: "<p>hi</p>".to_owned(),
            board_json: "{}".to_owned(),
            queries: BTreeMap::new(),
            width: 800,
            scale: 2,
            theme: CanvasTheme::Light,
            selector: None,
        };
        assert_eq!(
            ports.canvases.png(&picture).unwrap().png,
            FakeCanvasRenderer::PNG
        );
        assert_eq!(fakes.canvases.drawn(), [picture]);
        let link = Openable::Url("https://example.com".to_owned());
        ports.opener.open(&link).unwrap();
        assert_eq!(fakes.opener.opened(), [link]);
        assert!(!ports.opener.has_app("com.example.app"));
        ports.sounds.play(Sound::Finished);
        assert_eq!(fakes.sounds.played(), [Sound::Finished]);
        assert!(ports.secrets.get(SecretKey::GrafanaToken).is_none());
        fakes.secrets.set(SecretKey::GrafanaToken, "glsa_example");
        let secret = ports.secrets.get(SecretKey::GrafanaToken).unwrap();
        assert_eq!(secret.expose(), "glsa_example");
    }
}
