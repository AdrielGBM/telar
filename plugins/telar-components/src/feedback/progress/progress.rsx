[logic]
use crate::look::ToneLook;
use crate::shared;
use crate::{CaptionedProps, captioned};
use telar::{ControlSize, NumericValue, SizeDimension, Tone, Variant};

/// A progress bar's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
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

/// A determinate bar filled to a bound value, from the inline start: the left edge on a left-to-right surface, the right edge on a right-to-left one, under a small caption of its `label`: "Exporting Logo.png", "Question 2 of 5".
///
/// A reader hears it as a progress bar standing at its reading out of 100, named by its label.
pub struct Props {
    /// What is filling: the caption drawn above the bar, as a [`slider`](crate::slider) draws its own, and the bar's name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a bar whose work the words beside it already say. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Progress, normalized to 0.0..=1.0 (out-of-range inputs are clamped on read, not here).
    ///
    /// A closure rather than a signal: a bar *reports* a reading, it never writes one, and a caller whose reading is derived from two services has no signal to hand over. Insisting on one is what makes a shell reimplement this widget next to the catalog.
    #[props(into, default, control = range(0, 1).slider)]
    pub value: Reactive<f32>,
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
let reached = ToneLook::shown(props.tone.clone(), Variant::Solid);
let rail = ToneLook::shown(props.tone.clone(), Variant::Soft);

let tokens = memo(ProgressTokens::current);
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};

[view]
// Named by the label itself, the caption it draws hidden from a reader, so the name is heard once and a hidden caption still names it.
col role:progressbar a11y_label:$props.label
        valued:(NumericValue::new(0.0..=100.0, f64::from($props.value.clamp(0.0, 1.0)) * 100.0).ok())
        width:($tokens.width(size)) max_width:100% min_width:0
    captioned size:size label:caption a11y:hidden
        row clip surface:props.style height:($tokens.height(size)) radius:($tokens.radius()) fill:(rail.fill($text.ink))
            box width:(SizeDimension::Percent($props.value.clamp(0.0, 1.0))) shrink:0
                    radius:($tokens.radius()) fill:(reached.fill($text.ink)) surface:props.fill_style
