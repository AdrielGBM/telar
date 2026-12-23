[logic]
use crate::look::ToneLook;
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::{self, Picture, PictureProps, picture};
use telar::{ControlSize, ImageSource, Tone, Variant};

/// How many control heights tall the picture across the top of an attachment laid out as a tile stands.
const COVER_HEIGHTS: f32 = 2.5;

/// What pictures an [`attachment`](crate::attachment): its thumbnail where it has one, and otherwise its icon on a tile washed in its tone, a square at its start as large as the theme's icon tile ([`TileTokens`](crate::TileTokens)), or a band across its top when it is laid out as a tile. Hidden from readers, whom the attachment's name names.
pub(crate) struct Props {
    /// The thumbnail, while there is one; the icon stands in while there is none.
    #[props(into)]
    pub thumbnail: Reactive<Option<ImageSource>>,
    /// What the tile shows while there is no thumbnail.
    #[props(into)]
    pub icon: Picture,
    /// What the icon's color says.
    #[props(into)]
    pub tone: Reactive<Tone>,
    /// How large it is drawn, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// Drawn as a band across the attachment's top rather than a square at its start.
    #[props(default)]
    pub across: bool,
}

let size = props.size;
let tile = memo(crate::TileTokens::current);
let band = shared::control_height(size) * COVER_HEIGHTS;
let look = ToneLook::shown(props.tone.clone(), Variant::Soft);
let band_icon = match size {
    ControlSize::Small => ControlSize::Regular,
    ControlSize::Regular | ControlSize::Large => ControlSize::Large,
};

[view]
if props.across
    col width:100% height:band align:center justify:center fill:(look.fill($text.ink)) color:(look.ink($text.ink)) a11y:hidden
        if let Some(src) = $props.thumbnail
            image src:src alt:"" fit:cover width:100% height:100%
        else
            picture icon:(props.icon.clone()) size:band_icon
else if let Some(src) = $props.thumbnail
    image src:src alt:"" fit:cover width:($tile.side(size)) height:($tile.side(size)) shrink:0 radius:(shared::radius_control())
else
    icon_tile icon:(props.icon.clone()) tone:(props.tone.clone()) size:size
