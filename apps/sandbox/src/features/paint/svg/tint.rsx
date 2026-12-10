[logic]
use crate::shared::demo_svgs::make_icon;

let star = make_icon();

[view]
row gap:20 align:center
    svg src:star color:$theme.primary a11y:hidden width:48 height:48
    svg src:star color:$theme.success a11y:hidden width:48 height:48
    svg src:star color:$theme.danger a11y:hidden width:48 height:48
    svg src:star color:$theme.purple a11y:hidden width:48 height:48
