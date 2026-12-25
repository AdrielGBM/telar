[logic]
use crate::feedback::empty_state::host::EmptyStateHost;
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::{self, IconContent};
use telar::{Color, ControlSize, Role, Tone, Variant};

/// An empty state's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the empty state paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct EmptyStateTokens {
    /// Corner radius of a framed or filled empty state. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the empty state's edge and what it holds, at the regular size, scaled with its own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub pad: Option<f32>,
    /// The widest its description runs before it wraps, at the regular size, scaled with its text. `None` is 28 ems of the document's text.
    pub measure: Option<f32>,
}

impl EmptyStateTokens {
    /// The widest the description of an empty state of `size` runs.
    pub fn measure(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.measure, 28.0)
    }
}

/// What stands where there is nothing yet: a list with no rows, a search that found nothing, a page before its first file. It says what is missing, and offers what fills it.
///
/// Centered, top to bottom: an `icon` on a tile washed in its `tone`, or the `media` it is handed, an [`avatar`](crate::avatar), an [`avatar_group`](crate::avatar_group) or a picture; its `title`, in the theme's strong weight; its `description`, quiet and held to a readable width; and its `children` last, the actions that fill it, a [`button`](crate::button), an input or a [`link`](crate::link), in a row that wraps and reads in the reading direction. How far it is set apart is its `variant`: `ghost`, unframed, by default; a `style` amends its corners, frame and fill, a `linear(…)` or `radial(…)` fill laid over it included. Its `size` goes from compact, inside a list or a menu, to roomy, as a whole page.
///
/// The [`list`](crate::list), the [`table`](crate::table) and the [`tree_view`](crate::tree_view) draw one while they have no rows, and so do the searches of a [`menu`](crate::menu), a [`select`](crate::select), a [`combobox`](crate::combobox) and the [`command_menu`](crate::command_menu) that find nothing: the one written in their `empty` slot ([`EmptyContent`](crate::EmptyContent)), else one titled by a localized message. There, and wherever `announced` is set, a reader hears its title as a status as it appears, and then reads what it describes and offers in place. Elsewhere it is read in place: its title as a heading of `heading_level` where it is given one, the title of a whole page, and as words otherwise.
pub struct Props {
    /// What is missing, in a few words: "No layers yet", "No results". What a reader hears first.
    #[props(into)]
    pub title: Reactive<String>,
    /// Makes the title a heading of this level in the page's outline, for an empty state that is a whole page or a section of one. A title said as a status is no heading. `None` (the default) reads it as words.
    #[props(some, default)]
    pub heading_level: Option<HeadingLevel>,
    /// What the place is for, or how to fill it, in a sentence, drawn quiet under the title. `None` (the default) draws nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Drawn above the title on a tile washed in its `tone` ([`TileTokens`](crate::TileTokens)), as tall as a control of the empty state's size by default: an icon, `set:name` (`icon:"lucide:layers"`), or one of the catalog's marks. Not heard: the title says what is missing. Cannot be set with `media`, which stands in the same place.
    #[props(some, into, default, excludes(media))]
    pub icon: Option<IconContent>,
    /// What the icon's color says: `ink`, the default, draws it in the ink of the text around it on a wash of that ink; a named tone or a color of the caller's marks what the place is about.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// What pictures the place above the title, for anything an `icon` is not: an [`avatar`](crate::avatar), an [`avatar_group`](crate::avatar_group), an `image`. Read where it stands, before the title. Nothing by default.
    #[props(default)]
    pub media: Children,
    /// What fills the place, under the description: a [`button`](crate::button), a [`text_input`](crate::text_input), a [`link`](crate::link), in a row that wraps, centered, in the reading direction. Each is a control of its own. Nothing by default.
    #[props(default)]
    pub children: Children,
    /// Whether a reader hears the title as a status as the empty state appears, for one shown in answer to something the person did: a filter that left nothing, a search with no match. Off (the default), it is read in place, unless a collection shows it in place of its rows, which says its title for it.
    #[props(default)]
    pub announced: bool,
    /// How set apart it is from what it sits on: `ghost` (the default), no frame and no fill; `outline`, the theme's border; `soft`, the quiet surface; `solid`, the quiet surface inside the border. A reader meets every variant alike.
    pub variant: Variant = Variant::Ghost,
    /// How large it is drawn: its padding, tile, text and the space between them, as [`ControlSize`] works them out, `small` inside a list or a menu and `large` as a whole page. What its `children` and `media` hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the empty state, its **principal surface**: its corners, its frame and its fill. See [`telar::amend_surface`] for when a theme token or [`EmptyStateTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let host = EmptyStateHost::find();
if let Some(host) = &host {
    host.says(props.title.clone());
}
let region = (props.announced && host.is_none()).then_some(Role::Status);
let said = host.is_some() || region.is_some();
let heading_level = props.heading_level.filter(|_| !said);
let named = {
    let (title, region) = (props.title.clone(), region.is_some());
    move || match region {
        true => title.get(),
        false => String::new(),
    }
};
let media = props.media.without_membership::<EmptyStateHost>();
let actions = props.children.without_membership::<EmptyStateHost>();
let size = props.size;
let variant = props.variant;
let framed = matches!(variant, Variant::Solid | Variant::Outline);
let fill = move || match variant {
    Variant::Solid | Variant::Soft => shared::surface_alt(),
    Variant::Outline | Variant::Ghost => Color::TRANSPARENT,
};
let tokens = memo(EmptyStateTokens::current);

[view]
col align:center justify:center gap:(shared::gap_md(size)) pad:($tokens.pad(size)) radius:($tokens.radius())
        fill:(fill()) stroke:(shared::border()) stroke_width:(if framed { shared::border_width() } else { 0.0 })
        surface:(props.style.clone()) font_size:(size.text_scale())em text_align:center
    if let Some(icon) = props.icon.clone()
        icon_tile icon:icon tone:(props.tone.clone()) size:size
    else if props.media.is_handed()
        row shrink:0 justify:center
            children media
    col align:center gap:(shared::gap_xs(size)) max_width:($tokens.measure(size)) min_width:0
        col align:center role:(region.clone()) a11y_label:(named())
            if let Some(level) = heading_level
                heading text:(props.title.clone()) level:level
            else if said
                text "{$props.title}" text_wrap:wrap font_weight:$theme.font_weight_strong a11y:hidden
            else
                text "{$props.title}" text_wrap:wrap font_weight:$theme.font_weight_strong
        if let Some(description) = $props.description
            text "{$description}" text_wrap:wrap color:(shared::muted())
    if props.children.is_handed()
        row wrap align_self:stretch justify:center align:center gap:(shared::gap_sm(size))
            children actions
