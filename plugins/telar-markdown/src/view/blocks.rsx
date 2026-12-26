[logic]
use crate::document::{Block, BlockKind, Blocks};
use crate::view::drawing::{Drawing, MarkdownTokens};
use crate::view::one_block::{OneBlockProps, one_block};
use std::rc::Rc;

/// Blocks one under another, each kept while it is there and drawn as what it is. A footnote is drawn at the end of the document instead of where it is written.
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

/// The ones of `blocks` drawn where they are written.
pub(crate) fn shown(blocks: &Blocks) -> Vec<Rc<Block>> {
    let is_shown = |block: &&Rc<Block>| !matches!(block.kind, BlockKind::Footnote { .. });
    blocks.iter().filter(is_shown).cloned().collect()
}

let tokens = memo(MarkdownTokens::current);
let depth = props.depth;
let drawing = props.drawing.clone();
let blocks = props.blocks.clone();
let drawn = memo(move || {
    shown(&blocks.get())
        .into_iter()
        .enumerate()
        .collect::<Vec<_>>()
});

[view]
col align:stretch min_width:0 gap:(if $props.tight { $tokens.item_gap() } else { $tokens.gap() })
    for (place, block) in $drawn key block.id
        one_block place:$place block:block depth:depth drawing:(drawing.clone())
