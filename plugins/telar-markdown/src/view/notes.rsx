[logic]
use crate::strings;
use crate::view::blocks::{BlocksProps, blocks};
use crate::view::drawing::{Drawing, MarkdownTokens, direction_of, place};
use crate::view::outline::Note;
use telar::ControlSize;
use telar_components::{LinkProps, Mark, SeparatorProps, link, metrics, separator};

/// The footnotes of a document under a rule at its end, each numbered as the words that refer to it are and with a link back to them.
pub(crate) struct Props {
    pub drawing: Drawing,
}

let tokens = memo(MarkdownTokens::current);
let drawing = props.drawing.clone();
let notes = {
    let outline = drawing.outline;
    memo(move || {
        outline.with(|outline| {
            outline
                .notes
                .iter()
                .cloned()
                .enumerate()
                .collect::<Vec<(usize, Note)>>()
        })
    })
};

[view]
col role:namedgroup a11y_label:(strings::text(strings::FOOTNOTES)) align:stretch min_width:0 gap:$tokens.gap() font_size:($tokens.notes_scale())em
    separator
    col role:list copied_as:(CopiedAs::NumberedList { first: 1 }) align:stretch min_width:0 gap:$tokens.item_gap()
        for (index, note) in $notes key (*index, note.id)
            let number = index.peek() + 1
            row role:listitem positioned:(place(0, $index, notes.with(Vec::len))) align:start min_width:0 gap:(metrics::gap_md(ControlSize::Regular)) page_anchor:(drawing.note_name(number))
                    dir:(direction_of(&$note.blocks))
                text "{number}." a11y:hidden selectable:false text_wrap:nowrap shrink:0
                col shrink:1 min_width:0 align:stretch
                    blocks blocks:$note.blocks drawing:(drawing.clone())
                if $note.is_referred_to()
                    link icon:Mark::ChevronUp label:(strings::text(strings::BACK_TO_TEXT)) to:(drawing.back_from(number))
