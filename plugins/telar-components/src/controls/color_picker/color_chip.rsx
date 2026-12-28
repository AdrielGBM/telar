[logic]
use crate::ColorPickerTokens;
use crate::controls::color_picker::color_checker::{ColorCheckerProps, color_checker};
use crate::shared;
use telar::{Binding, Color, ControlSize};

/// A color as it stands, alpha and all, over the checker: beside a picker's sliders, or in a color input's frame.
pub(crate) struct Props {
    /// The color.
    pub value: Binding<Color>,
    /// How large the control it is part of is drawn, which the checker follows.
    pub size: ControlSize,
    /// How wide and tall it is.
    #[props(into)]
    pub side: Reactive<f32>,
}

let value = props.value;
let tokens = memo(ColorPickerTokens::current);

[view]
box width:$props.side height:$props.side shrink:0 color_content a11y:hidden
    color_checker size:props.size radius:($tokens.radius())
    box absolute inset_top:0 inset_bottom:0 inset_start:0 inset_end:0 fill:$value radius:($tokens.radius()) stroke:(shared::control_border()) stroke_width:(shared::border_width())
