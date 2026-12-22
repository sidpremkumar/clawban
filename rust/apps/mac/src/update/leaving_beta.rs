//! What the stable track may install, which depends on how this copy got the build it has.
//!
//! - A copy that has the build it ran on the beta track keeps it until a full release passes it. It is never moved back
//!   to the older full release.
//! - A copy that got its build from the stable track follows the feed even to an older version. That is how a bad
//!   release is withdrawn.
//!
//! So the last build that ran on the beta track is remembered. Installing anything from the stable track leaves that
//! build behind, and the copy is an ordinary stable one again without anything to reset.

use objc2_foundation::{NSUserDefaults, ns_string};
use rune_update::feed::ChannelSwitch;

use super::Track;

/// A `CFBundleVersion`: the UTC time of the build, `202612212130`. `None` for a build that has no such number.
pub type Build = Option<i64>;

pub fn build_number(bundle_version: &str) -> Build {
    bundle_version.parse().ok().filter(|build| *build > 0)
}

/// Whether `track` may move this copy to an older version. A build without a number can't be told apart, so it stays.
pub fn switch(track: Track, installed: Build, last_beta: Build) -> ChannelSwitch {
    let came_from_stable = installed.is_some() && installed != last_beta;
    ChannelSwitch {
        allow_downgrade: track == Track::Stable && came_from_stable,
    }
}

/// The last build that ran here on the beta track.
pub fn last_beta() -> Build {
    let saved =
        NSUserDefaults::standardUserDefaults().integerForKey(ns_string!("ClawbanLastBetaBuild"));
    i64::try_from(saved).ok().filter(|build| *build > 0)
}

/// Call this whenever a build runs on the beta track, not only when someone leaves it: the setting can also change
/// while the app is closed.
pub fn remember_beta(build: Build) {
    if let Some(build) = build.and_then(|build| isize::try_from(build).ok()) {
        NSUserDefaults::standardUserDefaults()
            .setInteger_forKey(build, ns_string!("ClawbanLastBetaBuild"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Identity;
    use crate::identity::tests::lab;
    use crate::update::config::tests::offer;

    /// What a copy at `installed` does when its feed offers `offered`. Builds are numbered like their versions.
    fn installs(track: Track, installed: i64, last_beta: Build, offered: i64) -> bool {
        let identity = Identity {
            version: format!("0.1.{installed}"),
            ..lab()
        };
        let policy = switch(track, Some(installed), last_beta);
        offer(&identity, track, policy, &format!("0.1.{offered}")).0
    }

    #[test]
    fn a_copy_that_left_beta_stays_when_the_release_is_older() {
        assert!(!installs(Track::Stable, 1012, Some(1012), 1004));
        assert!(!installs(Track::Stable, 1012, Some(1012), 1012));
    }

    #[test]
    fn a_copy_that_left_beta_installs_the_release_that_passes_it() {
        assert!(installs(Track::Stable, 1012, Some(1012), 1013));
    }

    #[test]
    fn a_copy_always_on_stable_follows_a_withdrawn_release() {
        assert!(installs(Track::Stable, 1010, None, 1004));
        assert!(!installs(Track::Stable, 1010, None, 1010));
        assert!(installs(Track::Stable, 1010, None, 1013));
    }

    #[test]
    fn a_copy_that_left_beta_is_a_stable_one_after_the_next_release() {
        assert!(installs(Track::Stable, 1013, Some(1012), 1004));
    }

    #[test]
    fn beta_only_moves_forward() {
        assert!(!installs(Track::Beta, 1012, Some(1012), 1004));
        assert!(!installs(Track::Beta, 1010, None, 1004));
        assert!(installs(Track::Beta, 1012, Some(1012), 1013));
    }

    #[test]
    fn a_build_without_a_number_never_goes_back() {
        assert_eq!(build_number("202612212130"), Some(202_612_212_130));
        for other in ["", "0", "-1", "1.2", "dev"] {
            assert_eq!(build_number(other), None);
        }
        assert!(!switch(Track::Stable, None, None).allow_downgrade);
        assert!(!switch(Track::Stable, None, Some(1012)).allow_downgrade);
    }
}
