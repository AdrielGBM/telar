use super::*;

fn blocks(blocks: &[&[&[&str]]]) -> String {
    let owned = |block: &&[&[&str]]| {
        let rows = block.iter();
        rows.map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
            .collect()
    };
    tab_separated(blocks.iter().map(owned).collect())
}

#[test]
fn cells_are_parted_by_tabs_rows_by_lines_and_blocks_by_a_blank_line() {
    assert_eq!(
        blocks(&[&[&["a", "b"], &["", "d"]], &[&["e"]]]),
        "a\tb\n\td\n\ne"
    );
}

#[test]
fn a_cell_that_holds_what_parts_cells_is_quoted_and_its_quotes_doubled() {
    assert_eq!(blocks(&[&[&["a\tb", "c\nd"]]]), "\"a\tb\"\t\"c\nd\"");
    assert_eq!(blocks(&[&[&["5\" nail"]]]), "\"5\"\" nail\"");
    assert_eq!(blocks(&[&[&["=1+1, as it is"]]]), "=1+1, as it is");
}
