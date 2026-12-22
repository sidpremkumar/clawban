//! What the updater trusts and where it looks, worked out from the build's [`Identity`].

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rune_update::MacTeamPolicy;
use rune_update::config::UpdaterConfig;
use rune_update::feed::{ChannelSwitch, Feed, StaticJsonFeed, VersionPolicy};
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

    /// Stable follows its feed even to an older version: that is how a copy leaves beta, and how a bad release is
    /// withdrawn. Beta only moves forward.
    pub fn switch(self) -> ChannelSwitch {
        ChannelSwitch {
            allow_downgrade: self == Self::Stable,
        }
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

    pub fn feed(&self, track: Track) -> Arc<dyn Feed> {
        let url = match track {
            Track::Stable => &self.stable_feed,
            Track::Beta => &self.beta_feed,
        };
        let policy: VersionPolicy = track.switch().version_policy();
        Arc::new(
            StaticJsonFeed::new(url)
                .with_version_policy(policy)
                .with_expected_identity(APP, ARTIFACT, track.as_str()),
        )
    }

    pub fn updater(&self, identity: &Identity, track: Track) -> UpdaterConfig {
        let mut config = UpdaterConfig::new("Clawban", &identity.version)
            // Named outright: Rune's own default for a beta build is a feed called "dev".
            .with_channels(track.build_channel(), track.as_str())
            .with_trust(self.trust.clone());
        config.bundle_id.clone_from(&identity.bundle_id);
        config.excluded_sibling_binaries = super::helpers();
        config.check_interval = CHECK_EVERY;
        config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::tests::lab;

    #[test]
    fn a_configured_build_requires_a_signature_a_rising_sequence_and_the_team() {
        let config = Settings::of(&lab()).unwrap().updater(&lab(), Track::Beta);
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
    fn only_stable_may_go_back_to_an_older_build() {
        assert!(Track::Stable.switch().allow_downgrade);
        assert!(!Track::Beta.switch().allow_downgrade);
        assert_eq!(Track::Beta.other(), Track::Stable);
        assert_eq!(Track::Stable.other(), Track::Beta);
    }
}
