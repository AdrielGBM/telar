[logic]
use crate::shared;
use telar::ControlSize;

/// A card's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the card paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CardTokens {
    /// Corner radius of the card. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the card's frame and what it holds, at the regular size, scaled with the card's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Width of the card's frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// A frame round what belongs together, setting it apart from what is around it: a setting with its explanation, a summary, a plan to choose. It draws the theme's border with no fill and no shadow, so it reads on whatever it sits on as what it holds does, and holds its content in a column.
///
/// It is no control and a reader hears nothing of it: what it holds is read as it would be without it. For a card that is the frame of a radio, a checkbox or a switch, see [`control_card`](crate::control_card).
pub struct Props {
    /// What the card holds, in a column.
    #[props(default)]
    pub children: Children,
    /// How large the card is drawn: its padding and the space between what it holds, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card, its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`CardTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

let size = props.size;
let tokens = memo(CardTokens::current);

[view]
col gap:(shared::gap_md(size)) pad:($tokens.pad(size)) radius:($tokens.radius())
        stroke:(shared::border()) stroke_width:($tokens.border_width()) surface:props.style
    children props.children
