use super::*;
use crate::clipboard_support::{install_thread_clipboard, take_copied};

/// What the copy chord, the one a field answers, puts on the clipboard.
fn copied_from(stage: &mut Stage) -> Option<String> {
    install_thread_clipboard();
    take_copied();
    stage.chord(Key::Char('c'), ctrl());
    take_copied().map(|content| content.text)
}

fn copy(sheet: &mut Sheet) -> Option<String> {
    copied_from(&mut sheet.stage)
}

/// The cells chosen are copied a row to a line, in the order the rows are sorted in, and a reader is told.
#[test]
fn the_cells_chosen_are_copied_as_they_are_shown() {
    let mut sheet = Sheet::of(4);
    sheet.click("a1");
    sheet.click_with("b2", shift());
    assert_eq!(copy(&mut sheet).as_deref(), Some("a1\tb1\na2\tb2"));
    assert_eq!(sheet.said(), "Copied");
    sheet.sort.set(vec![TableSort {
        column: "name",
        direction: SortDirection::Descending,
    }]);
    sheet.stage.settle();
    assert_eq!(copy(&mut sheet).as_deref(), Some("a2\tb2\na1\tb1"));
}

/// With none chosen the cell under the cursor is copied, and from the header nothing is.
#[test]
fn with_none_chosen_the_cell_of_the_cursor_is_copied() {
    let mut sheet = Sheet::of(3);
    sheet.click("b1");
    sheet.ranges.set(Ranges::default());
    sheet.stage.settle();
    assert_eq!(copy(&mut sheet).as_deref(), Some("b1"));
    for _ in 0..2 {
        sheet.stage.key(NamedKey::ArrowUp);
    }
    assert_eq!(sheet.cursor(), "B");
    sheet.ranges.set(Ranges::default());
    sheet.stage.settle();
    assert_eq!(copy(&mut sheet), None);
}

/// Each range is a block of its own, a blank line between, with the cells taken away from it left blank.
#[test]
fn several_ranges_are_copied_one_after_another() {
    let mut sheet = Sheet::of(4);
    sheet.click("a0");
    sheet.click_with("b1", shift());
    sheet.click_with("b0", ctrl());
    sheet.click_with("c3", ctrl());
    assert_eq!(copy(&mut sheet).as_deref(), Some("a0\t\na1\tb1\n\nc3"));
}

/// Rows that are chosen and not built are copied too, each saying what it says now.
#[test]
fn rows_out_of_view_are_copied_with_the_rest() {
    let mut sheet = Sheet::of(500);
    sheet.click("b3");
    sheet.stage.chord(Key::Named(NamedKey::Space), ctrl());
    let copied = copy(&mut sheet).expect("the column is copied");
    let lines: Vec<_> = copied.lines().collect();
    assert_eq!(lines.len(), 500);
    assert_eq!((lines[0], lines[499]), ("b0", "b499"));
}

/// A table whose rows are chosen leaves the copy chord alone.
#[test]
fn a_table_whose_rows_are_chosen_copies_nothing() {
    let mut stage = Stage::new(|| {
        let columns = vec![Col::new("name", "A"), Col::new("size", "B")];
        let props = TableProps::props()
            .children(content(columns, || rows_of(3)))
            .selection(signal(Vec::<Arc<str>>::new()))
            .label("Rows");
        table(props.build()).expect("the table builds")
    });
    stage.click(Role::GridCell, "b1");
    assert_eq!(copied_from(&mut stage), None);
}
