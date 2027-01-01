[logic]
use crate::EmptyContent;
use crate::feedback::empty_state::empty_place::{EmptyPlaceProps, empty_place};
use crate::feedback::empty_state::host::{EmptyContentProps, empty_content};
use crate::strings;
use telar::{CommandTable, ControlSize, SizeDimension};

/// The rows of a list or a table, and under them, while it has none, what `empty` holds, else an empty state titled by the localized `telar_components.nothing_to_show`.
///
/// While empty, the rows keep only `kept` px, their header or for a list without one a row's height, so there is still a box to hold focus in, and the empty state takes the rest, centered. Beside the rows rather than over them, since a list box or a grid holds nothing but its rows.
pub(crate) struct Props {
    /// How large the collection is drawn.
    pub size: ControlSize,
    /// Whether it has no rows.
    pub nothing: Reactive<bool>,
    /// The height the rows keep while there are none.
    pub kept: f32,
    /// The empty state written for it.
    pub empty: EmptyContent,
    /// What keys run while the keyboard is on the rows, beside those the rows keep themselves.
    #[props(default)]
    pub commands: Vec<CommandTable>,
    /// What stands over the rows while `has_over`, whether or not there are any.
    #[props(default)]
    pub over: Children,
    /// Whether `over` stands there now.
    #[props(default = Reactive::constant(false))]
    pub has_over: Reactive<bool>,
    /// What scrolls the rows.
    #[props(default)]
    pub children: Children,
}

let (nothing, over, has_over) = (props.nothing, props.over, props.has_over);
let kept = props.kept;
let height = move || match nothing.get() {
    true => SizeDimension::Px(kept),
    false => SizeDimension::Auto,
};

[view]
col grow:1 min_height:0
    if $has_over
        children over
    col min_height:0 height:(height()) grow:(if $nothing { 0.0 } else { 1.0 }) shrink:(if $nothing { 0.0 } else { 1.0 }) commands:(props.commands.clone())
        children props.children
    empty_place nothing:nothing
        empty_content empty:(props.empty.clone()) title:strings::NOTHING_TO_SHOW size:props.size
