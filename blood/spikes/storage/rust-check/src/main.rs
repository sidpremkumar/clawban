//! The Rust side of the storage trial: makes the sample folders, and says what the app's own store finds in the ones
//! Blood wrote. Every command works on the folder in `CLAWBAN_HOME` and stops when that is empty.

use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use std::time::Instant;

use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::time::{SystemClock, Timestamp};
use clawban_engine::demo;
use clawban_engine::ports::fakes::Fakes;
use clawban_store::atomic;
use clawban_store::lock::{LockError, LockedRoot};
use clawban_store::paths::{DataRoot, home_override};
use clawban_store::store::Store;
use clawban_store::workspace::{Workspace, file};
use serde_json::{Value, json};

type Done = Result<(), Box<dyn Error>>;

const USAGE: &str = "demo | salt | grow <cards> | pick | open | compare <before folder> <card> <column> <board> <name> \
                     | hold | settings | time <runs>";

fn main() -> Done {
    let root = DataRoot::new(home_override().ok_or("CLAWBAN_HOME is empty")?)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["demo"] => make_demo(&root),
        ["salt"] => salt(&root),
        ["grow", cards] => grow(&root, cards.parse()?),
        ["pick"] => pick(&root),
        ["open"] => open(&root),
        ["compare", before, card, column, board, name] => {
            compare(&DataRoot::new(PathBuf::from(before))?, &root, [card, column, board, name])
        }
        ["hold"] => hold(root),
        ["settings"] => settings(&root),
        ["time", runs] => time(&root, runs.parse()?),
        _ => Err(USAGE.into()),
    }
}

fn load(root: &DataRoot) -> Result<Workspace, Box<dyn Error>> {
    let (store, _) = Store::open(LockedRoot::acquire(root.clone())?, &SystemClock)?;
    Ok((*store.snapshot()).clone())
}

fn json(root: &DataRoot) -> Result<Value, Box<dyn Error>> {
    let bytes = atomic::read(&root.workspace())?.ok_or("no workspace.json")?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// The demo's boards, as `clawban-mcp`'s `mcp_demo` example opens them.
fn make_demo(root: &DataRoot) -> Done {
    root.create()?;
    drop(demo::open(root.path(), &Fakes::at(demo::NOW))?);
    // Opening saves nothing by itself, so the import's own file is what is there.
    println!("{} boards, {} cards", load(root)?.boards.len(), load(root)?.cards.len());
    Ok(())
}

/// Text that is hard to carry.
fn hard_text() -> String {
    let controls: String = (0..=0x1f_u8).map(char::from).collect();
    format!(
        "👩🏽‍💻 🏳️‍🌈 e\u{301} é ﷽ \u{202e}rtl\u{202c} \u{feff} \u{2028} \u{fffd} \u{10ffff} {controls}\u{7f}\u{85} \
         \"quoted\" \\back\\ /slash/ </script> \\ud800 $dollar ${{n}}"
    )
}

/// What a newer build might add.
fn future() -> Value {
    json!({
        "text": hard_text(),
        "whole": [0, -1, u64::MAX, i64::MIN],
        "parts": [0.1, -0.0, 1.5e300, 5e-324, 1e21, 123_456_789.123_456_78],
        "nested": { "": null, "a": [[], {}, [null, true, false]], "schema": 9, "id": "not one" },
    })
}

/// Adds keys no build knows at all five levels, and hard values to the ones it does know.
fn salt(root: &DataRoot) -> Done {
    let mut file = json(root)?;
    file["minor"] = 7.into();
    file["futureTop"] = future();
    file["aaaFirst"] = 1.into();
    for (at, board) in file["boards"].as_array_mut().ok_or("boards")?.iter_mut().enumerate() {
        board["futureBoard"] = json!({ "at": at, "value": future() });
    }
    for (at, card) in file["cards"].as_array_mut().ok_or("cards")?.iter_mut().enumerate() {
        card["futureCard"] = json!({ "at": at, "value": future() });
    }
    for list in file["missions"].as_object_mut().ok_or("missions")?.values_mut() {
        for (at, mission) in list.as_array_mut().ok_or("a mission list")?.iter_mut().enumerate() {
            mission["futureMission"] = json!({ "at": at, "value": future() });
        }
    }
    let sections = file["sections"].as_array_mut().ok_or("sections")?;
    if sections.is_empty() {
        sections.push(json!({ "id": "0A0A0A0A-0A0A-0A0A-0A0A-0A0A0A0A0A0A", "name": "Made up", "sortOrder": 0.0 }));
    }
    for (at, section) in sections.iter_mut().enumerate() {
        section["futureSection"] = json!({ "at": at, "value": future() });
    }

    let cards = file["cards"].as_array_mut().ok_or("cards")?;
    let [first, second, third, fourth, ..] = cards.as_mut_slice() else {
        return Err("the demo has too few cards".into());
    };
    first["title"] = hard_text().into();
    first["notes"] = (hard_text() + "\r\n\t").repeat(20_000).into();
    first["dueDate"] = "0000-01-01T00:00:00Z".into();
    first["sortOrder"] = json!(-0.1);
    second["dueDate"] = "9999-12-31T23:59:59.999Z".into();
    second["sortOrder"] = json!(1.797_693_134_862_315_7e308);
    third["dueDate"] = "1969-12-31T23:59:59.001Z".into();
    third["sortOrder"] = json!(9_007_199_254_740_993.0_f64);
    fourth["dueDate"] = "2024-02-29T12:00:00.100Z".into();
    fourth["sortOrder"] = json!(1e-7);

    atomic::write(&root.workspace(), &serde_json::to_vec_pretty(&file)?)?;
    // Written once more by the store, so the file is byte for byte what the app itself would leave.
    let workspace = load(root)?;
    file::save(root, &workspace)?;
    println!("unknown fields: {:?}", workspace.unknown().names());
    Ok(())
}

/// Repeats the demo's cards until there are `wanted`.
fn grow(root: &DataRoot, wanted: usize) -> Done {
    let mut workspace = load(root)?;
    let models: Vec<Card> = workspace.cards.iter().cloned().collect();
    for (n, model) in models.iter().cycle().take(wanted.saturating_sub(models.len())).enumerate() {
        let mut card = model.clone();
        let mut id = [0xAB; 16];
        id[..8].copy_from_slice(&u64::try_from(n)?.to_be_bytes());
        card.id = CardId::from_bytes(id);
        card.title = format!("{} {n}", model.title);
        workspace.cards.push(card);
    }
    file::save(root, &workspace)?;
    println!("{} cards, {} bytes", workspace.cards.len(), std::fs::metadata(root.workspace())?.len());
    Ok(())
}

/// A card, a column of its board that it isn't in, and that board: `<card> <column> <board>`.
fn pick(root: &DataRoot) -> Done {
    let workspace = load(root)?;
    let board = workspace.boards.iter().find(|b| b.columns.len() > 1 && !workspace.cards.on(b.id).is_empty());
    let board = board.ok_or("no board to try")?;
    let card = &workspace.cards.on(board.id)[0];
    let column = board.columns.iter().rfind(|c| c.id != card.column_id && !c.hidden).ok_or("no other column")?;
    println!("{} {} {}", card.id, column.id, board.id);
    Ok(())
}

/// Opens the folder as the app does, and says what is in it.
fn open(root: &DataRoot) -> Done {
    match LockedRoot::acquire(root.clone()) {
        Err(LockError::Held { pid }) => return Err(format!("refused: held by {pid:?}").into()),
        locked => {
            let (store, found) = Store::open(locked?, &SystemClock)?;
            let now = store.snapshot();
            let missions: usize = now.missions.values().map(|m| m.len()).sum();
            println!(
                "{found:?}: {} boards, {missions} missions, {} cards, {} sections, unknown {:?}",
                now.boards.len(),
                now.cards.len(),
                now.sections.len(),
                now.unknown().names()
            );
        }
    }
    Ok(())
}

/// The two folders differ in one card's column and one board's name, and in nothing else.
fn compare(before: &DataRoot, after: &DataRoot, [card, column, board, name]: [&str; 4]) -> Done {
    let (card, column, board): (CardId, _, BoardId) = (card.parse()?, column.parse()?, board.parse()?);

    // As the store sees them. A workspace holds the unknown fields too.
    let (mut wanted, found) = (load(before)?, load(after)?);
    if wanted == found {
        return Err("nothing changed at all".into());
    }
    let was = wanted.cards.edit(card, |c| std::mem::replace(&mut c.column_id, column)).ok_or("no such card")?;
    let renamed = wanted.boards.get_mut(board).ok_or("no such board")?;
    let old = std::mem::replace(&mut renamed.name, name.to_owned());
    if was == column || old == name {
        return Err("a change that changes nothing proves nothing".into());
    }
    if wanted != found {
        return Err("the store finds other differences than the two intended ones".into());
    }

    // As plain JSON, which also has what is nested too deep for the store to keep.
    let (mut wanted, found) = (json(before)?, json(after)?);
    let find = |list: &mut Value, id: String| -> Result<usize, Box<dyn Error>> {
        let list = list.as_array().ok_or("not a list")?;
        list.iter().position(|item| item["id"] == id.as_str()).ok_or_else(|| "no such id".into())
    };
    let at = find(&mut wanted["cards"], card.to_string())?;
    wanted["cards"][at]["columnID"] = json!(column);
    let at = find(&mut wanted["boards"], board.to_string())?;
    wanted["boards"][at]["name"] = name.into();
    if wanted != found {
        return Err("the JSON has other differences than the two intended ones".into());
    }

    // And as bytes: what Blood left is what the app would have written.
    let same = serde_json::to_vec_pretty(&wanted)? == std::fs::read(after.workspace())?;
    println!("only the two intended differences; byte for byte what Rust writes: {same}");
    Ok(())
}

/// Reads the settings and writes them, as the app does; made-up ones when there are none.
fn settings(root: &DataRoot) -> Done {
    use clawban_store::settings::{Saved, Settings};
    if !root.settings().exists() {
        let made_up = json!({ "schema": 1, "minor": 4, "future": { "a": [1, null] },
            "app": { "later": hard_text(), "tourSeen": true }, "captain": { "instructions": hard_text() } });
        atomic::write(&root.settings(), &serde_json::to_vec_pretty(&made_up)?)?;
    }
    let saved = Saved::<Settings>::load(root, Timestamp::from_unix(0))?;
    if !saved.value.app.tour_seen || saved.value.captain.instructions != hard_text() {
        return Err("a setting is gone".into());
    }
    Ok(saved.save()?)
}

/// Holds the folder until its input ends.
fn hold(root: DataRoot) -> Done {
    let _locked = LockedRoot::acquire(root)?;
    println!("held by {}", std::process::id());
    std::io::stdin().read_to_end(&mut Vec::new())?;
    Ok(())
}

/// The middle of `runs` loads and saves, without opening a store around them.
fn time(root: &DataRoot, runs: usize) -> Done {
    use clawban_store::migrate::Context;
    use clawban_store::seed::Seed;
    let (mut loads, mut saves) = (Vec::new(), Vec::new());
    for _ in 0..runs {
        let context = Context::new(Timestamp::from_unix(0), Seed::fixed([0; 16]));
        let start = Instant::now();
        let loaded = file::load(root, context)?.ok_or("no workspace.json")?;
        loads.push(start.elapsed());
        let start = Instant::now();
        file::save(root, &loaded.workspace)?;
        saves.push(start.elapsed());
    }
    loads.sort();
    saves.sort();
    println!("rust: load {:?}, save {:?} (middle of {runs})", loads[runs / 2], saves[runs / 2]);
    Ok(())
}
