[logic]
use std::rc::Rc;

use crate::shared::search::Searching;
use crate::{TextInputProps, text_input};
use telar::focus::FocusId;
use telar::{ConsumedKeys, ControlSize, Key, RwSignal};

/// The field over the rows of a list searched by typing: what is typed in it is the list's query.
///
/// It answers `keys` before it acts on them itself, so the arrows, Enter and Escape do in it what they do to the list. It points a reader at the row the cursor is on, and names the list as the one it controls, only while there is a list to name: while nothing matches there is none.
pub(crate) struct Props {
    /// How large the list is drawn.
    pub size: ControlSize,
    /// What is typed: the list's query.
    pub query: RwSignal<String>,
    /// What the field says.
    pub searching: Searching,
    /// Whether the query finds any row.
    pub matches: Reactive<bool>,
    /// The control of the row the cursor rests on, while it is built.
    pub pointed: Reactive<Option<FocusId>>,
    /// The list's own control.
    pub list: RwSignal<Option<FocusId>>,
    /// What the list does with a key, and whether it did anything.
    pub keys: Rc<dyn Fn(&Key) -> bool>,
    /// Receives the id the field holds in the order Tab walks.
    pub track_focus_id: RwSignal<Option<FocusId>>,
}

let (matches, pointed, list) = (props.matches, props.pointed, props.list);
let hint = props.searching.placeholder;
let keys = props.keys;

[view]
text_input value:props.query label:hint label_hidden:true placeholder:hint size:props.size width:100%
        on_key:(move |key, _| keys(&key)) consumes_keys:(ConsumedKeys::TAB)
        active_descendant:($matches.then(|| $pointed).flatten()) controls:($matches.then(|| $list).flatten())
        track_focus_id:props.track_focus_id
