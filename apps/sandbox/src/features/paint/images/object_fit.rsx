[logic]
use crate::shared::demo_images::make_gradient;
use std::sync::Arc;

let gradient = Arc::new(make_gradient(128, 128));

[view]
row gap:20 wrap align:start font_size:12 color:$theme.muted
    col gap:6 align:center
        image src:gradient alt:"" fit:contain width:150 height:80
        text "contain (the default)"
    col gap:6 align:center
        image src:gradient alt:"" fit:cover width:150 height:80
        text "cover"
    col gap:6 align:center
        image src:gradient alt:"" fit:fill width:150 height:80
        text "fill"
