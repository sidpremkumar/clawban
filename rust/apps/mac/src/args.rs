//! What the app was started with. Rune's own flags (`--snap`, `--scene`, `--script`, `--tree`) and the updater's are read
//! by them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// The demo boards in a temporary folder, with nothing outside them: no agents, no network.
    pub demo: bool,
    /// Let the engine talk to the outside world. It refuses when the boards are a copy of real ones.
    pub live: bool,
}

impl Args {
    pub fn parse(args: &[String]) -> Self {
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        let demo = has("--demo");
        Self {
            demo,
            live: has("--live") && !demo,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Args {
        let args: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        Args::parse(&args)
    }

    #[test]
    fn nothing_is_live_unless_asked() {
        assert_eq!(parse("--snap /tmp/a.png --scene shell"), Args::default());
        assert!(parse("--live").live);
    }

    #[test]
    fn the_demo_is_never_live() {
        let args = parse("--demo --live");
        assert!(args.demo && !args.live);
    }
}
