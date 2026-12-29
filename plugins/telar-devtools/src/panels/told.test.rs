use telar::backend::{PanelFact, PanelNode, PanelRow, PanelTable};

use super::*;

fn seconds(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn entry(what: &str, with: Option<&str>, course: PanelCourse) -> PanelEntry {
    PanelEntry {
        what: what.into(),
        with: with.map(Into::into),
        about: None,
        at: seconds(1.0),
        course,
    }
}

fn texts(line: &Line) -> Vec<&str> {
    line.cells.iter().map(|cell| cell.text.as_str()).collect()
}

fn table(rows: &[(&str, &str)]) -> PanelBlock {
    let row = |(key, name): &(&str, &str)| PanelRow {
        key: (*key).into(),
        cells: vec![(*name).into(), 3.into()],
        controls: Vec::new(),
        opens: false,
    };
    PanelBlock::Table(PanelTable {
        headers: vec!["Name".into(), "Size".into()],
        rows: rows.iter().map(row).collect(),
        omitted: 0,
    })
}

#[test]
fn a_value_is_written_as_what_it_is() {
    let written = |cell: PanelCell| Said::of(&cell).text;
    assert_eq!(written(3.into()), "3");
    assert_eq!(written(2.5.into()), "2.5");
    assert_eq!(written(true.into()), "yes");
    assert_eq!(written(seconds(0.0425).into()), "42 ms");
    assert_eq!(written(seconds(1.64).into()), "1.6 s");
    assert_eq!(written(seconds(125.0).into()), "2:05");
    assert_eq!(written(seconds(3_725.0).into()), "1:02:05");
    let long = "x".repeat(70_000);
    assert!(written(long.into()).ends_with('…'), "one cut short says so");
}

#[test]
fn durations_and_numbers_sort_by_how_much_they_are() {
    let sort = |cell: PanelCell| Said::of(&cell).sort;
    assert_eq!(sort(seconds(90.0).into()), CellValue::Number(90.0));
    assert_eq!(sort(12.into()), CellValue::Number(12.0));
    assert_eq!(
        sort("12".into()),
        CellValue::Text("12".into()),
        "an id is words"
    );
}

#[test]
fn what_happened_is_told_newest_first_with_how_it_went() {
    let panels = Panels::new();
    panels.elapsed.set(seconds(4.5));
    let ended = |tone| PanelCourse::Ended {
        lasted: seconds(0.2),
        tone,
    };
    panels.history.set(Kept::new(PanelHistory {
        entries: vec![
            entry("Connect", None, ended(PanelTone::Success)),
            entry("Send", Some("hello"), ended(PanelTone::Danger)),
            entry("Received", None, PanelCourse::Moment),
            entry("Reconnect", None, PanelCourse::Running),
        ],
        dropped: 10,
    }));
    let lines = history_lines(panels, None);
    let lines: Vec<_> = lines.iter().map(texts).collect();
    assert_eq!(
        lines,
        [
            ["0:01.0", "Reconnect", "3.5 s · running"],
            ["0:01.0", "Received", "–"],
            ["0:01.0", "Send · hello", "200 ms · failed"],
            ["0:01.0", "Connect", "200 ms"],
        ]
    );
    let first = &history_lines(panels, None)[3];
    assert_eq!(
        first.opens,
        Opened::Entry(10),
        "counted with those let go of"
    );
    let history = panels.history.get();
    assert_eq!(
        super::entry(&history, 10).map(|entry| entry.what),
        Some("Connect".into())
    );
    assert!(super::entry(&history, 9).is_none());
}

#[test]
fn how_long_has_a_column_once_something_took_time() {
    let panels = Panels::new();
    let labels = |course| {
        panels.history.set(Kept::new(PanelHistory {
            entries: vec![
                entry("Received", None, PanelCourse::Moment),
                entry("Send", None, course),
            ],
            dropped: 0,
        }));
        let columns = history_columns(panels).into_iter();
        columns.map(|column| column.label).collect::<Vec<_>>()
    };
    assert_eq!(labels(PanelCourse::Moment), ["When", "What"]);
    assert_eq!(labels(PanelCourse::Running), ["When", "What", "How long"]);
}

#[test]
fn a_search_keeps_the_lines_that_hold_it_whatever_its_case() {
    let lines = || table_lines(&table(&[("1", "Cursor"), ("2", "Layer")]));
    let names = |search| -> Vec<String> {
        let found = found(lines(), search).into_iter();
        found.map(|line| line.cells[0].text.clone()).collect()
    };
    assert_eq!(names("  "), ["Cursor", "Layer"]);
    assert_eq!(names(" cUR "), ["Cursor"]);
    assert!(names("nothing").is_empty());
}

#[test]
fn an_open_row_is_found_in_whichever_table_holds_it() {
    let blocks = [table(&[("1", "Cursor")]), table(&[("2", "Layer")])].map(Kept::new);
    let (facts, controls) = open_row(&blocks, "2").expect("the row");
    let facts: Vec<_> = facts
        .iter()
        .map(|fact| (fact.label.as_str(), fact.value.text.as_str()))
        .collect();
    assert_eq!(facts, [("Name", "Layer"), ("Size", "3")]);
    assert!(controls.is_empty());
    assert!(open_row(&blocks, "3").is_none());
}

#[test]
fn columns_too_narrow_to_read_take_the_least_they_read_at() {
    let columns = table_columns(&table(&[("1", "Cursor")]));
    assert_eq!(
        columns
            .iter()
            .map(|column| column.at_end)
            .collect::<Vec<_>>(),
        [false, true],
        "numbers sit at the end"
    );
    assert_eq!(fitted(columns.clone(), 400.0), columns);
    let narrow = fitted(columns, 100.0);
    assert!(narrow.iter().all(|column| column.width != Width::Shared));
}

#[test]
fn each_part_is_told_by_its_place_among_those_of_its_kind() {
    let facts = |label: &str| {
        PanelBlock::Facts(vec![PanelFact {
            label: label.into(),
            value: 1.into(),
        }])
    };
    let blocks = [
        facts("a"),
        PanelBlock::Heading("Queue".into()),
        facts("b"),
        table(&[]),
    ];
    let parts = parts(&blocks.map(Kept::new));
    let places: Vec<_> = parts
        .iter()
        .map(|part| (part.kind, part.nth, part.under.as_deref()))
        .collect();
    assert_eq!(
        places,
        [
            (Kind::Facts, 0, None),
            (Kind::Heading, 0, Some("Queue")),
            (Kind::Facts, 1, Some("Queue")),
            (Kind::Table, 0, Some("Queue")),
        ]
    );
}

#[test]
fn a_value_is_a_tree_whose_parts_keep_their_names() {
    let part = |depth, name: &str, value: &str| PanelNode {
        depth,
        name: name.into(),
        value: value.into(),
    };
    let items = tree_items(&PanelBlock::Data(PanelData {
        label: "Body".into(),
        nodes: vec![
            part(0, "", "Message"),
            part(1, "to", "[1]"),
            part(2, "0", "\"ada\""),
            part(1, "id", "7"),
        ],
        omitted: 0,
    }));
    assert_eq!(items.len(), 1);
    assert_eq!(&*items[0].label, "Body: Message");
    let inside = items[0].child_nodes();
    let labels: Vec<_> = inside.iter().map(|node| &*node.label).collect();
    assert_eq!(labels, ["to: [1]", "id: 7"]);
    assert_eq!(&*inside[0].child_nodes()[0].label, "0: \"ada\"");
}
