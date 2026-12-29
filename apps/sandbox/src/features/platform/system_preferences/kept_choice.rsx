[logic]
use telar::Stored;

const TEXT_SIZE: Stored<f32> = Stored::new("sandbox.text_size", 1);

let size = TEXT_SIZE.signal(16.0);

[view]
col gap:12
    text "It is read at this size the next time too" font_size:$size color:$theme.ink
    slider label:"Text size" value:size min:12.0 max:28.0 step:1.0
