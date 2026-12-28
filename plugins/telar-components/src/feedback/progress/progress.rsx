[logic]
use crate::feedback::progress::progress_bar::{
    ProgressBarProps, progress_bar, reading, share_of,
};
use crate::shared;
use telar::{ControlSize, Tone};

/// The tokens of a [`progress`](crate::progress) bar and a [`meter`](crate::meter), which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the bar paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ProgressTokens {
    /// Corner radius of the track and its fill. `None` rounds both ends fully, whatever the bar's thickness.
    #[token(or = || BorderRadius::FULL)]
    pub radius: Option<f32>,
    /// The width a bar takes where what holds it leaves the room, at the regular size, scaled with the bar's own: narrower where it does not, and as the call places it (`width:100%`). `None` is 16 ems of the document's text.
    pub width: Option<f32>,
    /// The track's thickness at the regular size, scaled with the bar's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub height: Option<f32>,
}

impl ProgressTokens {
    /// The width a bar of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, 16.0)
    }
}

/// A bar filled as far as its work has come, from the inline start: the left edge on a left-to-right surface, the right edge on a right-to-left one, under a small caption of its `label`: "Exporting Logo.png", "Question 2 of 5". Work that cannot say how far it has come moves a piece of the bar along it instead, standing still in the middle where less motion is asked for.
///
/// A reader hears it as a progress bar standing at its share of the way out of 100, or at the words its `format` gives, and with no reading while it cannot say one, named by its label. How full something stands that is no work, a disk or a battery, is a [`meter`](crate::meter).
pub struct Props {
    /// What is filling: the caption drawn above the bar, as a [`slider`](crate::slider) draws its own, and the bar's name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a bar whose work the words beside it already say. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How far the work has come, between `min` and `max` and drawn at the nearer of them outside, or `None` (the default) while it cannot say.
    ///
    /// A reading rather than a signal: a bar *reports* a value, it never writes one, so a value derived from two services drives it as a signal does.
    #[props(into, default)]
    pub value: Reactive<Option<f32>>,
    /// Where the bar stands empty, `0.0` by default.
    #[props(into, default)]
    pub min: Reactive<f32>,
    /// Where the bar stands full, `1.0` by default: the bytes to upload, the room on a disk. While it is not above `min`, the bar stands empty.
    #[props(into)]
    pub max: Reactive<f32> = Reactive::constant(1.0),
    /// The words a reader hears for where the work has come: "3 of 5 files", "12 GB". `None` (the default) leaves it the share the bar has reached, out of 100.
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
    memo(move || {
        value
            .get()
            .map(|value| share_of(value, min.get(), max.get()))
    })
};
let format = props.format.clone();

let tokens = memo(ProgressTokens::current);

[view]
// Named by the label itself, the caption it draws hidden from a reader, so the name is heard once and a hidden caption still names it.
col role:progressbar a11y_label:$props.label
        valued:($props.value.and_then(|value| reading($share?, value, format.as_ref())))
        width:($tokens.width(size)) max_width:100% min_width:0
    progress_bar label:(props.label.clone()) label_hidden:(props.label_hidden) share:share size:size tone:(props.tone.clone()) fill_style:props.fill_style style:props.style
