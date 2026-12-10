[logic]
use crate::shared::demo_svgs::make_icon;

let star = make_icon();

[view]
row gap:20 align:end
    svg src:star a11y:hidden width:20 height:20
    svg src:star a11y:hidden width:36 height:36
    svg src:star a11y:hidden width:64 height:64
    svg src:star a11y_label:"A star" width:96 height:96
