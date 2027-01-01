[logic]
use crate::document::{Block, BlockKind};
use crate::view::code_block::{CodeBlockProps, code_block};
use crate::view::data_table::{DataTableProps, data_table};
use crate::view::drawing::{Drawing, MarkdownTokens, direction};
use crate::view::list_items::{ListItemsProps, list_items};
use crate::view::picture_box::{PictureBoxProps, picture_box};
use crate::view::quoted::{QuotedProps, quoted};
use crate::view::words::{ParagraphProps, paragraph, words_for};
use std::rc::Rc;
use std::sync::Arc;
use telar_components::{SeparatorProps, separator};

/// A block drawn as what it is, those it holds in turn.
pub(crate) struct Props {
    /// Where it stands among the ones beside it.
    #[props(into)]
    pub place: Reactive<usize>,
    #[props(into)]
    pub block: Reactive<Rc<Block>>,
    /// How many lists it is inside of.
    #[props(default)]
    pub depth: usize,
    pub drawing: Drawing,
}

let tokens = memo(MarkdownTokens::current);
let depth = props.depth;
let block = props.block.clone();
let id = untrack(|| block.get().id);
let drawing = props.drawing.clone();
let is_named = drawing.anchors && !drawing.in_rows;

[view]
col align:stretch min_width:0 dir:(direction(&$block.kind))
        margin_top:(if $props.place > 0 && matches!($block.kind, BlockKind::Heading { .. }) { $tokens.title_gap() } else { 0.0 })
    match $block.kind.clone()
        BlockKind::Words(words)
            paragraph words:$words drawing:(drawing.clone())
        BlockKind::Heading { level, words }
            if is_named
                paragraph words:$words heading:(drawing.level($level)) drawing:(drawing.clone())
                        anchor:(drawing.outline.with(|outline| outline.title(id).cloned()).unwrap_or_else(|| Arc::from("")))
            else
                paragraph words:$words heading:(drawing.level($level)) drawing:(drawing.clone())
        BlockKind::Code { info, code, closed }
            code_block info:$info code:$code closed:$closed drawing:(drawing.clone())
        BlockKind::Quote { alert, blocks }
            quoted alert:$alert blocks:$blocks depth:depth drawing:(drawing.clone())
        BlockKind::List { first, loose, items }
            list_items first:$first loose:$loose items:$items depth:depth drawing:(drawing.clone())
        BlockKind::Table { columns, head, rows }
            data_table columns:$columns head:$head rows:$rows drawing:(drawing.clone())
        BlockKind::Picture(picture)
            if $picture.link.is_none() && drawing.pictures.draw(&$picture)
                picture_box picture:$picture drawing:(drawing.clone())
            else
                paragraph words:(words_for(&$picture)) drawing:(drawing.clone())
        BlockKind::Footnote { .. }
        BlockKind::Rule
            separator
