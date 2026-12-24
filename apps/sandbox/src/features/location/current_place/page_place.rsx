[logic]
let on_page = memo(|| {
    use_page_anchor_at(48.0).map_or_else(
        || "none: each section here scrolls itself".to_string(),
        |name| name.to_string(),
    )
});

[view]
text "Under a 48px line of the primary scroll: {$on_page}" font_size:13 color:$theme.ink
