//! The Clawban Workbench: a dev-only app where each stage of the Rune port shows its work, one pane per area.
//!
//! May import any workspace crate. It never ships and never writes to the shipped app's data. To fill a pane, edit
//! only its file under `panes/`; rust/AGENTS.md says how.

mod command;
mod empty_state;
mod pane;
mod panes;
mod window;

use std::process::ExitCode;

#[expect(clippy::disallowed_methods, reason = "times a subcommand from main")]
fn main() -> ExitCode {
    let started = std::time::Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match command::parse(&args) {
        command::Invocation::Window => {
            window::app().run();
            ExitCode::SUCCESS
        }
        command::Invocation::Run(command, rest) => match (command.run)(rest) {
            Ok(()) => {
                eprintln!("{} took {:.1?}", command.name, started.elapsed());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}: {error}", command.name);
                ExitCode::FAILURE
            }
        },
        command::Invocation::Unknown(name) => {
            eprintln!("no command {name:?}\n\n{}", command::usage());
            ExitCode::from(2)
        }
    }
}
