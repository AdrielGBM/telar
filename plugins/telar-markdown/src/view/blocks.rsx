[logic]
use crate::document::{BlockKind, Blocks};
use crate::view::code_block::{CodeBlockProps, code_block};
use crate::view::data_table::{DataTableProps, data_table};
use crate::view::drawing::{Drawing, MarkdownTokens, direction};
use crate::view::list_items::{ListItemsProps, list_items};
use crate::view::quoted::{QuotedProps, quoted};
use crate::view::words::{ParagraphProps, paragraph, words_for};
use std::rc::Rc;
use std::sync::Arc;
use telar_components::{SeparatorProps, separator};

/// Blocks one under another, each kept while it is there and drawn as what it is, those it holds drawn the same way in turn. A footnote is drawn at the end of the document instead of where it is written.
pub(crate) struct Props {
    #[props(into)]
    pub blocks: Reactive<Blocks>,
    /// Whether they stand as close as the items of a list whose items do not stand apart.
    #[props(into, default)]
    pub tight: Reactive<bool>,
    /// How many lists they are inside of.
    #[props(default)]
    pub depth: usize,
    pub drawing: Drawing,
}

let tokens = memo(MarkdownTokens::current);
let depth = props.depth;
let drawing = props.drawing.clone();
let shown = {
    let blocks = props.blocks.clone();
    memo(move || {
        let blocks = blocks.get();
        let shown = blocks
            .iter()
            .filter(|block| !matches!(block.kind, BlockKind::Footnote { .. }));
        shown.cloned().enumerate().collect::<Vec<_>>()
    })
};

[view]
col align:stretch min_width:0 gap:(if $props.tight { $tokens.item_gap() } else { $tokens.gap() })
    for (place, block) in $shown key block.id
        let id = block.peek().id
        col align:stretch min_width:0 dir:(direction(&$block.kind))
                margin_top:(if $place > 0 && matches!($block.kind, BlockKind::Heading { .. }) { $tokens.title_gap() } else { 0.0 })
            match $block.kind.clone()
                BlockKind::Words(words)
                    paragraph words:$words drawing:(drawing.clone())
                BlockKind::Heading { level, words }
                    if drawing.anchors
                        paragraph words:$words heading:(drawing.level($level)) drawing:(drawing.clone())
                                anchor:(drawing.outline.with(|outline| outline.title(id).cloned()).unwrap_or_else(|| Arc::from("")))
                    else
                        paragraph words:$words heading:(drawing.level($level)) drawing:(drawing.clone())
                BlockKind::Code { info, code, .. }
                    code_block info:$info code:$code languages:(Rc::clone(&drawing.languages))
                BlockKind::Quote { alert, blocks }
                    quoted alert:$alert blocks:$blocks depth:depth drawing:(drawing.clone())
                BlockKind::List { first, loose, items }
                    list_items first:$first loose:$loose items:$items depth:depth drawing:(drawing.clone())
                BlockKind::Table { columns, head, rows }
                    data_table columns:$columns head:$head rows:$rows drawing:(drawing.clone())
                BlockKind::Picture(picture)
                    paragraph words:(words_for(&$picture)) drawing:(drawing.clone())
                BlockKind::Footnote { .. }
                BlockKind::Rule
                    separator
