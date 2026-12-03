[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
use crate::shared::components::prop_row::{PropRowProps, prop_row};
use crate::shared::demo_images::{make_checker, make_gradient, make_radial_alpha};
use std::sync::Arc;

// Bitmaps generated pixel-by-pixel at startup — see demo_images.rs. Any Arc<ImageData> works as a src.
let gradient = Arc::new(make_gradient(128, 128));
let checker = Arc::new(make_checker(64, 64, 8));
let alpha = Arc::new(make_radial_alpha(128, 128));

[style]
@swatch
    gap: 6
    align: center

[view]
col gap:20
    doc_header kicker:"MEDIA" title:"Images" desc:"image draws an RGBA bitmap named by its alt. Feed it an Arc<ImageData> built in Rust, a quoted path that is decoded and baked into the binary at build time, or where a load stands."
    example title:"A procedural bitmap built from raw pixels"
        card
            image src:gradient alt:"A gradient from corner to corner" width:128 height:128
        code_line code:"let gradient = Arc::new(make_gradient(128, 128));   image src:gradient alt:'…'"
    example title:"Scaling filter — Linear smooths, Nearest keeps hard pixels"
        card
            row gap:20 align:end wrap
                col @swatch
                    image src:checker alt:"A checkerboard, smoothed" raster:linear width:120 height:120
                    text "Linear" font_size:12 color:$theme.muted
                col @swatch
                    image src:checker alt:"A checkerboard, with hard pixels" raster:nearest width:120 height:120
                    text "Nearest" font_size:12 color:$theme.muted
        code_line code:"image src:checker alt:'…' raster:nearest   (a 64px bitmap upscaled to 120)"
    example title:"object-fit — how the bitmap fills a non-square box"
        card
            row gap:20 wrap align:start
                col @swatch
                    image src:gradient alt:"" fit:contain width:150 height:80
                    text "contain (default)" font_size:12 color:$theme.muted
                col @swatch
                    image src:gradient alt:"" fit:cover width:150 height:80
                    text "cover" font_size:12 color:$theme.muted
                col @swatch
                    image src:gradient alt:"" fit:fill width:150 height:80
                    text "fill" font_size:12 color:$theme.muted
        code_line code:"image src:gradient alt:'' fit:cover width:150 height:80"
    example title:"A PNG baked from disk at build time"
        card
            row gap:20 align:center
                image src:"dot.png" alt:"A baked dot" width:64 height:64 priority
                image src:"dot.png" alt:"" raster:nearest width:96 height:96
        code_line code:"image src:'assets/dot.png' alt:'…'   (decoded + baked, no runtime loader)"
        code_line code:"on the web: a file beside the page, fetched first with priority"
    example title:"Attributes"
        col gap:6
            prop_row name:"src" values:"Arc<ImageData> · 'path'" about:"Runtime bitmap, or a baked file path."
            prop_row name:"filter" values:"Linear · Nearest" about:"Sampling when scaled (default Linear)."
            prop_row name:"fit" values:"contain · cover · fill" about:"Aspect handling in the box (default contain)."
            prop_row name:"priority" values:"flag" about:"On the web, fetched at once rather than lazily."
