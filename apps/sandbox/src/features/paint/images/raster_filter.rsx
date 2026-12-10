[logic]
use crate::shared::demo_images::make_checker;
use std::sync::Arc;

let checker = Arc::new(make_checker(64, 64, 8));

[view]
row gap:20 align:end wrap font_size:12 color:$theme.muted
    col gap:6 align:center
        image src:checker alt:"A checkerboard, smoothed" raster:linear width:120 height:120
        text "linear"
    col gap:6 align:center
        image src:checker alt:"A checkerboard, with hard pixels" raster:nearest width:120 height:120
        text "nearest"
