[logic]
use crate::look::ToneLook;
use crate::shared::{self, IconContent, IconContentProps, icon_content};
use telar::{ControlSize, Tone, Variant};

/// The tile an icon stands on before a title, which a theme supplies through a `#[theme(extension)]` field: a [`card`](crate::card)'s, a [`control_card`](crate::control_card)'s, a [`dialog`](crate::dialog)'s and a [`drawer`](crate::drawer)'s, an [`empty_state`](crate::empty_state)'s, a [`notice`](crate::notice)'s and a toast's, so every icon of the catalog that pictures what it stands beside is set alike.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TileTokens {
    /// The side of the square tile, at the regular size, scaled with the size of the component it stands in. `None` is [`metrics::control_width`](crate::metrics::control_width), so a tile is the square of a control that shows an icon alone.
    #[token(or = shared::control_width, scaled)]
    pub side: Option<f32>,
}

/// An icon on a tile washed in its tone, standing before a title and what is said under it, its side [`TileTokens::side`]. Hidden from readers, whom the title it stands beside names.
pub(crate) struct Props {
    /// What the tile shows, drawn at an icon's size.
    #[props(into)]
    pub icon: IconContent,
    /// What the icon's color says: `ink` draws it in the ink around it on a wash of that ink, a named tone or a color of the caller's marks what it stands beside.
    #[props(into)]
    pub tone: Reactive<Tone>,
    /// How large the tile and its icon are drawn, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let look = ToneLook::shown(props.tone, Variant::Soft);
let tokens = memo(TileTokens::current);

[view]
col shrink:0 width:($tokens.side(size)) height:($tokens.side(size)) radius:(shared::radius_control()) align:center justify:center
        fill:(look.fill($text.ink)) color:(look.ink($text.ink)) a11y:hidden
    icon_content icon:(props.icon.clone()) size:size
