//! The board on Rune: columns, cards and dragging. rust/docs/spikes/board-drag.md is the write-up.

use clawban_kit::board::{Board, BoardCard, BoardColumn, BoardState, Slot};
use rune::{Color, Cx, El, Tx};
use rune_kit::Kit;

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

pub const PANE: Pane = Pane {
    id: "board_spike",
    title: "Board spike",
    init: |states| states.insert(BoardSpike::new(default_board())),
    view,
    scenes: &[
        ("board_spike", |w| show(w, default_board())),
        ("board_spike/default", |w| show(w, default_board())),
        ("board_spike/dragging", |w| {
            show(w, default_board());
            if let Some(board) = board_mut(w) {
                board.pose_drag("c0-0", Slot::new("doing", 1), [236.0, 118.0], 7.0);
            }
        }),
        ("board_spike/empty-column", |w| {
            let mut columns = default_board();
            columns[1].cards = [].into();
            show(w, columns);
        }),
        ("board_spike/huge", |w| show(w, huge_board())),
        ("board_spike/busy", |w| {
            show(w, huge_board());
            if let Some(spike) = w.states.get_mut::<BoardSpike>() {
                spike.busy = true;
            }
        }),
    ],
    commands: &[Command {
        name: "board-frames",
        about: "Drag through a 2,000-card column for N seconds (default 20) and print what the frames cost; `N busy` changes \
                a card in another column every frame",
        run: drag_frames,
    }],
};

struct BoardSpike {
    board: BoardState,
    /// New data comes in every frame, as from a board whose agents are all at work.
    busy: bool,
}

impl BoardSpike {
    fn new(columns: Vec<BoardColumn>) -> Self {
        Self {
            board: BoardState::new(columns),
            busy: false,
        }
    }
}

/// In the busy scene, gives a card in a short column another height.
pub fn poll(w: &mut Workbench, _now: f64, _tx: &mut Tx) -> bool {
    let Some(spike) = w.states.get_mut::<BoardSpike>().filter(|spike| spike.busy) else {
        return false;
    };
    let mut columns = spike.board.columns().to_vec();
    let mut cards = columns[2].cards.to_vec();
    cards[1].height = if cards[1].height > 60.0 { 58.0 } else { 74.0 };
    columns[2].cards = cards.into();
    spike.board.set_columns(columns);
    true
}

fn board_mut(w: &mut Workbench) -> Option<&mut BoardState> {
    w.states
        .get_mut::<BoardSpike>()
        .map(|spike| &mut spike.board)
}

fn show(w: &mut Workbench, columns: Vec<BoardColumn>) {
    w.states.insert(BoardSpike::new(columns));
    w.open("board_spike");
}

fn view(w: &Workbench, cx: &mut Cx<Workbench>, k: &Kit) -> El {
    match w.states.get::<BoardSpike>() {
        Some(spike) => Board::new(board_mut).build(&spike.board, cx),
        None => empty_state(
            k,
            "Nothing to show",
            "The Board spike pane has no state.",
            None,
        ),
    }
}

const TITLES: [&str; 10] = [
    "Load the store before the window opens",
    "Retry a failed sync with a longer wait each time",
    "Show which agent is waiting",
    "Keep the board's scroll position when switching boards",
    "Rename a column in place",
    "Tint cards by status, off by default",
    "Import a project and match its workflow states to columns, keeping the order people gave them",
    "Close the card panel on Escape",
    "Say why a merge is blocked",
    "Measure a board switch on 300 cards",
];

/// Card heights for one, two and three lines of title, as today's cards come.
const HEIGHTS: [f32; 10] = [58.0, 74.0, 58.0, 92.0, 58.0, 74.0, 108.0, 58.0, 58.0, 74.0];

fn column(index: usize, id: &str, title: &str, color: [u8; 3], count: usize) -> BoardColumn {
    BoardColumn {
        id: id.into(),
        title: title.into(),
        color: Color::srgb_u8(color[0], color[1], color[2]),
        cards: (0..count)
            .map(|i| BoardCard {
                id: format!("c{index}-{i}").into(),
                title: TITLES[(index * 3 + i) % TITLES.len()].into(),
                height: HEIGHTS[(index * 3 + i) % HEIGHTS.len()],
            })
            .collect(),
    }
}

fn default_board() -> Vec<BoardColumn> {
    vec![
        column(0, "backlog", "Backlog", [94, 94, 99], 12),
        column(1, "todo", "To do", [145, 145, 150], 8),
        column(2, "doing", "In progress", [178, 122, 250], 6),
        column(3, "review", "In review", [92, 133, 255], 5),
        column(4, "done", "Done", [77, 204, 133], 9),
    ]
}

fn huge_board() -> Vec<BoardColumn> {
    let mut columns = default_board();
    columns[1] = column(1, "todo", "To do", [145, 145, 150], 2000);
    columns
}

/// Drags a card up and down a 2,000-card column, into the edges that scroll it, by replaying a script through Rune's
/// headless run. Rune prints what each frame cost.
fn drag_frames(args: &[String]) -> Outcome {
    let seconds: u32 = match args.first() {
        Some(seconds) => seconds.parse()?,
        None => 20,
    };
    let scene = match args.get(1).map(String::as_str) {
        None => "board_spike/huge",
        Some("busy") => "board_spike/busy",
        Some(other) => return Err(format!("`{other}`: only `busy` can follow the seconds").into()),
    };
    let script = std::env::temp_dir().join("clawban-board-frames.json");
    std::fs::write(&script, sweep(seconds).to_string())?;
    let frames = (seconds * FPS).to_string();
    let script = script.display().to_string();
    let flags = [
        "--scene", scene, "--size", "1400x900", "--fps", "120", "--script", &script,
    ];
    let flags = flags
        .into_iter()
        .chain(["--frames", &frames])
        .map(str::to_owned);
    Ok(crate::window::app().args(flags).try_run()?)
}

const FPS: u32 = 120;

/// The pointer's moves: the first card picked up, then a hand sweeping the long column, one move a frame.
fn sweep(seconds: u32) -> serde_json::Value {
    let event = |frame: u32, kind: &str, x: f64, y: f64| serde_json::json!({ "t": f64::from(frame) / f64::from(FPS), "type": kind, "x": x, "y": y });
    let start = [
        event(10, "move", 340.0, 141.0),
        event(12, "down", 340.0, 141.0),
    ];
    let moves = (14..seconds * FPS).map(|frame| {
        let t = f64::from(frame - 14) / f64::from(FPS);
        event(
            frame,
            "move",
            640.0 - 300.0 * (-t * 8.0).exp() + 60.0 * (t * 5.0).sin(),
            510.0 - 369.0 * (t * 1.5).cos(),
        )
    });
    start.into_iter().chain(moves).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use clawban_kit::testing::{Golden, Tolerance, assert_golden};
    use serde_json::Value;

    /// The ids of the cards built in a column, top to bottom, from the tree Rune writes.
    fn cards(tree: &Value, column: &str) -> Vec<String> {
        let inside = format!("/rows-{column}/");
        let elements = tree["elements"].as_array().unwrap();
        let mut cards: Vec<(f64, String)> = elements
            .iter()
            .filter(|each| {
                each["role"] == "listitem" && each["path"].as_str().unwrap().contains(&inside)
            })
            .map(|each| {
                (
                    each["rect"][1].as_f64().unwrap(),
                    each["key"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        cards.sort_by(|a, b| a.0.total_cmp(&b.0));
        cards.into_iter().map(|(_, key)| key).collect()
    }

    #[test]
    fn the_drag_script_moves_the_first_card_to_the_third_columns_second_place() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let tree =
            std::env::temp_dir().join(format!("clawban-board-drag-{}.json", std::process::id()));
        let (script, out) = (
            root.join("scripts/board-drag.json"),
            tree.display().to_string(),
        );
        let script = script.display().to_string();
        let flags = [
            "--scene",
            "board_spike/default",
            "--script",
            &script,
            "--frames",
            "200",
            "--tree",
            &out,
        ];
        crate::window::app()
            .args(flags.map(str::to_owned))
            .try_run()
            .unwrap();
        let json = std::fs::read_to_string(&tree).unwrap();
        std::fs::remove_file(&tree).unwrap();
        let tree: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(cards(&tree, "doing")[..3], ["c2-0", "c0-0", "c2-1"]);
        assert_eq!(cards(&tree, "backlog")[0], "c0-1");
    }

    #[test]
    fn matches_the_goldens() {
        for (name, scene) in [
            ("default", "board_spike/default"),
            ("dragging", "board_spike/dragging"),
        ] {
            let size = (1200, 640);
            let golden = Golden {
                area: "board",
                name,
                scene,
                size,
                tolerance: Tolerance::default(),
            };
            assert_golden(crate::pane::alone("board_spike"), &golden);
        }
    }
}
