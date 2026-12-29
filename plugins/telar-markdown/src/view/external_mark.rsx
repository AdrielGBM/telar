[logic]
use crate::strings;
use crate::view::drawing::{MarkdownTokens, link_ink};
use telar::ControlSize;
use telar_components::{Mark, MarkProps, mark, metrics};

/// What follows the words of a link that leaves the application, left out of a copy: where it goes, when its words read as an address of somewhere else, and the catalog's mark of one, heard as the words that say so.
pub(crate) struct Props {
    #[props(into)]
    pub elsewhere: Reactive<Option<String>>,
}

[view]
row kept_with_word align:center gap:(metrics::gap_sm(ControlSize::Small)) pad_start:(metrics::gap_sm(ControlSize::Small)) copies:"" color:(link_ink())
    if let Some(place) = $props.elsewhere
        row dir:ltr
            text "({$place})" font_size:(MarkdownTokens::current().address_scale())em
    row a11y_label:(strings::text(strings::EXTERNAL_LINK))
        mark name:Mark::External size:ControlSize::Small
