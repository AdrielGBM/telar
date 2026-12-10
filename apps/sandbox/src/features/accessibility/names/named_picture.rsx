[logic]
use crate::shared::demo_svgs::make_icon;

let star = make_icon();

[view]
row gap:20 align:center
    svg src:star a11y:hidden width:40 height:40
    svg src:star a11y_label:"Telar logo" color:$theme.primary width:40 height:40
    text "The first is skipped; the second is read as “Telar logo, image”." font_size:12 color:$theme.muted
