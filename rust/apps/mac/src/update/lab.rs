//! Arguments that let `scripts/update-lab.sh` run the updater without a person at the keyboard. They exist in debug
//! builds only, like Rune's own permission to read a feed from `http://127.0.0.1`.

use std::io::Write as _;
use std::ops::ControlFlow;
use std::path::PathBuf;

use rune::task::Queue;

use super::Track;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabArgs {
    /// `--lab-log <file>`: append every status line to a file.
    pub log: Option<PathBuf>,
    /// `--lab-install`: restart into an update as soon as it is ready.
    pub install: bool,
    /// `--lab-track beta|stable`: switch track after launch, the way the menu item does.
    pub track: Option<Track>,
}

impl LabArgs {
    pub fn parse(args: &[String]) -> Self {
        if !cfg!(debug_assertions) {
            return Self::default();
        }
        let after = |flag: &str| {
            let at = args.iter().position(|arg| arg == flag)?;
            args.get(at + 1)
        };
        Self {
            log: after("--lab-log").map(PathBuf::from),
            install: args.iter().any(|arg| arg == "--lab-install"),
            track: match after("--lab-track").map(String::as_str) {
                Some("beta") => Some(Track::Beta),
                Some("stable") => Some(Track::Stable),
                _ => None,
            },
        }
    }

    /// Writes lines off the UI thread. `None` without `--lab-log`.
    pub fn log_queue(&self) -> Option<Queue<String>> {
        let path = self.log.clone()?;
        Some(rune::task::queue("clawban-lab-log", move |line: String| {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path);
            match file.and_then(|mut file| writeln!(file, "{line}")) {
                Ok(()) => ControlFlow::Continue(()),
                Err(error) => {
                    eprintln!("can't write {}: {error}", path.display());
                    ControlFlow::Break(())
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_flags_and_ignores_everything_else() {
        let args = ["--lab-track", "stable", "-x", "--lab-log", "/tmp/a.log"].map(String::from);
        assert_eq!(
            LabArgs::parse(&args),
            LabArgs {
                log: Some("/tmp/a.log".into()),
                install: false,
                track: Some(Track::Stable),
            }
        );
        assert_eq!(LabArgs::parse(&["--lab-log".into()]), LabArgs::default());
    }
}
