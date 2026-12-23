//! Self-update through Rune's updater: which feed, what it trusts, and the line the window shows.

mod asked;
mod config;
mod lab;
mod leaving_beta;
pub mod waiting;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use clawban_engine::services::Care;
use rune::task::Queue;
use rune::{AppHandle, QuitReason, Tx, Waker};
use rune_update::engine::UpdateEngine;
use rune_update::feed::ChannelSwitch;
use rune_update::hooks::DefaultHooks;
use rune_update::machine::View;
use rune_update::macos::{MacPlatform, MacUpdateConfig, SupervisorOptions, receipt};
use rune_update::platform::Platform;
use rune_update::service::{Answer, QuitDecision, QuitRequester, Snapshot, Ticket, UpdaterService};
use rune_update::store::{FileUpdateStore, UpdateStore};
use rune_update::transport::UreqTransport;

pub use config::{NoUpdates, Settings, Track};
pub use lab::LabArgs;

use crate::identity::Identity;
use crate::platform;
use crate::repeat::repeat;
use asked::Next;
use leaving_beta::Build;

/// The helper binaries beside the app. An update must not end them: agents talk through the bridge, which is there under
/// two names because their settings hold the one the Swift app used.
fn helpers() -> Vec<String> {
    ["clawban-mcp", "clawban-mcp-bridge", "clawban-rex-hook"]
        .map(String::from)
        .to_vec()
}

/// For the `--apply-update` process, which starts before any configuration is read.
pub fn supervisor_options() -> SupervisorOptions {
    SupervisorOptions {
        excluded_sibling_binaries: helpers(),
        ..SupervisorOptions::default()
    }
}

/// An install that was asked for.
struct Install {
    ticket: Ticket,
    /// Nobody pressed anything: the Mac was idle.
    is_automatic: bool,
    /// The user has work open, so it is tried again later.
    is_put_off: bool,
}

/// The updater as the window sees it.
pub struct Updates {
    settings: Settings,
    service: UpdaterService,
    track: Track,
    is_automatic: bool,
    /// Whether a ready update installs when the Mac is idle or the app quits.
    installs_by_itself: bool,
    install: Option<Install>,
    /// The user asked to restart into an update that isn't ready yet. It happens when it is.
    is_asked_for: bool,
    /// Why the last install didn't happen. Cleared by the next request, and when the updater moves on: it would hide
    /// an update that is ready.
    refused: Option<String>,
    version: String,
    build: Build,
    log: Option<Queue<String>>,
    logged: String,
}

impl Updates {
    pub fn start<S: 'static>(
        exe: PathBuf,
        identity: &Identity,
        lab: &LabArgs,
        handle: &AppHandle<S>,
        poll: fn(&mut S, &mut Tx),
        idle: fn(&mut S, &mut Tx),
        care: &Arc<Care>,
    ) -> Result<Self, NoUpdates> {
        let settings = Settings::of(identity)?;
        let track = Track::from_beta(platform::beta_updates());
        let build = leaving_beta::build_number(&identity.build);
        let feed = settings.feed(track, may_go_back(track, build));
        let mut config = settings.updater(identity, track, platform::automatic_updates());
        let installs_by_itself = platform::installs_updates();
        config.install_on_quit = installs_by_itself;
        if lab.install || lab.log.is_some() {
            config.auto_install_on_ready = lab.install;
            config.initial_delay = std::time::Duration::from_secs(1);
        }
        let store: Arc<dyn UpdateStore> = Arc::new(FileUpdateStore::new(
            receipt::default_updates_dir(&identity.bundle_id).join("updater-store.json"),
        ));
        let engine = Arc::new(UpdateEngine::new(
            config.clone(),
            feed,
            Arc::new(UreqTransport::new()),
            Arc::clone(&store),
        ));
        let on_worker = config.clone();
        let service = UpdaterService::start(
            &config,
            Box::new(move || {
                let mac = MacUpdateConfig::default();
                MacPlatform::with_engine(&exe, on_worker, mac, engine, Arc::new(DefaultHooks))
                    .map(|platform| Arc::new(platform) as Arc<dyn Platform>)
            }),
            Some(store),
            None,
            Some(ask_to_quit(handle.clone(), poll)),
            Some(waker(handle.clone(), poll)),
        );
        let mut updates = Self {
            settings,
            service,
            track,
            is_automatic: config.auto_check,
            installs_by_itself,
            install: None,
            is_asked_for: false,
            refused: None,
            version: identity.version.clone(),
            build,
            log: lab.log_queue(),
            logged: String::new(),
        };
        if let Some(track) = lab.track.filter(|asked| *asked != track) {
            updates.switch(track);
        }
        watch_idle(handle.clone(), idle, care);
        Ok(updates)
    }

    pub fn track(&self) -> Track {
        self.track
    }

    pub fn checks_by_itself(&self) -> bool {
        self.is_automatic
    }

    /// Starts or stops looking for updates by itself. The user can always look.
    pub fn check_by_itself(&mut self, on: bool) {
        self.is_automatic = on;
        platform::set_automatic_updates(on);
        self.service.set_auto_check_enabled(on);
    }

    pub fn installs_by_itself(&self) -> bool {
        self.installs_by_itself
    }

    /// Whether an update that is ready goes in when the Mac is idle or the app quits, or waits to be asked.
    pub fn install_by_itself(&mut self, on: bool) {
        self.installs_by_itself = on;
        platform::set_installs_updates(on);
        self.service.set_install_on_quit(on);
    }

    /// Installs a waiting update if nobody is at the Mac, and nothing would be lost that they left open.
    pub fn look_if_idle(&mut self, has_draft: bool) {
        waiting::look(self, rune::system_idle_time(), has_draft);
    }

    /// Whether the app may end for the update being installed. What the user left open puts off an install that nobody
    /// asked for: someone may have come back since it began.
    pub fn may_restart(&mut self, has_draft: bool) -> bool {
        let Some(install) = &mut self.install else {
            return true;
        };
        install.is_put_off = waiting::is_put_off(install.is_automatic, has_draft);
        !install.is_put_off
    }

    pub fn line(&self) -> String {
        match &self.refused {
            Some(why) => format!("Update refused: {why}"),
            None if self.is_asked_for => {
                format!("{}, then restarting", status_line(self.service.snapshot()))
            }
            None => status_line(self.service.snapshot()),
        }
    }

    pub fn check(&mut self) {
        self.refused = None;
        self.service.check();
    }

    /// Restarts into a ready update, once every window has agreed to quit. One that is still on its way is waited for,
    /// and with none in sight it looks for one first.
    pub fn install(&mut self) {
        self.refused = None;
        match asked::when_asked(&self.service.snapshot().state) {
            Next::Install => self.start_install(false),
            Next::Check => {
                self.service.check();
                self.is_asked_for = true;
            }
            Next::Wait => self.is_asked_for = true,
            Next::Stop => {}
        }
    }

    /// Does the restart that was asked for early, now that the updater has moved on.
    fn install_if_asked(&mut self) {
        if !self.is_asked_for {
            return;
        }
        match asked::while_waiting(&self.service.snapshot().state) {
            Next::Wait => {}
            Next::Install => self.start_install(false),
            Next::Check | Next::Stop => self.is_asked_for = false,
        }
    }

    fn start_install(&mut self, is_automatic: bool) {
        self.is_asked_for = false;
        self.refused = None;
        self.install = Some(Install {
            ticket: self.service.install(),
            is_automatic,
            is_put_off: false,
        });
    }

    pub fn switch(&mut self, track: Track) {
        self.refused = None;
        self.track = track;
        platform::set_beta_updates(track == Track::Beta);
        let switch = may_go_back(track, self.build);
        // `StaticJsonFeed` can't make a feed for another channel itself, so it always gets one.
        let feed = self.settings.feed(track, switch);
        self.service
            .set_feed_channel_with(track.as_str(), switch, Some(feed));
    }

    /// Takes in what the worker did. Call it when the waker fires.
    pub fn poll(&mut self, tx: &mut Tx) {
        let before = self.service.snapshot().state.clone();
        self.service.poll();
        if self.service.snapshot().state != before {
            self.refused = None;
        }
        self.install_if_asked();
        if let Some(install) = &self.install
            && let Some(answer) = self.service.take_answer(install.ticket)
        {
            let is_put_off = install.is_put_off;
            self.install = None;
            if let Answer::Installed(Err(why)) = answer {
                tx.cancel_quit();
                // One that was put off waits on, like before it began.
                self.refused = (!is_put_off).then_some(why);
            }
        }
        if let Some(why) = self.service.take_apply_error() {
            self.refused = Some(why);
        }
        self.write_log();
        if self.service.take_handoff_quit() {
            // The supervisor is waiting for this process to end; it starts the new build.
            tx.quit();
        }
    }

    /// Starts installing a waiting update, if it goes in by itself.
    pub fn quitting(&mut self) {
        self.service.quitting();
    }

    /// Waits until what [`Self::quitting`] started is handed over, which has to be before the process ends.
    pub fn finish_quit(&mut self) {
        self.service.finish_quit();
    }

    fn write_log(&mut self) {
        let Some(log) = &self.log else { return };
        let line = format!("{} {} {}", self.version, self.track.as_str(), self.line());
        if line != self.logged {
            log.send(line.clone()).ok();
            self.logged = line;
        }
    }
}

impl waiting::Waiting for Updates {
    fn is_waiting(&self) -> bool {
        let is_ready = matches!(self.service.snapshot().state, View::Ready(_));
        is_ready && self.install.is_none() && self.refused.is_none()
    }

    fn installs_by_itself(&self) -> bool {
        self.installs_by_itself
    }

    fn install(&mut self) {
        self.start_install(true);
    }
}

/// Runs `idle` in the app now and then while nobody is at the Mac.
fn watch_idle<S: 'static>(handle: AppHandle<S>, idle: fn(&mut S, &mut Tx), care: &Arc<Care>) {
    let look = move || {
        if rune::system_idle_time().is_some_and(|idle| idle >= waiting::IDLE_LIMIT) {
            handle.update(idle);
        }
    };
    if let Err(why) = repeat(care, "watching for an idle Mac", waiting::LOOK_EVERY, look) {
        eprintln!("can't watch for an idle Mac: {why}");
    }
}

/// Whether this copy may move to an older version on `track`. Beta is noted here, so leaving it later is recognised.
fn may_go_back(track: Track, build: Build) -> ChannelSwitch {
    if track == Track::Beta {
        leaving_beta::remember_beta(build);
    }
    leaving_beta::switch(track, build, leaving_beta::last_beta())
}

/// Asks the app to quit for an update, so unsaved work can say no.
fn ask_to_quit<S: 'static>(handle: AppHandle<S>, poll: fn(&mut S, &mut Tx)) -> QuitRequester {
    Arc::new(move |_, reply| {
        let reply = Mutex::new(Some(reply));
        let after = handle.clone();
        handle.request_quit_then(QuitReason::Update, move |agreed| {
            let decision = if agreed {
                QuitDecision::Approved
            } else {
                QuitDecision::Cancelled
            };
            if let Some(reply) = reply.lock().ok().and_then(|mut reply| reply.take()) {
                reply(decision);
            }
            after.update(poll);
        });
    })
}

fn waker<S: 'static>(handle: AppHandle<S>, poll: fn(&mut S, &mut Tx)) -> Waker {
    Arc::new(move || {
        handle.update(poll);
    })
}

fn status_line(snapshot: &Snapshot) -> String {
    match &snapshot.state {
        View::Starting => "Starting".into(),
        View::Disabled => "Updates are off for this copy".into(),
        View::Idle => "Not checked yet".into(),
        View::Checking => "Checking for updates".into(),
        View::UpToDate => "Up to date".into(),
        View::Downloading(version) => match snapshot.progress.and_then(|p| p.fraction()) {
            Some(done) => format!("Downloading {version}: {:.0}%", done * 100.0),
            None => format!("Downloading {version}"),
        },
        View::Ready(version) => format!("Update ready: {version}"),
        View::Installing(version) => format!("Restarting into {version}"),
        View::Installed(version) => format!("{version} is installed: restart to use it"),
        View::DownloadRequired(version) => format!("{version} has to be downloaded by hand"),
        View::Error(why) => format!("Update refused: {why}"),
    }
}

#[cfg(test)]
impl Updates {
    /// A real updater wired to a test `Platform`, with no timers or macOS defaults I/O on startup.
    pub(crate) fn for_test(
        platform: Arc<dyn Platform>,
        track: Track,
        quit: Option<QuitRequester>,
    ) -> Self {
        let identity = crate::identity::tests::lab();
        let settings = Settings::of(&identity).unwrap();
        let mut config = settings.updater(&identity, track, false);
        config.initial_delay = std::time::Duration::from_secs(3600);
        let service = UpdaterService::start(
            &config,
            Box::new(move || Some(platform)),
            None,
            None,
            quit,
            None,
        );
        Self {
            settings,
            service,
            track,
            is_automatic: false,
            installs_by_itself: true,
            install: None,
            is_asked_for: false,
            refused: None,
            version: identity.version,
            build: None,
            log: None,
            logged: String::new(),
        }
    }

    pub(crate) fn wait_until(&mut self, tx: &mut Tx, ready: impl Fn(&View) -> bool) {
        for _ in 0..500 {
            self.poll(tx);
            if ready(&self.service.snapshot().state) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!(
            "timed out waiting for updater; state is {:?}",
            self.service.snapshot().state
        );
    }
}

#[cfg(test)]
mod tests {
    use rune_update::platform::StageStep;
    use rune_update::service::Progress;

    use super::*;

    fn line(state: View, progress: Option<Progress>) -> String {
        status_line(&Snapshot {
            state,
            progress,
            staging: None,
            version: "0.1.1".into(),
            channel: "beta".into(),
        })
    }

    #[test]
    fn the_line_names_the_version_and_how_far_it_is() {
        let half = Progress {
            step: StageStep::Downloading { delta: false },
            downloaded: 5,
            total: 10,
        };
        let downloading = View::Downloading("0.1.2".into());
        assert_eq!(
            line(downloading.clone(), Some(half)),
            "Downloading 0.1.2: 50%"
        );
        assert_eq!(line(downloading, None), "Downloading 0.1.2");
        assert_eq!(
            line(View::Ready("0.1.2".into()), None),
            "Update ready: 0.1.2"
        );
        assert_eq!(line(View::Error("no".into()), None), "Update refused: no");
    }
}
