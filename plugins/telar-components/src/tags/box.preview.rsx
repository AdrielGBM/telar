[logic]
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Built-in tags/box" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
box pad:16 radius:8 fill:$theme.surface_alt
    text "Box"

[preview "Fill, frame and shadow" matrix:themes]
row gap:16 wrap
    box width:80 height:80 radius:8 fill:$theme.primary
    box width:80 height:80 radius:8 stroke:$theme.border stroke_width:2
    box width:80 height:80 radius:full fill:linear($theme.primary, $theme.info)
    box width:80 height:80 radius:8 fill:$theme.surface shadow_y:6 shadow_blur:16 shadow_color:#00000040

[preview "Held to a ratio"]
col width:240 gap:12
    box width:100% aspect:(16.0 / 9.0) radius:8 fill:$theme.surface_alt align:center justify:center
        text "16 : 9"
    box width:100% aspect:4 radius:8 fill:$theme.surface_alt align:center justify:center
        text "4 : 1"

[preview "Pressed" signals(presses:0u32) matrix:themes]
col gap:8
    box role:button pad_x:16 pad_y:8 radius:8 fill:$theme.surface_alt hover_style(fill:$theme.highlight_low) active_style(fill:$theme.highlight_high) on_press:(move |_| presses.update(|n| *n += 1))
        text "Duplicate"
    text "Copies: {$presses}"

[play]
canvas.click(by_role(Role::Button).named("Duplicate"))?;
canvas.expect(by_text("Copies: 1"))?;

[preview "Set over another" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
box width:200 height:120 radius:8 fill:$theme.surface_alt
    box absolute inset_top:8 inset_end:8 pad_x:8 pad_y:4 radius:full fill:$theme.primary
        text "New" font_size:12 color:$theme.on_primary

[preview "Turned and scaled"]
row gap:48
    box width:64 height:64 radius:8 fill:$theme.primary rotate:15
    box width:64 height:64 radius:8 fill:$theme.primary scale:0.75
    box width:64 height:64 radius:8 fill:$theme.primary opacity:0.4
