//! Subcommands, which panes register in their own file (`Pane::commands`).

use std::error::Error;

use crate::panes;

/// How a command ended; the error's text is printed.
pub type Outcome = Result<(), Box<dyn Error>>;

/// `clawban-workbench <name> [args]`: something a pane does from the terminal, without a window.
pub struct Command {
    pub name: &'static str,
    /// One line for the usage text.
    pub about: &'static str,
    /// Gets the arguments after the name.
    pub run: fn(&[String]) -> Outcome,
}

/// What the command line asked for.
pub enum Invocation<'a> {
    /// The window, or a headless render of it: Rune reads the flags.
    Window,
    Run(&'static Command, &'a [String]),
    Unknown(&'a str),
}

pub fn parse(args: &[String]) -> Invocation<'_> {
    match args.split_first() {
        Some((name, rest)) if !name.starts_with('-') => {
            match all().find(|command| command.name == name) {
                Some(command) => Invocation::Run(command, rest),
                None => Invocation::Unknown(name),
            }
        }
        _ => Invocation::Window,
    }
}

pub fn usage() -> String {
    let mut usage = "Commands:".to_owned();
    for command in all() {
        usage += &format!("\n  {:<16}{}", command.name, command.about);
    }
    usage + "\nWithout a command, the window opens; --help lists Rune's flags."
}

pub fn all() -> impl Iterator<Item = &'static Command> {
    panes::ALL.iter().flat_map(|pane| pane.commands)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn flags_open_the_window_and_names_run_a_command() {
        assert!(matches!(parse(&[]), Invocation::Window));
        assert!(matches!(
            parse(&args(&["--snap", "about.png"])),
            Invocation::Window
        ));
        assert!(matches!(
            parse(&args(&["nope"])),
            Invocation::Unknown("nope")
        ));

        let about = args(&["about", "--short"]);
        let Invocation::Run(command, rest) = parse(&about) else {
            panic!("about is a command")
        };
        assert_eq!((command.name, rest), ("about", &about[1..]));
    }

    #[test]
    fn command_names_are_unique() {
        let mut seen = HashSet::new();
        for command in all() {
            assert!(
                seen.insert(command.name),
                "two panes register `{}`",
                command.name
            );
        }
    }
}
