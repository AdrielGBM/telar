//! A table of a document, drawn as the catalog draws one: its cells wrap, and it scrolls sideways once its columns have no more room to give.

use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::{
    Align, ControlSize, Inherited, LayoutError, LayoutItem, Props, Reactive, TextAlign,
    measure_text,
};
use telar_components::{
    CellProps, ResizableTokens, TableColumnProps, TableContent, TableProps, TableRowProps,
    TableTokens, cell, metrics, table, table_column, table_row,
};

use crate::document::{BlockId, CellAlign, Row, Words};
use crate::strings;
use crate::view::drawing::Drawing;
use crate::view::words::{ParagraphProps, paragraph};

/// The narrowest a column is drawn, as a share of the document's text, however short its head is.
const NARROWEST: f32 = 6.0;

/// Room for a head to be measured on one line, however long.
const UNWRAPPED: f32 = 1.0e6;

/// What a [`data_table`] draws.
#[derive(Props)]
pub(crate) struct DataTableProps {
    #[props(into)]
    pub(crate) columns: Reactive<Rc<[Option<CellAlign>]>>,
    #[props(into)]
    pub(crate) head: Reactive<Rc<[Words]>>,
    #[props(into)]
    pub(crate) rows: Reactive<Rc<[Row]>>,
    pub(crate) drawing: Drawing,
}

/// A table: its head naming each column, and its rows under it, each kept while it is there.
pub(crate) fn data_table(props: DataTableProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let content = content(props);
    table(
        TableProps::props()
            .label(Reactive::of(|| strings::text(strings::TABLE)))
            .children(content)
            .build(),
    )
}

fn content(props: DataTableProps) -> TableContent<BlockId, usize> {
    let DataTableProps {
        columns,
        head,
        rows,
        drawing,
    } = props;
    markup(move |table| {
        let aligned = columns.get();
        for (at, words) in head.get().iter().enumerate() {
            let column = TableColumnProps::props()
                .key(at)
                .label(words.text.to_string())
                .align(across(aligned.get(at).copied().flatten()))
                .narrowest(narrowest(&words.text))
                .wrap(true);
            MarkupCall::call(table, column.build(), table_column)?;
        }
        let drawing = drawing.clone();
        MarkupEach::each(
            table,
            move || rows.get().to_vec(),
            |row| row.id,
            move |lines, row| {
                let (drawing, aligned) = (drawing.clone(), Rc::clone(&aligned));
                let cells = markup(move |cells| {
                    for at in 0..aligned.len() {
                        let said =
                            move || row.with(|row| row.cells.get(at).cloned().unwrap_or_default());
                        let (drawing, align) = (drawing.clone(), across(aligned[at]));
                        let drawn = markup(move |content| {
                            let words = ParagraphProps::props()
                                .words(Reactive::of(said))
                                .drawing(drawing.clone())
                                .align(match align {
                                    Align::Start => TextAlign::Start,
                                    Align::Center => TextAlign::Center,
                                    Align::End => TextAlign::End,
                                });
                            MarkupCall::call(content, words.build(), paragraph)
                        });
                        let props = CellProps::props()
                            .column(at)
                            .text(Reactive::of(move || said().text.to_string()))
                            .children(drawn);
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    Ok(())
                });
                MarkupCall::call(
                    lines,
                    TableRowProps::props().children(cells).build(),
                    table_row,
                )
            },
            0.0,
        )
    })
}

/// Which side of its column a cell keeps to, a table read from right to left keeping to the right what says nothing.
fn across(align: Option<CellAlign>) -> Align {
    match align {
        None => Align::Start,
        Some(CellAlign::Center) => Align::Center,
        Some(CellAlign::Left) => Align::Start,
        Some(CellAlign::Right) => Align::End,
    }
}

/// How narrow a column headed by `head` may get: as wide as its head on one line, so none is cut.
fn narrowest(head: &str) -> f32 {
    let style = Inherited::initial().text;
    let least = style.font_size * NARROWEST;
    let style = style.with_font_weight(metrics::strong_weight());
    let drawn = measure_text(head, None, UNWRAPPED, &style).0;
    let rule = ResizableTokens::current().thickness() / 2.0;
    let beside = TableTokens::current().pad_x(ControlSize::Regular) * 2.0 + rule;
    least.max((drawn + beside).ceil() + 1.0)
}
