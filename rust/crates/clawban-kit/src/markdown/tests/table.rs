use crate::markdown::{Alignment, Part, Table, column_widths, split_tables};

fn tables(text: &str) -> Vec<Table> {
    let parts = split_tables(text).into_iter();
    parts
        .filter_map(|part| match part {
            Part::Table(table) => Some(table),
            Part::Text(_) => None,
        })
        .collect()
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|cell| (*cell).to_owned()).collect()
}

fn text(text: &str) -> Part {
    Part::Text(text.to_owned())
}

#[test]
fn basic_table() {
    let source = "| Host | What it does | Ticket |\n|---|---|---|\n| skippy | Skippy's **webhooks** | PLA-1039 |\n\
                  | api | `serve` traffic | [PLA-1](https://linear.app/x) |";
    let table = Table {
        header: row(&["Host", "What it does", "Ticket"]),
        alignments: vec![Alignment::Leading; 3],
        rows: vec![
            row(&["skippy", "Skippy's **webhooks**", "PLA-1039"]),
            row(&["api", "`serve` traffic", "[PLA-1](https://linear.app/x)"]),
        ],
    };
    assert_eq!(split_tables(source), [Part::Table(table)]);
}

#[test]
fn alignment_and_optional_outer_pipes() {
    let tables = tables("a | b | c | d\n:--- | :-: | --: | ---\n1 | 2 | 3 | 4");
    let [table] = tables.as_slice() else {
        panic!("{tables:?}");
    };
    use Alignment::{Center, Leading, Trailing};
    assert_eq!(table.alignments, [Leading, Center, Trailing, Leading]);
    assert_eq!(table.header, ["a", "b", "c", "d"]);
    assert_eq!(table.rows, [["1", "2", "3", "4"]]);
}

#[test]
fn escaped_pipe() {
    let tables = tables("| cmd | note |\n|---|---|\n| `a \\| b` | x\\|y |");
    assert_eq!(tables[0].rows, [["`a | b`", "x|y"]]);
}

#[test]
fn ragged_rows_are_padded_or_cut() {
    let tables = tables("| a | b | c |\n|---|---|---|\n| 1 |\n| 1 | 2 | 3 | 4 | 5 |");
    assert_eq!(tables[0].rows, [["1", "", ""], ["1", "2", "3"]]);
}

#[test]
fn a_paragraph_with_pipes_stays_text() {
    for source in [
        "Pipe it: `ls | grep x` then | sort.\nNext line here.",
        "a | b\n---",
        // The dashes don't match the header.
        "| a | b |\n|---|---|---|",
        "```\n| a | b |\n|---|---|\n```",
    ] {
        assert_eq!(split_tables(source), [text(source)]);
    }
}

#[test]
fn a_header_still_arriving_stays_text_until_its_dashes() {
    let source = "Hosts:\n\n| Host | Ticket |";
    assert_eq!(split_tables(source), [text(source)]);
    let tables = tables("Hosts:\n\n| Host | Ticket |\n|---|---|");
    assert!(tables[0].rows.is_empty());
}

#[test]
fn a_table_between_paragraphs() {
    let source = "Here they are:\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nThat's **all**.\nBye";
    let table = Table {
        header: row(&["a", "b"]),
        alignments: vec![Alignment::Leading; 2],
        rows: vec![row(&["1", "2"])],
    };
    assert_eq!(
        split_tables(source),
        [
            text("Here they are:"),
            Part::Table(table),
            text("That's **all**.\nBye")
        ]
    );
    // A line without a pipe ends the table, blank line or not.
    let parts = split_tables("| a |\n|---|\n| 1 |\nAfter");
    assert_eq!(parts.last(), Some(&text("After")));
}

#[test]
fn widths_of_columns() {
    // They fit: their own widths.
    assert_eq!(column_widths(&[50.0, 100.0], 300.0, 64.0), [50.0, 100.0]);
    // Narrow ones keep theirs, and the wide ones share the rest.
    let shared = column_widths(&[60.0, 400.0, 500.0], 300.0, 64.0);
    assert_eq!(shared, [60.0, 120.0, 120.0]);
    // Too many: never below the floor.
    assert_eq!(column_widths(&[200.0; 3], 90.0, 64.0), [64.0; 3]);
}
