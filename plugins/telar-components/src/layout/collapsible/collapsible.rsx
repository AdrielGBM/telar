[logic]
use crate::shared;
use crate::shared::trigger::TriggerContext;
use telar::NodeId;
use telar::focus;

/// A control that shows and hides what it holds, under it and in the flow, pushing what follows: options past the common ones, the details of a row, a branch of nested groups. The control is the caller's, in the `trigger` slot: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the collapsible makes the one that opens and shuts it. It draws nothing of its own, no frame and no mark: the control in its trigger draws the [`disclosure_chevron`](crate::disclosure_chevron) after itself, as every member of a disclosure does ([`TriggerMember::mark`](crate::TriggerMember::mark)), down while it is shut and up while it is open, or what its `open_mark` holds.
///
/// What it holds is built once, with the collapsible, and kept while it is shut, so it keeps its state. It opens its height as it is shown, moving what follows along, and shuts it again before it is hidden, out of reach meanwhile. A reader hears the trigger expanded while it is open and pointing at what it holds; a reader moving into what it holds takes the keyboard to its first control.
pub struct Props {
    /// Whether what it holds is shown, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press on its trigger flips. `None` (the default) keeps its own state, starting shut.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs with whether it is open each time the person opens or shuts it by its trigger; a change written through `open` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(bool)>>,
    /// Whether it cannot be opened or shut now: the control in its `trigger` takes no press, is passed over by Tab, is announced as disabled, and draws muted. What it holds stays shown or hidden, as it was.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the box round its trigger and what it holds, its **principal surface**: a frame round them, say.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What opens and shuts it: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the collapsible makes the one that does.
    pub trigger: Children,
    /// What it holds, under its trigger while it is open.
    #[props(default)]
    pub children: Children,
}

let open = props.open.unwrap_or_else(|| signal(false).into());
let open = match props.on_change.clone() {
    Some(on_change) => open.on_set(move |open: &bool| on_change.run(*open)),
    None => open,
};
let opener = TriggerContext::disclosure(open.clone(), props.disabled.clone());
let content = opener.controls();
let content_node = signal(None::<NodeId>);
let reach = move || {
    if let Some(node) = content_node.peek() {
        focus::focus_first_in(node);
    }
};

[view]
col surface:props.style
    children props.trigger member_of:opener
    col shown:($open) role:group reached_by:reach track_focus_id:content track_node_id:content_node
            presence:(shared::motion::collapsing())
        children props.children
