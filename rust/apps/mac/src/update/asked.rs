//! "Restart to Update" can be asked before there is an update to restart into: while it is looked for, or half
//! downloaded. The updater itself refuses that. Here it is remembered instead, and done once the update is ready.

use rune_update::machine::View;

/// What to do about a restart the user asked for, given what the updater is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Hand it to the updater, which restarts or says why not.
    Install,
    /// Look for an update first.
    Check,
    /// One is on its way.
    Wait,
    /// Nothing came of it. The status line says what.
    Stop,
}

/// When the user asks.
pub const fn when_asked(view: &View) -> Next {
    match view {
        View::Checking | View::Downloading(_) => Next::Wait,
        View::Starting | View::Idle | View::UpToDate | View::Error(_) => Next::Check,
        View::Ready(_)
        | View::Installing(_)
        | View::Installed(_)
        | View::DownloadRequired(_)
        | View::Disabled => Next::Install,
    }
}

/// Each time the updater has moved on while a restart is waited for.
pub const fn while_waiting(view: &View) -> Next {
    match view {
        View::Starting | View::Checking | View::Downloading(_) => Next::Wait,
        View::Ready(_) => Next::Install,
        _ => Next::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version() -> String {
        "0.1.2".to_owned()
    }

    /// What becomes of a restart asked for at `first`, as the updater goes through `then`.
    fn asked_at(first: &View, then: &[View]) -> Vec<Next> {
        let mut steps = vec![when_asked(first)];
        for view in then {
            if matches!(steps.last(), Some(Next::Install | Next::Stop)) {
                break;
            }
            steps.push(while_waiting(view));
        }
        steps
    }

    #[test]
    fn a_restart_asked_for_during_the_download_happens_when_it_is_ready() {
        let downloading = View::Downloading(version());
        let then = [downloading.clone(), View::Ready(version())];
        assert_eq!(
            asked_at(&downloading, &then),
            [Next::Wait, Next::Wait, Next::Install]
        );
        assert_eq!(
            asked_at(&View::Checking, &then),
            [Next::Wait, Next::Wait, Next::Install]
        );
    }

    #[test]
    fn a_restart_asked_for_before_anything_was_found_looks_first() {
        let found = [
            View::Checking,
            View::Downloading(version()),
            View::Ready(version()),
        ];
        for idle in [
            View::Starting,
            View::Idle,
            View::UpToDate,
            View::Error("offline".into()),
        ] {
            assert_eq!(
                asked_at(&idle, &found),
                [Next::Check, Next::Wait, Next::Wait, Next::Install],
                "{idle:?}"
            );
        }
    }

    #[test]
    fn a_restart_is_forgotten_when_there_is_nothing_to_restart_into() {
        let nothing = [View::Checking, View::UpToDate, View::Ready(version())];
        assert_eq!(
            asked_at(&View::Idle, &nothing),
            [Next::Check, Next::Wait, Next::Stop]
        );
        let failed = [View::Error("the archive was changed".into())];
        assert_eq!(
            asked_at(&View::Downloading(version()), &failed),
            [Next::Wait, Next::Stop]
        );
    }

    #[test]
    fn a_ready_update_is_installed_at_once() {
        assert_eq!(asked_at(&View::Ready(version()), &[]), [Next::Install]);
    }
}
