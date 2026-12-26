[logic]
/// Fruit to choose from by the keyboard, in a list that is the control itself, over a button that says what it opens.
pub struct Props {
    /// What there is to choose from.
    pub fruit: Vec<String>,
    /// Which one the cursor rests on.
    pub cursor: RwSignal<usize>,
    /// Whether the list is shown.
    pub open: RwSignal<bool>,
    /// Whether several may be chosen.
    #[props(default)]
    pub several: bool,
    /// Whether what it holds can only be read.
    #[props(default)]
    pub readonly: Reactive<bool>,
}

let several = props.several;
let cursor = props.cursor;
let open = props.open;
let readonly = props.readonly;
let fruit = props.fruit;
let last = fruit.len().saturating_sub(1);
let trigger = signal(None::<telar::NodeId>);
let list = signal(None::<telar::FocusId>);
let view = signal(None::<telar::ScrollViewport>);
let line = signal(None::<telar::NodeId>);
let popup = several.then_some(telar::HasPopup::ListBox);
let session: telar::DragSession<String> = telar::DragSession::new();
let carried = several.then(|| {
    (
        session,
        telar::DragItem::new(|| Some(String::from("Fruit"))),
    )
});
let walk = move |key: &telar::Key| match key {
    telar::Key::Named(telar::NamedKey::ArrowDown) => {
        cursor.update(|at| *at = (*at + 1).min(last));
        true
    }
    _ => false,
};

[view]
col
    box role:button a11y_label:"Fruit" track_node_id:trigger has_popup:(popup) expanded:open on_press:(|_| open.update(|shown| *shown = !*shown)) input_opaque:(several)
        text "Choose"
    box role:slider a11y_label:"Amount" readonly:$readonly on_assign:(|_: &telar::Value| false) drag_item:(carried) drag_within:(telar::Rect::new(0.0, 0.0, 100.0, 10.0))
        text "Some"
    if $open
        scroll role:listbox a11y_label:"Fruit" on_key:(Some(walk)) consumes_keys:arrows multiselectable:(several) track_focus_id:list track_viewport:view reserve_bar stop_while:$open focus_ring:(None) height:80 bars_hidden:(!several)
            for (at, name) in fruit.iter().cloned().enumerate()
                box role:option toggled:($cursor == at) contents:(several && $open) align_self:(Some(AlignItems::START))
                    text "{name}" ellipsis:($open) max_lines:1
    rule track_node_id:line
