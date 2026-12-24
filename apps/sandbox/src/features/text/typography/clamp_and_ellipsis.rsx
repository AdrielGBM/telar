[view]
col gap:8 font_size:14
    text "This paragraph is clamped to two lines with lines:2, so however long the copy gets the box never grows past two lines and the overflow is simply dropped." color:$theme.muted max_lines:2
    text "With ellipsis the truncated tail is replaced by a … so it reads as intentionally cut rather than abruptly clipped at the boundary." color:$theme.ink max_lines:2 ellipsis
    text "A single-line label that ellipsizes when it runs out of room in its box." color:$theme.primary max_lines:1 ellipsis max_width:300
