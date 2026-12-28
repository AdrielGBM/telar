[logic]
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use crate::TextInputTokens;
use crate::overlays::menu::context_menu::is_context_menu_key;
use crate::shared;
use telar::focus::{self, AccessAction, TextSelection};
use telar::{
    Align, Anchored, Announcement, Binding, ControlSize, Handler, Key, Lines, ModifiersState,
    NodeId, Side, effect, untrack,
};

/// How wide the reason a name was refused grows before it wraps, in ems.
const REASON_EMS: f32 = 20.0;

/// The field a name is edited in where its label stands, as tall as a line of the row it is in and its text over where the label's was: it takes the keyboard as it opens, with a part of the name selected, and shows why a name was refused under it, over what is below.
pub(crate) struct Props {
    /// The name typed.
    #[props(into)]
    pub text: Binding<String>,
    /// What a reader calls the field: the name of what it names.
    #[props(into)]
    pub label: Reactive<String>,
    /// The characters that start selected.
    pub selected: Range<usize>,
    /// Why the name was refused, while it is.
    pub refusal: RwSignal<Option<String>>,
    /// How large the row around it is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// The height of a line of that row.
    pub line: f32,
    /// Runs on Enter.
    #[props(some, default)]
    pub on_enter: Option<Handler>,
    /// Runs on Escape.
    #[props(some, default)]
    pub on_cancel: Option<Handler>,
    /// Runs as the keyboard leaves the field.
    #[props(some, default)]
    pub on_leave: Option<Handler>,
}

let size = props.size;
let text = props.text;
let label = props.label;
let refusal = props.refusal;
let line: RwSignal<Option<telar::FocusId>> = signal(None);
let frame: RwSignal<Option<NodeId>> = signal(None);
let said = signal(Announcement::default());
let selected = props.selected.clone();
effect(move || {
    if let Some(id) = line.get() {
        let selection = TextSelection {
            anchor: selected.start,
            focus: selected.end,
        };
        untrack(|| {
            focus::request(id);
            focus::perform(id, AccessAction::SetSelection(selection));
        });
    }
});
let held = Rc::new(Cell::new(false));
let on_leave = props.on_leave;
effect(move || {
    let holds = line.get().is_some_and(focus::is_focused);
    if held.replace(holds)
        && !holds
        && let Some(on_leave) = &on_leave
    {
        on_leave.run();
    }
});
effect(move || {
    if let Some(why) = refusal.get() {
        said.update(|said| said.say(why));
    }
});
let (on_enter, on_cancel) = (props.on_enter, props.on_cancel);
let height = props.line - shared::gap_xs(size) * 2.0;
let pad = move || shared::gap_sm(size);
let edge = move || match refusal.with(Option::is_some) {
    true => shared::error_ink(),
    false => shared::control_border(),
};

[view]
col grow:1 shrink:1 min_width:0 height:height margin_start:(-pad()) pad_x:(pad()) justify:center track_node_id:frame
        fill:(shared::surface_alt()) stroke:(edge()) stroke_width:(shared::border_width()) radius:(shared::radius_item())
        frames_focus_of:(line.get()) presses:(line.get()) on_context_menu:(move |_x: f32, _y: f32| {})
    input value:text lines:(Lines::One) a11y_label:(label.get()) height:height min_width:0
            track_focus_id:line on_submit:on_enter on_cancel:on_cancel
            on_key:(|key: &Key, _: ModifiersState| is_context_menu_key(key))
            described:(refusal.get()) invalid:(refusal.with(Option::is_some))
    box role:status absolute announces:(said.get())
    if let Some(why) = refusal.get()
        overlay click_through
            col anchored:(Anchored::new(frame, Side::Below).align(Align::Start).gap(shared::gap_xs(size)))
                    max_width:(shared::measure(size, REASON_EMS)) pad_x:(shared::gap_md(size)) pad_y:(shared::gap_sm(size)) text_wrap:wrap
                    fill:(shared::surface()) stroke:(shared::error_ink()) stroke_width:(shared::border_width())
                    radius:(TextInputTokens::current().radius()) color:(shared::error_ink()) a11y:hidden
                text "{why}"
