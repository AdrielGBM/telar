//! The cells of a [`table`](crate::table) copied as text: rows on lines, cells parted by tabs, as spreadsheets and editors take a table pasted in them.

use telar::{copy_to_clipboard, untrack};

use crate::collections::table::cell_choice::CellChoice;
use crate::collections::table::pipeline::Lines;
use crate::collections::table::table_state::{CellAt, Table};
use crate::shared::rows::{GridRow, RowKey};
use crate::strings;

/// A block of cells by what each says, a row of them after another.
type Block = Vec<Vec<String>>;

/// `text` as it stands between tabs: in quotes, those it holds doubled, where it holds what parts cells or a quote, which would otherwise be read as one.
fn quoted(text: String) -> String {
    match text.contains(['\t', '\n', '\r', '"']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text,
    }
}

/// `blocks` as text, a blank line between each and the next.
fn tab_separated(blocks: Vec<Block>) -> String {
    let line = |cells: Vec<String>| {
        let cells = cells.into_iter().map(quoted);
        cells.collect::<Vec<_>>().join("\t")
    };
    let blocks = blocks.into_iter().map(|rows| {
        let lines = rows.into_iter().map(line);
        lines.collect::<Vec<_>>().join("\n")
    });
    blocks.collect::<Vec<_>>().join("\n\n")
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// What the cell in `column` of `row` says, blank where the row has none there.
    fn text_at(&self, rows: &Lines<K, C>, row: usize, column: usize) -> String {
        let column = &self.columns.peek()[column].key;
        let cell = rows[row].cell(column);
        cell.map_or_else(String::new, |cell| cell.text.get())
    }

    /// The cells chosen, a block for each range that chooses some with those taken away from it left blank, or the one under the cursor of the grid while none is, each said as it is now whether or not its row is built.
    fn copied_cells(&self, cells: CellChoice<K, C>) -> Vec<Block> {
        let rows = cells.rows.peek();
        let chosen = cells.chosen_now();
        let of_range = chosen.blocks().filter_map(|block| {
            let across = || block.columns.clone();
            let chooses_in = |row| across().any(|column| chosen.holds(row, column));
            let said = |row| {
                let text = |column| {
                    chosen
                        .holds(row, column)
                        .then(|| self.text_at(&rows, row, column))
                };
                across()
                    .map(|column| text(column).unwrap_or_default())
                    .collect()
            };
            let any = block.rows.clone().any(chooses_in);
            any.then(|| block.rows.clone().map(said).collect())
        });
        let blocks: Vec<Block> = of_range.collect();
        if !blocks.is_empty() {
            return blocks;
        }
        let under_the_cursor = self.grid().cursor().and_then(|at| {
            let lines = self.grid().entries();
            let line = &lines[lines.position(at.row.as_ref().entry()?)?];
            let columns = self.columns.peek();
            let column = columns.iter().position(|column| column.key == at.column)?;
            let said = self.summed_text(line, column).unwrap_or_else(|| {
                let cell = line.cell(&columns[column].key);
                cell.map_or_else(String::new, |cell| cell.text.get())
            });
            line.shown_under().is_none().then(|| vec![vec![said]])
        });
        Vec::from_iter(under_the_cursor)
    }

    /// Whether copying finds a cell, followed: one chosen, or the one under the cursor.
    pub(crate) fn has_cells_to_copy(&self, cells: CellChoice<K, C>) -> bool {
        let cursor = self.grid().cursor();
        let says = |at: CellAt<K, C>| at.row.entry().is_some_and(|row| !row.is_one_cell());
        cells.chooses_any() || cursor.is_some_and(says)
    }

    /// Puts the cells chosen on the clipboard, and tells a reader it did.
    pub(crate) fn copy_cells(&self, cells: CellChoice<K, C>) {
        let blocks = untrack(|| self.copied_cells(cells));
        if blocks.is_empty() {
            return;
        }
        copy_to_clipboard(tab_separated(blocks));
        cells.say(strings::text(strings::COPIED));
    }
}

#[cfg(test)]
#[path = "cell_copy.test.rs"]
mod tests;
