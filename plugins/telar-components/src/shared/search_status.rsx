[logic]
use crate::EmptyContent;
use crate::collections::list::list::ListTokens;
use crate::feedback::empty_state::host::{EmptyContentProps, empty_content};
use crate::{SpinnerProps, shared, spinner, strings};
use telar::{ControlSize, Role};

/// What a list says beside its rows: that more are on their way while `loading` reads true, in a row as tall as theirs lined up with their labels, else, while `matches` finds none of them, what `empty` holds, else nothing. Heard as a status as it appears.
pub(crate) struct Props {
    /// How large the list is drawn.
    pub size: ControlSize,
    /// What stands in place of the rows of a search that finds none: the empty state it holds, else one titled by the localized `telar_components.no_results`. `None` for a list searched by nothing, which says nothing then.
    #[props(some, default)]
    pub empty: Option<EmptyContent>,
    /// Whether more rows are on their way.
    pub loading: Reactive<bool>,
    /// Whether the list shows any row.
    pub matches: Reactive<bool>,
    /// How far past a row's padding the rows' labels start.
    pub lead: Reactive<f32>,
    /// How tall a row stands.
    pub row_height: f32,
}

let size = props.size;
let empty = props.empty;
let tokens = memo(ListTokens::current);

[view]
if $props.loading
    row role:Role::Status align:center height:props.row_height gap:(shared::gap_md(size)) pad_start:($tokens.pad_x(size) + $props.lead) pad_end:($tokens.pad_x(size))
        row a11y:hidden
            spinner label:(strings::text(strings::LOADING)) label_hidden:true size:size
        row align_self:stretch align:stretch color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            text "{strings::text(strings::LOADING)}" text_wrap:nowrap font_size:(size.text_scale())em
else if !$props.matches
    if let Some(empty) = empty.clone()
        empty_content empty:empty title:strings::NO_RESULTS announced:true size:size
