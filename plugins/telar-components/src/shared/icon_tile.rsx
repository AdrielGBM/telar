[logic]
use crate::look::ToneLook;
use crate::shared::{self, Picture, PictureProps, picture};
use telar::{ControlSize, Tone, Variant};

/// An icon on a tile washed in its tone, standing before a title and what is said under it: a dialog's icon, a card's. Hidden from readers, whom the title it stands beside names.
pub(crate) struct Props {
    /// What the tile shows, drawn at an icon's size.
    #[props(into)]
    pub icon: Picture,
    /// What the icon's color says: `ink` draws it in the ink around it on a wash of that ink, a named tone or a color of the caller's marks what it stands beside.
    #[props(into)]
    pub tone: Reactive<Tone>,
    /// How large the icon is drawn, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// The side of the square tile.
    #[props(into)]
    pub side: Reactive<f32>,
}

let size = props.size;
let look = ToneLook::shown(props.tone.clone(), Variant::Soft);

[view]
col shrink:0 width:($props.side) height:($props.side) radius:(shared::radius_control()) align:center justify:center
        fill:(look.fill($text.ink)) color:(look.ink($text.ink)) a11y:hidden
    picture icon:(props.icon.clone()) size:size
