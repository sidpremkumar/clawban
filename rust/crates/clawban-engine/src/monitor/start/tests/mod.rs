mod prompts;
mod starting;
mod titles;

use clawban_domain::ids::{BoardId, CardId};

use crate::command::{QuickTask, SessionCommand, SessionOptions, WorksIn};
use crate::monitor::fakes::Watch;

/// A card made for a prompt, which takes its title from the thread.
fn quick_task(watch: &Watch, board: BoardId, prompt: &str) -> CardId {
    let task = QuickTask {
        board,
        prompt: prompt.to_owned(),
        works_in: WorksIn::T3(watch.board(board).t3.unwrap()),
        options: SessionOptions::default(),
        hands_off: false,
    };
    let made = watch.run(SessionCommand::QuickTask(Box::new(task))).made;
    made.card().unwrap()
}
