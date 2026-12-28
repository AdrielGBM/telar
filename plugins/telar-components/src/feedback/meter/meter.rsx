[logic]
use crate::ProgressTokens;
use crate::feedback::progress::progress_bar::{
    ProgressBarProps, progress_bar, reading, share_of,
};
use telar::{ControlSize, Tone};

/// A bar filled as far as something stands between two ends, with no work going on: the room taken on a disk, the charge of a battery, the strength of a password, drawn as a [`progress`](crate::progress) bar is, with its [`ProgressTokens`].
///
/// A reader hears it as a meter standing at its share of the range out of 100, or at the words its `format` gives, named by its label.
pub struct Props {
    /// What is measured: the caption drawn above the bar, as a [`slider`](crate::slider) draws its own, and the bar's name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a bar whose work the words beside it already say. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Where it stands, between `min` and `max` and drawn at the nearer of them outside. A meter always has one: work that cannot say how far it has come is a [`progress`](crate::progress) with no value.
    #[props(into)]
    pub value: Reactive<f32>,
    /// Where the bar stands empty, `0.0` by default.
    #[props(into, default)]
    pub min: Reactive<f32>,
    /// Where the bar stands full, `1.0` by default: the bytes to upload, the room on a disk. While it is not above `min`, the bar stands empty.
    #[props(into)]
    pub max: Reactive<f32> = Reactive::constant(1.0),
    /// The words a reader hears for where it stands: "3 of 5 files", "12 GB". `None` (the default) leaves it the share the bar has reached, out of 100.
    #[props(some, default)]
    pub format: Option<Handler<fn(f32) -> String>>,
    /// How large the bar is drawn: its thickness, its caption and the width it takes where nothing narrower holds it, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What the bar's color says: a named tone, or a color of the caller's (`tone:$theme.brand`). The fill carries it whole and the track a wash of it, as a soft surface does.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// Amends the paint of the fill, the part of the track the reading has reached: `fill_style:@class` on the call.
    #[props(some, default)]
    pub fill_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Amends the paint of the track — its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`ProgressTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let share = {
    let (value, min, max) = (props.value.clone(), props.min.clone(), props.max.clone());
    memo(move || share_of(value.get(), min.get(), max.get()))
};
let format = props.format.clone();

let tokens = memo(ProgressTokens::current);

[view]
// Named by the label itself, the caption it draws hidden from a reader, so the name is heard once and a hidden caption still names it.
col role:meter a11y_label:$props.label valued:(reading($share, $props.value, format.as_ref()))
        width:($tokens.width(size)) max_width:100% min_width:0
    progress_bar label:(props.label.clone()) label_hidden:(props.label_hidden) share:(Some($share)) size:size tone:(props.tone.clone()) fill_style:props.fill_style style:props.style
