//! A downloaded update waits for the user to restart. With automatic install on, it goes in by itself once nobody has
//! used the Mac for a while, or when the app quits. Clawban stays open for days, so without this it would never land.

use std::time::Duration;

/// How long the Mac must go without keyboard or mouse input before a waiting update installs and relaunches.
pub const IDLE_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How often to look.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);

/// The updater, as far as a waiting update goes.
pub trait Waiting {
    /// Whether an update is ready that nobody tried to install yet.
    fn is_waiting(&self) -> bool;
    fn installs_by_itself(&self) -> bool;
    fn install(&mut self);
}

/// Installs a waiting update if the user wants that and hasn't touched the Mac for `idle`. `None` is a Mac that can't say.
/// With `has_draft`, a sheet is open with something in it that the restart would lose.
pub fn look(updater: &mut impl Waiting, idle: Option<Duration>, has_draft: bool) {
    let is_away = idle.is_some_and(|idle| idle >= IDLE_LIMIT);
    if is_away
        && !is_put_off(true, has_draft)
        && updater.installs_by_itself()
        && updater.is_waiting()
    {
        updater.install();
    }
}

/// Whether an install waits for what the user left open. One they asked for goes on.
pub const fn is_put_off(is_automatic: bool, has_draft: bool) -> bool {
    is_automatic && has_draft
}

#[cfg(test)]
mod tests {
    use rune::{Key, Mods};

    use super::*;
    use crate::shell::command::Command;
    use crate::testing::Rig;

    struct Fake {
        is_waiting: bool,
        by_itself: bool,
        installed: u32,
    }

    impl Waiting for Fake {
        fn is_waiting(&self) -> bool {
            self.is_waiting
        }

        fn installs_by_itself(&self) -> bool {
            self.by_itself
        }

        fn install(&mut self) {
            self.is_waiting = false;
            self.installed += 1;
        }
    }

    /// How many times an update was installed over looks at a Mac that was idle for that long each time.
    fn installed(is_waiting: bool, by_itself: bool, idle: &[Option<Duration>]) -> u32 {
        let mut fake = Fake {
            is_waiting,
            by_itself,
            installed: 0,
        };
        for idle in idle {
            look(&mut fake, *idle, false);
        }
        fake.installed
    }

    const HOURS: Duration = Duration::from_secs(6 * 60 * 60);

    #[test]
    fn a_waiting_update_holds_while_someone_uses_the_mac() {
        let almost = IDLE_LIMIT.checked_sub(Duration::from_secs(1));
        let in_use = [Some(Duration::ZERO), almost, None];
        assert_eq!(installed(true, true, &in_use), 0);
    }

    #[test]
    fn a_waiting_update_installs_once_when_the_mac_is_idle() {
        assert_eq!(installed(true, true, &[Some(IDLE_LIMIT)]), 1);
        assert_eq!(installed(true, true, &[Some(HOURS), Some(HOURS)]), 1);
    }

    #[test]
    fn an_open_sheet_with_a_draft_holds_the_install_until_it_is_closed() {
        let mut rig = Rig::new();
        let mut fake = Fake {
            is_waiting: true,
            by_itself: true,
            installed: 0,
        };
        rig.run(Command::NewTask);
        rig.key(Key::Text("Show the snow depth".into()), Mods::default());
        look(&mut fake, Some(HOURS), rig.app().has_open_draft());
        assert_eq!(fake.installed, 0);
        assert!(fake.is_waiting, "it goes in later");

        rig.click("close-sheet");
        look(&mut fake, Some(HOURS), rig.app().has_open_draft());
        assert_eq!(fake.installed, 1);
    }

    #[test]
    fn a_draft_puts_off_only_an_install_that_nobody_asked_for() {
        assert!(is_put_off(true, true));
        assert!(!is_put_off(true, false));
        assert!(!is_put_off(false, true));
    }

    #[test]
    fn nothing_installs_by_itself_unless_the_user_asked_for_it() {
        assert_eq!(installed(true, false, &[Some(HOURS)]), 0);
        assert_eq!(installed(false, true, &[Some(HOURS)]), 0);
    }
}
