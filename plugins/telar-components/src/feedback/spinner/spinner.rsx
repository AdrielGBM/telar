[logic]
use std::time::Duration;

use crate::shared::{self, Mark, MarkProps, mark};
use telar::motion::{Easing, Keyframes, Repeat};
use telar::{ControlSize, Tone};

/// One full rotation's duration — fast enough to read as "busy", slow enough not to strobe.
const ROTATION: Duration = Duration::from_millis(900);

/// An icon that turns on its center for as long as it is shown, for work with no bound value to show, followed by its `label`: "Exporting Logo.png…". The icon stands in a box an icon's size, so with `label_hidden` it takes an icon's place beside words of the caller's without moving them.
///
/// What turns is an open arc, drawn like every other mark of the catalog, or whatever the call nests instead: an `icon`, an `svg`, which sizes the spinner when it is larger than an icon.
///
/// A reader hears it as a progress bar with no reading, which says the work is under way and not how far along it is, named by its label.
pub struct Props {
    /// What is under way: the words drawn after the icon, in the ink of the text around it, and the spinner's name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the label undrawn while it stays the name a reader hears, for a spinner whose work the words beside it already say, or one inside a control that names it. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// What the spinner's color says. `ink`, the default, is the ink of the text around it, as an icon's is; a named tone or a color of the caller's marks the work it stands for. The label keeps the ink of the text around it.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// How large the spinner is drawn: the theme's icon size, and its label at the text of a control this size, as [`ControlSize`] scales them.
    #[props(default)]
    pub size: ControlSize,
    /// What turns in place of the arc, in the spinner's ink.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let angle = Keyframes::<f32>::new(0.0)
    .then(360.0, ROTATION, Easing::Linear)
    .start(Repeat::Loop);

[view]
// Named by the label itself, the words it draws hidden from a reader, so the name is heard once and a hidden label still names it.
row role:progressbar a11y_label:$props.label align:center gap:(shared::gap_sm(size))
    // Sized by what it holds and never stretched, so it turns as a square whatever room the spinner is given.
    row align_self:center shrink:0 align:center justify:center rotate:$angle
            min_width:(shared::icon_size(size)) min_height:(shared::icon_size(size))
            color:($props.tone.color($text.ink))
        children props.children
            mark name:Mark::Arc size:size
    if !props.label_hidden
        text "{$props.label}" font_size:(size.text_scale())em a11y:hidden
