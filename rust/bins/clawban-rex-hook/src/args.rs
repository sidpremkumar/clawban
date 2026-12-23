//! The command line. Anything it doesn't know is ignored, so an older hook keeps working with a newer app's flags.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use clawban_rex_protocol::Provider;

/// What the hook was asked to do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub provider: Option<Provider>,
    /// Where to write: always an absolute path. Without it the hook writes nothing.
    pub state_folder: Option<PathBuf>,
}

impl Args {
    /// Reads `--provider X`, `--state-dir X` and their `--name=X` forms. The last of each counts.
    pub fn parse(args: impl IntoIterator<Item = OsString>, home: Option<&Path>) -> Self {
        let mut args = args.into_iter();
        let mut parsed = Self::default();
        while let Some(arg) = args.next() {
            if let Some(value) = value(&arg, "--provider", &mut args) {
                parsed.provider = value.to_str().and_then(Provider::parse);
            } else if let Some(value) = value(&arg, "--state-dir", &mut args) {
                parsed.state_folder = expand(&value, home);
            }
        }
        parsed
    }
}

/// What `arg` gives `name`: the rest of `--name=X`, or the argument after `--name`.
fn value(arg: &OsStr, name: &str, rest: &mut impl Iterator<Item = OsString>) -> Option<OsString> {
    let after = arg.as_bytes().strip_prefix(name.as_bytes())?;
    match after {
        [] => rest.next(),
        [b'=', value @ ..] => Some(OsStr::from_bytes(value).to_owned()),
        _ => None,
    }
}

/// `~` is the home folder, as for the Swift hook. No shell does that for `--state-dir=~/x`. `None` when that isn't an
/// absolute path: the hook runs in the agent's folder, which can be the user's repo, so a relative one would lead there.
fn expand(folder: &OsStr, home: Option<&Path>) -> Option<PathBuf> {
    let rest = match folder.as_bytes() {
        b"~" => Some(&b""[..]),
        path => path.strip_prefix(b"~/"),
    };
    let folder = match rest {
        Some(rest) => home?.join(OsStr::from_bytes(rest)),
        None => PathBuf::from(folder),
    };
    folder.is_absolute().then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        Args::parse(
            args.iter().map(OsString::from),
            Some(Path::new("/home/sam")),
        )
    }

    #[test]
    fn both_forms_are_read_and_the_rest_ignored() {
        let expected = Args {
            provider: Some(Provider::Agy),
            state_folder: Some("/s".into()),
        };
        assert_eq!(
            parse(&["x", "--provider", "AGY", "--help", "--state-dir", "/s"]),
            expected
        );
        assert_eq!(parse(&["--state-dir=/s", "--provider=agy", "-v"]), expected);
        assert_eq!(
            parse(&["--provider=other", "--state-dir="]),
            Args::default()
        );
        // The next argument is the value, whatever it looks like.
        assert_eq!(parse(&["--provider", "--state-dir", "/s"]), Args::default());
        assert_eq!(parse(&["--state-dir", "/s", "--provider"]).provider, None);
    }

    #[test]
    fn a_tilde_is_the_home_folder() {
        assert_eq!(
            parse(&["--state-dir=~/x"]).state_folder,
            Some("/home/sam/x".into())
        );
        assert_eq!(
            parse(&["--state-dir", "/a~/x"]).state_folder,
            Some("/a~/x".into())
        );
        let homeless = Args::parse(["--state-dir=~/x".into()], None);
        assert_eq!(homeless.state_folder, None, "not a folder named ~");
    }

    #[test]
    fn only_an_absolute_state_folder_counts() {
        for folder in ["rel/x", "./x", "../x", ".", "..", "", " ", "a~/x", "~sam/x"] {
            let named = parse(&["--state-dir", folder]).state_folder;
            assert_eq!(named, None, "{folder:?}");
        }
        // The last one counts, even when it's no use.
        assert_eq!(
            parse(&["--state-dir=/s", "--state-dir=x"]).state_folder,
            None
        );
        let lost = Args::parse(["--state-dir=~/x".into()], Some(Path::new("home")));
        assert_eq!(lost.state_folder, None, "in a home folder that is relative");
    }
}
