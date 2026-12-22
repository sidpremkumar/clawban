//! How fast large boards are, for the report: `cargo test --release -p clawban-mac large_boards -- --ignored --nocapture`.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::command::{CardCommand, CardField};

use rune::{Key, Mods};

use super::tests::{cards, center, column, fill, trailhead};
use crate::shell::command::Command;
use crate::testing::Rig;

fn time<T>(rig: &mut Rig, act: impl FnOnce(&mut Rig) -> T) -> f64 {
    let start = SystemClock.instant();
    act(rig);
    (SystemClock.instant() - start).as_secs_f64() * 1000.0
}

/// The middle and the 99th of a hundred of many, and the slowest.
fn spread(mut took: Vec<f64>) -> String {
    took.sort_by(f64::total_cmp);
    let at = |part: usize| took[(took.len() - 1) * part / 100];
    format!(
        "p50 {:.2} ms, p99 {:.2} ms, most {:.2} ms",
        at(50),
        at(99),
        at(100)
    )
}

const FRAME: f64 = 1.0 / 60.0;

#[test]
#[ignore = "measures time, which a busy machine spoils"]
fn large_boards_keep_their_frames_short() {
    for count in [500, 5_000] {
        let (mut rig, board) = trailhead();
        let columns = [
            ColumnRole::Backlog,
            ColumnRole::Todo,
            ColumnRole::InProgress,
            ColumnRole::Review,
        ];
        for role in columns {
            let column = column(rig.app(), board, role);
            fill(&rig, board, column, count / columns.len());
        }
        let all = rig.app().view().unwrap().cards_on(board).count();
        println!("{all} cards on one board");
        let first = time(&mut rig, |rig| rig.update(|_, _| {}));
        println!("  first frame with them: {first:.1} ms");

        let chores = rig.board("Chores");
        let opened = (0..20).map(|_| {
            rig.run(Command::OpenBoard(chores));
            time(&mut rig, |rig| rig.run(Command::OpenBoard(board)))
        });
        println!(
            "  opening it from another board: {}",
            spread(opened.collect())
        );

        let still = (0..200).map(|_| time(&mut rig, |rig| rig.rt.frame(FRAME)));
        println!(
            "  a frame when nothing happens: {}",
            spread(still.collect())
        );

        let todo = column(rig.app(), board, ColumnRole::Todo);
        let card = cards(rig.app(), todo)[0];
        let edited = (0..100).map(|n| {
            time(&mut rig, |rig| {
                rig.update(|app, tx| {
                    let title = CardField::Title(format!("Edit {n}"));
                    app.apply(CardCommand::Edit(card, vec![title]), tx);
                });
            })
        });
        println!(
            "  a title changed, with its frame: {}",
            spread(edited.collect())
        );

        let (x, y) = center(&rig, &card.to_string());
        rig.rt.pointer_move(x, y);
        let scrolled = (0..300).map(|_| {
            time(&mut rig, |rig| {
                rig.rt.wheel(x, y, 90.0);
                rig.rt.frame(FRAME);
            })
        });
        println!("  scrolling a column: {}", spread(scrolled.collect()));

        rig.click("board-filter");
        let typed: Vec<_> = "title two lines"
            .chars()
            .map(|key| {
                time(&mut rig, |rig| {
                    rig.key(Key::Text(key.to_string()), Mods::default())
                })
            })
            .collect();
        println!("  a letter typed in the filter: {}", spread(typed));
    }
}
