[logic]
use std::sync::Arc;

use telar::{ControlSize, Rect, use_theme_tokens};

use crate::shared;

/// While `label` reads a name, a chip with it just past the pointer, over everything else on the surface and never in the pointer's way: what a [`DragSession`](telar::DragSession) carries.
///
/// The chip is built only while there is one, so a list of items that each hold it costs nothing while nothing is carried.
pub(crate) struct Props {
    /// The name of what is carried, while it is the one to say it.
    #[props(into)]
    pub label: Reactive<Option<Arc<str>>>,
    /// Where the pointer carrying it is.
    #[props(into)]
    pub pointer: Reactive<Option<(f32, f32)>>,
}

let size = ControlSize::Regular;
let label = props.label;
let pointer = props.pointer;
let carried = memo(move || label.get().is_some());
let laid: RwSignal<Rect> = signal(Rect::default());
let past = move |laid: Rect| {
    let past = shared::gap_lg(size);
    pointer
        .get()
        .map_or((0.0, 0.0), |(x, y)| (x + past - laid.x, y + past - laid.y))
};

[view]
if $carried
    overlay click_through
        row absolute input_transparent inset_top:0 inset_start:0 pad_x:(shared::gap_md(size)) pad_y:(shared::gap_xs(size))
                fill:(use_theme_tokens().inverse_surface()) radius:(shared::radius_control()) track_rect:laid
                translate_x:(past($laid).0) translate_y:(past($laid).1)
            text "{label.get().as_deref().unwrap_or_default()}" text_wrap:nowrap font_size:(size.text_scale())em color:(use_theme_tokens().inverse_ink())
