[logic]
let width = memo(|| use_surface_width().round() as i32);
let height = memo(|| use_surface_height().round() as i32);

[view]
text "{$width} × {$height}" font_size:22 color:$theme.ink
