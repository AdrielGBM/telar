use super::*;

/// The cells `ranges` choose of `rows` in `columns`, by what each is named by.
fn chosen(ranges: &CellRanges<char, u8>, rows: &str, columns: &[u8]) -> Vec<String> {
    let row = |key: &char| rows.chars().position(|row| row == *key);
    let column = |key: &u8| columns.iter().position(|column| column == key);
    let count = rows.chars().count();
    let chosen = Chosen::of(ranges, (count, &row), (columns.len(), &column));
    let cells = rows.chars().enumerate().flat_map(|(at, row)| {
        let across = columns.iter().enumerate();
        across.map(move |(column, key)| ((at, column), format!("{row}{key}")))
    });
    cells
        .filter(|((row, column), _)| chosen.holds(*row, *column))
        .map(|(_, cell)| cell)
        .collect()
}

fn between(from: (char, u8), to: (char, u8)) -> CellRange<char, u8> {
    CellRange::new(
        CellSpan::Between(from.0, to.0),
        CellSpan::Between(from.1, to.1),
    )
}

#[test]
fn a_range_holds_what_stands_between_its_corners_as_they_are_shown() {
    let ranges = between(('a', 2), ('b', 1)).into();
    assert_eq!(chosen(&ranges, "abc", &[1, 2, 3]), ["a1", "a2", "b1", "b2"]);
    assert_eq!(
        chosen(&ranges, "acb", &[2, 1]),
        ["a2", "a1", "c2", "c1", "b2", "b1"]
    );
}

#[test]
fn a_range_holds_nothing_while_a_corner_is_gone() {
    let ranges = between(('a', 1), ('c', 2)).into();
    assert!(chosen(&ranges, "ab", &[1, 2]).is_empty());
    assert!(chosen(&ranges, "abc", &[1]).is_empty());
    assert_eq!(chosen(&ranges, "ac", &[1, 2]).len(), 4);
}

#[test]
fn a_whole_row_or_column_takes_in_what_comes() {
    let row = CellRange::row(&'b').into();
    assert_eq!(chosen(&row, "abc", &[1, 2]), ["b1", "b2"]);
    assert_eq!(chosen(&row, "b", &[1, 2, 3]), ["b1", "b2", "b3"]);
    let column = CellRange::column(&2).into();
    assert_eq!(chosen(&column, "abc", &[1, 2]), ["a2", "b2", "c2"]);
    let every = CellRange::every().into();
    assert_eq!(chosen(&every, "ab", &[1, 2]).len(), 4);
    assert!(chosen(&every, "", &[1, 2]).is_empty());
}

#[test]
fn the_last_range_that_holds_a_cell_says_whether_it_is_chosen() {
    let mut ranges = CellRanges::from(between(('a', 1), ('b', 2)));
    let away = CellRange {
        takes_away: true,
        ..CellRange::cell(&'a', &1)
    };
    ranges.push(away);
    assert_eq!(chosen(&ranges, "ab", &[1, 2]), ["a2", "b1", "b2"]);
    ranges.push(CellRange::cell(&'a', &1));
    assert_eq!(ranges.ranges().len(), 2, "the one with its corners is gone");
    assert_eq!(chosen(&ranges, "ab", &[1, 2]).len(), 4);
}

#[test]
fn the_last_range_is_stretched_from_where_it_started() {
    let mut ranges: CellRanges<_, _> = [CellRange::cell(&'a', &1), CellRange::row(&'b')]
        .into_iter()
        .collect();
    ranges.stretch((&'c', &2));
    assert_eq!(
        chosen(&ranges, "abc", &[1, 2]),
        ["a1", "b1", "b2", "c1", "c2"]
    );
}
