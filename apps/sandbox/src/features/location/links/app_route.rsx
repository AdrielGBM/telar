[logic]
let page = signal(1u32);

[style]
@link_box
    fill: $theme.surface_alt
    radius: 8
    pad_x: 14
    pad_y: 6
    font_size: 14

[view]
row gap:10 align:center wrap
    box @link_box to:Location::root().segment("links").segment($page.to_string()) hover_style(fill:$theme.border)
        text "Open /links/{$page}" color:$theme.primary
    button label:"Next page" variant:ghost on_press:(|_| page.set(page.get() + 1))
