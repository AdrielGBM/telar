[logic]
use crate::layout::control_part::control_part::PartMember;
use crate::shared;
use telar::focus::{self, FocusId};
use telar::{ControlSize, LinkTarget, Memo};

/// Hands the keyboard to `id` from the control holding it, showing it there only where it showed on the control it left, so a press by the pointer draws no ring.
pub(crate) fn hand_keyboard_to(id: FocusId) {
    match focus::current().is_some_and(focus::is_focus_visible) {
        true => focus::request(id),
        false => focus::request_from_pointer(id),
    }
}

/// One control of a [`pagination`](crate::pagination): a page's number, Previous or Next, a link where the pagination has somewhere for it to go and a button otherwise.
pub(crate) struct Props {
    /// The name a reader hears it by.
    #[props(into)]
    pub name: Reactive<String>,
    /// Where it goes, which makes it a link; `None` makes it a button.
    pub to: Option<LinkTarget>,
    /// Whether it is the page shown: framed, drawn in the theme's strong weight and announced as current.
    #[props(into)]
    pub current: Reactive<bool>,
    /// Whether it cannot be used now: no press, no Tab stop, announced as disabled and drawn muted.
    #[props(into)]
    pub disabled: Reactive<bool>,
    /// Runs on a press, before a link is followed, handed the [`Press`]: whether the link then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// The signal it writes its focus id into.
    pub held: RwSignal<Option<FocusId>>,
    /// Whether the keyboard rests on an arrow of its pagination that turned unavailable, which it takes while it is the page shown.
    #[props(some, default)]
    pub stranded: Option<Memo<bool>>,
    /// Whether it draws words beside its arrow, which then stand as far from its edges as a button's of its size; a number or an arrow alone stands in a square.
    #[props(into)]
    pub words: Reactive<bool>,
    /// How large it is drawn.
    pub size: ControlSize,
    /// What it draws: a number, or an arrow and its words.
    pub children: Children,
}

let size = props.size;
let held = props.held;
if let Some(stranded) = props.stranded {
    let current = props.current.clone();
    effect(move || {
        if let Some(id) = held.get().filter(|_| current.get() && stranded.get()) {
            untrack(|| hand_keyboard_to(id));
        }
    });
}
let part = PartMember::find();
let reach = {
    let disabled = props.disabled.clone();
    part.reached_by(held, move || !disabled.get())
};
let on_press = props.on_press.clone();
let press = move |pressed: Press| {
    part.pressed();
    if let Some(on_press) = &on_press {
        on_press.run(pressed);
    }
};

[view]
row role:button to:props.to current:$props.current disabled:$props.disabled on_press:press track_focus_id:held reached_by:reach
        a11y_label:$props.name align:center justify:center gap:(shared::gap_sm(size))
        min_width:(shared::control_height(size)) min_height:(shared::control_height(size))
        pad_x:(if $props.words { shared::gap_md(size) } else { shared::gap_sm(size) })
        text_wrap:nowrap font_size:(size.text_scale())em radius:(shared::radius_control())
        font_weight:(if $props.current { Some($theme.font_weight_strong) } else { None })
        stroke:(if $props.current { shared::border() } else { Color::TRANSPARENT }) stroke_width:(shared::border_width())
        hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash())) disabled_style(fill:(Color::TRANSPARENT))
        color:(if $props.disabled { shared::muted() } else { $text.ink })
    children props.children
