[logic]
use crate::shared::demo_svgs::{make_blurred, make_shapes};

let shapes = make_shapes();
let blurred = make_blurred();

[view]
row gap:24 align:center font_size:12 color:$theme.muted
    col gap:6 align:center
        svg src:shapes a11y_label:"Overlapping shapes in a gradient" width:88 height:88
        text "gradient + shapes"
    col gap:6 align:center
        svg src:blurred a11y_label:"A blurred red disc" width:88 height:88
        row gap:4 align:center
            text "feGaussianBlur"
            icon name:"lucide:arrow-right" icon_size:12 color:$theme.muted a11y:hidden
            text "raster"
