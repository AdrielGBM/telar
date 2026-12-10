[logic]
let primary = memo(|| match use_primary_scroll() {
    Some(page) => format!(
        "{}% of the page",
        (page.progress(Axis::Vertical) * 100.0).round()
    ),
    None => "none: each section here scrolls itself".to_string(),
});

[view]
text "Primary scroll: {$primary}" font_size:13 color:$theme.ink
