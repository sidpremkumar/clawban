//! The macOS app menu's update items show the Updates section of Settings instead of running silently, and deferring
//! an automatic update cancels Rune's quit handoff so the updater doesn't wedge in `AwaitingQuit`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rune::{Key, Mods, QuitReason, QuitResponse};
use rune_update::feed::{ChannelSwitch, Feed};
use rune_update::machine::{Target, View};
use rune_update::platform::{Platform, Report};
use rune_update::service::{QuitDecision, QuitRequester};

use super::command::Command;
use super::route::Route;
use crate::platform::menu::{Does, Entry, entries, items};
use crate::testing::{Rig, app_at};
use crate::update::waiting::{self, IDLE_LIMIT, Waiting};
use crate::update::{Track, Updates};

struct FakePlatform {
    version: String,
    offer: Option<String>,
    checks: AtomicUsize,
    channel_switches: AtomicUsize,
}

impl FakePlatform {
    fn new(offer: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            version: "0.1.519".to_owned(),
            offer: offer.map(str::to_owned),
            checks: AtomicUsize::new(0),
            channel_switches: AtomicUsize::new(0),
        })
    }
}

impl Platform for FakePlatform {
    fn version(&self) -> &str {
        &self.version
    }

    fn check(&self) -> Result<Option<Target>, String> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        Ok(self.offer.clone().map(Target::Restart))
    }

    fn stage(&self, _report: Report<'_>) -> Result<(), String> {
        Ok(())
    }

    fn install(&self) -> Result<(), String> {
        Ok(())
    }

    fn set_feed_channel(
        &self,
        _channel: &str,
        _switch: ChannelSwitch,
        _feed: Option<Arc<dyn Feed>>,
    ) -> Result<(), String> {
        self.channel_switches.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn rig_with_updates(platform: Arc<FakePlatform>, track: Track, quit: Option<QuitRequester>) -> Rig {
    let folder = tempfile::tempdir().unwrap();
    let place = crate::startup::Place::demo(folder.path()).unwrap();
    let phase = super::state::Phase::of(place.open());
    let mut app = app_at(place, phase);
    app.build.updates = Ok(Updates::for_test(platform, track, quit));
    let mut rig = Rig::with(app, folder);
    rig.update(|app, tx| {
        let updates = app.build.updates.as_mut().unwrap();
        updates.wait_until(tx, |state| *state != View::Starting);
    });
    rig
}

fn choose(rig: &mut Rig, title: &str) {
    let entry = entries(rig.app()).into_iter().find(|e| e.title == title);
    let Some(Entry {
        does: Does::Run(command),
        enabled: true,
        ..
    }) = entry
    else {
        panic!("`{title}` isn't enabled in the menu");
    };
    rig.run(command);
}

fn poll_until(rig: &mut Rig, ready: impl Fn(&View) -> bool) {
    rig.update(|app, tx| {
        app.build.updates.as_mut().unwrap().wait_until(tx, ready);
    });
}

#[test]
fn check_for_updates_menu_opens_updates_settings_and_runs_check() {
    let platform = FakePlatform::new(None);
    let mut rig = rig_with_updates(Arc::clone(&platform), Track::Stable, None);

    choose(&mut rig, "Check for Updates…");
    assert_eq!(
        rig.app().sheet.as_ref().map(|s| s.route),
        Some(Route::Settings)
    );
    assert!(
        rig.rt.find("section-updates").is_some(),
        "Updates section should be rendered"
    );
    assert!(rig.rt.find("check-updates").is_some());

    poll_until(&mut rig, |state| *state == View::UpToDate);
    assert!(platform.checks.load(Ordering::SeqCst) >= 1);
    assert!(rig.says("Up to date"));
}

#[test]
fn restart_to_update_menu_opens_updates_settings_so_progress_is_visible() {
    let platform = FakePlatform::new(None);
    let mut rig = rig_with_updates(Arc::clone(&platform), Track::Stable, None);

    choose(&mut rig, "Restart to Update");
    assert_eq!(
        rig.app().sheet.as_ref().map(|s| s.route),
        Some(Route::Settings)
    );
    assert!(
        rig.rt.find("section-updates").is_some(),
        "Updates section should be rendered"
    );

    poll_until(&mut rig, |state| *state == View::UpToDate);
    assert!(platform.checks.load(Ordering::SeqCst) >= 1);
    assert!(rig.says("Up to date"));
}

#[test]
fn switch_update_track_menu_shows_updates_settings_but_keeps_tour_open() {
    let previous = crate::platform::beta_updates();
    let platform = FakePlatform::new(None);
    let mut rig = rig_with_updates(Arc::clone(&platform), Track::Stable, None);

    choose(&mut rig, "Switch Between Beta and Stable");
    assert_eq!(
        rig.app().build.updates.as_ref().unwrap().track(),
        Track::Beta
    );
    assert_eq!(
        rig.app().sheet.as_ref().map(|s| s.route),
        Some(Route::Settings)
    );
    assert!(
        rig.rt.find("section-updates").is_some(),
        "Updates section should be rendered"
    );

    // In Getting Started, flipping the beta toggle must keep the tour on screen.
    rig.run(Command::GettingStarted);
    assert_eq!(rig.app().sheet.as_ref().map(|s| s.route), Some(Route::Tour));
    rig.run(Command::SwitchUpdateTrack);
    assert_eq!(
        rig.app().build.updates.as_ref().unwrap().track(),
        Track::Stable
    );
    assert_eq!(rig.app().sheet.as_ref().map(|s| s.route), Some(Route::Tour));

    crate::platform::set_beta_updates(previous);
}

#[test]
fn update_menu_jumps_without_unmounting_open_settings() {
    let platform = FakePlatform::new(None);
    let mut rig = rig_with_updates(Arc::clone(&platform), Track::Stable, None);

    choose(&mut rig, "Settings…");
    assert!(rig.rt.find("section-updates").is_none());
    let before_about = rig.app().sheet.clone();

    choose(&mut rig, "Check for Updates…");
    assert_eq!(rig.app().sheet, before_about, "Settings stayed mounted");
    assert!(
        rig.rt.find("section-updates").is_some(),
        "Settings should jump to Updates"
    );
}

#[test]
fn update_menu_items_build_valid_rune_menu_entries() {
    let platform = FakePlatform::new(None);
    let rig = rig_with_updates(platform, Track::Stable, None);
    let entries = entries(rig.app());
    for title in [
        "Check for Updates…",
        "Restart to Update",
        "Switch Between Beta and Stable",
    ] {
        assert!(
            entries.iter().any(|e| e.title == title && e.enabled),
            "`{title}` should be enabled when the updater is configured"
        );
    }
    assert!(!items(&entries).is_empty());
}

#[test]
fn local_build_disables_update_menu_items_and_warns_without_opening_settings() {
    let mut rig = Rig::new();
    let entries = entries(rig.app());
    for title in [
        "Check for Updates…",
        "Restart to Update",
        "Switch Between Beta and Stable",
    ] {
        assert!(
            entries.iter().any(|e| e.title == title && !e.enabled),
            "`{title}` should be disabled without an updater"
        );
    }
    rig.run(Command::CheckForUpdates);
    assert_eq!(rig.app().sheet, None);
    assert!(rig.says("this build doesn't update itself"));
}

#[test]
fn deferring_an_automatic_update_cancels_the_quit_handoff() {
    type QuitReply = Box<dyn FnOnce(QuitDecision) + Send>;
    let platform = FakePlatform::new(Some("0.1.524"));
    let reply_slot: Arc<Mutex<Option<QuitReply>>> = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&reply_slot);
    let quit: QuitRequester = Arc::new(move |_, reply| {
        *slot.lock().unwrap() = Some(reply);
    });
    let mut rig = rig_with_updates(platform, Track::Stable, Some(quit));

    // Stage 0.1.524 so the updater reaches Ready.
    rig.update(|app, _| app.build.updates.as_mut().unwrap().check());
    poll_until(&mut rig, |state| matches!(state, View::Ready(_)));
    assert!(rig.app().build.updates.as_ref().unwrap().is_waiting());

    // Idle auto-install starts and asks the host to quit.
    rig.update(|app, _| {
        waiting::look(app.build.updates.as_mut().unwrap(), Some(IDLE_LIMIT), false);
    });
    poll_until(&mut rig, |state| matches!(state, View::Installing(_)));
    assert!(
        reply_slot.lock().unwrap().is_some(),
        "updater should have requested quit consent"
    );

    // Before quit consent runs, the user starts typing a draft in a sheet.
    rig.run(Command::NewTask);
    rig.key(Key::Text("Show the snow depth".into()), Mods::default());
    assert!(rig.app().has_open_draft());

    // may_quit must defer AND cancel Rune's quit handoff so request_quit_then resolves with false.
    let response = rig.rt.request_quit(QuitReason::Update);
    assert_eq!(response, QuitResponse::Defer);
    let consent = rig.rt.core_mut().take_quit_consent();
    assert_eq!(
        format!("{consent:?}"),
        "Some(Cancel)",
        "deferring an automatic update must call tx.cancel_quit() to unblock the updater"
    );

    // Once Rune delivers the cancellation to the updater, it must return cleanly to Ready.
    let reply = reply_slot.lock().unwrap().take().unwrap();
    reply(QuitDecision::Cancelled);
    poll_until(&mut rig, |state| matches!(state, View::Ready(_)));
    let updates = rig.app().build.updates.as_ref().unwrap();
    assert!(updates.is_waiting(), "update should stay ready to install");
    assert_eq!(updates.line(), "Update ready: 0.1.524");
}
