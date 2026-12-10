[logic]
let safe_area = memo(|| {
    let insets = telar::use_safe_area_insets();
    format!(
        "top {} · right {} · bottom {} · left {}",
        insets.top, insets.right, insets.bottom, insets.left
    )
});

[view]
text "{$safe_area}" font_size:13 color:$theme.ink
