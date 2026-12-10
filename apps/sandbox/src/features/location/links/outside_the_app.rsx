[style]
@link_box
    fill: $theme.surface_alt
    radius: 8
    pad_x: 14
    pad_y: 6
    font_size: 14
    color: $theme.primary

[view]
row gap:10 align:center wrap
    box @link_box to:external("https://github.com/AdrielGBM/telar") hover_style(fill:$theme.border)
        text "Telar's repository"
    box @link_box to:external("mailto:someone@example.com") hover_style(fill:$theme.border)
        text "Write an email"
