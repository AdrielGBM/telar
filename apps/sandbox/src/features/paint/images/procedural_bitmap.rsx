[logic]
use crate::shared::demo_images::make_gradient;
use std::sync::Arc;

let gradient = Arc::new(make_gradient(128, 128));

[view]
image src:gradient alt:"A gradient from corner to corner" width:128 height:128
