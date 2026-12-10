[logic]
let caption: Option<&'static str> = Some("read from a plain Option, decided once");

[view]
match caption
    Some(note)
        text "{note}" font_size:13 color:$theme.ink
    None
        text "no caption" font_size:13 color:$theme.muted
