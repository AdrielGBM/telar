[logic]
use crate::shared;
use telar::{Clip, ControlSize, Role};

/// A card's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the card paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CardTokens {
    /// Corner radius of the card. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the card's frame and what it holds, between its title and its body, and round its footer, at the regular size, scaled with the card's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Width of the card's frame and of the rule over its footer. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// A frame round what belongs together, setting it apart from what is around it: a setting with its explanation, a summary, a plan to choose. It draws the theme's border with no fill and no shadow, so it reads on whatever it sits on as what it holds does.
///
/// It holds its `cover` edge to edge across its top, then its `title` with its `description` under it and its `action` at their end, then its `children` in a column, and last its `footer`, a row on the theme's quiet surface across its bottom, under a rule. Each part is drawn only when it is handed.
///
/// It is no control. A card with a `title` is a section a reader hears named by it, holding what the card shows, which a call's `role:article` makes a piece that stands alone; one without is nothing of its own, and what it holds is read as it would be without it. For a card that is the frame of a radio, a checkbox or a switch, see [`control_card`](crate::control_card).
pub struct Props {
    /// The card's heading, over its body, and the name a reader hears the card by. `None` (the default) draws no heading and leaves the card unnamed.
    #[props(some, into, default)]
    pub title: Option<Reactive<String>>,
    /// Where the title sits in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    #[props(control = range(1, 6))]
    pub heading_level: u8 = 3,
    /// What the card is about, in a sentence, drawn quiet under its title. `None` (the default) draws nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// What acts on the card as a whole, a [`button`](crate::button) or a [`tag`](crate::tag), set at the end of its title and description, level with their top. Nothing by default.
    #[props(default)]
    pub action: Children,
    /// A picture of what the card shows, an [`image`](crate::image) or any box, laid edge to edge across the card's top, above its title, and cut to its top corners. Nothing by default.
    #[props(default)]
    pub cover: Children,
    /// What the card holds, in a column, under its title.
    #[props(default)]
    pub children: Children,
    /// The actions on what the card shows, a row of [`button`](crate::button)s set at its end, on the theme's quiet surface across the card's bottom, under a rule. Nothing by default.
    #[props(default)]
    pub footer: Children,
    /// How large the card is drawn: its padding and the space between what it holds, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and what it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card, its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`CardTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

let size = props.size;
let tokens = memo(CardTokens::current);
let heading_level = props.heading_level;
let region = props.title.is_some().then_some(Role::Section);
let name = {
    let title = props.title.clone();
    move || title.as_ref().map(|title| title.get()).unwrap_or_default()
};
let headed = props.title.is_some() || props.description.is_some() || props.action.is_handed();
let bodied = headed || props.children.is_handed();
let inner = move || {
    let tokens = tokens.get();
    Clip::both().rounded((tokens.radius() - tokens.border_width()).max(0.0)).inset(tokens.border_width())
};

[view]
col radius:($tokens.radius()) stroke:(shared::border()) stroke_width:($tokens.border_width())
        surface:props.style role:(region.clone()) a11y_label:(name())
    col grow:1 clip:(inner())
        if props.cover.is_handed()
            col
                children props.cover
        if bodied
            col grow:1 gap:($tokens.pad(size)) pad:($tokens.pad(size))
                if headed
                    row align:start gap:(shared::gap_md(size))
                        col grow:1 shrink:1 min_width:0 gap:(shared::gap_sm(size))
                            if let Some(title) = props.title.clone()
                                heading text:title level:heading_level
                            if let Some(description) = props.description.clone()
                                text "{$description}" color:(shared::muted())
                        if props.action.is_handed()
                            row shrink:0 gap:(shared::gap_sm(size))
                                children props.action
                if props.children.is_handed()
                    col gap:(shared::gap_md(size))
                        children props.children
        if props.footer.is_handed()
            row justify:end align:center wrap gap:(shared::gap_md(size)) pad:($tokens.pad(size))
                    fill:(shared::surface_alt()) stroke:(shared::border()) stroke_top:($tokens.border_width())
                children props.footer
