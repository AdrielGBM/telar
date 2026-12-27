//! The blocks of a document too long to lay out whole: only those its scroll shows are built.

use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Container, LayoutError, LayoutItem, LayoutStyle, Props, Reactive, ScrollViewport, VirtualList,
    VirtualRows, box_item, memo, use_direction, use_direction_at,
};

use crate::document::{Block, BlockId, Blocks};
use crate::view::blocks::shown;
use crate::view::copied::copied;
use crate::view::drawing::{Drawing, MarkdownTokens};
use crate::view::one_block::{OneBlockProps, one_block};

/// What a block not built yet is taken to be tall: a paragraph of a few lines. It is the mean of the ones built from the first of them on.
const ESTIMATE: f32 = 96.0;
/// How far past each edge of the view blocks are built.
const OVERSCAN: f32 = 480.0;

/// The blocks of a document one under another as `viewport` shows them. A block that is not built is copied as its words and reached by the names of its titles as one that is.
#[derive(Props)]
pub(crate) struct BlocksInViewProps {
    #[props(into)]
    pub(crate) blocks: Reactive<Blocks>,
    pub(crate) drawing: Drawing,
    pub(crate) viewport: ScrollViewport,
}

pub(crate) fn blocks_in_view(props: BlocksInViewProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let BlocksInViewProps {
        blocks,
        drawing,
        viewport,
    } = props;
    let drawing = Drawing {
        in_rows: true,
        ..drawing
    };
    let tokens = memo(MarkdownTokens::current);
    let drawn = memo(move || shown(&blocks.get()));
    let rows: VirtualRows<BlockId> = VirtualRows::measured(viewport, ESTIMATE);
    rows.copies({
        let drawing = drawing.clone();
        move || {
            let around = drawing
                .root
                .get()
                .map_or_else(use_direction, use_direction_at);
            let copy = |block: &Rc<Block>| Some((block.id, copied(block, &drawing, around)?));
            drawn.with(|blocks| blocks.iter().filter_map(copy).collect::<Vec<_>>())
        }
    });
    rows.page_anchors({
        let drawing = drawing.clone();
        move || drawn.with(|blocks| anchors(blocks, &drawing))
    });
    let list = VirtualList::new(
        LayoutStyle::new().flex_column(),
        rows,
        OVERSCAN,
        move || drawn.get(),
        |block: &Rc<Block>| block.id,
        move |place, block| {
            let props = OneBlockProps::props()
                .place(place)
                .block(block)
                .drawing(drawing.clone());
            let held = one_block(props.build())?;
            let above = move || match place.get() {
                0 => 0.0,
                _ => tokens.get().gap(),
            };
            let style = move || LayoutStyle::new().flex_column().pad_top(above());
            let row = Container::new(style(), vec![held])?.styled_by(style);
            Ok(box_item(row))
        },
    )?;
    Ok(box_item(list))
}

/// The names of `blocks` a link reaches: of the titles each holds, and of the words its footnotes go back to.
fn anchors(blocks: &[Rc<Block>], drawing: &Drawing) -> Vec<(BlockId, Arc<str>)> {
    let outline = drawing.outline.get();
    let mut named = Vec::new();
    for block in blocks {
        let (titles, notes) = outline.reached_in(block);
        named.extend(titles.into_iter().map(|title| (block.id, title)));
        let notes = notes.into_iter().map(|note| drawing.reference_name(note));
        named.extend(notes.map(|name| (block.id, name)));
    }
    named
}
