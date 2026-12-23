//! What the updater trusts and where it looks, worked out from the build's [`Identity`].

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rune_update::MacTeamPolicy;
use rune_update::config::UpdaterConfig;
use rune_update::feed::{ChannelSwitch, Feed, StaticJsonFeed};
use rune_update::model::BuildChannel;
use rune_update::trust::{SignatureMode, TrustPolicy};

use crate::identity::Identity;

/// The names a manifest must carry; they are part of what is signed.
const APP: &str = "clawban";
const ARTIFACT: &str = "mac";
/// Lab only: macOS won't start a build that names a team without an Apple certificate, so a Mac without one can only
/// run an update between builds that name none.
const ANY_SIGNER: &str = "any";
/// How often the Swift app asks Sparkle to look.
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    Stable,
    Beta,
}

impl Track {
    pub fn from_beta(beta: bool) -> Self {
        if beta { Self::Beta } else { Self::Stable }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }

    pub fn other(self) -> Self {
        Self::from_beta(self == Self::Stable)
    }

    /// One archive serves both tracks, so the build can't say which it is: the copy's own setting does.
    fn build_channel(self) -> BuildChannel {
        match self {
            Self::Stable => BuildChannel::Stable,
            Self::Beta => BuildChannel::Beta,
        }
    }
}

/// Why a copy has no updater. A build without all of its update settings never updates, rather than updating with
/// weaker checks.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoUpdates {
    #[error("this build doesn't update itself")]
    NotConfigured,
    #[error("this build's update key isn't a 32-byte Ed25519 key")]
    BadKey,
}

#[derive(Clone, Debug)]
pub struct Settings {
    stable_feed: String,
    beta_feed: String,
    trust: TrustPolicy,
}

impl Settings {
    pub fn of(identity: &Identity) -> Result<Self, NoUpdates> {
        let set = |value: &Option<String>| {
            value
                .clone()
                .filter(|value| !value.trim().is_empty())
                .ok_or(NoUpdates::NotConfigured)
        };
        let key: [u8; 32] = STANDARD
            .decode(set(&identity.public_key)?)
            .ok()
            .and_then(|key| key.try_into().ok())
            .ok_or(NoUpdates::BadKey)?;
        let team = set(&identity.team)?;
        let mac_team = match &identity.requirement {
            // The archive's signature still has to verify, but anyone may have made it.
            Some(any) if cfg!(debug_assertions) && any == ANY_SIGNER => MacTeamPolicy::Disabled,
            Some(requirement) if cfg!(debug_assertions) => {
                MacTeamPolicy::requirement([team], requirement)
            }
            _ => MacTeamPolicy::apple_development(team),
        };
        Ok(Self {
            stable_feed: set(&identity.stable_feed)?,
            beta_feed: set(&identity.beta_feed)?,
            trust: TrustPolicy {
                ed25519_public_keys: vec![key],
                signature_mode: SignatureMode::Required,
                enforce_monotonic_sequence: true,
                mac_team,
                ..TrustPolicy::default()
            },
        })
    }

    /// `switch` says whether an older version may be installed: see [`super::leaving_beta`].
    pub fn feed(&self, track: Track, switch: ChannelSwitch) -> Arc<dyn Feed> {
        let url = match track {
            Track::Stable => &self.stable_feed,
            Track::Beta => &self.beta_feed,
        };
        Arc::new(
            StaticJsonFeed::new(url)
                .with_version_policy(switch.version_policy())
                .with_expected_identity(APP, ARTIFACT, track.as_str()),
        )
    }

    /// `automatic` is whether it looks for updates by itself, or only when the user asks.
    pub fn updater(&self, identity: &Identity, track: Track, automatic: bool) -> UpdaterConfig {
        let mut config = UpdaterConfig::new("Clawban", &identity.version)
            // Named outright: Rune's own default for a beta build is a feed called "dev".
            .with_channels(track.build_channel(), track.as_str())
            .with_trust(self.trust.clone());
        config.bundle_id.clone_from(&identity.bundle_id);
        config.excluded_sibling_binaries = super::helpers();
        config.check_interval = CHECK_EVERY;
        config.auto_check = automatic;
        config
    }
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use rune_update::feed::{CheckCtx, FeedOutcome};
    use rune_update::model::{InstallKind, TargetArch, TargetOs, TargetPlatform};
    use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError};

    use super::*;
    use crate::identity::tests::lab;

    /// Answers every request with one manifest, and keeps the address that was asked for.
    struct Served {
        manifest: String,
        asked: Mutex<Vec<String>>,
    }

    impl Transport for Served {
        fn get(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
            self.asked.lock().unwrap().push(request.url.clone());
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Box::new(std::io::Cursor::new(self.manifest.clone().into_bytes())),
            })
        }
    }

    /// Runs the real feed of `track` against a manifest that offers `version`: whether it is an update for this copy,
    /// and the address the feed read.
    pub fn offer(
        identity: &Identity,
        track: Track,
        switch: ChannelSwitch,
        version: &str,
    ) -> (bool, String) {
        let channel = track.as_str();
        let served = Served {
            manifest: format!(
                r#"{{"schema":1,"app":"clawban","artifact":"mac","channel":"{channel}","sequence":1,"release":{{
                "version":"{version}","targets":{{"darwin-aarch64":{{"url":"https://example.com/a.zip","size":1,
                "sha256":"{}"}}}}}}}}"#,
                "0".repeat(64)
            ),
            asked: Mutex::default(),
        };
        let feed = Settings::of(identity).unwrap().feed(track, switch);
        let outcome = feed
            .check(&CheckCtx {
                transport: &served,
                platform: TargetPlatform {
                    os: TargetOs::Macos,
                    arch: TargetArch::Aarch64,
                    install: InstallKind::MacosApp,
                },
                current_version: &identity.version,
                installed_sha256: None,
                build_channel: track.build_channel(),
                feed_channel: channel,
                rollout_bucket: 0,
                preferred_targets: &[],
                cache: None,
            })
            .unwrap();
        let update = match outcome {
            FeedOutcome::Available(_) => true,
            FeedOutcome::UpToDate => false,
            other => panic!("unexpected answer: {other:?}"),
        };
        let asked = served.asked.lock().unwrap().join(" ");
        (update, asked)
    }

    #[test]
    fn a_configured_build_requires_a_signature_a_rising_sequence_and_the_team() {
        let config = Settings::of(&lab())
            .unwrap()
            .updater(&lab(), Track::Beta, true);
        assert_eq!(config.feed_channel, "beta");
        assert_eq!(config.build_channel, BuildChannel::Beta);
        assert_eq!(config.bundle_id, "com.example.lab");
        assert_eq!(config.trust.signature_mode, SignatureMode::Required);
        assert!(config.trust.enforce_monotonic_sequence);
        assert_eq!(
            config.trust.mac_team,
            MacTeamPolicy::apple_development("TEAM123456")
        );
        assert!(config.validate().is_ok());
    }

    #[test]
    fn it_looks_for_updates_by_itself_only_when_the_user_lets_it() {
        let settings = Settings::of(&lab()).unwrap();
        for automatic in [true, false] {
            let config = settings.updater(&lab(), Track::Stable, automatic);
            assert_eq!(config.auto_check, automatic);
            assert_eq!(config.check_interval, CHECK_EVERY);
        }
    }

    #[test]
    fn a_build_missing_any_setting_has_no_updater() {
        type Clear = fn(&mut Identity);
        let clears: [Clear; 4] = [
            |i| i.stable_feed = None,
            |i| i.beta_feed = Some(" ".into()),
            |i| i.public_key = None,
            |i| i.team = None,
        ];
        for clear in clears {
            let mut identity = lab();
            clear(&mut identity);
            assert_eq!(
                Settings::of(&identity).err(),
                Some(NoUpdates::NotConfigured)
            );
        }
        let short = Identity {
            public_key: Some("AAAA".into()),
            ..lab()
        };
        assert_eq!(Settings::of(&short).err(), Some(NoUpdates::BadKey));
    }

    #[test]
    fn stable_copies_read_the_stable_feed() {
        let (_, asked) = offer(&lab(), Track::Stable, ChannelSwitch::default(), "0.1.1");
        assert_eq!(asked, "https://example.com/stable.json");
    }

    #[test]
    fn beta_copies_read_the_beta_feed() {
        let (_, asked) = offer(&lab(), Track::Beta, ChannelSwitch::default(), "0.1.1");
        assert_eq!(asked, "https://example.com/beta.json");
    }

    #[test]
    fn the_other_track() {
        assert_eq!(Track::Beta.other(), Track::Stable);
        assert_eq!(Track::Stable.other(), Track::Beta);
    }
}
