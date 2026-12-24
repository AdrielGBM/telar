[logic]
use std::rc::Rc;

use crate::overlays::drawer::drawer::{DrawerTokens, Swipe};
use crate::shared;
use crate::shared::scrim::Clear;
use crate::strings;
use telar::{BorderRadius, ConsumedKeys, ControlSize, Cursor, Key, Side};

/// What a grab handle is to the keyboard and a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HandleReach {
    /// A splitter the keyboard stops at, named and holding how much of the window the panel covers, whose arrows step between the panel's snap points: a drawer's.
    Splitter,
    /// A bar only the pointer drags, which a reader does not hear and Tab passes: a sheet's, which rests at one place and which Escape puts away.
    Pointer,
}

/// The grab handle a [`drawer`](crate::drawer) or a sheet shows on its panel's open edge, over the panel's padding: a bar the panel is dragged by and, as its `reach` says, a splitter the keyboard stops at, whose arrows step between the drawer's snap points.
pub(crate) struct Props {
    /// How the panel the handle belongs to moves and rests.
    pub swipe: Rc<Swipe>,
    /// The edge the drawer is pinned to: the handle sits on the opposite one.
    pub side: Side,
    /// How far in from the panel's edges what it holds keeps past its padding, which the handle keeps to along the edge it stands on.
    #[props(into)]
    pub clear: Reactive<Clear>,
    /// How large the bar and the space around it are drawn.
    pub size: ControlSize,
    /// What the handle is to the keyboard and a reader.
    pub reach: HandleReach,
    /// The handle's name to a reader, where it is heard. `None` (the default) uses the localized `telar_components.resize` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
}

let swipe = Rc::clone(&props.swipe);
let side = props.side;
let size = props.size;
let across = matches!(side, Side::Start | Side::End);
let tokens = memo(DrawerTokens::current);
let pad = move || tokens.get().pad(size);
let length = shared::measure(size, 2.5);
let thickness = shared::gap_sm(size);
let reach = length + shared::gap_md(size) * 2.0;
let steps = move || {
    match across {
        true => ConsumedKeys::HORIZONTAL_ARROWS,
        false => ConsumedKeys::VERTICAL_ARROWS,
    }
    .with(ConsumedKeys::EDGES)
};
let label = props.label.clone();
let name = move || match &label {
    Some(label) => label.get(),
    None => strings::text(strings::RESIZE),
};
let grip_width = move || match across {
    true => pad(),
    false => reach,
};
let grip_height = move || match across {
    true => reach,
    false => pad(),
};
let (bar_width, bar_height) = match across {
    true => (thickness, length),
    false => (length, thickness),
};

[view]
row absolute justify:center align:center
        inset_top:((side != Side::Above).then_some($props.clear.top)) inset_bottom:((side != Side::Below).then_some($props.clear.bottom))
        inset_start:((side != Side::Start).then_some($props.clear.start)) inset_end:((side != Side::End).then_some($props.clear.end))
        width:(across.then(pad)) height:((!across).then(pad))
    if props.reach == HandleReach::Splitter
        box role:splitter oriented:(swipe.runs()) a11y_label:(name()) valued:(swipe.reading())
                on_step:(move |direction| swipe.stepped(direction)) consumes_keys:(steps()) on_key:(move |key: &Key| swipe.key(key))
                cursor:(Cursor::Grab) radius:(shared::radius_control()) align:center justify:center
                width:(grip_width()) height:(grip_height())
            box a11y:hidden radius:(BorderRadius::FULL) fill:($tokens.handle()) width:(bar_width) height:(bar_height)
    else
        box a11y:hidden cursor:(Cursor::Grab) align:center justify:center width:(grip_width()) height:(grip_height())
            box radius:(BorderRadius::FULL) fill:($tokens.handle()) width:(bar_width) height:(bar_height)
