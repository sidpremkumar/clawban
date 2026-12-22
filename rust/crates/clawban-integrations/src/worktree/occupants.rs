//! Which programs have something open in a worktree, from `lsof`.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::safety::said;
use crate::process::{Invocation, ProcessRunner, Tool};

const LSOF: Duration = Duration::from_secs(5);

/// A program with a file or folder open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occupant {
    pub pid: i32,
    pub command: String,
    pub path: PathBuf,
}

/// Every file each of the user's programs has open, its working folder included. An error when `lsof` can't say, since
/// nothing may be removed then.
pub(super) fn all(runner: &dyn ProcessRunner) -> Result<Vec<Occupant>, String> {
    // No host or port names, which would only slow it down.
    let run = Invocation::new(Tool::Lsof, ["-n", "-P", "-F", "pcfn"])
        .env("LC_ALL", "en_US.UTF-8")
        .timeout(LSOF);
    let output = said(runner, &run, "lsof")?;
    Ok(parse(&output))
}

/// Reads `lsof -F pcfn`: a line per field, each starting with the field's letter.
pub(super) fn parse(output: &[u8]) -> Vec<Occupant> {
    let mut occupants = Vec::new();
    let mut pid = None;
    let mut command = None;
    for line in output.split(|b| *b == b'\n') {
        let Some((field, value)) = line.split_first() else {
            continue;
        };
        match field {
            b'p' => {
                pid = std::str::from_utf8(value).ok().and_then(|v| v.parse().ok());
                command = None;
            }
            b'c' => command = Some(String::from_utf8_lossy(value).into_owned()),
            b'n' if value.starts_with(b"/") => {
                if let (Some(pid), Some(command)) = (pid, &command) {
                    // It shows folders without working in them.
                    if command != "Finder" {
                        occupants.push(Occupant {
                            pid,
                            command: command.clone(),
                            path: OsString::from_vec(unescaped(value)).into(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    occupants
}

/// `lsof` writes bytes it can't print as `\xc3`, and some control characters as `\n`.
fn unescaped(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len());
    let mut rest = name;
    while let [first, after @ ..] = rest {
        let hex = |digits: &[u8]| {
            let digits = std::str::from_utf8(digits).ok()?;
            u8::from_str_radix(digits, 16).ok()
        };
        let (byte, length) = match (first, after) {
            (b'\\', [b'x', a, b, ..]) => hex(&[*a, *b]).map_or((*first, 1), |byte| (byte, 4)),
            (b'\\', [b'n', ..]) => (b'\n', 2),
            (b'\\', [b't', ..]) => (b'\t', 2),
            _ => (*first, 1),
        };
        out.push(byte);
        rest = &rest[length..];
    }
    out
}

/// The first program with something open at or below `worktree`, which is canonical.
pub(super) fn in_worktree<'a>(occupants: &'a [Occupant], worktree: &Path) -> Option<&'a Occupant> {
    occupants.iter().find(|occupant| {
        occupant.path.starts_with(worktree)
            || (occupant.path.is_dir()
                && occupant
                    .path
                    .canonicalize()
                    .is_ok_and(|path| path.starts_with(worktree)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_files_and_folders_are_read() {
        let output = b"p1\ncFinder\nfcwd\nn/dev/app.clove/x\np2\ncvim\nfcwd\nn/\nf4\nn/dev/app.clove/x/a\\xc3\\xa9.txt\n\
                       f5\nn*:4000\np3\ncbash\nfcwd\nn/dev/app.clove/x-old\n";
        let occupants = parse(output);
        let paths: Vec<_> = occupants
            .iter()
            .map(|o| (o.pid, o.path.to_str().unwrap()))
            .collect();
        assert_eq!(
            paths,
            [
                (2, "/"),
                (2, "/dev/app.clove/x/aé.txt"),
                (3, "/dev/app.clove/x-old")
            ]
        );
        let found = |path: &str| in_worktree(&occupants, Path::new(path)).map(|o| o.pid);
        assert_eq!(found("/dev/app.clove/x"), Some(2));
        assert_eq!(found("/dev/app.clove/x-old"), Some(3));
        assert_eq!(found("/dev/app.clove/x-ol"), None);
        assert_eq!(unescaped(b"a\\x4g\\n\\"), b"a\\x4g\n\\");
    }
}
