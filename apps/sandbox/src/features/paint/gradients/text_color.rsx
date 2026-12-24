[style]
@words
    font_size: 40
    font_weight: heavy
    align_self: start

[view]
col gap:8 width:100%
    text @words "Horizon" color:linear(horizontal, $theme.primary, $theme.purple, $theme.danger)
    text @words "Sunrise" color:linear($theme.warning, $theme.danger)
